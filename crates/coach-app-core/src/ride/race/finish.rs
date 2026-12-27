//! How a race's finish shows: where the last kilometre begins, the mark beside the distance to
//! go, and the brief notices on the race card.
//!
//! All of it is read from what the race tells. Nothing here reaches the simulation or the trainer.

use std::time::Duration;

use serde::{Deserialize, Serialize};

/// The last kilometre, in metres: where the flamme rouge stands.
pub(super) const LAST_KILOMETRE_M: f64 = 1000.0;
/// A race shorter than this has no flamme rouge: it would hang over the start.
const SHORTEST_WITH_IT_M: f64 = 1200.0;
/// Under so many metres the finish is in sight: its mark replaces the flamme rouge's.
const FINISH_IN_SIGHT_M: f64 = 100.0;
/// For how long, in seconds of riding, a notice stands.
const NOTICE_TOLD_S: f64 = 10.0;

/// Where the flamme rouge stands, in metres from the beginning of the course, every lap counted;
/// none in a race that is too short for one.
pub(super) fn flamme_m(finish_m: f64, start_m: f64) -> Option<f64> {
    (finish_m - start_m >= SHORTEST_WITH_IT_M).then_some(finish_m - LAST_KILOMETRE_M)
}

/// The mark that stands beside the distance to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DistanceMark {
    /// The last kilometre: the flamme rouge's small red triangle.
    LastKilometre,
    /// Less than 100 m: the chequered flag of the finish.
    Finish,
}

/// The mark for `left_m` to go, in a race with a flamme rouge or without.
pub(super) fn distance_mark(left_m: f64, has_flamme: bool) -> Option<DistanceMark> {
    if left_m < FINISH_IN_SIGHT_M {
        Some(DistanceMark::Finish)
    } else if has_flamme && left_m <= LAST_KILOMETRE_M {
        Some(DistanceMark::LastKilometre)
    } else {
        None
    }
}

/// What a brief notice is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceNoticeKind {
    /// The flag has dropped after a neutral roll-out.
    Flag,
    /// The last kilometre has begun.
    LastKilometre,
    /// A lap is over and it was not the last.
    LapsToGo,
}

/// A brief notice on the race card: told for 10 s of riding, and replaced by a later one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveNotice {
    /// What about.
    pub kind: RaceNoticeKind,
    /// It in words: "Racing", "Last kilometre", "2 laps to go", "Last lap".
    pub text: String,
    /// How long ago it was, in seconds of riding.
    pub age_s: f64,
}

/// What the notices go by, at one moment of a race that the rider has not finished.
#[derive(Debug, Clone, Copy)]
pub(super) struct Moment {
    /// The time of riding since the race began.
    pub raced: Duration,
    /// Whether it began with a flag, after a roll-out.
    pub had_flag: bool,
    /// The lap he is in, from 1, and how many there are.
    pub lap: u32,
    pub laps: u32,
    /// How far he has to go.
    pub left_m: f64,
    /// Whether the race has a flamme rouge.
    pub has_flamme: bool,
}

/// Notices as the race goes on. Only a change seen from one moment to the next says one: a ride
/// that is carried on in the last kilometre is not told of it anew.
#[derive(Debug, Default)]
pub(super) struct Notices {
    /// The lap and the distance to go at the last moment.
    before: Option<(u32, f64)>,
    /// The latest of those that the race has passed, and when, in the race's time.
    latest: Option<(RaceNoticeKind, String, Duration)>,
}

