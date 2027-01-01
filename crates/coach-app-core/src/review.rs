//! A ride looked at: the popover of the calendar and the summary after a ride.

use std::sync::Arc;
use std::time::Duration;

use coach_core::metrics::{PowerZones, best_averages, mean, power_summary};
use coach_core::model::settings::STRAVA_PUBLISH;
use coach_core::model::{
    EntityLink, FEELS, Id, JournalStamp, PlannedSession, ProblemKind, Proposal, Record, Ride,
    RideAnnotations, RideOrigin, RiderOn, SyncProblem, SyncState, feel_word,
};
use coach_core::race::resolve::ResolvedRace;
use coach_core::units::Watts;
use coach_record::{LapSpan, Ride as Replayed, Second};
use coach_store::{Reader, Reindex};
use coach_sync::queue::{AnnotationStatus, SyncStatus};
use coach_sync::strava;
use jiff::civil::{Date, DateTime};
use jiff::tz::Offset;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::calendar::{CardNumbers, ride_blocks, ride_numbers, session_numbers};
use crate::command::Command;
use crate::context::RideContext;
use crate::efforts::{Effort, StepSecond, UnplannedEffort, of_ride, on_target, unplanned};
use crate::error::{AppError, Result};
use crate::ftp_test::{self, FtpProtocol, FtpResult, TestStretch};
use crate::look::{self, CoachLook};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::prepare::RidePage;
use crate::preview::{ZoneTime, zone_times};
use crate::race_setup::field_of;
use crate::reply::{Reply, Watch};
use crate::ride::{RideRace, as_ridden, placing_text, race_text};
use crate::ride_link;
use crate::rider::zone_reference;
use crate::services::{self, ServiceRow};
use crate::strava_post::{self, PublicationQuestion};
use crate::sync;
use crate::view::chart::round_up;
use crate::view::format::{heart_rate, height, ordinal, power, road_length, when, whole};
use crate::view::strip::Block;
use crate::wire::Span;

/// Points of the chart of a ride: about one for every two pixels of a wide one.
const CHART_POINTS: usize = 600;

/// The ride that is open.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewState {
    /// None.
    #[default]
    Closed,
    /// This one.
    Open(Arc<RideReview>),
    /// It cannot be shown. Why.
    Failed(String),
}

impl ReviewState {
    /// The ride, if one is open.
    #[must_use]
    pub fn ride(&self) -> Option<&Arc<RideReview>> {
        match self {
            Self::Open(review) => Some(review),
            Self::Closed | Self::Failed(_) => None,
        }
    }
}

/// The ride that is open, or why it cannot be shown.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideReviewState {
    /// Whether one is open.
    pub stage: ReviewStage,
    /// It; none if none is open, or it cannot be shown.
    pub ride: Option<Arc<RideReview>>,
    /// Why it cannot be shown.
    pub problem_text: Option<String>,
}

/// Whether a ride is open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReviewStage {
    /// None is.
    #[default]
    Closed,
    /// One is.
    Open,
    /// One was to be opened, and cannot be shown.
    Failed,
}

/// A figure of a ride as it is shown.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FigureLine {
    /// Which, as the fields of [`RideFigures`] are called without their units.
    pub key: String,
    /// Its name: "Average power".
    pub name: String,
    /// Its value, in the unit of its words; a time in seconds. None as long as it is not known:
    /// the words say so.
    pub value: Option<f64>,
    /// It in words: "171 W".
    pub text: String,
}

/// Whether a ride has its FIT file.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FitFile {
    /// It is there.
    Made,
    /// It could not be made, or has gone.
    Missing,
}

/// Where a ride stands with a platform it is sent to, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TransferWord {
    /// It is not there and not meant to be.
    NotSent,
    /// It is there.
    Sent,
    /// It is still to be sent.
    Waiting,
    /// It was given up.
    Refused,
}

impl From<&Transfer> for TransferWord {
    fn from(transfer: &Transfer) -> Self {
        match transfer {
            Transfer::NotSent => Self::NotSent,
            Transfer::Sent { .. } => Self::Sent,
            Transfer::Waiting { .. } => Self::Waiting,
            Transfer::Refused(_) => Self::Refused,
        }
    }
}

/// Where what the rider says of a ride stands with intervals.icu, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AnnotationWord {
    /// It is still to be sent.
    Waiting,
    /// It is there.
    Sent,
    /// Something else is there, and stays.
    Kept,
    /// It was given up.
    Refused,
}

impl AnnotationWord {
    fn of(status: &AnnotationStatus) -> Option<Self> {
        match status {
            AnnotationStatus::Nothing => None,
            AnnotationStatus::Waiting { .. } => Some(Self::Waiting),
            AnnotationStatus::Told(_) => Some(Self::Sent),
            AnnotationStatus::Kept(_) => Some(Self::Kept),
            AnnotationStatus::Refused { .. } => Some(Self::Refused),
        }
    }
}

/// Where a ride stands with Strava, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PublicationWord {
    /// The rider has not answered.
    Open,
    /// It is not from here: whoever recorded it publishes it.
    NotAvailable,
    /// He does not want to.
    Declined,
    /// It is to be sent.
    Waiting,
    /// It is there.
    Published,
    /// It was refused there.
    Refused,
}

impl From<&Publication> for PublicationWord {
    fn from(publication: &Publication) -> Self {
        match publication {
            Publication::Open { .. } => Self::Open,
            Publication::NotAvailable(_) => Self::NotAvailable,
            Publication::Declined | Publication::Wanted(Transfer::NotSent) => Self::Declined,
            Publication::Wanted(Transfer::Waiting { .. }) => Self::Waiting,
            Publication::Wanted(Transfer::Sent { .. }) => Self::Published,
            Publication::Wanted(Transfer::Refused(_)) => Self::Refused,
        }
    }
}

/// A ride in a list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideLine {
    /// Which.
    pub id: Id<Ride>,
    /// Its day.
    pub date: Date,
    /// When it began.
    pub started_at_unix_ms: i64,
    /// Its name.
    pub title: String,
    /// Its numbers.
    pub numbers: CardNumbers,
    /// Whether it was recorded elsewhere and taken in.
    pub is_imported: bool,
}

fn line(
    core: &Core,
    reader: &Reader<'_>,
    record: &Record<Ride>,
) -> std::result::Result<RideLine, coach_store::Error> {
    let ride = &record.data;
    Ok(RideLine {
        id: record.id,
        date: ride.facts.date,
        started_at_unix_ms: ride.facts.started_at.as_millisecond(),
        title: ride_link::shown_name(core, reader, record)?,
        numbers: ride_numbers(&ride.facts),
        is_imported: ride.origin == RideOrigin::Import,
    })
}

