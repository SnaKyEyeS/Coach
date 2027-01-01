//! The calendar: weeks of days with what was planned and what was ridden, and the
//! session to ride next.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use coach_core::model::{
    Id, Plan, PlannedSession, Record, Ride, RideFacts, RideOrigin, SessionStatus, Source,
};
use coach_core::units::Watts;
use coach_store::{Area, Reader, Writer};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider, lock};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plan::asked;
use crate::prepare::RideChoice;
use crate::preview::WorkoutPreview;
use crate::reply::{Reply, Watch};
use crate::review::JUDGED_WITHOUT_FTP;
use crate::ride::race_text;
use crate::ride::{in_hand, write_sparing};
use crate::ride_link::{RideLink, name_in_session};
use crate::view::format::{day, day_of_year, distance, heart_rate, power, whole};
use crate::view::strip::{Block, Stretch, blocks};
use crate::week_load::WeekLoad;
use crate::wire::{Span, Stored};

/// Weeks shown until the rider asks for others: the last one and what comes.
const WEEKS: u8 = 5;
/// Weeks shown of a month: from the one of its first day on.
const MONTH_WEEKS: u8 = 6;
/// Most weeks shown at once.
const MOST_WEEKS: u8 = 60;
/// How far ahead the next session is looked for.
const AHEAD_DAYS: i64 = 60;

/// The weeks that are shown.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Range {
    monday: Date,
    weeks: u8,
    /// The month that was asked for, by its first day.
    month: Option<Date>,
}

impl Range {
    fn around(date: Date, weeks: u8) -> Self {
        Self {
            monday: monday(date),
            weeks: weeks.clamp(1, MOST_WEEKS),
            month: None,
        }
    }

    /// The weeks a month has days in, and as many as any month needs.
    fn month(date: Date) -> Self {
        let first = date.first_of_month();
        Self {
            month: Some(first),
            ..Self::around(first, MONTH_WEEKS)
        }
    }

    fn usual(today: Date) -> Self {
        Self::around(today.saturating_sub(7.days()), WEEKS)
    }
}

pub(crate) fn monday(date: Date) -> Date {
    date.saturating_sub(i64::from(date.weekday().to_monday_zero_offset()).days())
}

/// The calendar.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CalendarState {
    /// The day it is.
    pub today: Date,
    /// The month they are of, in words: "December 2026". That of today, for the usual
    /// weeks.
    pub month: String,
    /// The same.
    pub month_text: String,
    /// The first day of that month.
    pub month_date: Date,
    /// Shows the month before it.
    pub previous: Option<Offer>,
    /// Shows the month after it.
    pub following: Option<Offer>,
    /// A day of the month before that one, for [`App::show_month`].
    pub month_before: Date,
    /// A day of the month after it.
    pub month_after: Date,
    /// The weeks shown, oldest first.
    pub weeks: Arc<[Week]>,
    /// The next session to ride.
    pub next: Option<NextSession>,
    /// With nothing in the weeks shown and nothing to come: the ways on.
    pub empty_text: Option<String>,
}

impl CalendarState {
    /// A day, if it is among those shown.
    #[must_use]
    pub fn day(&self, date: Date) -> Option<&Day> {
        self.weeks
            .iter()
            .flat_map(|week| &week.days)
            .find(|day| day.date == date)
    }
}

/// A week, from Monday to Sunday.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Week {
    /// Its Monday.
    pub monday: Date,
    /// The same.
    pub monday_date: Date,
    /// Its days.
    pub days: Vec<Day>,
    /// What it adds up to.
    pub totals: WeekTotals,
}

/// What a week adds up to.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WeekTotals {
    /// Time ridden.
    pub done_time: Span,
    /// Load of the rides.
    pub done_load: f64,
    /// That in words: "212".
    pub done_load_text: String,
    /// Distance ridden, in metres.
    pub done_distance_m: f64,
    /// That in words: "87 km".
    pub done_distance_text: String,
    /// Time planned at first, of all sessions but those skipped.
    pub planned_time: Span,
    /// Load of those sessions, as far as their workouts tell it.
    pub planned_load: f64,
    /// That in words.
    pub planned_load_text: String,
    /// Estimated load of the sessions of today and later that are not ridden.
    pub to_come_load: f64,
    /// The week's load, ridden and still planned: "Load 222", "Load 123 of 373". None for
    /// a week without any.
    pub load_text: Option<String>,
    /// The bar under it; none for a week without any.
    pub load_bar: Option<LoadBar>,
    /// What stands first beside the week: the time ridden, or before that the time planned.
    /// None for a week with neither.
    pub headline_text: Option<String>,
    /// What stands under it, a line each: "87 km"; in the week of today how much was planned
    /// instead of the distance: "of 6 h 00 planned".
    pub detail_texts: Vec<String>,
}

