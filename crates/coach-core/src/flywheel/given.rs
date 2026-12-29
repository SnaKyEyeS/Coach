//! The most energy that he can have given between two moments, by what his power meter tells.
//!
//! A power is a mean, and of what: the time since the reading before, or, of pedals that count whole turns, the last turn that
//! has ended. Those say 0 W during the first turn, and the last one again during any that is longer than the time between
//! two readings. What they say then is no power of that time but nothing at all, and the turn that is under way is told
//! afterwards, or never if he stops in it.

use crate::units::Instant;

use super::{LATE_MS, READING_MS, SHIFT_MS, Told};

/// So many times the mean of a turn he may give for a part of it. Legs that set a wheel off push with about the same force
/// all the time, so their power grows with the speed, from nothing to twice the mean; and so it does in every stroke.
const UNEVEN: f64 = 2.0;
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
    fn began(&self) -> Instant {
        Instant(self.until.0.saturating_sub(self.turn))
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
        // Of the turn that was under way then the next one that is told says something, or nobody does if he never ended it.
        let of_then = self.0.iter().position(|piece| piece.until >= until)?;
        if self.0[of_then].turn > 0 {
            let mut later = self.0[of_then + 1..].iter();
            last = last.max(of_then + 1 + later.position(|piece| piece.is_news)?);
        }
        let mut since = self.0.first()?.began();
        let within = self.0.iter().enumerate();
        for (n, piece) in within.take_while(|(_, piece)| piece.since < until) {
            if piece.is_hole() {
                // Nor how late the reading after it is, and whether that is of the time that is missing.
                since = piece.until;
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
    since: Instant,
    /// The most watts of all.
    most: f64,
    /// What he had given by some moments, the first of them the first reading.
    sums: Vec<Sum>,
}

/// What he had given by then, in joules.
#[derive(Debug, Clone, Copy)]
struct Sum {
    at: f64,
    joules: f64,
    /// Since the moment before he has turned the cranks once, and that took long: he need not have given it evenly.
    is_long: bool,
}

impl Known {
    fn new(pieces: &[Piece], since: Instant) -> Self {
        let most = pieces.iter().map(|piece| piece.watts).fold(0.0, f64::max);
        let mut sums: Vec<Sum> = Vec::with_capacity(pieces.len());
        // Until when it has been told.
        let mut told = 0.0;
        for (n, piece) in pieces.iter().enumerate() {
            let at = piece.until.0 as f64;
            let Some(&last) = sums.last() else {
                sums.push(Sum {
                    at,
                    joules: 0.0,
                    is_long: false,
                });
                told = at;
                continue;
            };
            let is_long = piece.is_news && piece.began() < piece.since;
            if is_long {
                // A turn that is longer than the time since the reading before: it is told now, and what the readings said
                // meanwhile was nothing.
                let began = (piece.began().0 as f64).max(told);
                while sums.len() > 1 && sums[sums.len() - 2].at >= began {
                    sums.pop();
                }
                if let [.., before, last] = sums.as_mut_slice()
                    && last.at > began
                {
                    let passed = (began - before.at) / (last.at - before.at);
                    last.joules = before.joules + (last.joules - before.joules) * passed;
                    last.at = began;
                }
                let joules = sums.last().map_or(0.0, |last| last.joules);
                sums.push(Sum {
                    at,
                    joules: joules + piece.watts * piece.turn as f64 / 1000.0,
                    is_long: true,
                });
            } else {
                // A meter may tell the mean of a second or the power of a moment, and he may have stopped or begun in
                // between: no more than the higher of the two. Of the time before anything was known of it he is taken to
                // have given as much as he ever did since: too much makes the wheel seem heavier, which is what it is
                // taken for anyway.
                let watts = if piece.since < since {
                    most
                } else {
                    piece.watts.max(pieces[n - 1].watts)
                };
                sums.push(Sum {
                    at,
                    joules: last.joules + watts * (at - last.at) / 1000.0,
                    is_long: false,
                });
            }
            if piece.is_news {
                told = at;
            }
        }
        Self { since, most, sums }
    }

    /// Whether it is known from this moment on, or as good as: a power is told up to a reading late.
    pub(super) fn is_since(&self, begin: Instant) -> bool {
        self.since.0 <= begin.0 + READING_MS
    }

    /// The most that he can have given to the wheel between two speeds, in joules, however far the two
    /// sensors are apart.
    pub(super) fn gave(&self, since: Instant, until: Instant) -> f64 {
        let long = until.millis_since(since).max(READING_MS) as f64;
        let shifts = (0..=(LATE_MS + READING_MS) / SHIFT_MS).map(|n| n * SHIFT_MS);
        let gave = shifts.map(|shift| {
            let until = (until.0 + shift) as f64 - LATE_MS as f64;
            self.by(until).1 - self.by(until - long).0
        });
        gave.fold(0.0, f64::max)
    }

    /// What he had given by that moment, at least and at most.
    fn by(&self, at: f64) -> (f64, f64) {
        let (Some(first), Some(last)) = (self.sums.first(), self.sums.last()) else {
            return (0.0, 0.0);
        };
        if at <= first.at {
            let missing = self.most * (first.at - at) / 1000.0;
            return (-missing, -missing);
        }
        let within = self.sums.windows(2).find(|two| two[1].at >= at);
        within.map_or((last.joules, last.joules), |two| {
            let (from, all) = (two[0].joules, two[1].joules - two[0].joules);
            let passed = (at - two[0].at) / (two[1].at - two[0].at).max(1.0);
            if two[1].is_long {
                let (least, most) = (UNEVEN * passed - (UNEVEN - 1.0), UNEVEN * passed);
                (from + all * least.max(0.0), from + all * most.min(1.0))
            } else {
                (from + all * passed, from + all * passed)
            }
        })
    }
}