/// Everything there is to show about a ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideReview {
    /// Which.
    pub id: Id<Ride>,
    /// Its name.
    pub title: String,
    /// What it was, in the words of the page before a ride: that of a test has a page of its
    /// own after the ride as well.
    pub page: RidePage,
    /// When it began, where the rider was.
    pub started_at: DateTime,
    /// When it ended.
    pub ended_at: DateTime,
    /// That in words: "Fri 25 Dec 2026, 17:31 to 18:41".
    pub when: String,
    /// Whether it was recorded elsewhere and taken in.
    pub is_imported: bool,
    /// The session it fulfilled, and how it met it.
    pub planned: Option<AgainstPlan>,
    /// What the file it came from called it, where it goes by the session's name.
    pub file_title_text: Option<String>,
    /// Says that it was not that session after all.
    pub unlink: Option<Offer>,
    /// Chooses the same ride again; none if it cannot be ridden again.
    pub again: Option<Offer>,
    /// Its numbers.
    pub figures: RideFigures,
    /// The efforts of its workout, none without one.
    pub efforts: Vec<Effort>,
    /// What the rider did besides: a sprint in the cool-down. See [`crate::efforts`].
    pub unplanned_efforts: Vec<UnplannedEffort>,
    /// Its course over time.
    pub series: RideSeries,
    /// Time in each power zone of the rider that day, easiest first.
    pub power_zones: Vec<ZoneTime>,
    /// Time in each heart-rate zone of the rider that day; none if his zones are
    /// not known.
    pub heart_rate_zones: Vec<ZoneTime>,
    /// What the rider says about it. How it felt goes from 1, the best, to 5.
    pub annotations: RideAnnotations,
    /// How it felt, in a word: "Good". None if he has not said.
    pub feel_text: Option<String>,
    /// The words there are for that, the best first; the one he gave is chosen.
    pub feel_offers: Vec<Offer>,
    /// How hard it was: "6 of 10". None if he has not said.
    pub effort_text: Option<String>,
    /// The scale of that, one offer for each step; the one he gave is chosen.
    pub effort_offers: Vec<Offer>,
    /// What the scale means: "Effort, 1 (very easy) to 10 (maximal)".
    pub effort_scale_text: String,
    /// His note; empty if there is none.
    pub note_text: String,
    /// To write one, or another. The text is to be asked for.
    pub note_offer: Offer,
    /// The race it was: what came of it, who took part and what happened. None of any other
    /// ride.
    pub race: Option<Box<RaceReview>>,
    /// The strip of its workout, or of the ride without one, as in the calendar.
    pub blocks: Arc<[Block]>,
    /// What an FTP test says, if it was one.
    pub test: Option<FtpResult>,
    /// What that rests on: "Your best 20 minutes: 200 W, from 15:00"; of a test that was not
    /// ridden far enough, that. None if it was no test.
    pub test_text: Option<String>,
    /// Where in the ride that is, to be marked on the chart; none without a result.
    pub test_stretch: Option<TestStretch>,
    /// The proposals it gave rise to, whatever became of them; they are among
    /// [`App::proposals`].
    pub proposals: Vec<Id<Proposal>>,
    /// Where it stands with the platform the app synchronises with.
    pub upload: Transfer,
    /// That in words: "Uploaded to intervals.icu · 18:42", or "Taken in from intervals.icu" of
    /// one that came from there. None if it is not there and not meant to be.
    pub upload_text: Option<String>,
    /// Its page at intervals.icu, to open in the browser; none before it is there.
    pub upload_page: Option<String>,
    /// Where what he says of it (its `feel`, effort and note) stands with
    /// intervals.icu. None if there is nothing to say: he has said nothing, or the ride
    /// is not there.
    pub annotation_state: Option<AnnotationWord>,
    /// That in words: "How it felt is on intervals.icu".
    pub annotation_text: Option<String>,
    /// Whether the rider is to be asked to send it there
    /// ([`App::answer_upload`]).
    pub asks_to_upload: bool,
    /// When it was saved here.
    pub saved_at_unix_ms: i64,
    /// That in words: "Saved on this computer · 18:41".
    pub saved_text: String,
    /// Where it stands with Strava.
    pub publication: Publication,
    /// That in words: "Published to Strava".
    pub publication_text: String,
    /// Whether the app can send it there now that he presses the offer to: Strava is linked.
    /// Without a link he makes it ready with that offer, and uploads it himself.
    pub can_publish: bool,
    /// Its page on Strava ("View on Strava"), to open in the browser; none before the app
    /// has sent it.
    pub publication_url: Option<String>,
    /// What to ask him about it now that it has been saved; none once he has answered or gone
    /// on, or if he does not want to be asked.
    pub publication_question: Option<PublicationQuestion>,
    /// The coach's look at it, which he takes by himself; none if the setting is off, the
    /// ride was not recorded here or nothing was ever tried.
    pub coach_look: Option<CoachLook>,
    /// The line under its name: when, where, and how it met the plan: "Mon 21 Dec 2026,
    /// 17:31 to 18:36 · indoor · done as planned".
    pub facts_text: String,
    /// When it was: "Fri 25 Dec 2026, 17:31 to 18:41".
    pub when_text: String,
    /// Its numbers in words, in the order they are shown; what was not measured is not
    /// among them.
    pub figure_list: Vec<FigureLine>,
    /// Whether its FIT file is there.
    pub fit_file: FitFile,
    /// Where it stands with intervals.icu, in a word.
    pub upload_state: TransferWord,
    /// Its page there, to open in the browser; none before it is there.
    pub upload_page_url: Option<String>,
    /// Where it stands with Strava, in a word.
    pub publication_state: PublicationWord,
    /// When it was saved here.
    pub saved_unix_ms: i64,
    /// What can be done with it.
    pub offers: Vec<Offer>,
    /// Where it stands with each service it goes to: intervals.icu, then Strava. One that
    /// rides never go to has no row.
    pub services: Vec<ServiceRow>,
    /// The same of this computer, for the summary after a ride.
    pub local_row: ServiceRow,
}

/// A race that was ridden.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceReview {
    /// What came of it: "Race, 7th of 12", "Race, not finished".
    pub about_text: String,
    /// The rider's place; when he ended the ride, if he did not come to the finish.
    pub rank: u32,
    /// That in words: "7th".
    pub rank_text: String,
    /// What heads the card of the race, where "Race" stands above it already: "7th of 12",
    /// "Not finished".
    pub placing_text: String,
    /// Whether he came to the finish.
    pub is_finished: bool,
    /// Who was there, and how far it went: "11 riders at 90 to 105 % of your FTP · 2 laps ·
    /// 10 km", with "500 m neutral before it" after a roll-out.
    pub setup_text: String,
    /// Who took part, what happened, and the result.
    pub race: RideRace,
}