/// The bar of a week's load, in shares of the highest week that is shown.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct LoadBar {
    /// What was ridden.
    pub done: f64,
    /// What is still planned.
    pub to_come: f64,
}

/// A day.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Day {
    /// Which.
    pub date: Date,
    /// What stands in its corner: "25", and "1 Jan" for the first of a month.
    pub label: String,
    /// The same.
    pub date_text: String,
    /// It is the day it is.
    pub is_today: bool,
    /// It is over.
    pub is_past: bool,
    /// It takes a session that is dragged: it is not over.
    pub takes_drop: bool,
    /// What a session held over it says, "To Sat 26"; none if it takes none.
    pub drop_text: Option<String>,
    /// It is of the month that is shown, and not of one beside it.
    pub is_in_month: bool,
    /// What to say where there is nothing planned nor ridden: "Rest". None if there is.
    pub empty_text: Option<String>,
    /// What was planned and ridden, in this order: planned sessions, with the ride
    /// that fulfilled them, then other rides.
    pub cards: Vec<CalendarCard>,
}

/// Where the content of a card stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardStatus {
    /// To do, today or later.
    Planned,
    /// To do, but its day has passed.
    Missed,
    /// Left out on purpose.
    Skipped,
    /// A session that was ridden, or marked done.
    Done,
    /// A ride that nobody planned.
    Unplanned,
}

/// Something to do with a card of the calendar.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CardAction {
    /// Look at its ride: [`App::open_ride`].
    OpenRide,
    /// Ride it: [`App::choose`].
    Ride,
    /// Leave it out: [`App::skip_session`].
    Skip,
    /// Take it up again: [`App::restore_session`].
    Restore,
    /// Delete it: [`App::delete_session`].
    Delete,
}

impl CardStatus {
    fn actions(self, has_ride: bool) -> Vec<CardAction> {
        use CardAction::{Delete, OpenRide, Restore, Ride, Skip};
        match self {
            Self::Planned | Self::Missed => vec![Ride, Skip, Delete],
            Self::Skipped => vec![Ride, Restore, Delete],
            Self::Done | Self::Unplanned if has_ride => vec![OpenRide],
            Self::Done | Self::Unplanned => Vec::new(),
        }
    }

    /// It in words.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Planned => "Planned",
            Self::Missed => "Missed",
            Self::Skipped => "Skipped",
            Self::Done => "Done",
            Self::Unplanned => "Not planned",
        }
    }
}

/// A session, a ride, or both in one, as the calendar shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CalendarCard {
    /// The planned session, if there is one.
    pub session: Option<Id<PlannedSession>>,
    /// The ride, if there is one.
    pub ride: Option<Id<Ride>>,
    /// Where it stands.
    pub status: CardStatus,
    /// That in words: "Missed".
    pub status_text: String,
    /// What can be done with it.
    pub actions: Vec<CardAction>,
    /// The same, ready to be sent.
    pub offers: Vec<Offer>,
    /// Its name.
    pub title: String,
    /// The numbers: of the ride if there is one, else of the plan.
    pub numbers: CardNumbers,
    /// The load with its name: "Load 66", or "Est. load 72" of what is not ridden yet.
    pub load_label: Option<String>,
    /// It in a line: "Fri 25 Dec 2026 · 1 h 10 · estimated load 72", and where it stands
    /// unless it is planned and to come.
    pub facts_text: String,
    /// What was planned, for a ride that fulfilled a session.
    pub planned: Option<CardNumbers>,
    /// The small picture: a ride's as it was ridden, a session's as planned.
    pub blocks: Arc<[Block]>,
    /// Notes on the session.
    pub notes: String,
    /// What to say about it: its notes, or without any its workout in a sentence; of a race with
    /// a name of its own what came of it.
    pub description: String,
    /// The day it was first planned for, if it was moved.
    pub moved_from: Option<Date>,
    /// The same.
    pub moved_from_date: Option<Date>,
    /// That in words: "Fri 25 Dec".
    pub moved_from_text: Option<String>,
    /// Whether the ride was recorded elsewhere and taken in.
    pub is_imported: bool,
    /// Present if it can be dragged to another day: it can be moved, and is not being
    /// ridden.
    pub drag: Option<CardDrag>,
    /// The sessions a ride that was none can be dragged onto, of those shown.
    pub link_targets: Vec<LinkTarget>,
}

