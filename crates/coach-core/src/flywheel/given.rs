//! The most energy that he can have given between two moments, by what his power meter tells.
//!
//! A power is a mean, and of what: the time since the reading before, or, of pedals that count whole turns, the last turn that
//! has ended. Those say 0 W during the first turn, and the last one again during any that is longer than the time between
//! two readings. What they say then is no power of that time but nothing at all, and the turn that is under way is told
//! afterwards, or never if he stops in it.

use crate::units::Instant;

use super::{LATE_MS, READING_MS, SHIFT_MS, Told};

/// After so long without a reading one is missing.
const OVERDUE_MS: u64 = READING_MS * 3 / 2;

/// A power that the meter has told, in watts.
#[derive(Debug, Clone, Copy)]
pub(super) struct Power {
    pub(super) watts: f64,
    pub(super) at: Instant,
}

impl Told for Power {
    fn at(&self) -> Instant {
        self.at
    }
}

/// The time between two readings, and what the second of them says.
#[derive(Debug, Clone, Copy)]
struct Piece {
    since: Instant,
    until: Instant,
    watts: f64,
    /// The turn of which that is the mean, in milliseconds; 0 if it is that of this time.
    turn: u64,
    /// It is neither 0 nor of the turn that was told before.
    is_news: bool,
}

impl Piece {
    /// A reading is missing in it: nobody tells of all that he gave.
    fn is_hole(&self) -> bool {
        self.until.millis_since(self.since) > OVERDUE_MS
    }

    /// When the turn began of which it tells, if that has just ended.
    fn began(&self) -> u64 {
        self.until.0.saturating_sub(self.turn)
    }
}

/// What the meter has told.
#[derive(Debug, Clone)]
pub(super) struct Given(Vec<Piece>);

impl Given {
    /// These readings, and how long the turn was of which each of them tells.
    pub(super) fn new(powers: &[Power], turn: impl Fn(Instant) -> u64) -> Self {
        let mut pieces: Vec<Piece> = Vec::with_capacity(powers.len());
        // The last turn that was told has not ended before this.
        let mut ended = None;
        for &Power { watts, at } in powers {
            let since = pieces.last().map(|last| last.until);
            let since = since.unwrap_or(Instant(at.0.saturating_sub(READING_MS)));
            let turn = if watts > 0.0 { turn(at) } else { 0 };
            // One that is longer than all the time since then is the same turn again.
            let is_news = watts > 0.0 && ended.is_none_or(|ended| turn <= at.millis_since(ended));
            if is_news {
                ended = Some(since);
            }
            pieces.push(Piece {
                since,
                until: at,
                watts,
                turn,
                is_news,
            });
        }
        Self(pieces)
    }

    /// What is known of it until this moment, or none as long as it has not all been told. `gains` says whether the wheel has
    /// become faster between two moments.
    pub(super) fn known(
        &self,
        until: Instant,
        gains: impl Fn(Instant, Instant) -> bool,
    ) -> Option<Known> {
        // A meter is behind by a reading, or by the turn under way, and that is no longer than the one before.
        let mut turn = 0;
        let mut last = self.0.iter().position(|piece| {
            if piece.watts > 0.0 {
                turn = piece.turn;
            }
            piece.until.millis_since(until) >= turn.max(READING_MS)
        })?;
        let mut since = self.0.first()?.began();
        let within = self.0.iter().enumerate();
        for (n, piece) in within.take_while(|(_, piece)| piece.since < until) {
            if piece.is_hole() {
                // Nor how late the reading after it is, and whether that is of the time that is missing.
                since = piece.until.0;
            }
            if !piece.is_news && gains(piece.since, piece.until.min(until)) {
                let next = n + self.0[n..].iter().position(|piece| piece.is_news)?;
                since = self.0[next].began();
                last = last.max(next);
            }
        }
        Some(Known::new(&self.0[..=last], since))
    }
}

/// What he can have given at most, from the moment on from which that is known.
#[derive(Debug, Clone)]
pub(super) struct Known {
    since: u64,
    /// The most watts of all.
    most: f64,
    /// For each reading when it came, what he had given by then, in joules, since the first of them, and whether nobody knows
    /// where between it and the one before that was given.
    sums: Vec<(u64, f64, bool)>,
}

impl Known {
    fn new(pieces: &[Piece], since: u64) -> Self {
        let told = pieces.iter().enumerate().map(|(n, piece)| {
            // A meter may tell the mean of a second or the power of a moment, and he may have stopped or begun in between: no
            // more than the higher of the two. And as much as in the turn that this was a part of.
            let higher = if n > 0 { pieces[n - 1].watts } else { 0.0 }.max(piece.watts);
            let turns = pieces[n..]
                .iter()
                .filter(|later| later.began() < piece.until.0);
            let watts = turns.map(|turn| turn.watts).fold(higher, f64::max);
            // He gives more at the end of a turn that sets a wheel off than at its beginning.
            let mut turns = pieces[n..]
                .iter()
                .filter(|later| later.began() < later.since.0);
            (watts, turns.any(|turn| turn.began() < piece.until.0))
        });
        let told: Vec<_> = told.collect();
        let most = told.iter().map(|(watts, _)| *watts).fold(0.0, f64::max);
        let mut sum = 0.0;
        let sums = pieces
            .iter()
            .zip(told)
            .enumerate()
            .map(|(n, (piece, (watts, is_lump)))| {
                if n > 0 {
                    // Of the time before anything was known of it he is taken to have given as much as he ever did since: too much
                    // makes the wheel seem heavier, which is what it is taken for anyway.
                    let watts = if piece.until.0 <= since { most } else { watts };
                    sum += watts * piece.until.millis_since(piece.since) as f64 / 1000.0;
                }
                (piece.until.0, sum, is_lump)
            });
        Self {
            since,
            most,
            sums: sums.collect(),
        }
    }

    /// Whether it is known from this moment on, or as good as: a power is told up to a reading late.
    pub(super) fn is_since(&self, begin: Instant) -> bool {
        self.since <= begin.0 + READING_MS
    }

    /// The most that he can have given to the wheel between two speeds, in joules, however far the two
    /// sensors are apart.
    pub(super) fn gave(&self, since: Instant, until: Instant) -> f64 {
        let long = until.millis_since(since).max(READING_MS) as i64;
        let shifts = (-(LATE_MS as i64)..=READING_MS as i64).step_by(SHIFT_MS);
        let gave = shifts.map(|shift| {
            let until = until.0 as i64 + shift;
            self.by(until).1 - self.by(until - long).0
        });
        gave.fold(0.0, f64::max)
    }

    /// What he had given by that moment, at least and at most.
    fn by(&self, millis: i64) -> (f64, f64) {
        let (Some(&(first, ..)), Some(&(_, all, _))) = (self.sums.first(), self.sums.last()) else {
            return (0.0, 0.0);
        };
        let earlier = first as i64 - millis;
        if earlier >= 0 {
            let missing = self.most * earlier as f64 / 1000.0;
            return (-missing, -missing);
        }
        let within = self.sums.windows(2).find(|two| two[1].0 as i64 >= millis);
        within.map_or((all, all), |two| {
            let ((since, before, _), (until, after, is_lump)) = (two[0], two[1]);
            let passed = (millis - since as i64) as f64 / (until - since) as f64;
            if is_lump && passed < 1.0 {
                (before, after)
            } else {
                let by = before + (after - before) * passed;
                (by, by)
            }
        })
    }
}
