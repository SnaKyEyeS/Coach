//! FTP tests: the protocols as workouts, and what a finished one says.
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
//!   Its test differs from ours in the warm-up: 20 min at 65 % of FTP, three fast
//!   minutes, 5 min easy, 5 min at full effort, 10 min easy. Ours has 15 min in place
//!   of the first 31, as in the mock-up, and is easier in between.
//! - The length of the cool-down is ours for the ramp; for the long test the study
//!   has 10 to 15 min.
//!
//! # What the long test needs from a trainer
//!
//! In its hard efforts the rider chooses the power, so the trainer must resist without
//! a target. A free-ride step releases the trainer (decision 61), and with one gear
//! there is then next to nothing to push against. So **it cannot be ridden well yet**
//! on a trainer with a single cog. It needs those steps ridden on a slope, and virtual
//! gears to choose the power on it; neither exists inside a workout yet. The ramp is
//! ridden in ERG mode and needs none of this.

use std::collections::BTreeMap;
use std::time::Duration;

use coach_core::metrics::best_averages;
use coach_core::model::{
    Change, EntityLink, Id, ProfileField, Proposal, ProposalStatus, Ride, Source,
};
use coach_core::units::Watts;
use coach_core::workout::{CadenceTarget, Step, Target, Workout};
use coach_record::Ride as Replayed;
use coach_store::Reader;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{Core, lock};
use crate::context::RideContext;
use crate::efforts::StepSecond;
use crate::error::Result;
use crate::proposals;
use crate::review::by_step;
use crate::view::format::clock;
use crate::wire::Span;

/// The warm-up and, a step above it, the first minute of the ramp.
const RAMP_WARM_UP: f64 = 46.0;
const RAMP_RISE: f64 = 6.0;
/// Up to 196 % of FTP, just under what a workout may ask for: far above anything
/// a rider whose FTP is roughly right can reach.
const RAMP_STEPS: u32 = 25;
const RAMP_SHARE: f64 = 0.75;
/// See [`FtpProtocol::assumed_ftp`]: warm-up at 92 W, then 104 W and 12 W more each
/// minute, up to 392 W. A convention of ours.
const RAMP_ASSUMED: Watts = Watts(200);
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

/// A test as it is put to the rider.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestOffer {
    /// Which.
    pub protocol: FtpProtocol,
    /// Its name.
    pub name: String,
    /// What it is like, and how the result is found.
    pub description: String,
    /// How long it takes at most.
    pub duration: Span,
    /// Why it cannot be ridden, in words; none if it can.
    pub unavailable: Option<String>,
}

/// A test that was ridden.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PastTest {
    /// Its ride.
    pub ride: Id<Ride>,
    /// Its day.
    pub date: Date,
    /// That in words: "Thu 31 Dec 2026".
    pub day: String,
    /// Which test it was.
    pub protocol: FtpProtocol,
    /// Its name.
    pub name: String,
    /// What it says; none if it was not ridden far enough to say anything.
    pub result: Option<FtpResult>,
    /// The proposal that came of it; none if it confirmed the FTP, or says nothing.
    pub proposal: Option<Id<Proposal>>,
    /// What was proposed: "FTP 190 → 194 W".
    pub proposed: Option<String>,
    /// Where that stands.
    pub status: Option<ProposalStatus>,
    /// What the rider said to it.
    pub answer: String,
    /// What came of the test, in a sentence.
    pub outcome: String,
}

/// What is known of each ride that had a workout: whether it was a test, and what that
/// says. Reading a test takes a moment, and what it says does not change.
pub(crate) type KnownTests = BTreeMap<Id<Ride>, Option<(FtpProtocol, Option<FtpResult>)>>;

/// Looks which rides were tests, as far as that is not known. Not where others wait.
pub(crate) fn find_past(core: &Core) -> Result<()> {
    let mut rides = core.store.read(|reader| reader.all::<Ride>())?;
    {
        let known = lock(&core.tests);
        rides.retain(|ride| ride.data.facts.workout.is_some() && !known.contains_key(&ride.id));
    }
    for ride in rides {
        let dir = core.store.ride_dir(&ride.data);
        let protocol =
            RideContext::of(&dir).and_then(|context| FtpProtocol::of(context.workout.as_ref()?));
        let test = protocol.map(|protocol| {
            let replayed = dir
                .read_journal()
                .ok()
                .and_then(|mut journal| Replayed::read(&mut journal).ok());
            let result = replayed.and_then(|ride| protocol.evaluate(&by_step(&ride)));
            (protocol, result)
        });
        lock(&core.tests).insert(ride.id, test);
    }
    Ok(())
}