/// A session that a ride can be dropped on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LinkTarget {
    /// The session.
    pub session: Id<PlannedSession>,
    /// Says that the ride was it. Its label is to be said while the ride is held over
    /// it: "Link to Sweet spot 3 × 12 · moves it to Sun 3".
    pub offer: Offer,
}

/// What goes with a card that is dragged.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CardDrag {
    /// What else to say over a day, of a session of a plan: "moves the day only, not the
    /// plan".
    pub note_text: Option<String>,
}

/// What a move did, and how to take it back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Moved {
    /// The session that was moved: of the calendar or of the plan, as was asked.
    pub id: String,
    /// "Moved to Sat 26 Dec", "Moved to Thursday, week 5".
    pub text: String,
    /// Takes it back, while nothing of it has changed since.
    pub undo: Offer,
}

/// "Sat 26".
pub(crate) fn short_day(date: Date) -> String {
    date.strftime("%a %-d").to_string()
}

/// The numbers of a card; each only if it is known.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CardNumbers {
    /// Time ridden, or planned.
    pub duration: Option<Span>,
    /// Distance in metres.
    pub distance_m: Option<f64>,
    /// That in words: "31 km".
    pub distance_text: Option<String>,
    /// Average heart rate in bpm.
    pub average_heart_rate: Option<f64>,
    /// That in words: "142 bpm".
    pub average_heart_rate_text: Option<String>,
    /// Normalized power in watts.
    pub normalized_power_w: Option<f64>,
    /// That in words: "171 W".
    pub normalized_power_text: Option<String>,
    /// Load; of a planned session an estimate.
    pub load: Option<f64>,
    /// That in words: "57".
    pub load_text: Option<String>,
    /// Why there is no load, if that is for want of an FTP.
    pub no_ftp_text: Option<String>,
}

/// The session to ride next.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NextSession {
    /// Which.
    pub id: Id<PlannedSession>,
    /// Its day.
    pub date: Date,
    /// Its day in words: "Fri 25 Dec".
    pub day: String,
    /// The same.
    pub date_text: String,
    /// What it is: "Today's session", "Next session · Fri 25 Dec".
    pub heading_text: String,
    /// It in a line: its length, the first line of what is said about it, its load.
    pub facts_text: String,
    /// Its name.
    pub title: String,
    /// Notes on it.
    pub notes: String,
    /// What to say about it: its notes, or without any its workout in a sentence; of a race with
    /// a name of its own what came of it.
    pub description: String,
    /// Its planned length.
    pub duration: Option<Span>,
    /// Its workout; none for a ride that is up to the rider.
    pub workout: Option<Arc<WorkoutPreview>>,
}

/// What to say about a session: its notes, or without any its workout in a sentence.
pub(crate) fn describe(notes: &str, workout: Option<&WorkoutPreview>) -> String {
    match (notes.trim(), workout) {
        ("", Some(workout)) => workout.sentence.clone(),
        (notes, _) => notes.to_owned(),
    }
}

fn seconds(seconds: u32) -> Duration {
    Duration::from_secs(seconds.into())
}

/// The load of something that is not ridden yet, in a line of facts.
pub(crate) fn estimated(load: f64) -> String {
    format!("estimated load {}", whole(load))
}

/// The load with its name, and the line about a card.
fn card_texts(date: Date, status: CardStatus, numbers: &CardNumbers) -> (Option<String>, String) {
    let is_ridden = matches!(status, CardStatus::Done | CardStatus::Unplanned);
    let load = numbers.load_text.as_ref();
    let label = load.map(|load| match is_ridden {
        true => format!("Load {load}"),
        false => format!("Est. load {load}"),
    });
    let facts = [
        Some(day_of_year(date)),
        numbers.duration.as_ref().map(|span| span.text.clone()),
        load.map(|load| match is_ridden {
            true => format!("load {load}"),
            false => format!("estimated load {load}"),
        }),
        (status != CardStatus::Planned).then(|| status.label().to_owned()),
    ];
    let facts: Vec<String> = facts.into_iter().flatten().collect();
    (label, facts.join(" · "))
}

pub(crate) fn ride_numbers(facts: &RideFacts) -> CardNumbers {
    CardNumbers {
        duration: Some(Span::length(seconds(facts.timer_s))),
        distance_m: facts.distance_m,
        distance_text: facts.distance_m.map(distance),
        average_heart_rate: facts.average_heart_rate,
        average_heart_rate_text: facts.average_heart_rate.map(heart_rate),
        normalized_power_w: facts.normalized_power_w,
        normalized_power_text: facts.normalized_power_w.map(power),
        load: facts.load,
        load_text: facts.load.map(whole),
        no_ftp_text: (facts.ftp_w <= 0).then(|| JUDGED_WITHOUT_FTP.to_owned()),
    }
}

