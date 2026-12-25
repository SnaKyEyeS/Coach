//! FTP tests: the protocols as data, the workouts they make, and what counts in them.
//!
//! The figures are conventions, not physiology. Looked up on 2026-12-24:
//!
//! - **The ramp.** TrainerRoad describes its own test: "Starting with a 5-minute
//!   warmup", then it "gradually increases power in one-minute steps", from "a low
//!   percentage of a rider's previous FTP", and "We use 75% of your best one-minute
//!   power output as your FTP" (trainerroad.com, "Introducing the Group Ramp Test";
//!   the same in its help pages 360006903031 and 360003910912). Zwift Insider gives
//!   the same 75 % for Zwift's ramp test, whose steps are 20 W.
//!   CONFIRMED by the source: 5 min of warm-up, steps of a minute, 75 %.
//! - **Its size.** TrainerRoad publishes no figures. In its forum (thread 19124) a
//!   user reads them off the workout: "Starting at 46% of FTP for the warm-up, then
//!   bumps to 52%, 58%, 64% ... until failure"; a member of its staff remembers 5 or
//!   6 %. SECOND-HAND, and taken over: before, the warm-up was at 50 % and the first
//!   step below it, at 46 %. The result does not depend on it, only how long the test
//!   is.
//! - **95 % of 20 minutes**, CONFIRMED in the literature: "95% of the mean power
//!   output during a maximal 20-min effort", after H. Allen and A. Coggan, *Training
//!   and Racing with a Power Meter* (VeloPress 2010), in a study of 19 trained
//!   cyclists of whom 17 held the result for an hour (PubMed Central, PMC6886609).
//! - **The steps of the long test** are those of the owner's own set of workouts
//!   (decision 316): 15 min of warm-up, three fast minutes, 5 min easy, 5 min hard to
//!   empty the short reserves, 10 min easy, the 20 minutes, 10 min of cool-down.
//! - The length of the ramp's cool-down is ours.
//!
//! # What the long test needs from a trainer
//!
//! In its 20 minutes the rider chooses the power, so the trainer must resist without a
//! target. With virtual gears a free step is a road, flat unless the ride goes along one with
//! hills, on which he shifts as in a free ride. Without them such a step releases the trainer
//! (decision 61) and there is next to nothing to push against, so then **it is not ridden**.
//! The ramp is ridden in ERG mode and needs none of this.

use core::ops::Range;
use core::time::Duration;

use serde::{Deserialize, Serialize};

use crate::units::Watts;
use crate::workout::{Step, Target, Workout};

/// A way to test the FTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FtpProtocol {
    /// Steps of a minute, each harder, until the rider cannot go on.
    #[default]
    Ramp,
    /// Twenty minutes as hard as can be held evenly.
    TwentyMinutes,
}

/// What a protocol consists of.
struct Protocol {
    /// Its value in the settings, and its name on the wire.
    key: &'static str,
    /// What its workout is known by, also when a plan uses it.
    tag: &'static str,
    name: &'static str,
    description: &'static str,
    /// Why it cannot be ridden without virtual gears, if it cannot.
    needs_gears: Option<&'static str>,
    stages: &'static [Stage],
    /// Which of the stages is measured.
    counted: usize,
    /// The best average over so many seconds counts,
    best_s: u32,
    /// and so much of it is the FTP.
    share: f64,
}

