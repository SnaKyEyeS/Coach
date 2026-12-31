//! FTP tests: what is offered, what a finished one says, and those that were ridden. The
//! protocols themselves are in [`coach_core::ftp_test`].

use std::collections::BTreeMap;
use std::time::Duration;

pub use coach_core::ftp_test::FtpProtocol;
use coach_core::metrics::best_averages;
use coach_core::model::{
    Change, EntityLink, Id, ProfileField, Proposal, ProposalStatus, Ride, Source,
};
use coach_core::units::Watts;
use coach_record::Ride as Replayed;
use coach_store::Reader;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{Core, lock};
use crate::command::Command;
use crate::context::RideContext;
use crate::efforts::StepSecond;
use crate::error::Result;
use crate::offer::{Action, Offer};
use crate::prepare::RideChoice;
use crate::proposals::{self, ProposalCard};
use crate::review::by_step;
use crate::view::format::{clock, day_of_year, power};
use crate::wire::Span;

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

/// What to say of a test that gave nothing.
pub(crate) const NOT_FAR_ENOUGH: &str = "Too short to give a result.";

/// The part of a ride that a test counts, to be marked on its chart.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestStretch {
    /// When it began, in ride time.
    pub start_s: f64,
    /// How long it is.
    pub length_s: f64,
    /// Where it begins along the chart, 0 to 1.
    pub from: f32,
    /// Where it ends.
    pub to: f32,
    /// What it is: "Best 20 minutes · 200 W".
    pub text: String,
}

impl FtpResult {
    fn what(&self) -> &'static str {
        match self.protocol {
            FtpProtocol::Ramp => "minute",
            FtpProtocol::TwentyMinutes => "20 minutes",
        }
    }

    /// Where in a ride of so many seconds what it rests on was ridden.
    pub(crate) fn stretch(&self, ride_s: usize) -> TestStretch {
        let length_s = f64::from(self.protocol.measure().0);
        let share = |at: f64| (at / ride_s.max(1) as f64).min(1.0) as f32;
        TestStretch {
            start_s: self.at.s,
            length_s,
            from: share(self.at.s),
            to: share(self.at.s + length_s),
            text: format!("Best {} · {}", self.what(), power(self.best_w)),
        }
    }

    /// What it rests on: "Your best 20 minutes: 200 W, from 15:00".
    pub(crate) fn found_text(&self) -> String {
        let what = self.what();
        format!(
            "Your best {what}: {}, from {}",
            power(self.best_w),
            self.at.text
        )
    }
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
    /// What can be done with it: ride it.
    pub offers: Vec<Offer>,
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
    /// The same.
    pub date_text: String,
    /// Which test it was.
    pub protocol: FtpProtocol,
    /// Its name.
    pub name: String,
    /// What it says; none if it was not ridden far enough to say anything.
    pub result: Option<FtpResult>,
    /// The proposal that came of it; none if it confirmed the FTP, or says nothing.
    pub proposal: Option<Id<Proposal>>,
    /// What its figure is, for a row of a list: "FTP 190 → 194 W proposed" while that waits for
    /// an answer, "FTP 190 → 194 W" once accepted, "FTP 190 → 194 W, declined", "FTP 190 W
    /// confirmed". The first is the FTP it was ridden with, whatever it is today. None if the
    /// test says nothing: `outcome` says so.
    pub ftp_text: Option<String>,
    /// What was proposed: "FTP 190 → 194 W". As above, that is what it changed then.
    pub proposed: Option<String>,
    /// Where that stands.
    pub status: Option<ProposalStatus>,
    /// What the rider said to it.
    pub answer: String,
    /// What came of the test, in a sentence.
    pub outcome: String,
    /// It in a line: "20-minute test · FTP 182 → 190 W · Accepted."
    pub text: String,
    /// What can be done with it: look at its ride.
    pub offers: Vec<Offer>,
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
            let result = replayed.and_then(|ride| evaluate(protocol, &by_step(&ride)));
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
        let card = proposal.map(|proposal| proposals::card(core, proposal, &rider, reader, None));
        let date = ride.data.facts.date;
        let outcome = match (&result, &card) {
            (None, _) => NOT_FAR_ENOUGH.to_owned(),
            (Some(_), Some(card)) => card.status_text.clone(),
            (Some(_), None) => "It confirmed your FTP.".to_owned(),
        };
        let ftp_then = ride.data.facts.ftp_w;
        let found = result.as_ref().map(|result| {
            let to = power(f64::from(result.ftp_w));
            match &card {
                Some(_) if ftp_then > 0 => format!("FTP {ftp_then} → {to}"),
                _ => format!("FTP {to}"),
            }
        });
        let ftp_text = found.as_ref().map(|found| match &card {
            Some(card) => format!("{found}{}", became_of(card)),
            None => format!("{found} confirmed"),
        });
        let proposed = found.clone().filter(|_| card.is_some());
        let parts = [
            Some(protocol.name().to_owned()),
            found,
            Some(outcome.clone()),
        ];
        past.push((
            ride.data.facts.started_at,
            PastTest {
                text: parts.into_iter().flatten().collect::<Vec<_>>().join(" · "),
                date_text: day_of_year(date),
                outcome,
                offers: vec![Offer::new(Action::Open, "Open", Command::OpenRide { id })],
                ride: id,
                date,
                day: date.strftime("%a %-d %b %Y").to_string(),
                protocol,
                name: protocol.name().to_owned(),
                result,
                proposal: card.as_ref().map(|card| card.id),
                proposed,
                ftp_text,
                status: card.as_ref().map(|card| card.status),
                answer: card.map(|card| card.answer).unwrap_or_default(),
            },
        ));
    }
    past.sort_by_key(|(started_at, _)| std::cmp::Reverse(*started_at));
    Ok(past.into_iter().map(|(_, test)| test).collect())
}