/// What a session was planned to be, judged with the figures of its day.
pub(crate) fn session_numbers(core: &Core, session: &PlannedSession, rider: &Rider) -> CardNumbers {
    let judge = rider.judge_on(session.date.min(rider.today));
    let workout = core.workout_of(session, rider);
    let preview = workout
        .as_ref()
        .map(|workout| core.preview(workout, &judge));
    let planned = || session.duration_s.map(seconds);
    let load = preview.and_then(|preview| preview.load);
    CardNumbers {
        duration: workout
            .as_ref()
            .map(|workout| workout.duration())
            .or_else(planned)
            .map(Span::length),
        no_ftp_text: (workout.is_some() && judge.ftp.is_none())
            .then(|| "FTP not set: load unknown.".to_owned()),
        load,
        load_text: load.map(whole),
        ..CardNumbers::default()
    }
}

/// A ride as it was ridden.
pub(crate) fn ride_blocks(facts: &RideFacts, rider: &Rider) -> Arc<[Block]> {
    let stretches: Vec<Stretch> = facts
        .shape
        .iter()
        .map(|bar| Stretch {
            duration: seconds(bar.seconds),
            watts: bar.watts.map(|watts| (watts, watts)),
            is_free: false,
            aim_w: None,
        })
        .collect();
    let zones = rider.zones_on(facts.date);
    blocks(&stretches, Watts(facts.ftp_w), &zones).into()
}

pub(crate) fn session_card(
    core: &Core,
    record: &Record<PlannedSession>,
    ride: Option<&Record<Ride>>,
    rider: &Rider,
) -> CalendarCard {
    let session = &record.data;
    let planned = session_numbers(core, session, rider);
    let status = match session.status {
        SessionStatus::Done => CardStatus::Done,
        SessionStatus::Skipped => CardStatus::Skipped,
        SessionStatus::Planned if session.date < rider.today => CardStatus::Missed,
        SessionStatus::Planned => CardStatus::Planned,
    };
    let judge = rider.judge_on(session.date.min(rider.today));
    let workout = core.workout_of(session, rider);
    let preview = workout.map(|workout| core.preview(&workout, &judge));
    let blocks = match (ride, &preview) {
        (Some(ride), _) => ride_blocks(&ride.data.facts, rider),
        (None, Some(preview)) => Arc::clone(&preview.blocks),
        (None, None) => Arc::default(),
    };
    let numbers = ride.map_or_else(|| planned.clone(), |ride| ride_numbers(&ride.data.facts));
    let (load_label, facts_text) = card_texts(session.date, status, &numbers);
    CalendarCard {
        load_label,
        facts_text,
        session: Some(record.id),
        ride: ride.map(|ride| ride.id),
        status,
        status_text: status.label().to_owned(),
        actions: status.actions(ride.is_some()),
        offers: offers(
            status,
            Some(record.id),
            ride.map(|ride| ride.id),
            &asked(
                core,
                usize::from(status != CardStatus::Done),
                format!(
                    "Delete the session \"{}\" from the calendar?",
                    session.title
                ),
            ),
        ),
        title: ride
            .map_or(session.title.as_str(), |ride| {
                name_in_session(core, &ride.data, session)
            })
            .to_owned(),
        numbers,
        planned: ride.map(|_| planned),
        blocks,
        description: describe(&session.notes, preview.as_deref()),
        notes: session.notes.clone(),
        moved_from: session.moved_from,
        moved_from_date: session.moved_from,
        moved_from_text: session.moved_from.map(day),
        is_imported: ride.is_some_and(|ride| ride.data.origin == RideOrigin::Import),
        // What is still to ride can be put on another day.
        drag: (matches!(status, CardStatus::Planned | CardStatus::Missed)
            && !in_hand(core).contains(&record.id))
        .then(|| CardDrag {
            note_text: session
                .plan
                .map(|_| "moves the day only, not the plan".to_owned()),
        }),
        link_targets: Vec::new(),
    }
}

