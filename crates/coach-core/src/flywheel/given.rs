//! The most energy that he can have given between two moments, by what his power meter tells.
//!
//! A power is a mean, and of what: the time since the reading before, or, of pedals that count whole turns, the last turn that
//! has ended. Those say 0 W during the first turn, and the last one again during any that is longer than the time between
//! two readings. What they say then is no power of that time but nothing at all, and the turn that is under way is told
//! afterwards, or never if he stops in it.
//!
//! What was given in a gap, or in a turn that nobody told of, is known to nobody, and a stretch begins only after it: at the
//! reading that follows, or a reading before that, for of that time it tells. **That is right for a speed that is told at
//! once and an approximation for a late one**: a speed that is two seconds old may still be of the gap, and then what he
//! gave there raises a speed that is told later (`what_was_given_in_a_missing_reading_teaches_nothing_when_the_speed_comes_later`,
//! open). In the same way a power that is told late may be missing just after a stretch. To begin two seconds later and to end
//! one sooner would follow from these limits, and was tried: with one reading in ten lost a light wheel is then known less often than
//! before the readings counted at their own times, and what is known of a usual one hardly changes.

use crate::units::Instant;

use super::{GAP_MS, LATE_MS, READING_MS, SHIFT_MS, Told};

/// So many times the mean of a turn he may give for a part of it. Legs that set a wheel off push with about the same force
/// all the time, so their power grows with the speed, from nothing to twice the mean; and so it does in every stroke.
const UNEVEN: f64 = 2.0;
/// So many of the last times between two readings say how often a meter tells. With fewer than the second it has not shown
/// it yet, and is taken for one that tells once a second, as they do.
const TIMES: usize = 16;
const FEWEST_TIMES: usize = 3;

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

/// How often the meter tells, by itself: nobody says it, and one that tells every other second misses nothing in two.
///
/// A reading that is lost can only make a time between two longer, and never shorter. So it is the shorter ones that say how
/// often a meter tells: it does so at least as often as it did in a quarter of the last times. For gaps to be taken
/// for its way three in four of them have to be gaps, over half a minute; and one that begins to tell more often is known by
/// four readings. That is kept through silences, for a rest does not change it.
#[derive(Debug, Clone, Default)]
pub(super) struct Rhythm {
    last: Option<Instant>,
    /// The last times between two readings, in milliseconds, the latest last.
    times: Vec<u64>,
}

impl Rhythm {
    pub(super) fn tells(&mut self, at: Instant) {
        let time = self.last.replace(at).map(|last| at.millis_since(last));
        // After a longer one the meter was gone, or slept while he rested.
        let Some(time) = time.filter(|time| *time <= GAP_MS) else {
            return;
        };
        if self.times.len() == TIMES {
            self.times.remove(0);
        }
        self.times.push(time);
    }

    /// The time of which a reading tells, in milliseconds: that between two of them, and a second at least.
    pub(super) fn reading(&self) -> u64 {
        if self.times.len() < FEWEST_TIMES {
            return READING_MS;
        }
        let mut times = self.times.clone();
        times.sort_unstable();
        times[(times.len() - 1) / 4].max(READING_MS)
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
    /// A reading is missing in it: nobody tells of all that he gave.
    is_hole: bool,
}

impl Piece {
    /// When the turn began of which it tells, if that has just ended.
    fn began(&self) -> Instant {
        Instant(self.until.0.saturating_sub(self.turn))
    }
}

/// What the meter has told.
#[derive(Debug, Clone)]
pub(super) struct Given {
    pieces: Vec<Piece>,
    /// The time of which a reading tells ([`Rhythm::reading`]).
    reading: u64,
}

impl Given {
    /// These readings of a meter that tells so often, and how long the turn was of which each of them tells.
    pub(super) fn new(powers: &[Power], rhythm: &Rhythm, turn: impl Fn(Instant) -> u64) -> Self {
        let reading = rhythm.reading();
        let mut pieces: Vec<Piece> = Vec::with_capacity(powers.len());
        // The last turn that was told has not ended before this.
        let mut ended = None;
        for &Power { watts, at } in powers {
            let since = pieces.last().map(|last| last.until);
            let since = since.unwrap_or(Instant(at.0.saturating_sub(reading)));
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
                // It is nearer to two of its times than to one.
                is_hole: at.millis_since(since) > reading * 3 / 2,
            });
        }
        Self { pieces, reading }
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
        let mut last = self.pieces.iter().position(|piece| {
            if piece.watts > 0.0 {
                turn = piece.turn;
            }
            piece.until.millis_since(until) >= turn.max(self.reading)
        })?;
        // Of the turn that was under way then the next one that is told says something, or nobody does if he never ended it.
        let of_then = self.pieces.iter().position(|piece| piece.until >= until)?;
        if self.pieces[of_then].turn > 0 {
            let mut later = self.pieces[of_then + 1..].iter();
            last = last.max(of_then + 1 + later.position(|piece| piece.is_news)?);
        }
        let mut since = self.pieces.first()?.began();
        let within = self.pieces.iter().enumerate();
        for (n, piece) in within.take_while(|(_, piece)| piece.since < until) {
            if piece.is_hole {
                // The reading after it is not of the time that is missing, for that was longer.
                since = piece.until;
            }
            if !piece.is_news && gains(piece.since, piece.until.min(until)) {
                let next = n + self.pieces[n..].iter().position(|piece| piece.is_news)?;
                since = self.pieces[next].began();
                last = last.max(next);
            }
        }
        Some(Known::new(&self.pieces[..=last], since, self.reading))
    }
}