fn race_review(data: &Ride, ride: &Replayed) -> Option<RaceReview> {
    let facts = data.facts.race?;
    let record = ride.header.race.as_ref()?;
    let lap_m = ride.header.mode.as_ref()?.course_m?;
    let laps = (record.finish_m / lap_m).round().max(1.0) as u32;
    let ftp = ride.ftp().map(f64::from);
    let percents = record.bots.iter().map(|bot| Some(bot.ftp_w / ftp? * 100.0));
    let percents: Option<Vec<f64>> = percents.collect();
    let setup = [
        percents.map(|percents| field_of(&percents)),
        (laps > 1).then(|| format!("{laps} laps")),
        Some(road_length(record.finish_m - record.began_at_m())),
        (record.roll_out).map(|car| format!("{} neutral before it", road_length(car.length_m))),
    ];
    let setup: Vec<String> = setup.into_iter().flatten().collect();
    Some(RaceReview {
        about_text: race_text(&facts),
        rank: facts.rank,
        rank_text: ordinal(facts.rank as usize),
        placing_text: placing_text(&facts),
        is_finished: facts.is_finished,
        setup_text: setup.join(" · "),
        race: as_ridden(
            &ResolvedRace::from(record),
            laps,
            record.began_at_m(),
            ride.race.as_ref()?,
        ),
    })
}

/// The numbers of a ride in words.
fn figure_list(of: &RideFigures) -> Vec<FigureLine> {
    let line = |key: &str, name: &str, value: Option<f64>, text: &dyn Fn(f64) -> String| {
        value.map(|value| FigureLine {
            key: key.to_owned(),
            name: name.to_owned(),
            value: Some(value),
            text: text(value),
        })
    };
    let rpm = |value: f64| format!("{value:.0} rpm");
    let is_stopped = of.elapsed.s - of.duration.s >= 60.0;
    [
        line("duration", "Duration", Some(of.duration.s), &|_| {
            of.duration.text.clone()
        }),
        line(
            "elapsed",
            "With pauses",
            is_stopped.then_some(of.elapsed.s),
            &|_| of.elapsed.text.clone(),
        ),
        line("distance", "Distance", of.distance_m, &road_length),
        line("ascent", "Climbed", of.ascent_m, &height),
        line("speed", "Average speed", of.speed_kmh, &|kmh| {
            format!("{kmh:.1} km/h")
        }),
        line("average_power", "Average power", of.average_power_w, &power),
        line(
            "normalized_power",
            "Normalized power",
            of.normalized_power_w,
            &power,
        ),
        line("max_power", "Highest power", of.max_power_w, &power),
        line("best_minute", "Best minute", of.best_minute_w, &power),
        line(
            "best_20_minutes",
            "Best 20 minutes",
            of.best_20_minutes_w,
            &power,
        ),
        line("intensity", "Intensity", of.intensity, &|share| {
            format!("{:.0} % of FTP", share * 100.0)
        }),
        line("load", "Load", of.load, &whole),
        line("work", "Work", Some(of.work_kj), &|kj| {
            format!("{kj:.0} kJ")
        }),
        line("cadence", "Cadence", of.cadence_rpm, &rpm),
        line(
            "average_heart_rate",
            "Average heart rate",
            of.average_heart_rate,
            &heart_rate,
        ),
        line(
            "max_heart_rate",
            "Highest heart rate",
            of.max_heart_rate,
            &heart_rate,
        ),
        line("temperature", "Temperature", of.temperature_c, &|celsius| {
            format!("{celsius:.0} °C")
        }),
        line("on_target", "On target", of.on_target, &|share| {
            format!("{:.0} % of the efforts", share * 100.0)
        }),
    ]
    .into_iter()
    .flatten()
    .collect()
}

/// What the question before a ride is deleted has to tell: its session, and where else
/// the ride is, where deleting it here does not reach.
#[derive(Clone, Copy)]
struct Deleting {
    /// What becomes of its planned session, if that stays.
    session: Option<Freed>,
    intervals: bool,
    strava: bool,
}

/// A session that loses its ride.
#[derive(Clone, Copy)]
enum Freed {
    /// Its day is today or to come.
    ToDo,
    /// Its day is past.
    Missed,
}

/// The question before a ride is deleted.
fn delete_question(title: &str, of: Deleting) -> String {
    let question = format!("Delete \"{title}\" for good?");
    let session = of.session.map(|session| match session {
        Freed::ToDo => "Its session is to do again.",
        Freed::Missed => "Its session will show as missed.",
    });
    let stays = match (of.intervals, of.strava) {
        (false, false) => None,
        (true, false) => Some("The copy on intervals.icu stays there."),
        (false, true) => Some("The activity on Strava stays there."),
        (true, true) => Some("The copies on intervals.icu and Strava stay there."),
    };
    let lines = [Some(question.as_str()), session, stays];
    lines.into_iter().flatten().collect::<Vec<_>>().join("\n")
}

/// What can be done with a ride. What it is asked of him comes first.
/// What he can say of how a ride felt.
fn feel_offers(id: Id<Ride>, said: Option<u8>) -> Vec<Offer> {
    let offer = |(feel, word): (u8, &str)| {
        let annotation = Annotation::Feel(Some(feel));
        let command = Command::AnnotateRide { id, annotation };
        Offer {
            is_chosen: said == Some(feel),
            ..Offer::new(Action::RateFeel, word, command)
        }
    };
    (1..).zip(FEELS).map(offer).collect()
}

/// What he can say of how hard a ride was.
fn effort_offers(id: Id<Ride>, said: Option<u8>) -> Vec<Offer> {
    let offer = |effort: u8| {
        let annotation = Annotation::Effort(Some(effort));
        let command = Command::AnnotateRide { id, annotation };
        Offer {
            is_chosen: said == Some(effort),
            ..Offer::new(Action::RateEffort, effort.to_string(), command)
        }
    };
    (1..=10).map(offer).collect()
}

fn offers(
    id: Id<Ride>,
    title: &str,
    asks_to_upload: bool,
    strava_offer: Option<Offer>,
    fit_file: FitFile,
    deleting: Deleting,
) -> Vec<Offer> {
    let mut offers = Vec::new();
    if asks_to_upload {
        let answer = |send| Command::AnswerUpload { id, send };
        offers.push(Offer::new(
            Action::Upload,
            "Send to intervals.icu",
            answer(true),
        ));
        offers.push(Offer::new(Action::KeepHere, "Keep it here", answer(false)));
    }
    offers.extend(strava_offer);
    if fit_file == FitFile::Missing {
        let make = Command::MakeFitFile { id };
        offers.push(Offer::new(Action::MakeFile, "Make the FIT file", make));
    }
    offers.push(Offer::to_ask(Action::Rename, "Rename"));
    let question = delete_question(title, deleting);
    offers.push(Offer::new(Action::Delete, "Delete", Command::DeleteRide { id }).asking(question));
    offers
}

/// What can be done with a ride and Strava. With a link: send it, or again; nothing once it
/// is on its way, and nothing of one he did not send if rides are never to go. Without one:
/// make it ready.
fn strava_offer(
    reader: &Reader<'_>,
    id: Id<Ride>,
    publication: &Publication,
    is_linked: bool,
    is_sent: bool,
) -> Result<Option<Offer>> {
    if matches!(publication, Publication::NotAvailable(_)) {
        return Ok(None);
    }
    if !is_linked {
        // One the app sent is there, and is looked at there: nothing is made ready.
        return Ok((!is_sent).then(|| strava_post::prepare(id)));
    }
    Ok(match publication {
        Publication::Open { .. } | Publication::Declined => {
            let is_never = reader.setting(&STRAVA_PUBLISH)? == "never";
            (!is_never).then(|| strava_post::send(id, "Send to Strava"))
        }
        Publication::Wanted(Transfer::Refused(_)) => Some(strava_post::send(id, "Try again")),
        Publication::Wanted(_) | Publication::NotAvailable(_) => None,
    })
}