/// What can be done with a card, in the words of its buttons.
fn offers(
    status: CardStatus,
    session: Option<Id<PlannedSession>>,
    ride: Option<Id<Ride>>,
    delete_question: &str,
) -> Vec<Offer> {
    let of_session = |id: Id<PlannedSession>, action: CardAction| match action {
        CardAction::Ride => {
            let ride = RideChoice::Session(id);
            Offer::new(
                Action::Ride,
                "Ride it",
                Command::Choose { ride, place: None },
            )
        }
        CardAction::Skip => Offer::new(Action::LeaveOut, "Skip", Command::SkipSession { id }),
        CardAction::Restore => Offer::new(
            Action::TakeUpAgain,
            "Restore",
            Command::RestoreSession { id },
        ),
        CardAction::Delete | CardAction::OpenRide => {
            Offer::new(Action::Delete, "Delete", Command::DeleteSession { id })
                .asking(delete_question)
        }
    };
    let actions = status.actions(ride.is_some()).into_iter();
    actions
        .filter_map(|action| match (action, ride) {
            (CardAction::OpenRide, Some(id)) => {
                Some(Offer::new(Action::Open, "Open", Command::OpenRide { id }))
            }
            _ => session.map(|session| of_session(session, action)),
        })
        .collect()
}

fn ride_card(record: &Record<Ride>, rider: &Rider) -> CalendarCard {
    let ride = &record.data;
    let numbers = ride_numbers(&ride.facts);
    let (load_label, facts_text) = card_texts(ride.facts.date, CardStatus::Unplanned, &numbers);
    // What came of a race, in the place of a name if he gave it none.
    let (title, description) = match (&ride.facts.race, &ride.annotations.title) {
        (Some(race), None) => (race_text(race), String::new()),
        (Some(race), Some(title)) => (title.clone(), race_text(race)),
        (None, _) => (ride.title().to_owned(), String::new()),
    };
    CalendarCard {
        load_label,
        facts_text,
        session: None,
        ride: Some(record.id),
        status: CardStatus::Unplanned,
        status_text: CardStatus::Unplanned.label().to_owned(),
        actions: CardStatus::Unplanned.actions(true),
        offers: offers(CardStatus::Unplanned, None, Some(record.id), ""),
        title,
        numbers,
        planned: None,
        blocks: ride_blocks(&ride.facts, rider),
        notes: String::new(),
        description,
        moved_from: None,
        moved_from_date: None,
        moved_from_text: None,
        is_imported: ride.origin == RideOrigin::Import,
        drag: None,
        link_targets: Vec::new(),
    }
}

/// Tells each ride from a file that was no session which of the sessions still to do it can
/// be dropped on. One the app recorded has no link to take back, so none to make so.
fn offer_links(core: &Core, days: &mut BTreeMap<Date, Day>) {
    let ridden = in_hand(core);
    let open: Vec<(Date, Id<PlannedSession>, String)> = days
        .values()
        .flat_map(|day| day.cards.iter().map(move |card| (day.date, card)))
        .filter(|(_, card)| matches!(card.status, CardStatus::Planned | CardStatus::Missed))
        .filter_map(|(date, card)| Some((date, card.session?, card.title.clone())))
        .filter(|(_, session, _)| !ridden.contains(session))
        .collect();
    for day in days.values_mut() {
        let date = day.date;
        for card in &mut day.cards {
            let ride = card.ride.filter(|_| card.is_imported);
            let (None, Some(ride)) = (card.session, ride) else {
                continue;
            };
            card.link_targets = open
                .iter()
                .map(|(of, session, title)| {
                    let moves = match *of == date {
                        true => String::new(),
                        false => format!(" · moves it to {}", short_day(date)),
                    };
                    let link = Command::LinkRides {
                        links: vec![RideLink {
                            ride,
                            session: *session,
                        }],
                        refused: Vec::new(),
                    };
                    LinkTarget {
                        session: *session,
                        offer: Offer::new(Action::Link, format!("Link to {title}{moves}"), link),
                    }
                })
                .collect();
        }
    }
}

/// What a week adds up to, while it is added up.
#[derive(Default)]
struct Sums {
    done: Duration,
    planned: Duration,
    load: WeekLoad,
    totals: WeekTotals,
}

impl Sums {
    /// With its words. `is_now`: it is the week of today, of which some is still to come.
    fn done(self, is_now: bool) -> WeekTotals {
        let planned = (!self.planned.is_zero()).then(|| Span::length(self.planned).text);
        let distance_m = self.totals.done_distance_m;
        let (headline_text, detail_texts) = if self.done.is_zero() {
            let below = planned.iter().map(|_| "planned".to_owned()).collect();
            (planned, below)
        } else {
            let below = match planned.filter(|_| is_now) {
                Some(planned) => Some(format!("of {planned} planned")),
                None => (distance_m > 0.0).then(|| distance(distance_m)),
            };
            let time = Span::length(self.done).text;
            (Some(time), below.into_iter().collect())
        };
        WeekTotals {
            headline_text,
            detail_texts,
            done_time: Span::length(self.done),
            planned_time: Span::length(self.planned),
            done_load_text: whole(self.totals.done_load),
            done_distance_text: distance(self.totals.done_distance_m),
            planned_load_text: whole(self.totals.planned_load),
            to_come_load: self.load.to_come,
            load_text: self.load.words("Load"),
            ..self.totals
        }
    }
}