/// A part of a protocol.
enum Stage {
    /// These steps, so many times.
    Steps(u32, &'static [Piece]),
    /// So many steps of this length, the first at this power in percent of FTP and each
    /// so much higher than the last.
    Rising {
        count: u32,
        seconds: u64,
        first: f64,
        by: f64,
        cue: &'static str,
    },
}

/// A step: seconds, power, and what the rider reads.
struct Piece(u64, Power, &'static str);

/// In percent of FTP.
enum Power {
    Steady(f64),
    Ramp(f64, f64),
    /// Up to the rider.
    Free,
}

/// Up to 196 % of FTP, just under what a workout may ask for: far above anything a rider
/// whose FTP is roughly right can reach.
static RAMP: Protocol = Protocol {
    key: "ramp",
    tag: "ftp-test-ramp",
    name: "Ramp test",
    description: "Short, very hard at the end, no pacing to get right. The trainer holds each \
                  target, which rises every minute. Keep pedalling until you can no longer hold \
                  your cadence, then stop: the cool-down starts by itself. FTP is taken as 75 % \
                  of your best minute.",
    needs_gears: None,
    stages: &[
        Stage::Steps(1, &[Piece(300, Power::Steady(46.0), "Warm-up")]),
        Stage::Rising {
            count: 25,
            seconds: 60,
            first: 52.0,
            by: 6.0,
            cue: "Ramp",
        },
        Stage::Steps(1, &[Piece(300, Power::Steady(50.0), "Cool-down")]),
    ],
    counted: 1,
    best_s: 60,
    share: 0.75,
};

static TWENTY_MINUTES: Protocol = Protocol {
    key: "twenty_minutes",
    tag: "ftp-test-20-min",
    name: "20-minute test",
    description: "One long even effort after a hard warm-up; you set the pace. The trainer \
                  holds the targets around it, but none during the 20 minutes: there you choose \
                  the power with cadence and gears. FTP is taken as 95 % of your 20-minute \
                  average.",
    needs_gears: Some(
        "The 20-minute test needs virtual gears: in its 20 minutes you choose the power yourself, \
         and without them the trainer gives you nothing to push against. Turn them on in the \
         settings, or ride the ramp test.",
    ),
    stages: &[
        Stage::Steps(1, &[Piece(900, Power::Ramp(50.0, 75.0), "Warm-up")]),
        Stage::Steps(
            3,
            &[
                Piece(60, Power::Steady(110.0), "Fast"),
                Piece(60, Power::Steady(55.0), "Easy"),
            ],
        ),
        Stage::Steps(
            1,
            &[
                Piece(300, Power::Steady(55.0), "Easy"),
                Piece(300, Power::Steady(105.0), "Hard, to open the legs"),
                Piece(600, Power::Steady(55.0), "Easy"),
            ],
        ),
        Stage::Steps(
            1,
            &[Piece(1200, Power::Free, "The most you can hold evenly")],
        ),
        Stage::Steps(1, &[Piece(600, Power::Ramp(60.0, 45.0), "Cool-down")]),
    ],
    counted: 3,
    best_s: 1200,
    share: 0.95,
};

impl Piece {
    fn step(&self) -> Step {
        let Self(seconds, power, cue) = self;
        let target = match power {
            Power::Steady(percent) => Target::percent(*percent),
            Power::Ramp(from, to) => Target::percent_ramp(*from, *to),
            Power::Free => Target::FreeRide,
        };
        Step::new(Duration::from_secs(*seconds), target).with_cue(*cue)
    }
}

impl Stage {
    /// How many steps it has.
    fn len(&self) -> usize {
        match self {
            Self::Steps(times, pieces) => *times as usize * pieces.len(),
            Self::Rising { count, .. } => *count as usize,
        }
    }

    fn add_to(&self, workout: Workout) -> Workout {
        match self {
            Self::Steps(1, pieces) => pieces
                .iter()
                .fold(workout, |workout, piece| workout.step(piece.step())),
            Self::Steps(times, pieces) => {
                let steps: Vec<Step> = pieces.iter().map(Piece::step).collect();
                workout.repeat(*times, &steps)
            }
            Self::Rising {
                count,
                seconds,
                first,
                by,
                cue,
            } => (0..*count).fold(workout, |workout, index| {
                let power = Power::Steady(first + by * f64::from(index));
                workout.step(Piece(*seconds, power, cue).step())
            }),
        }
    }
}

impl FtpProtocol {
    /// Every protocol, the one to preselect first.
    pub const ALL: [Self; 2] = [Self::Ramp, Self::TwentyMinutes];

    fn data(self) -> &'static Protocol {
        match self {
            Self::Ramp => &RAMP,
            Self::TwentyMinutes => &TWENTY_MINUTES,
        }
    }

    /// The protocol with this value in the settings
    /// ([`FTP_TEST`](crate::model::settings::FTP_TEST)); the first one if there is none.
    #[must_use]
    pub fn from_setting(value: &str) -> Self {
        let has = |protocol: &Self| protocol.data().key == value;
        Self::ALL.into_iter().find(has).unwrap_or_default()
    }

    /// Its value there.
    #[must_use]
    pub fn setting(self) -> &'static str {
        self.data().key
    }