impl Notices {
    /// Notes this moment and returns what is told now.
    pub(super) fn tell(&mut self, now: Moment) -> Option<LiveNotice> {
        if let Some((lap, left_m)) = self.before {
            if now.lap > lap && now.lap <= now.laps {
                let text = match now.laps - now.lap + 1 {
                    1 => "Last lap".to_owned(),
                    left => format!("{left} laps to go"),
                };
                self.latest = Some((RaceNoticeKind::LapsToGo, text, now.raced));
            }
            let entered = left_m > LAST_KILOMETRE_M && now.left_m <= LAST_KILOMETRE_M;
            if now.has_flamme && entered {
                let text = "Last kilometre".to_owned();
                self.latest = Some((RaceNoticeKind::LastKilometre, text, now.raced));
            }
        }
        self.before = Some((now.lap, now.left_m));
        let (kind, text, since) = match &self.latest {
            Some((kind, text, since)) => (*kind, text.clone(), *since),
            None if now.had_flag => (RaceNoticeKind::Flag, "Racing".to_owned(), Duration::ZERO),
            None => return None,
        };
        let age_s = now.raced.saturating_sub(since).as_secs_f64();
        (age_s < NOTICE_TOLD_S).then_some(LiveNotice { kind, text, age_s })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(seconds: f64, lap: u32, left_m: f64) -> Moment {
        Moment {
            raced: Duration::from_secs_f64(seconds),
            had_flag: false,
            lap,
            laps: 3,
            left_m,
            has_flamme: true,
        }
    }

    fn told(notice: Option<LiveNotice>) -> Option<(RaceNoticeKind, String, f64)> {
        notice.map(|notice| (notice.kind, notice.text, notice.age_s))
    }

    #[test]
    fn a_race_long_enough_has_a_flamme_rouge_one_kilometre_before_the_finish() {
        assert_eq!(flamme_m(6000.0, 0.0), Some(5000.0));
        assert_eq!(flamme_m(1200.0, 0.0), Some(200.0));
        assert_eq!(flamme_m(1199.0, 0.0), None);
        // A roll-out on a road ridden once is not raced.
        assert_eq!(flamme_m(2000.0, 900.0), None);
        assert_eq!(flamme_m(3000.0, 500.0), Some(2000.0));
    }

    #[test]
    fn the_mark_beside_the_distance() {
        use DistanceMark::{Finish, LastKilometre};
        for (left_m, mark) in [
            (1001.0, None),
            (1000.0, Some(LastKilometre)),
            (101.0, Some(LastKilometre)),
            (100.0, Some(LastKilometre)),
            (99.0, Some(Finish)),
            (0.0, Some(Finish)),
        ] {
            assert_eq!(distance_mark(left_m, true), mark, "{left_m}");
        }
        assert_eq!(distance_mark(500.0, false), None);
        assert_eq!(distance_mark(50.0, false), Some(Finish));
    }

    #[test]
    fn a_line_crossed_says_how_many_laps_are_left_and_the_last_line_says_nothing() {
        use RaceNoticeKind::LapsToGo;
        let mut notices = Notices::default();
        assert_eq!(notices.tell(at(100.0, 1, 9000.0)), None);
        let two = told(notices.tell(at(101.0, 2, 6000.0)));
        assert_eq!(two, Some((LapsToGo, "2 laps to go".to_owned(), 0.0)));
        let still = told(notices.tell(at(110.0, 2, 5900.0)));
        assert_eq!(still, Some((LapsToGo, "2 laps to go".to_owned(), 9.0)));
        assert_eq!(notices.tell(at(111.0, 2, 5800.0)), None);
        let last = told(notices.tell(at(400.0, 3, 3000.0)));
        assert_eq!(last, Some((LapsToGo, "Last lap".to_owned(), 0.0)));
        // It is said once: the lap stays the last one.
        for seconds in [411.0, 600.0, 900.0] {
            assert_eq!(notices.tell(at(seconds, 3, 2000.0)), None);
        }
        assert_eq!(
            notices.tell(at(1000.0, 3, 0.0)).map(|n| n.kind),
            Some(RaceNoticeKind::LastKilometre)
        );
        assert_eq!(notices.tell(at(1011.0, 3, 0.0)), None);
    }

    #[test]
    fn the_last_kilometre_is_told_once_as_it_begins() {
        use RaceNoticeKind::LastKilometre;
        let mut notices = Notices::default();
        assert_eq!(notices.tell(at(50.0, 3, 1005.0)), None);
        let begins = told(notices.tell(at(51.0, 3, 998.0)));
        assert_eq!(
            begins,
            Some((LastKilometre, "Last kilometre".to_owned(), 0.0))
        );
        assert_eq!(
            told(notices.tell(at(60.9, 3, 900.0))).map(|t| t.0),
            Some(LastKilometre)
        );
        assert_eq!(notices.tell(at(61.0, 3, 890.0)), None);
        assert_eq!(notices.tell(at(62.0, 3, 880.0)), None);
        // Carried on inside it, nobody is told anew.
        assert_eq!(Notices::default().tell(at(51.0, 3, 998.0)), None);
        // Without a flamme rouge there is nothing to say.
        let short = |left_m| Moment {
            has_flamme: false,
            ..at(5.0, 1, left_m)
        };
        let mut notices = Notices::default();
        assert_eq!(notices.tell(short(1010.0)), None);
        assert_eq!(notices.tell(short(990.0)), None);
    }

    #[test]
    fn a_later_notice_replaces_an_earlier_one() {
        let flagged = |seconds, lap, left_m| Moment {
            had_flag: true,
            ..at(seconds, lap, left_m)
        };
        let mut notices = Notices::default();
        let flag = told(notices.tell(flagged(0.0, 1, 3000.0)));
        assert_eq!(flag, Some((RaceNoticeKind::Flag, "Racing".to_owned(), 0.0)));
        // A lap of a minute, or so: the line is crossed while the flag still stands.
        let lap = told(notices.tell(flagged(4.0, 2, 2000.0)));
        assert_eq!(
            lap,
            Some((RaceNoticeKind::LapsToGo, "2 laps to go".to_owned(), 0.0))
        );
        let kilometre = told(notices.tell(flagged(6.0, 2, 1000.0)));
        assert_eq!(kilometre.map(|t| t.1), Some("Last kilometre".to_owned()));
        // The later one, and not the lap it replaced, runs out.
        assert_eq!(notices.tell(flagged(16.0, 2, 900.0)), None);
    }
}