/// The tests up to a day, the latest first.
pub(crate) fn past(core: &Core, reader: &Reader<'_>, until: Date) -> Result<Vec<PastTest>> {
    let tests: Vec<_> = {
        let known = lock(&core.tests);
        let tests = known.iter();
        tests
            .filter_map(|(ride, test)| Some((*ride, test.clone()?)))
            .collect()
    };
    if tests.is_empty() {
        return Ok(Vec::new());
    }
    let (rider, proposals) = (core.rider(reader)?, reader.all::<Proposal>()?);
    let mut past = Vec::new();
    for (id, (protocol, result)) in tests {
        // It may have been deleted since.
        let Some(ride) = reader
            .find(id)?
            .filter(|ride| ride.data.facts.date <= until)
        else {
            continue;
        };
        let proposal = proposals.iter().find(|proposal| {
            let about = proposal.data.draft.about;
            let mut changes = proposal.data.draft.changes.iter();
            proposal.source == Source::App
                && about == Some(EntityLink::Ride(id))
                && changes.any(is_ftp)
        });
        let card = proposal.map(|proposal| proposals::card(core, proposal, &rider, reader));
        let date = ride.data.facts.date;
        past.push((
            ride.data.facts.started_at,
            PastTest {
                ride: id,
                date,
                day: date.strftime("%a %-d %b %Y").to_string(),
                protocol,
                name: protocol.name().to_owned(),
                outcome: match (&result, &card) {
                    (None, _) => "Not ridden far enough to say anything.".to_owned(),
                    (Some(_), Some(card)) => card.status_text.clone(),
                    (Some(_), None) => "It confirmed your FTP.".to_owned(),
                },
                result,
                proposal: card.as_ref().map(|card| card.id),
                proposed: card.as_ref().and_then(|card| card.changes.first().cloned()),
                status: card.as_ref().map(|card| card.status),
                answer: card.map(|card| card.answer).unwrap_or_default(),
            },
        ));
    }
    past.sort_by_key(|(started_at, _)| std::cmp::Reverse(*started_at));
    Ok(past.into_iter().map(|(_, test)| test).collect())
}

fn is_ftp(change: &Change) -> bool {
    matches!(change, Change::SetProfile(entry)
        if matches!(entry.value.field(), ProfileField::Ftp | ProfileField::IndoorFtp))
}

/// Every test, those that cannot be ridden included.
pub(crate) fn offers() -> Vec<TestOffer> {
    let offer = |protocol: FtpProtocol| TestOffer {
        protocol,
        name: protocol.name().to_owned(),
        description: protocol.description().to_owned(),
        duration: Span::length(protocol.workout().duration()),
        unavailable: protocol.unavailable().map(str::to_owned),
    };
    FtpProtocol::ALL.into_iter().map(offer).collect()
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

    /// Why it cannot be ridden, in words; `None` if it can. See "What the long test
    /// needs from a trainer" above.
    #[must_use]
    pub fn unavailable(self) -> Option<&'static str> {
        match self {
            Self::Ramp => None,
            Self::TwentyMinutes => Some(
                "The 20-minute test cannot be ridden here yet: in its hard efforts you choose the \
                 power yourself, and without virtual gears the trainer gives you nothing to push \
                 against. Ride the ramp test instead.",
            ),
        }
    }

    /// The FTP to ride it by as long as the rider's is not known. The ramp rises until he
    /// gives up and its result is his best minute, so where it begins only decides how
    /// long it takes. The long test is ridden by feel and is of no use without one.
    pub(crate) fn assumed_ftp(self) -> Option<Watts> {
        (self == Self::Ramp).then_some(RAMP_ASSUMED)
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
        let warm_up = Step::new(minutes(5), Target::percent(RAMP_WARM_UP)).with_cue("Warm-up");
        match self {
            Self::Ramp => (1..=RAMP_STEPS)
                .fold(workout.step(warm_up), |workout, step| {
                    let target = Target::percent(RAMP_WARM_UP + RAMP_RISE * f64::from(step));
                    workout.step(Step::new(minutes(1), target).with_cue("Ramp"))
                })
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
        assert_eq!(watts, [Some(99.0), Some(110.0), Some(122.0)]);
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
                (26, 300, 95.0),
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