    /// The tag its workout is known by, also when a plan uses it.
    #[must_use]
    pub fn tag(self) -> &'static str {
        self.data().tag
    }

    /// The protocol a workout follows, by its tag.
    #[must_use]
    pub fn of(workout: &Workout) -> Option<Self> {
        let has = |protocol: &Self| workout.tags.iter().any(|tag| tag == protocol.tag());
        Self::ALL.into_iter().find(has)
    }

    /// Its name on the screen.
    #[must_use]
    pub fn name(self) -> &'static str {
        self.data().name
    }

    /// What it is like, and how the result is found.
    #[must_use]
    pub fn description(self) -> &'static str {
        self.data().description
    }

    /// Why it cannot be ridden, with virtual gears or without, in words; `None` if it can. See "What the long test
    /// needs from a trainer" above.
    #[must_use]
    pub fn unavailable(self, has_gears: bool) -> Option<&'static str> {
        self.data().needs_gears.filter(|_| !has_gears)
    }

    /// The FTP to ride it by as long as the rider's is not known. The ramp rises until he
    /// gives up and its result is his best minute, so where it begins only decides how
    /// long it takes: warm-up at 92 W, then 104 W and 12 W more each minute, up to 392 W.
    /// A convention of ours. The long test is of no use without one.
    #[must_use]
    pub fn assumed_ftp(self) -> Option<Watts> {
        (self == Self::Ramp).then_some(Watts(200))
    }

    /// The test as a workout.
    #[must_use]
    pub fn workout(self) -> Workout {
        let data = self.data();
        let workout = Workout {
            description: data.description.to_owned(),
            tags: vec!["ftp test".to_owned(), data.tag.to_owned()],
            ..Workout::new(data.name)
        };
        let stages = data.stages.iter();
        stages.fold(workout, |workout, stage| stage.add_to(workout))
    }

    /// The steps that are measured, from 0.
    #[must_use]
    pub fn counted_steps(self) -> Range<usize> {
        let count = |stages: &[Stage]| stages.iter().map(Stage::len).sum();
        let data = self.data();
        count(&data.stages[..data.counted])..count(&data.stages[..=data.counted])
    }

    /// How long the average is that counts, in seconds, and the share of it that is the
    /// FTP.
    #[must_use]
    pub fn measure(self) -> (u32, f64) {
        (self.data().best_s, self.data().share)
    }

    /// What the part without a target is meant for, as a share of the FTP: the average that
    /// gives back the FTP he has. None for a test whose every step has a target.
    #[must_use]
    pub fn aim(self) -> Option<f64> {
        let data = self.data();
        let is_free = |piece: &Piece| matches!(piece.1, Power::Free);
        let has_free = matches!(&data.stages[data.counted],
            Stage::Steps(_, pieces) if pieces.iter().any(is_free));
        has_free.then(|| 1.0 / data.share)
    }

    /// Where the rider's giving up leads to, for a test that ends so: the steps that are
    /// ridden until then, and the one that follows.
    #[must_use]
    pub fn gives_up(self) -> Option<(Range<usize>, usize)> {
        let steps = self.counted_steps();
        let next = steps.end;
        (self == Self::Ramp).then_some((steps, next))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::settings::{FTP_TEST, SettingValue};
    use crate::problem::Validate as _;
    use crate::workout::Limits;

    #[test]
    fn the_protocols_are_workouts_like_others() {
        for protocol in FtpProtocol::ALL {
            let workout = protocol.workout();
            assert_eq!(workout.validate(), Ok(()));
            assert_eq!(FtpProtocol::of(&workout), Some(protocol));
            let read = Workout::from_json(&workout.to_json());
            assert_eq!(read.as_ref().ok().and_then(FtpProtocol::of), Some(protocol));
            // What the setting stores is what the wire says.
            let key = protocol.data().key;
            assert_eq!(serde_json::to_value(protocol).ok(), Some(key.into()));
            assert_eq!(FtpProtocol::from_setting(key), protocol);
            assert!(
                FTP_TEST
                    .spec
                    .check(&SettingValue::Text(key.to_owned()))
                    .is_ok()
            );
        }
        let default = SettingValue::Text(RAMP.key.to_owned());
        assert_eq!(FTP_TEST.spec.default_value(), default);
        assert_eq!(FtpProtocol::of(&Workout::new("Ramp test")), None);
    }

    /// Seconds, and watts at the start and the end, at an FTP of 100 W.
    fn steps(protocol: FtpProtocol) -> Vec<(u64, Option<f64>, Option<f64>)> {
        let workout = protocol.workout().resolve(Watts(100), &Limits::default());
        let steps = workout.iter().flat_map(|workout| workout.steps());
        steps
            .map(|step| {
                let at = |share| step.target.watts_at(share);
                (step.duration.as_secs(), at(0.0), at(1.0))
            })
            .collect()
    }

    #[test]
    fn the_long_test_is_the_owners() {
        let (even, free) = (|s, w| (s, Some(w), Some(w)), |s| (s, None, None));
        assert_eq!(
            steps(FtpProtocol::TwentyMinutes),
            [
                (900, Some(50.0), Some(75.0)),
                even(60, 110.0),
                even(60, 55.0),
                even(60, 110.0),
                even(60, 55.0),
                even(60, 110.0),
                even(60, 55.0),
                even(300, 55.0),
                even(300, 105.0),
                even(600, 55.0),
                free(1200),
                (600, Some(60.0), Some(45.0)),
            ]
        );
        let length = FtpProtocol::TwentyMinutes.workout().duration();
        assert_eq!(length, Duration::from_secs(71 * 60));
        assert_eq!(FtpProtocol::TwentyMinutes.counted_steps(), 10..11);
        assert_eq!(FtpProtocol::TwentyMinutes.gives_up(), None);
        assert_eq!(FtpProtocol::TwentyMinutes.unavailable(true), None);
        assert!(FtpProtocol::TwentyMinutes.unavailable(false).is_some());
        assert_eq!(FtpProtocol::Ramp.unavailable(false), None);
    }

    #[test]
    fn the_ramp_rises_to_just_under_what_may_be_asked() {
        let steps = steps(FtpProtocol::Ramp);
        assert_eq!(steps.len(), 27);
        assert_eq!(steps[1], (60, Some(52.0), Some(52.0)));
        assert_eq!(steps[2].1, Some(58.0));
        assert_eq!(steps[25].1, Some(196.0));
        assert_eq!(FtpProtocol::Ramp.gives_up(), Some((1..26, 26)));
    }
}