/// The order in which sessions are offered: by day, those still to ride first, and on one
/// day that of the plan with the nearest goal before the others.
pub(crate) fn order_sessions(sessions: &mut [Record<PlannedSession>], plans: &[Record<Plan>]) {
    let goal = |session: &PlannedSession| {
        let plan = plans.iter().find(|plan| Some(plan.id) == session.plan);
        let date = plan.and_then(|plan| plan.data.goal.as_ref()?.date);
        // A goal that has passed, or none, comes after all others.
        date.filter(|date| *date >= session.date)
            .unwrap_or(Date::MAX)
    };
    // Stable: otherwise in the order they were made.
    sessions.sort_by_cached_key(|record| {
        let session = &record.data;
        let is_over = session.status != SessionStatus::Planned;
        (session.date, is_over, goal(session))
    });
}

/// The weeks from one Monday on.
pub(crate) fn weeks(
    core: &Core,
    reader: &Reader<'_>,
    monday: Date,
    count: u8,
) -> Result<Vec<Week>> {
    weeks_of(core, reader, monday, count, None)
}

/// The same, of a month if one is given.
fn weeks_of(
    core: &Core,
    reader: &Reader<'_>,
    monday: Date,
    count: u8,
    month: Option<Date>,
) -> Result<Vec<Week>> {
    let rider = core.rider(reader)?;
    let is_in_month = |date: Date| month.is_none_or(|month| date.first_of_month() == month);
    let last = monday.saturating_add((i64::from(count) * 7 - 1).days());
    let sessions = reader.sessions_between(monday, last)?;
    let mut rides: BTreeMap<Id<Ride>, Record<Ride>> = reader
        .rides_between(monday, last)?
        .into_iter()
        .map(|ride| (ride.id, ride))
        .collect();
    let mut days: BTreeMap<Date, Day> = (0..i64::from(count) * 7)
        .map(|day| {
            let date = monday.saturating_add(day.days());
            let label = match date.day() {
                1 => date.strftime("%-d %b").to_string(),
                day => day.to_string(),
            };
            let day = Day {
                date,
                date_text: label.clone(),
                label,
                is_today: date == rider.today,
                is_past: date < rider.today,
                takes_drop: date >= rider.today,
                drop_text: (date >= rider.today).then(|| format!("To {}", short_day(date))),
                is_in_month: is_in_month(date),
                empty_text: None,
                cards: Vec::new(),
            };
            (date, day)
        })
        .collect();
    let mut totals: BTreeMap<Date, Sums> = BTreeMap::new();
    for ride in rides.values() {
        let facts = &ride.data.facts;
        let week = totals.entry(self::monday(facts.date)).or_default();
        week.done += seconds(facts.timer_s);
        week.load.done += facts.load.unwrap_or(0.0);
        let week = &mut week.totals;
        week.done_load += facts.load.unwrap_or(0.0);
        week.done_distance_m += facts.distance_m.unwrap_or(0.0);
    }
    for session in &sessions {
        // As a rule of the same day: see `fulfil`.
        let ride = match session.data.ride {
            Some(id) => rides
                .remove(&id)
                .map_or_else(|| reader.find(id), |ride| Ok(Some(ride)))?,
            None => None,
        };
        let card = session_card(core, session, ride.as_ref(), &rider);
        if card.status != CardStatus::Skipped {
            let planned = card.planned.as_ref().unwrap_or(&card.numbers);
            let week = totals.entry(self::monday(session.data.date)).or_default();
            week.planned += planned.duration.as_ref().map_or(Duration::ZERO, Span::time);
            week.totals.planned_load += planned.load.unwrap_or(0.0);
            if card.status == CardStatus::Planned {
                week.load.to_come += planned.load.unwrap_or(0.0);
            }
        }
        if let Some(day) = days.get_mut(&session.data.date) {
            day.cards.push(card);
        }
    }
    for ride in rides.values() {
        // Fulfils a session of a week that is not shown: shown there.
        if let Some(day) = days.get_mut(&ride.data.facts.date)
            && reader.session_of_ride(ride.id)?.is_none()
        {
            day.cards.push(ride_card(ride, &rider));
        }
    }
    offer_links(core, &mut days);
    let mut days = days.into_values().map(|day| Day {
        empty_text: day.cards.is_empty().then(|| "Rest".to_owned()),
        ..day
    });
    let mut weeks: Vec<Week> = (0..i64::from(count))
        .map(|week| {
            let monday = monday.saturating_add((week * 7).days());
            Week {
                monday,
                monday_date: monday,
                days: days.by_ref().take(7).collect(),
                totals: totals
                    .remove(&monday)
                    .unwrap_or_default()
                    .done(monday == self::monday(rider.today)),
            }
        })
        .collect();
    load_bars(&mut weeks);
    Ok(weeks)
}