/// What to say of a proposed FTP: whether it is his.
fn became_of(card: &ProposalCard) -> &'static str {
    match card.status {
        ProposalStatus::Pending => " proposed",
        ProposalStatus::Accepted if card.undone_unix_ms.is_some() => ", undone",
        ProposalStatus::Accepted => "",
        ProposalStatus::Declined => ", declined",
        ProposalStatus::Expired => ", not applied",
    }
}

fn is_ftp(change: &Change) -> bool {
    matches!(change, Change::SetProfile(entry)
        if matches!(entry.value.field(), ProfileField::Ftp | ProfileField::IndoorFtp))
}

/// Every test, those that cannot be ridden included, with virtual gears or without.
pub(crate) fn offers(has_gears: bool) -> Vec<TestOffer> {
    let offer = |protocol: FtpProtocol| TestOffer {
        protocol,
        name: protocol.name().to_owned(),
        description: protocol.description().to_owned(),
        duration: Span::length(protocol.workout().duration()),
        unavailable: protocol.unavailable(has_gears).map(str::to_owned),
        offers: vec![
            Offer::new(
                Action::Ride,
                "Ride it",
                Command::Choose {
                    ride: RideChoice::FtpTest(protocol),
                    place: None,
                },
            )
            .unless(protocol.unavailable(has_gears)),
        ],
    };
    FtpProtocol::ALL.into_iter().map(offer).collect()
}

/// The fewest minutes of the ramp, ridden whole after its warm-up, that say something of
/// the legs: fewer is a test that was stopped before it had begun to ask anything.
const RAMP_MINUTES_AT_LEAST: usize = 3;