/// A ride against the session it fulfilled.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AgainstPlan {
    /// The session.
    pub session: Id<PlannedSession>,
    /// Its name.
    pub title: String,
    /// What was planned.
    pub planned: CardNumbers,
    /// How the ride met it.
    pub verdict: PlanVerdict,
    /// That in words: "done as planned", "done, 2 of 3 efforts".
    pub verdict_text: String,
    /// What was planned, and how close he came to it, in a line: "Planned 1 h 05, load 66 ·
    /// 97 % of the efforts' time on target". What is not known is left out; empty if nothing
    /// is.
    pub text: String,
}

/// The line under a ride that fulfilled a session.
fn planned_text(planned: &CardNumbers, on_target: Option<f64>) -> String {
    let duration = planned.duration.as_ref().map(|span| span.text.clone());
    let load = planned
        .load_text
        .as_ref()
        .map(|load| format!("load {load}"));
    let numbers: Vec<String> = duration.into_iter().chain(load).collect();
    let numbers = (!numbers.is_empty()).then(|| format!("Planned {}", numbers.join(", ")));
    let on_target =
        on_target.map(|share| format!("{:.0} % of the efforts' time on target", share * 100.0));
    let parts: Vec<String> = numbers.into_iter().chain(on_target).collect();
    parts.join(" · ")
}

/// How a ride met its session. The first that fits, in this order.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PlanVerdict {
    /// Efforts of the workout were left out or broken off.
    EffortsMissing,
    /// It took less than nine tenths of the time.
    Shorter,
    /// Its load is less than four fifths of what was planned.
    Easier,
    /// It took more than a quarter longer.
    Longer,
    /// Its load is more than a third higher.
    Harder,
    /// None of these.
    AsPlanned,
}

impl PlanVerdict {
    fn met() -> (Self, String) {
        (Self::AsPlanned, "done as planned".to_owned())
    }

    /// Judges a ride. The limits are ours.
    fn of(planned: &CardNumbers, ridden: &RideFigures, efforts: &[Effort]) -> (Self, String) {
        let done = efforts.iter().filter(|effort| effort.is_completed).count();
        if done < efforts.len() {
            let text = format!("done, {done} of {} efforts", efforts.len());
            return (Self::EffortsMissing, text);
        }
        let share = |ridden: Option<f64>, planned: Option<f64>| {
            let planned = planned.filter(|planned| *planned > 0.0)?;
            Some(ridden? / planned)
        };
        let time = planned.duration.as_ref().map(|span| span.s);
        let time = share(Some(ridden.duration.s), time).unwrap_or(1.0);
        // What is left to the rider has no load beforehand.
        let is_told = efforts.iter().all(|effort| effort.target_w.is_some());
        let load = planned.load.filter(|_| is_told && !efforts.is_empty());
        let load = share(ridden.load, load).unwrap_or(1.0);
        let (verdict, text) = if time < 0.9 {
            (Self::Shorter, "done, shorter than planned")
        } else if load < 0.8 {
            (Self::Easier, "done, easier than planned")
        } else if time > 1.25 {
            (Self::Longer, "done, longer than planned")
        } else if load > 4.0 / 3.0 {
            (Self::Harder, "done, harder than planned")
        } else {
            return Self::met();
        };
        (verdict, text.to_owned())
    }
}

/// The numbers of a ride; each only if it was measured.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideFigures {
    /// Time ridden.
    pub duration: Span,
    /// Time from start to end.
    pub elapsed: Span,
    /// Distance in metres.
    pub distance_m: Option<f64>,
    /// Metres climbed, on a course.
    pub ascent_m: Option<f64>,
    /// Average speed in km/h.
    pub speed_kmh: Option<f64>,
    /// Average power in watts.
    pub average_power_w: Option<f64>,
    /// Normalized power in watts.
    pub normalized_power_w: Option<f64>,
    /// Highest power of one second, in watts.
    pub max_power_w: Option<f64>,
    /// Best average over a minute, in watts.
    pub best_minute_w: Option<f64>,
    /// Best average over 20 minutes, in watts.
    pub best_20_minutes_w: Option<f64>,
    /// Normalized power over FTP: 0.8 is 80 %.
    pub intensity: Option<f64>,
    /// That in words: "80 % of FTP".
    pub intensity_text: Option<String>,
    /// Load.
    pub load: Option<f64>,
    /// Work in kJ.
    pub work_kj: f64,
    /// Average cadence while pedalling, in rpm.
    pub cadence_rpm: Option<f64>,
    /// Average heart rate in bpm.
    pub average_heart_rate: Option<f64>,
    /// Highest heart rate in bpm.
    pub max_heart_rate: Option<f64>,
    /// Average temperature in °C.
    pub temperature_c: Option<f64>,
    /// The FTP it is judged by, in watts; none if there was none when it was ridden.
    pub ftp_w: Option<i16>,
    /// What it lacks for that, in a sentence; none if there was one.
    pub no_ftp_text: Option<String>,
    /// Share of the efforts' time that was on target, 0 to 1.
    pub on_target: Option<f64>,
}

/// A ride over time, evenly sampled: each value is the mean of `step_s` seconds
/// ridden, pauses cut out; the last one may be of fewer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideSeries {
    /// Seconds from one value to the next.
    pub step_s: u32,
    /// Power in watts.
    pub power_w: Vec<Option<f32>>,
    /// Power asked for, in watts.
    pub target_w: Vec<Option<f32>>,
    /// Heart rate in bpm.
    pub heart_rate: Vec<Option<f32>>,
    /// Cadence in rpm.
    pub cadence_rpm: Vec<Option<f32>>,
    /// Altitude in metres, on a course.
    pub altitude_m: Vec<Option<f32>>,
    /// Where the power scale of the chart ends, from 0 on.
    pub power_scale_w: f32,
    /// The least and the most of the chart's scale of heart rates.
    pub heart_rate_scale: [f32; 2],
    /// What the power of the chart is, for its legend: "Power, 0–200 W".
    pub power_legend_text: String,
    /// The same of the heart rate: "Heart rate, 80–180 bpm".
    pub heart_rate_legend_text: String,
    /// The time it covers: "0:00 – 1:05:21".
    pub time_legend_text: String,
}

/// Where a ride stands with a platform it is sent to.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Transfer {
    /// It is not there and not meant to be.
    NotSent,
    /// It is there.
    Sent {
        /// Since when; none if it came there without the app.
        at_unix_ms: Option<i64>,
    },
    /// It is still to be sent.
    Waiting {
        /// Since when.
        since_unix_ms: i64,
        /// When it is tried again; none: as soon as possible.
        next_attempt_unix_ms: Option<i64>,
        /// Why it has not been sent yet, if it was tried.
        problem: Option<SyncProblem>,
    },
    /// It was given up. Why.
    Refused(SyncProblem),
}