/// What he can have given at most, from the moment on from which that is known.
#[derive(Debug, Clone)]
pub(super) struct Known {
    since: Instant,
    /// The time of which a reading tells.
    reading: u64,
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
    fn new(pieces: &[Piece], since: Instant, reading: u64) -> Self {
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
        Self {
            since,
            reading,
            most,
            sums,
        }
    }

    /// Whether it is known from this moment on: the first reading of all that count tells of the time before it.
    pub(super) fn is_since(&self, begin: Instant) -> bool {
        self.since.0 <= begin.0 + self.reading
    }

    /// The most that he can have given to the wheel between two speeds, in joules, however far the two
    /// sensors are apart.
    pub(super) fn gave(&self, since: Instant, until: Instant) -> f64 {
        let long = until.millis_since(since).max(self.reading) as f64;
        let shifts = (0..=(LATE_MS + self.reading).div_ceil(SHIFT_MS)).map(|n| n * SHIFT_MS);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// What a meter is taken for that has told after each of these times, in milliseconds.
    fn heard(rhythm: &mut Rhythm, times: impl IntoIterator<Item = u64>) -> u64 {
        let mut at = rhythm.last.unwrap_or(Instant(5000)).0;
        if rhythm.last.is_none() {
            rhythm.tells(Instant(at));
        }
        for time in times {
            at += time;
            rhythm.tells(Instant(at));
        }
        rhythm.reading()
    }

    /// Once a second, or every so many: that shows after four readings, and until then it is once a second. One that tells more
    /// often than that is as if it did not.
    #[test]
    fn a_meter_shows_how_often_it_tells() {
        for (every, reading) in [
            (250, 1000),
            (1000, 1000),
            (1300, 1300),
            (1600, 1600),
            (2000, 2000),
        ] {
            let mut rhythm = Rhythm::default();
            assert_eq!(heard(&mut rhythm, [every; 2]), 1000);
            assert_eq!(heard(&mut rhythm, [every]), reading);
            // He rests, and it sleeps.
            assert_eq!(heard(&mut rhythm, [40_000]), reading);
            assert_eq!(heard(&mut rhythm, [every; 60]), reading);
        }
    }

    /// Readings that are lost do not make a meter one that tells seldom: every third or every other one in the long run, one
    /// at the very beginning, or eleven in a row of which each second one is.
    #[test]
    fn a_meter_of_which_readings_are_lost_tells_no_less_often() {
        for lost in [
            vec![2000, 1000, 1000],
            vec![2000, 1000],
            vec![1000, 2000, 2000],
            [vec![1000; 5], vec![2000; 11]].concat(),
        ] {
            let mut rhythm = Rhythm::default();
            for n in 0..20 {
                for time in &lost {
                    let reading = heard(&mut rhythm, [*time]);
                    assert_eq!(reading, 1000, "{lost:?}, {n}");
                }
            }
        }
    }

    /// Another meter takes its place, or it tells in another way from now on: seldom is believed after thirteen readings, often
    /// after four.
    #[test]
    fn a_meter_that_tells_in_another_way_from_now_on_is_known_again() {
        let mut rhythm = Rhythm::default();
        assert_eq!(heard(&mut rhythm, [1000; 30]), 1000);
        assert_eq!(heard(&mut rhythm, [2000; 12]), 1000);
        assert_eq!(heard(&mut rhythm, [2000]), 2000);
        assert_eq!(heard(&mut rhythm, [2000; 30]), 2000);
        assert_eq!(heard(&mut rhythm, [1000; 3]), 2000);
        assert_eq!(heard(&mut rhythm, [1000]), 1000);
    }
}