/// What a ride of this test says. `None` if it was not ridden far enough to say
/// anything.
pub(crate) fn evaluate(protocol: FtpProtocol, seconds: &[StepSecond<'_>]) -> Option<FtpResult> {
    let steps = protocol.counted_steps();
    let (best_s, share) = protocol.measure();
    let is_part = |second: &&StepSecond<'_>| second.0.is_some_and(|s| steps.contains(&s));
    if protocol == FtpProtocol::Ramp {
        let is_whole = |step: &usize| {
            let ridden = seconds.iter().filter(|second| second.0 == Some(*step));
            ridden.count() >= best_s as usize
        };
        if steps.clone().filter(is_whole).count() < RAMP_MINUTES_AT_LEAST {
            return None;
        }
    }
    let from = seconds.iter().position(|second| is_part(&second))?;
    let powers: Vec<Option<f64>> = seconds
        .iter()
        .filter(is_part)
        .map(|(_, second)| second.power)
        .collect();
    let best = best_averages(&powers, &[best_s]).pop()??;
    let ftp = Watts::rounded(best.value * share);
    let what = match protocol {
        FtpProtocol::Ramp => "best minute",
        FtpProtocol::TwentyMinutes => "20-minute average",
    };
    let at = Duration::from_secs((from + best.start) as u64);
    Some(FtpResult {
        protocol,
        ftp_w: ftp.0,
        best_w: best.value,
        at: Span::ridden(at),
        reasoning: format!(
            "Your {what} was {:.0} W, from {} on; {:.0} % of it is {} W.",
            best.value,
            clock(at),
            share * 100.0,
            ftp.0
        ),
    })
}

#[cfg(test)]
mod tests {
    use coach_core::units::Watts;
    use coach_core::workout::Workout;
    use coach_record::Second;

    use super::*;
    use crate::efforts::tests::second;
    use crate::preview::resolve;

    #[test]
    fn the_ramp_begins_easily_and_rises_every_minute() {
        let ramp = resolve(&FtpProtocol::Ramp.workout(), Watts(190));
        let steps = ramp.iter().flat_map(|w| w.steps()).skip(1).take(3);
        let watts: Vec<_> = steps.map(|step| step.target.watts_at(0.0)).collect();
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

    fn said(protocol: FtpProtocol, parts: &[(usize, usize, f64)]) -> Option<FtpResult> {
        let seconds = ridden(parts);
        let seconds: Vec<StepSecond<'_>> = seconds.iter().map(|(s, second)| (*s, second)).collect();
        evaluate(protocol, &seconds)
    }

    #[test]
    fn a_ramp_gives_three_quarters_of_its_best_minute() {
        // Stopped 50 s into the step of 270 W: the best minute is 10 s of 258 W
        // and 50 s of 270 W, 268 W; 75 % of it is 201 W. As in the mock-up.
        let result = said(
            FtpProtocol::Ramp,
            &[
                (0, 300, 95.0),
                (1, 60, 236.0),
                (2, 60, 247.0),
                (3, 60, 258.0),
                (4, 50, 270.0),
                (26, 300, 95.0),
            ],
        );
        let result = result.map(|r| (r.ftp_w, r.best_w.round(), r.at.s, r.reasoning));
        assert_eq!(
            result,
            Some((
                201,
                268.0,
                470.0,
                "Your best minute was 268 W, from 7:50 on; 75 % of it is 201 W.".to_owned()
            ))
        );
    }

    #[test]
    fn a_ramp_stopped_before_three_whole_minutes_of_it_says_nothing() {
        // Given up in the warm-up, or in the third minute of the ramp.
        assert_eq!(said(FtpProtocol::Ramp, &[(0, 300, 95.0)]), None);
        let short = [
            (0, 300, 95.0),
            (1, 60, 104.0),
            (2, 60, 116.0),
            (3, 59, 128.0),
        ];
        assert_eq!(said(FtpProtocol::Ramp, &short), None);
        let enough = [
            (0, 300, 95.0),
            (1, 60, 104.0),
            (2, 60, 116.0),
            (3, 60, 128.0),
        ];
        assert_eq!(said(FtpProtocol::Ramp, &enough).map(|r| r.ftp_w), Some(96));
        // A minute that was skipped half way is none of the three.
        let skipped = [
            (0, 300, 95.0),
            (1, 60, 104.0),
            (2, 20, 116.0),
            (3, 60, 128.0),
        ];
        assert_eq!(said(FtpProtocol::Ramp, &skipped), None);
    }

    #[test]
    fn a_long_test_counts_only_its_twenty_minutes() {
        let parts = [(8, 300, 260.0), (9, 600, 95.0), (10, 1200, 200.0)];
        let result = said(FtpProtocol::TwentyMinutes, &parts);
        assert_eq!(result.map(|r| r.ftp_w), Some(190));
        let short = [(8, 300, 260.0), (9, 600, 95.0), (10, 1199, 200.0)];
        assert_eq!(said(FtpProtocol::TwentyMinutes, &short), None);
        // The number of the step that counts, and its length.
        let workout = resolve(&FtpProtocol::TwentyMinutes.workout(), Watts(190));
        let step = workout.ok().and_then(|w| w.steps().get(10).cloned());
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