impl From<SyncStatus> for Transfer {
    fn from(status: SyncStatus) -> Self {
        match status {
            SyncStatus::NotSent => Self::NotSent,
            SyncStatus::Done { at } => Self::Sent {
                at_unix_ms: Some(at.as_millisecond()),
            },
            SyncStatus::Found => Self::Sent { at_unix_ms: None },
            SyncStatus::Waiting {
                since,
                next_attempt,
                problem,
                ..
            } => Self::Waiting {
                since_unix_ms: since.as_millisecond(),
                next_attempt_unix_ms: next_attempt.map(|at| at.as_millisecond()),
                problem,
            },
            SyncStatus::Refused { reason } => Self::Refused(reason),
        }
    }
}

/// Where a ride stands with Strava, which it only goes to when the rider says so.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Publication {
    /// The rider has not been asked, or not answered. `suggested` says what his
    /// setting would do.
    Open {
        /// Whether publishing is the default: never yet.
        suggested: bool,
    },
    /// It is not from here. Who publishes it, for the rider, who is not asked.
    NotAvailable(String),
    /// He does not want to publish it.
    Declined,
    /// He wants to: this is how far it is.
    Wanted(Transfer),
}

/// The ride that is looked at.
pub(crate) struct Open {
    pub(crate) id: Id<Ride>,
    /// It has just been ridden, and he has not looked away since.
    pub(crate) is_new: bool,
}

/// The ride last read: opening it takes a while, and every note the rider makes
/// would do it again.
#[derive(Default)]
pub(crate) struct ReplayCache(Option<(String, JournalStamp, Arc<Replayed>)>);

pub(crate) fn replay(core: &Core, ride: &Ride) -> Result<Arc<Replayed>> {
    if let Some((directory, stamp, replayed)) = &lock(&core.replays).0
        && (directory, stamp) == (&ride.directory, &ride.journal)
    {
        return Ok(Arc::clone(replayed));
    }
    let dir = core.store.ride_dir(ride);
    let mut journal = dir
        .read_journal()
        .map_err(|error| core.ride_fault(Some(plain::journal(&error)), &error))?;
    let replayed = Replayed::read(&mut journal)
        .map_err(|error| core.ride_fault(Some(plain::replay(&error)), &error))?;
    let replayed = Arc::new(replayed);
    lock(&core.replays).0 = Some((ride.directory.clone(), ride.journal, Arc::clone(&replayed)));
    Ok(replayed)
}

/// Every second with the step of the workout it was ridden in.
pub(crate) fn by_step(ride: &Replayed) -> Vec<StepSecond<'_>> {
    let laps: Vec<&LapSpan> = ride.laps().collect();
    let has_workout = ride.header.workout.is_some();
    ride.seconds()
        .map(|second| {
            let next = laps.partition_point(|lap| lap.ended_at < second.at);
            let step = laps.get(next).and_then(|lap| lap.step);
            (step.filter(|_| has_workout), second)
        })
        .collect()
}

pub(crate) fn sampled(
    seconds: &[&Second],
    step: usize,
    pick: impl Fn(&Second) -> Option<f64>,
) -> Vec<Option<f32>> {
    seconds
        .chunks(step)
        .map(|chunk| {
            let values: Vec<_> = chunk.iter().map(|second| pick(second)).collect();
            mean(&values).map(|value| value as f32)
        })
        .collect()
}

/// The ride over time in at most `most` values.
pub(crate) fn series(ride: &Replayed, most: usize) -> RideSeries {
    let seconds: Vec<&Second> = ride.seconds().collect();
    let step = seconds.len().div_ceil(most.max(1)).max(1);
    let power_w = sampled(&seconds, step, |s| s.power);
    let target_w = sampled(&seconds, step, |s| s.target);
    let heart_rate = sampled(&seconds, step, |s| s.heart_rate);
    let known = |series: &[Option<f32>]| series.iter().flatten().copied().collect::<Vec<_>>();
    let highest = known(&power_w).into_iter().chain(known(&target_w));
    let beats = known(&heart_rate);
    let power_scale_w = round_up(highest.fold(1.0, f32::max), 50.0);
    let least = beats.iter().copied().reduce(f32::min);
    let least = least.map_or(60.0, |bpm| (bpm / 10.0).floor() * 10.0);
    let most_beats = beats.iter().copied().reduce(f32::max);
    let most_beats = most_beats.map_or(200.0, |bpm| round_up(bpm + 1.0, 10.0));
    RideSeries {
        time_legend_text: format!(
            "0:00 – {}",
            Span::ridden(Duration::from_secs(seconds.len() as u64)).text
        ),
        step_s: step as u32,
        power_scale_w,
        power_legend_text: format!("Power, 0–{power_scale_w:.0} W"),
        heart_rate_scale: [least, most_beats],
        heart_rate_legend_text: format!("Heart rate, {least:.0}–{most_beats:.0} bpm"),
        power_w,
        target_w,
        heart_rate,
        cadence_rpm: sampled(&seconds, step, |s| s.cadence),
        altitude_m: sampled(&seconds, step, |s| s.position.map(|p| p.altitude_m)),
    }
}

fn heart_rate_zones(ride: &Replayed, rider: &RiderOn) -> Vec<ZoneTime> {
    let Some(reference) = zone_reference(rider) else {
        return Vec::new();
    };
    let zones = &rider.heart_rate_zones;
    let mut times = vec![Duration::ZERO; zones.upper_percent.len() + 1];
    for bpm in ride.seconds().filter_map(|second| second.heart_rate) {
        if let Some(time) = times.get_mut(zones.index_of(bpm, reference)) {
            *time += Duration::from_secs(1);
        }
    }
    zone_times(&times)
}

/// Said of a ride that began without an FTP. Its numbers are made from its own
/// recording, so what the rider sets later never comes into them.
pub(crate) const JUDGED_WITHOUT_FTP: &str = "FTP was not set for this ride: no zones or load.";

/// The zones of the day, with the FTP the ride was ridden at. None without one.
fn power_zones(ride: &Replayed, zones: &PowerZones) -> Vec<ZoneTime> {
    let Some(ftp) = ride.ftp() else {
        return Vec::new();
    };
    let powers = ride.seconds().map(|second| second.power);
    zone_times(&power_summary(powers, Watts(ftp), *zones).time_in_zones)
}

