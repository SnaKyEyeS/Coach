//! FTP tests: the protocols as workouts, and what a finished one says.
//!
//! The figures are conventions, not physiology. Read on 2026-12-24:
//!
//! - **75 % of the best minute of a ramp**: TrainerRoad's description of its ramp
//!   test ("We take 75% of your best one-minute power", support.trainerroad.com,
//!   article 360006903031).
//! - **95 % of a 20-minute average**, after a warm-up with fast minutes, a hard
//!   5 minutes and an easy stretch: H. Allen, A. Coggan, S. McGregor, *Training and
//!   Racing with a Power Meter*, as told by road.cc (through a search summary; the
//!   book itself was not read). Coaches and studies find the true share anywhere
//!   from some 86 to 96 %.
//! - The first step of the ramp (46 % of FTP), its rise (6 % of FTP a minute) and
//!   the lengths of warm-up and cool-down are UNVERIFIED: from memory, close to the
//!   mock-up's 90 W and 12 W at an FTP of 190 W.

use std::time::Duration;

use coach_core::metrics::best_averages;
use coach_core::units::Watts;
use coach_core::workout::{CadenceTarget, Step, Target, Workout};
use serde::{Deserialize, Serialize};

use crate::efforts::StepSecond;
use crate::view::format::clock;
use crate::wire::Span;

const RAMP_START: f64 = 46.0;
const RAMP_RISE: f64 = 6.0;
/// Up to 196 % of FTP, just under what a workout may ask for: far above anything
/// a rider whose FTP is roughly right can reach.
const RAMP_STEPS: u32 = 26;
const RAMP_SHARE: f64 = 0.75;
const RAMP_BEST_S: u32 = 60;
const LONG_SHARE: f64 = 0.95;
const LONG_BEST_S: u32 = 1200;

/// A way to test the FTP.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FtpProtocol {
    /// Steps of a minute, each harder, until the rider cannot go on.
    Ramp,
    /// Twenty minutes as hard as can be held evenly.
    TwentyMinutes,
}

/// What a finished test says.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FtpResult {
    /// Which test it was.
    pub protocol: FtpProtocol,
    /// The FTP it gives.
    pub ftp_w: i16,
    /// The average it rests on, in watts.
    pub best_w: f64,
    /// When that began, in ride time.
    pub at: Span,
    /// How the one follows from the other.
    pub reasoning: String,
}

impl FtpProtocol {
    /// Every protocol.
    pub const ALL: [Self; 2] = [Self::Ramp, Self::TwentyMinutes];

    /// The tag its workout is known by, also when a plan uses it.
    #[must_use]
    pub fn tag(self) -> &'static str {
        match self {
            Self::Ramp => "ftp-test-ramp",
            Self::TwentyMinutes => "ftp-test-20-min",
        }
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
        match self {
            Self::Ramp => "Ramp test",
            Self::TwentyMinutes => "20-minute test",
        }
    }

    /// What it is like, and how the result is found.
    #[must_use]
    pub fn description(self) -> &'static str {
        match self {
            Self::Ramp => {
                "Short, very hard at the end, no pacing to get right. The trainer holds each \
                 target, which rises every minute. Keep pedalling until you can no longer hold \
                 your cadence, then stop: the cool-down starts by itself. FTP is taken as 75 % \
                 of your best minute."
            }
            Self::TwentyMinutes => {
                "One long even effort; you set the pace. The trainer does not hold a target \
                 during the hard efforts: you choose the power with cadence and gears. FTP is \
                 taken as 95 % of your 20-minute average."
            }
        }
    }

    /// The test as a workout.
    #[must_use]
    pub fn workout(self) -> Workout {
        let minutes = |minutes: u64| Duration::from_secs(minutes * 60);
        let easy = |time, cue: &str| Step::new(time, Target::percent(50.0)).with_cue(cue);
        let workout = Workout {
            description: self.description().to_owned(),
            tags: vec!["ftp test".to_owned(), self.tag().to_owned()],
            ..Workout::new(self.name())
        };
        match self {
            Self::Ramp => (0..RAMP_STEPS)
                .fold(
                    workout.step(easy(minutes(5), "Warm-up")),
                    |workout, step| {
                        let target = Target::percent(RAMP_START + RAMP_RISE * f64::from(step));
                        workout.step(Step::new(minutes(1), target).with_cue("Ramp"))
                    },
                )
                .step(easy(minutes(5), "Cool-down")),
            Self::TwentyMinutes => workout
                .step(Step::new(minutes(9), Target::percent_ramp(50.0, 70.0)).with_cue("Warm-up"))
                .repeat(
                    3,
                    &[
                        Step::new(minutes(1), Target::percent(80.0))
                            .with_cue("Fast legs")
                            .with_cadence(CadenceTarget::exactly(100.0)),
                        easy(minutes(1), "Easy"),
                    ],
                )
                .step(Step::new(minutes(5), Target::FreeRide).with_cue("Hard, to open the legs"))
                .step(easy(minutes(10), "Easy"))
                .step(
                    Step::new(minutes(20), Target::FreeRide)
                        .with_cue("The most you can hold evenly"),
                )
                .step(easy(minutes(10), "Cool-down")),
        }
    }

    /// Where the rider's giving up leads to, for a test that ends so: the steps
    /// that are ridden until then, and the one that follows.
    pub(crate) fn gives_up(self) -> Option<(core::ops::Range<usize>, usize)> {
        let last = RAMP_STEPS as usize + 1;
        (self == Self::Ramp).then_some((1..last, last))
    }

    /// What a ride of this test says. `None` if it was not ridden far enough to
    /// say anything.
    pub(crate) fn evaluate(self, seconds: &[StepSecond<'_>]) -> Option<FtpResult> {
        let (steps, best_s, share) = match self {
            Self::Ramp => (1..RAMP_STEPS as usize + 1, RAMP_BEST_S, RAMP_SHARE),
            // The step of 20 minutes, after warm-up, six short ones, 5 and 10 min.
            Self::TwentyMinutes => (9..10, LONG_BEST_S, LONG_SHARE),
        };
        let is_part = |second: &&StepSecond<'_>| second.0.is_some_and(|s| steps.contains(&s));
        let from = seconds.iter().position(|second| is_part(&second))?;
        let powers: Vec<Option<f64>> = seconds
            .iter()
            .filter(is_part)
            .map(|(_, second)| second.power)
            .collect();
        let best = best_averages(&powers, &[best_s]).pop()??;
        let ftp = Watts::rounded(best.value * share);
        let (what, percent) = match self {
            Self::Ramp => ("best minute", 75),
            Self::TwentyMinutes => ("20-minute average", 95),
        };
        let at = Duration::from_secs((from + best.start) as u64);
        Some(FtpResult {
            protocol: self,
            ftp_w: ftp.0,
            best_w: best.value,
            at: Span::ridden(at),
            reasoning: format!(
                "Your {what} was {:.0} W, from {} on; {percent} % of it is {} W.",
                best.value,
                clock(at),
                ftp.0
            ),
        })
    }
}