/// Gives each week's load its bar, all to one scale.
fn load_bars(weeks: &mut [Week]) {
    let load = |totals: &WeekTotals| WeekLoad {
        done: totals.done_load,
        to_come: totals.to_come_load,
    };
    let highest = weeks
        .iter()
        .map(|week| load(&week.totals).total())
        .fold(0.0, f64::max);
    for week in weeks {
        let load = load(&week.totals);
        week.totals.load_bar = week.totals.load_text.is_some().then(|| LoadBar {
            done: load.done / highest,
            to_come: load.to_come / highest,
        });
    }
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<CalendarState> {
    let rider = core.rider(reader)?;
    let today = rider.today;
    let range = core.looks().calendar.unwrap_or_else(|| Range::usual(today));
    let mut to_come = reader.sessions_between(today, today.saturating_add(AHEAD_DAYS.days()))?;
    order_sessions(&mut to_come, &reader.all::<Plan>()?);
    let next = to_come
        .into_iter()
        .find(|session| session.data.status == SessionStatus::Planned)
        .map(|record| {
            let workout = core.workout_of(&record.data, &rider);
            let workout = workout.map(|workout| core.preview(&workout, &rider.judge()));
            let duration = record.data.planned_duration(rider.protocol);
            let duration = duration.map(Span::length);
            let description = describe(&record.data.notes, workout.as_deref());
            let about = description.lines().next().filter(|line| !line.is_empty());
            let load = workout.as_ref().and_then(|workout| workout.load);
            let facts = [
                duration.as_ref().map(|span| span.text.clone()),
                about.map(str::to_owned),
                load.map(estimated),
            ];
            let facts: Vec<String> = facts.into_iter().flatten().collect();
            NextSession {
                heading_text: if record.data.date == today {
                    "Today's session".to_owned()
                } else {
                    format!("Next session · {}", day(record.data.date))
                },
                facts_text: facts.join(" · "),
                id: record.id,
                date: record.data.date,
                day: day(record.data.date),
                date_text: day(record.data.date),
                duration,
                description,
                workout,
                title: record.data.title,
                notes: record.data.notes,
            }
        });
    let month = range.month.unwrap_or(today).first_of_month();
    let show = |action, label: &str, of| Offer::new(action, label, Command::ShowMonth { of });
    let (before, after) = (
        month.saturating_sub(1.month()),
        month.saturating_add(1.month()),
    );
    let weeks = weeks_of(core, reader, range.monday, range.weeks, range.month)?;
    let is_empty = next.is_none()
        && weeks
            .iter()
            .flat_map(|week| &week.days)
            .all(|day| day.cards.is_empty());
    // However far off it is, a session to come is something.
    let is_empty = is_empty
        && !reader
            .sessions_between(today, Date::MAX)?
            .iter()
            .any(|session| session.data.status == SessionStatus::Planned);
    Ok(CalendarState {
        empty_text: is_empty.then(|| "Nothing here yet. Follow a plan, or just ride.".to_owned()),
        today,
        month_text: month.strftime("%B %Y").to_string(),
        month_date: month,
        previous: Some(show(Action::ShowPrevious, "Previous month", before)),
        following: Some(show(Action::ShowFollowing, "Next month", after)),
        month: month.strftime("%B %Y").to_string(),
        month_before: before,
        month_after: after,
        weeks: weeks.into(),
        next,
    })
}

/// Marks a session done by a ride, which has to be there.
pub(crate) fn fulfil(
    writer: &mut Writer<'_>,
    session: Id<PlannedSession>,
    ride: Id<Ride>,
) -> std::result::Result<(), coach_store::Error> {
    writer.get(ride)?;
    writer.fulfil_session(session, ride)?;
    Ok(())
}

/// Makes a move and keeps how to take it back, in place of the one before it. None if it
/// changed nothing.
pub(crate) fn make_move(
    core: &Core,
    id: String,
    text: String,
    change: impl Fn(&mut Writer<'_>) -> std::result::Result<(), coach_store::Error>,
) -> Result<Option<Moved>> {
    let ((), reversal) = write_sparing(core, |writer| writer.reversibly(&change))?;
    if reversal.is_empty() {
        return Ok(None);
    }
    let mut moved = lock(&core.moved);
    let number = moved.as_ref().map_or(1, |last| last.0.wrapping_add(1));
    *moved = Some((number, reversal));
    let undo = Offer::new(Action::Undo, "Undo", Command::UndoMove { id: number });
    Ok(Some(Moved { id, text, undo }))
}

impl App {
    /// The calendar.
    #[must_use]
    pub fn calendar(&self) -> Watch<CalendarState> {
        self.core().states.calendar.watch()
    }

    /// Shows the weeks of the month that this day is in.
    pub fn show_month(&self, of: Date) -> Reply<()> {
        self.look(Some(Range::month(of)))
    }

    /// Shows the usual weeks again: the last one, this one and the next ones.
    pub fn show_this_week(&self) -> Reply<()> {
        self.look(None)
    }

    fn look(&self, range: Option<Range>) -> Reply<()> {
        self.submit(move |core| {
            core.looks().calendar = range;
            core.touch(&[Area::Calendar]);
            Ok(())
        })
    }

    /// The weeks that hold the days from one to another, without showing them.
    pub fn weeks_between(&self, first: Date, last: Date) -> Reply<Vec<Week>> {
        self.submit(move |core| {
            let monday = monday(first);
            let days = monday.until(last).map_or(0, |span| span.get_days());
            let count = (days.max(0) / 7 + 1).min(i32::from(MOST_WEEKS));
            core.store
                .read(|reader| Ok(weeks(core, reader, monday, count as u8)))?
        })
    }

    /// A planned session in full, with its workout.
    pub fn planned_session(&self, id: Id<PlannedSession>) -> Reply<Stored<PlannedSession>> {
        self.submit(move |core| Ok(core.store.read(|reader| reader.get(id))?.into()))
    }

    /// Puts a session on another day. Nothing comes of it if it is on that day.
    pub fn move_session(&self, id: Id<PlannedSession>, to: Date) -> Reply<Option<Moved>> {
        self.submit(move |core| {
            let text = format!("Moved to {}", day(to));
            make_move(core, id.to_string(), text, |writer| {
                writer.move_session(id, to)?;
                Ok(())
            })
        })
    }

    /// Takes back the last move, if `id` is that of its undo.
    pub fn undo_move(&self, id: u32) -> Reply<()> {
        self.submit(move |core| {
            let last = lock(&core.moved).clone().filter(|last| last.0 == id);
            let Some((_, reversal)) = last else {
                return Err(AppError::NotNow("That move can no longer be undone."));
            };
            let by_hand = crate::plan_grid::held(core);
            let told = write_sparing(core, |writer| {
                let mut by_hand = by_hand.clone();
                writer.take_back_change(Source::User, &reversal, &mut by_hand)?;
                Ok(by_hand)
            })?;
            crate::plan_grid::hold(core, told);
            *lock(&core.moved) = None;
            Ok(())
        })
    }

    /// Leaves a session out.
    pub fn skip_session(&self, id: Id<PlannedSession>) -> Reply<()> {
        self.set_status(id, SessionStatus::Skipped)
    }

    /// Has a session to do again that was skipped, or marked done. A ride that
    /// fulfilled it stands on its own then.
    pub fn restore_session(&self, id: Id<PlannedSession>) -> Reply<()> {
        self.set_status(id, SessionStatus::Planned)
    }

    fn set_status(&self, id: Id<PlannedSession>, status: SessionStatus) -> Reply<()> {
        self.submit(move |core| {
            core.store.write(|writer| {
                writer.edit(id, |session| {
                    session.release_ride();
                    session.status = status;
                })
            })?;
            Ok(())
        })
    }

    /// Takes a session out of the calendar.
    pub fn delete_session(&self, id: Id<PlannedSession>) -> Reply<()> {
        self.submit(move |core| write_sparing(core, |writer| writer.delete(id)))
    }

    /// Says that a ride fulfilled a session: for one that was ridden without it, or
    /// taken in from another recorder.
    pub fn fulfil_session(&self, id: Id<PlannedSession>, ride: Id<Ride>) -> Reply<()> {
        self.submit(move |core| write_sparing(core, |writer| fulfil(writer, id, ride)))
    }
}