fn figures(record: &Ride, ride: &Replayed, efforts: &[Effort]) -> RideFigures {
    let facts = &record.facts;
    let powers: Vec<_> = ride.seconds().map(|second| second.power).collect();
    let temperatures: Vec<_> = ride.seconds().map(|second| second.temperature).collect();
    let has_power = facts.average_power_w.is_some();
    let best = best_averages(&powers, &[60, 1200]);
    let best = |index: usize| {
        let best = best.get(index).copied().flatten();
        best.filter(|_| has_power).map(|best| best.value)
    };
    let ridden = f64::from(facts.timer_s);
    RideFigures {
        duration: Span::ridden(Duration::from_secs(facts.timer_s.into())),
        elapsed: Span::ridden(Duration::from_secs(facts.elapsed_s.into())),
        distance_m: facts.distance_m,
        ascent_m: facts.ascent_m,
        speed_kmh: facts
            .distance_m
            .filter(|_| ridden > 0.0)
            .map(|metres| metres / ridden * 3.6),
        average_power_w: facts.average_power_w,
        normalized_power_w: facts.normalized_power_w,
        max_power_w: facts.max_power_w,
        best_minute_w: best(0),
        best_20_minutes_w: best(1),
        intensity: facts.intensity,
        intensity_text: facts
            .intensity
            .map(|share| format!("{:.0} % of FTP", share * 100.0)),
        load: facts.load,
        work_kj: facts.work_kj,
        cadence_rpm: facts.average_cadence,
        average_heart_rate: facts.average_heart_rate,
        max_heart_rate: facts.max_heart_rate,
        temperature_c: mean(&temperatures),
        ftp_w: ride.ftp(),
        no_ftp_text: ride.ftp().is_none().then(|| JUDGED_WITHOUT_FTP.to_owned()),
        on_target: on_target(efforts),
    }
}

/// The test a ride was; none if it was none.
fn test_of(core: &Core, record: &Ride) -> Option<FtpProtocol> {
    let context = RideContext::of(&core.store.ride_dir(record))?;
    FtpProtocol::of(context.workout.as_ref()?)
}

/// What a ride says that was a test.
pub(crate) fn test_result(core: &Core, record: &Ride, ride: &Replayed) -> Option<FtpResult> {
    ftp_test::evaluate(test_of(core, record)?, &by_step(ride))
}

impl Publication {
    /// It in words.
    #[must_use]
    pub fn text(&self) -> String {
        match self {
            Self::NotAvailable(why) => why.clone(),
            Self::Open { .. } | Self::Declined | Self::Wanted(Transfer::NotSent) => {
                "Not published to Strava".to_owned()
            }
            Self::Wanted(Transfer::Sent { .. }) => "Published to Strava".to_owned(),
            Self::Wanted(Transfer::Waiting { problem: None, .. }) => {
                "Being sent to Strava".to_owned()
            }
            Self::Wanted(Transfer::Waiting {
                problem: Some(problem),
                ..
            }) => waiting_for_strava(problem),
            Self::Wanted(Transfer::Refused(why)) if why.kind == ProblemKind::Unfinished => {
                "Strava has not finished it".to_owned()
            }
            Self::Wanted(Transfer::Refused(why)) if why.kind == ProblemKind::Unsendable => {
                format!("Not sent to Strava: {}", plain::attempt(why))
            }
            Self::Wanted(Transfer::Refused(why)) => {
                format!("Strava did not take it: {}", plain::attempt(why))
            }
        }
    }
}

/// Why a ride has not gone to Strava yet, from what the last attempt met.
fn waiting_for_strava(problem: &SyncProblem) -> String {
    match problem.kind {
        ProblemKind::Offline => "Offline: sent to Strava later".to_owned(),
        ProblemKind::Unauthorised => "Waiting: sign in to Strava again in Settings".to_owned(),
        ProblemKind::Suspended => {
            "Waiting: Strava takes nothing from the application now".to_owned()
        }
        ProblemKind::RateLimited => "Waiting: Strava's limit is reached".to_owned(),
        _ => format!("Sent to Strava later: {}", plain::attempt(problem)),
    }
}

/// Why a ride is not published from here, if so.
pub(crate) fn is_from_elsewhere(ride: &Ride) -> Option<&'static str> {
    (ride.origin == RideOrigin::Import).then_some("Recorded elsewhere: publish it from there.")
}

fn publication(state: Option<&SyncState>, elsewhere: Option<&str>) -> Publication {
    if let Some(why) = elsewhere {
        return Publication::NotAvailable(why.to_owned());
    }
    match (state, SyncStatus::of(state)) {
        (None, _) => Publication::Open { suggested: false },
        // Not said to be there: the answer was no.
        (Some(_), SyncStatus::NotSent) => Publication::Declined,
        (Some(_), status) => Publication::Wanted(status.into()),
    }
}

fn local(record: &Ride, ride: &Replayed) -> (DateTime, DateTime) {
    let offset = ride
        .header
        .utc_offset_s
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or(Offset::UTC);
    let start = offset.to_datetime(record.facts.started_at);
    let elapsed = jiff::SignedDuration::from_secs(record.facts.elapsed_s.into());
    (start, start.saturating_add(elapsed))
}