#[cfg(test)]
mod tests {
    use coach_core::problem::Validate as _;
    use coach_record::Second;

    use super::*;
    use crate::efforts::tests::second;
    use crate::preview::resolve;

    #[test]
    fn the_protocols_are_workouts_like_others() {
        for protocol in FtpProtocol::ALL {
            let workout = protocol.workout();
            assert_eq!(workout.validate(), Ok(()));
            assert_eq!(FtpProtocol::of(&workout), Some(protocol));
            let read = Workout::from_json(&workout.to_json());
            assert_eq!(read.as_ref().ok().and_then(FtpProtocol::of), Some(protocol));
        }
        let ramp = resolve(&FtpProtocol::Ramp.workout(), Watts(190));
        let watts: Vec<_> = ramp
            .iter()
            .flat_map(|w| w.steps())
            .skip(1)
            .take(3)
            .collect();
        let watts: Vec<_> = watts.iter().map(|step| step.target.watts_at(0.0)).collect();
        assert_eq!(watts, [Some(87.0), Some(99.0), Some(110.0)]);
        assert_eq!(FtpProtocol::of(&Workout::new("Ramp test")), None);
    }

    fn ridden(parts: &[(usize, usize, f64)]) -> Vec<(Option<usize>, Second)> {
        let mut at = 0;
        let mut seconds = Vec::new();
        for &(step, length, watts) in parts {
            for _ in 0..length {
                seconds.push((Some(step), second(at, watts, None)));
                at += 1;
            }
        }
        seconds
    }

    fn evaluate(protocol: FtpProtocol, parts: &[(usize, usize, f64)]) -> Option<FtpResult> {
        let seconds = ridden(parts);
        let seconds: Vec<StepSecond<'_>> = seconds.iter().map(|(s, second)| (*s, second)).collect();
        protocol.evaluate(&seconds)
    }

    #[test]
    fn a_ramp_gives_three_quarters_of_its_best_minute() {
        // Stopped 50 s into the step of 270 W: the best minute is 10 s of 258 W
        // and 50 s of 270 W, 268 W; 75 % of it is 201 W. As in the mock-up.
        let result = evaluate(
            FtpProtocol::Ramp,
            &[
                (0, 300, 95.0),
                (1, 60, 258.0),
                (2, 50, 270.0),
                (27, 300, 95.0),
            ],
        );
        let result = result.map(|r| (r.ftp_w, r.best_w.round(), r.at.s, r.reasoning));
        assert_eq!(
            result,
            Some((
                201,
                268.0,
                350.0,
                "Your best minute was 268 W, from 5:50 on; 75 % of it is 201 W.".to_owned()
            ))
        );
        // Given up in the warm-up, or in the first minute.
        assert_eq!(evaluate(FtpProtocol::Ramp, &[(0, 300, 95.0)]), None);
        assert_eq!(
            evaluate(FtpProtocol::Ramp, &[(0, 300, 95.0), (1, 59, 90.0)]),
            None
        );
    }

    #[test]
    fn a_long_test_counts_only_its_twenty_minutes() {
        let parts = [(7, 300, 260.0), (8, 600, 95.0), (9, 1200, 200.0)];
        let result = evaluate(FtpProtocol::TwentyMinutes, &parts);
        assert_eq!(result.map(|r| r.ftp_w), Some(190));
        let short = [(7, 300, 260.0), (8, 600, 95.0), (9, 1199, 200.0)];
        assert_eq!(evaluate(FtpProtocol::TwentyMinutes, &short), None);
        // The number of the step that counts, and its length.
        let workout = resolve(&FtpProtocol::TwentyMinutes.workout(), Watts(190));
        let step = workout.ok().and_then(|w| w.steps().get(9).cloned());
        assert_eq!(step.map(|step| step.duration.as_secs()), Some(1200));
        let ramp = resolve(&FtpProtocol::Ramp.workout(), Watts(190));
        let cool_down = FtpProtocol::Ramp.gives_up().map(|(_, next)| next);
        let step = ramp
            .ok()
            .zip(cool_down)
            .and_then(|(w, i)| w.steps().get(i).cloned());
        assert_eq!(step.and_then(|step| step.cue).as_deref(), Some("Cool-down"));
    }
}