pub(crate) fn review(
    core: &Core,
    reader: &Reader<'_>,
    record: &Record<Ride>,
    ride: &Replayed,
    points: usize,
) -> Result<RideReview> {
    let data = &record.data;
    let rider = core.rider(reader)?;
    let on_the_day = rider.profile.on(data.facts.date);
    let link = EntityLink::Ride(record.id);
    let state_on = |platform: &str| -> Result<Option<SyncState>> {
        let state = reader.sync_state(platform, link)?;
        Ok(state.map(|record| record.data))
    };
    let efforts = ride
        .header
        .workout
        .as_ref()
        .map(|workout| of_ride(workout, &on_the_day.power_zones, &by_step(ride)));
    let efforts = efforts.unwrap_or_default();
    let unplanned_efforts = ride
        .header
        .workout
        .as_ref()
        .map(|workout| unplanned(workout, &on_the_day.power_zones, &by_step(ride)));
    let figures = figures(data, ride, &efforts);
    let upload_state = match core.sync.key() {
        Some(key) => state_on(&key)?,
        None => None,
    };
    let upload = SyncStatus::of(upload_state.as_ref());
    let on_strava = crate::strava::state_of(core, reader, record.id)?;
    let publication = publication(on_strava.as_ref(), is_from_elsewhere(data));
    let is_new = core
        .looks()
        .review
        .as_ref()
        .is_some_and(|open| open.is_new && open.id == record.id);
    let is_open = matches!(publication, Publication::Open { .. });
    let is_linked = core.strava.is_linked();
    let publication_url = on_strava
        .as_ref()
        .filter(|state| state.last_sync.is_some())
        .and_then(|state| strava::activity_page(state.remote_id.as_deref()?));
    // With a page: the app sent it. One the rider marked by hand has none.
    let strava_offer = strava_offer(
        reader,
        record.id,
        &publication,
        is_linked,
        publication_url.is_some(),
    )?;
    let publication_question = if is_new && is_open && !is_linked {
        strava_post::question(reader, record.id)?
    } else {
        None
    };
    let now = core.now();
    let session = reader.session_of_ride(record.id)?;
    let about = reader.all::<Proposal>()?;
    let (started_at, ended_at) = local(data, ride);
    let title = match &session {
        Some(session) => ride_link::name_in_session(core, data, &session.data).to_owned(),
        None => data.title().to_owned(),
    };
    let file_title_text = session
        .as_ref()
        .and_then(|_| ride_link::file_name(core, data))
        .filter(|name| *name != title);
    // A ride the app recorded was the session it rode: nothing to take back there.
    let is_from_file = data.origin == RideOrigin::Import;
    let unlink = session.as_ref().filter(|_| is_from_file).map(|_| {
        let unlink = Command::UnlinkRide { ride: record.id };
        Offer::new(Action::Unlink, "Unlink", unlink)
    });
    let protocol = test_of(core, data);
    let test = protocol.and_then(|protocol| ftp_test::evaluate(protocol, &by_step(ride)));
    let freed = match &session {
        Some(session) if reader.stays_without_its_ride(&session.data)? => {
            let entry = &session.data;
            let day = entry.day_before_ride.unwrap_or(entry.date);
            Some(if day < core.today() {
                Freed::Missed
            } else {
                Freed::ToDo
            })
        }
        _ => None,
    };
    let planned = session.map(|session| {
        let planned = session_numbers(core, &session.data, &rider);
        // A test that says something was ridden as it is meant to be: a ramp ends when the
        // legs do, long before its workout does.
        let (verdict, verdict_text) = if test.is_some() {
            PlanVerdict::met()
        } else {
            PlanVerdict::of(&planned, &figures, &efforts)
        };
        AgainstPlan {
            session: session.id,
            title: session.data.title,
            // A test is no matter of targets met.
            text: planned_text(&planned, figures.on_target.filter(|_| test.is_none())),
            planned,
            verdict,
            verdict_text,
        }
    });
    let when = when(started_at, ended_at);
    // What the app records is ridden on a trainer; of the rest it is not known.
    let place = (data.origin != RideOrigin::Import).then_some("indoor");
    let verdict = planned.as_ref().map(|planned| &*planned.verdict_text);
    let facts = [Some(&*when), place, verdict].into_iter().flatten();
    let facts_text = facts.collect::<Vec<_>>().join(" · ");
    let upload_text = if sync::came_from_there(core, data) {
        Some(sync::taken_in_text())
    } else {
        sync::upload_text(&upload, &now)
    };
    let asks_to_upload = sync::asks(core, reader, record)?;
    let has_file = fit_path(core, data).is_some();
    let fit_file = if has_file {
        FitFile::Made
    } else {
        FitFile::Missing
    };
    let is_never = reader.setting(&STRAVA_PUBLISH)? == "never";
    let strava_row = services::strava(
        record.id,
        &publication,
        publication_url.clone(),
        is_linked,
        is_never,
    );
    let annotation = sync::annotation_status(core, upload_state.as_ref(), &data.annotations);
    let upload: Transfer = upload.into();
    let upload_page = upload_state.as_ref().and_then(sync::page_of);
    let intervals_row = services::intervals(services::OnIntervals {
        id: record.id,
        is_connected: core.sync.is_connected(),
        is_never: core.sync.never_sends_rides(),
        came_from_there: sync::came_from_there(core, data),
        is_asked: asks_to_upload,
        upload: &upload,
        page: upload_page.clone(),
    });
    Ok(RideReview {
        services: intervals_row.into_iter().chain(strava_row).collect(),
        local_row: services::local(record.id, fit_file),
        when_text: when.clone(),
        coach_look: look::shown(core, reader, record)?,
        figure_list: figure_list(&figures),
        fit_file,
        upload_state: TransferWord::from(&upload),
        upload_page_url: upload_page.clone(),
        publication_state: PublicationWord::from(&publication),
        saved_unix_ms: record.created_at.as_millisecond(),
        can_publish: is_linked && strava_offer.is_some(),
        offers: offers(
            record.id,
            &title,
            asks_to_upload,
            strava_offer,
            fit_file,
            Deleting {
                session: freed,
                intervals: sync::is_there(reader, record.id)? || sync::came_from_there(core, data),
                strava: matches!(publication, Publication::Wanted(Transfer::Sent { .. })),
            },
        ),
        publication_url,
        id: record.id,
        title,
        file_title_text,
        unlink,
        again: crate::home::again(core, reader, data)?,
        when,
        started_at,
        ended_at,
        is_imported: data.origin == RideOrigin::Import,
        planned,
        figures,
        efforts,
        unplanned_efforts: unplanned_efforts.unwrap_or_default(),
        series: series(ride, points),
        power_zones: power_zones(ride, &on_the_day.power_zones),
        heart_rate_zones: heart_rate_zones(ride, &on_the_day),
        feel_text: data.annotations.feel.and_then(feel_word).map(str::to_owned),
        feel_offers: feel_offers(record.id, data.annotations.feel),
        effort_text: data.annotations.rpe.map(|rpe| format!("{rpe} of 10")),
        effort_offers: effort_offers(record.id, data.annotations.rpe),
        effort_scale_text: "Effort, 1 (very easy) to 10 (maximal)".to_owned(),
        note_text: data.annotations.note.clone(),
        note_offer: Offer::to_ask(Action::WriteNote, "Note for yourself and the coach"),
        blocks: ride_blocks(&data.facts, &rider),
        annotations: data.annotations.clone(),
        race: race_review(data, ride).map(Box::new),
        page: match (protocol, &data.facts.workout) {
            _ if ride.header.race.is_some() => RidePage::Race,
            (Some(_), _) => RidePage::FtpTest,
            (None, Some(_)) => RidePage::Workout,
            (None, None) => RidePage::Free,
        },
        test_text: protocol.map(|_| {
            test.as_ref().map_or_else(
                || ftp_test::NOT_FAR_ENOUGH.to_owned(),
                FtpResult::found_text,
            )
        }),
        test_stretch: test
            .as_ref()
            .map(|test| test.stretch(ride.seconds().count())),
        test,
        proposals: about
            .into_iter()
            .filter(|proposal| proposal.data.draft.about == Some(link))
            .map(|proposal| proposal.id)
            .collect(),
        upload_text,
        upload_page,
        annotation_state: AnnotationWord::of(&annotation),
        annotation_text: sync::annotation_text(&annotation),
        upload,
        asks_to_upload,
        saved_at_unix_ms: record.created_at.as_millisecond(),
        saved_text: format!(
            "Saved on this computer · {}",
            sync::moment(record.created_at, &now)
        ),
        publication_text: publication.text(),
        publication_question,
        publication,
        facts_text,
    })
}

/// The FIT file of a ride: that made from its recording, or the one it was taken in from.
fn fit_path(core: &Core, ride: &Ride) -> Option<std::path::PathBuf> {
    let dir = core.store.ride_dir(ride);
    let original = dir.path().join(coach_store::imports::ORIGINAL_FILE);
    let files = [dir.fit_path(), original];
    files.into_iter().find(|path| path.is_file())
}

/// Reads a ride and everything about it.
fn read(core: &Core, id: Id<Ride>, points: usize) -> Result<RideReview> {
    read_whole(core, id, points).map(|(_, _, review)| review)
}

/// A ride with its recording, and what is shown of it.
type Whole = (Record<Ride>, Arc<Replayed>, RideReview);

fn read_whole(core: &Core, id: Id<Ride>, points: usize) -> Result<Whole> {
    let record = core.store.read(|reader| reader.get(id))?;
    // Not while the store is locked: it takes a while.
    let ride = replay(core, &record.data)?;
    let review = core
        .store
        .read(|reader| Ok(review(core, reader, &record, &ride, points)))??;
    Ok((record, ride, review))
}

/// What a post about a ride is made of.
pub(crate) fn for_post(core: &Core, id: Id<Ride>) -> Result<Whole> {
    read_whole(core, id, 1)
}

/// Shows the open ride as it is now.
pub(crate) fn refresh(core: &Core) {
    let open = core.looks().review.as_ref().map(|open| open.id);
    let state = match open.map(|id| read(core, id, CHART_POINTS)) {
        None => ReviewState::Closed,
        Some(Ok(review)) => ReviewState::Open(Arc::new(review)),
        // Deleted: there is nothing to look at any more.
        Some(Err(AppError::Store(coach_store::Error::NotFound { .. }))) => {
            core.looks().review = None;
            ReviewState::Closed
        }
        Some(Err(error)) => ReviewState::Failed(error.to_string()),
    };
    core.states.ride_review.publish(match &state {
        ReviewState::Closed => RideReviewState::default(),
        ReviewState::Open(ride) => RideReviewState {
            stage: ReviewStage::Open,
            ride: Some(Arc::clone(ride)),
            problem_text: None,
        },
        ReviewState::Failed(why) => RideReviewState {
            stage: ReviewStage::Failed,
            ride: None,
            problem_text: Some(why.clone()),
        },
    });
    core.states.review.publish(state);
}

/// Something the rider says about a ride.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Annotation {
    /// A name of its own; without one it has that of its session or workout.
    Title(Option<String>),
    /// How hard it was, from 1 (nothing at all) to 10 (everything).
    Effort(Option<u8>),
    /// How it felt, from 1 (strong) to 5 (weak), as intervals.icu counts.
    Feel(Option<u8>),
    /// A note.
    Note(String),
}

impl App {
    /// The ride that is open.
    #[must_use]
    pub fn review(&self) -> Watch<ReviewState> {
        self.core().states.review.watch()
    }

    /// Opens a ride.
    pub fn open_ride(&self, id: Id<Ride>) -> Reply<()> {
        self.look_at(Some(id))
    }

    /// Closes the ride that is open.
    pub fn close_ride(&self) -> Reply<()> {
        self.look_at(None)
    }

    fn look_at(&self, id: Option<Id<Ride>>) -> Reply<()> {
        self.submit(move |core| {
            core.looks().review = id.map(|id| Open { id, is_new: false });
            refresh(core);
            Ok(())
        })
    }

    /// A ride in full without opening it, its series in at most `points` values.
    pub fn ride_review(&self, id: Id<Ride>, points: usize) -> Reply<RideReview> {
        self.submit(move |core| read(core, id, points))
    }

    /// What a ride is called, and its day.
    pub(crate) fn ride_name(&self, id: Id<Ride>) -> Reply<(String, Date)> {
        self.submit(move |core| {
            Ok(core.store.read(|reader| {
                let ride = reader.get(id)?;
                Ok((
                    ride_link::shown_name(core, reader, &ride)?,
                    ride.data.facts.date,
                ))
            })?)
        })
    }

    /// The rides from one day to another, both included, oldest first.
    pub fn rides_between(&self, first: Date, last: Date) -> Reply<Vec<RideLine>> {
        self.submit(move |core| {
            Ok(core.store.read(|reader| {
                let rides = reader.rides_between(first, last)?;
                rides.iter().map(|ride| line(core, reader, ride)).collect()
            })?)
        })
    }

    /// Notes what the rider says about a ride.
    pub fn annotate_ride(&self, id: Id<Ride>, annotation: Annotation) -> Reply<()> {
        self.submit(move |core| {
            let goes_there = !matches!(annotation, Annotation::Title(_));
            core.store.write(|writer| {
                let mut annotations = writer.get(id)?.data.annotations;
                match annotation {
                    Annotation::Title(title) => annotations.title = title,
                    Annotation::Effort(rpe) => annotations.rpe = rpe,
                    Annotation::Feel(feel) => annotations.feel = feel,
                    Annotation::Note(note) => annotations.note = note,
                }
                writer.annotate_ride(id, annotations)
            })?;
            if goes_there {
                sync::ride_annotated(core, id)?;
            }
            Ok(())
        })
    }

    /// The FIT file of a ride, to upload or copy it by hand.
    pub fn fit_file(&self, id: Id<Ride>) -> Reply<std::path::PathBuf> {
        self.submit(move |core| {
            let ride = core.store.read(|reader| reader.get(id))?;
            fit_path(core, &ride.data)
                .ok_or_else(|| AppError::Unwritten("There is no FIT file.".to_owned()))
        })
    }

    /// Deletes a ride with its files. A session it fulfilled is to do again.
    pub fn delete_ride(&self, id: Id<Ride>) -> Reply<()> {
        self.submit(move |core| {
            let ride = core.store.read(|reader| reader.get(id))?;
            RideContext::delete(&core.store.ride_dir(&ride.data))
                .map_err(|error| core.ride_fault(Some(plain::io(&error)), &error))?;
            core.store.delete_ride(id)?;
            core.deleted.send_modify(|count| *count += 1);
            Ok(())
        })
    }

    /// Makes the numbers of every ride again from what was recorded, for when the
    /// way they are made has changed.
    pub fn reindex_rides(&self) -> Reply<()> {
        self.submit(|core| {
            for (ride, reason) in core.store.index_rides(Reindex::All)?.unreadable {
                core.notice(format!("The ride {ride} cannot be read: {reason}"));
            }
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_is_asked_about_what_is_not_from_here() {
        let entity = EntityLink::Ride(Id::derived(jiff::Timestamp::UNIX_EPOCH, "ride"));
        let declined = sync::new_state(strava::NAME, entity);
        for state in [None, Some(&declined)] {
            assert_eq!(
                publication(state, Some("not from here")),
                Publication::NotAvailable("not from here".to_owned())
            );
        }
        assert_eq!(
            publication(None, None),
            Publication::Open { suggested: false }
        );
        assert_eq!(publication(Some(&declined), None), Publication::Declined);
    }

    /// What is deleted here is not deleted elsewhere, and the question says so.
    #[test]
    fn the_question_before_deleting_says_what_stays_elsewhere() {
        let cases = [
            (false, false, None),
            (true, false, Some("The copy on intervals.icu stays there.")),
            (false, true, Some("The activity on Strava stays there.")),
            (
                true,
                true,
                Some("The copies on intervals.icu and Strava stay there."),
            ),
        ];
        let sessions = [
            (None, None),
            (Some(Freed::ToDo), Some("Its session is to do again.")),
            (
                Some(Freed::Missed),
                Some("Its session will show as missed."),
            ),
        ];
        for (intervals, strava, said) in cases {
            for (session, becomes) in sessions {
                let deleting = Deleting {
                    session,
                    intervals,
                    strava,
                };
                let lines = [Some("Delete \"Sweet spot\" for good?"), becomes, said];
                let whole = lines.into_iter().flatten().collect::<Vec<_>>().join("\n");
                assert_eq!(delete_question("Sweet spot", deleting), whole);
            }
        }
    }
}
