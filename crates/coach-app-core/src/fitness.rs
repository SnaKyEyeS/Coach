//! Load, fitness, fatigue and form over time: what the home page's card, the calendar's
//! line and the full chart show, and what the coach is told. All from the app's own rides;
//! ahead of today from the estimated load of the sessions on the calendar.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use coach_core::metrics::{
    CURVE_SECONDS, FATIGUE_DAYS, FITNESS_DAYS, FORM_ZONES, Fitness, form_band, form_runs,
};
use coach_core::model::{Id, Plan, Record, Ride, SessionStatus};
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, Rider};
use crate::calendar::session_numbers;
use crate::error::Result;
use crate::plan::{Stands, days_between};
use crate::reply::{Reply, Watch};
use crate::view::format::{count, day_of_year, power, whole};
use crate::wire::Span;

/// Days of the card's curve.
const CARD_DAYS: i64 = 42;
/// The periods of the full chart, and the one it opens with.
const PERIODS: [(&str, i64); 3] = [("6 weeks", CARD_DAYS), ("3 months", 91), ("1 year", 365)];
const USUAL_PERIOD: usize = 1;
/// Furthest ahead that is looked.
const AHEAD_DAYS: i64 = 365;
/// Days after the first ride within which the averages, which start at zero, read too low:
/// after twice the days of fitness it has come 86 % of the way.
const EARLY_DAYS: i64 = 2 * FITNESS_DAYS as i64;
/// The form chart shows at least this range, so that every zone has its band.
const FORM_RANGE: (f64, f64) = (-40.0, 30.0);

/// What the screens show of the rider's fitness.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FitnessState {
    /// The home page's card.
    pub card: FitnessCard,
    /// The calendar's line; none where there is nothing to tell.
    pub line: Option<FitnessLine>,
    /// The full chart; none where there is nothing to draw.
    pub chart: Option<Arc<FitnessChart>>,
}

/// The home page's card.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FitnessCard {
    /// "Fitness".
    pub title_text: String,
    /// The way to the full chart: "Full chart".
    pub open_label: String,
    /// In place of everything else, why there is nothing to show.
    pub empty_text: Option<String>,
    /// Fitness, fatigue and form, in this order; none with [`Self::empty_text`].
    pub figures: Vec<FitnessFigure>,
    /// The last six weeks; none with [`Self::empty_text`].
    pub curve: Option<FitnessCurve>,
}

/// One of today's figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitnessFigure {
    /// "Fitness", "Fatigue", "Form".
    pub label: String,
    /// The figure.
    pub value: f64,
    /// That as it is shown: "40".
    pub value_text: String,
    /// What stands under it: "6 weeks", "7 days", and under form its zone: "Grey zone".
    pub note_text: String,
    /// The colour token of the zone, of form.
    pub colour: Option<String>,
}

/// Fitness and fatigue over a few weeks, day by day, without axes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitnessCurve {
    /// Its days, oldest first.
    pub fitness: Vec<f64>,
    /// The same days.
    pub fatigue: Vec<f64>,
    /// What the bottom of the curve's room stands for.
    pub low: f64,
    /// What its top stands for.
    pub high: f64,
    /// "Fitness".
    pub fitness_label: String,
    /// "Fatigue".
    pub fatigue_label: String,
    /// "6 weeks".
    pub period_label: String,
}

/// The calendar's line: "Fitness 40 · Form 0," and the zone's name in its colour.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitnessLine {
    /// Before the zone's name.
    pub text: String,
    /// The zone's name.
    pub zone_name: String,
    /// The zone's colour token.
    pub colour: String,
    /// What a press does: "Open the fitness chart".
    pub hint: String,
}

/// The full chart. A day is told by its place in the chart, from 0; [`Self::slots`] is how
/// many places there are, the days to come among them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FitnessChart {
    /// "Fitness".
    pub title_text: String,
    /// "From the load of your rides · Thu 31 Dec 2026".
    pub heading_text: String,
    /// Today's figures.
    pub figures: Vec<FitnessFigure>,
    /// Places along the chart.
    pub slots: usize,
    /// The place of today.
    pub today: usize,
    /// "Today".
    pub today_text: String,
    /// Fitness, from place 0 to today.
    pub fitness: Vec<f64>,
    /// Fatigue, the same days.
    pub fatigue: Vec<f64>,
    /// Form, cut into stretches of one zone.
    pub form_runs: Vec<ZoneRun>,
    /// The zones of form, the highest first.
    pub zones: Vec<ZoneBand>,
    /// The limits of the zones, marked on the axis of form.
    pub form_marks: Vec<AxisMark>,
    /// The periods that can be chosen.
    pub periods: Vec<ChartPeriod>,
    /// The one the chart opens with.
    pub usual_period: usize,
    /// Where the followed plans lead; none with no plan followed.
    pub forecast: Option<ChartForecast>,
    /// "Fitness".
    pub fitness_label: String,
    /// "Fatigue".
    pub fatigue_label: String,
    /// "Form".
    pub form_label: String,
    /// What the three figures and the zones are.
    pub about_text: String,
}

/// A stretch of the line of form in one zone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneRun {
    /// The zone's colour token.
    pub colour: String,
    /// Its points: their places, which fall between days where a limit is crossed.
    pub at: Vec<f64>,
    /// The form at each.
    pub form: Vec<f64>,
}

/// A zone of form as a band behind the line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneBand {
    /// Its name.
    pub name: String,
    /// Its colour token.
    pub colour: String,
    /// Its lower limit; none for the lowest.
    pub from: Option<f64>,
    /// Its upper limit; none for the highest.
    pub to: Option<f64>,
}

/// A mark on an axis of figures.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct AxisMark {
    /// Where.
    pub value: f64,
    /// "20".
    pub label: String,
}

/// A mark along the days: a month, or a goal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DayMark {
    /// Its place.
    pub at: usize,
    /// "Nov", "Jan 2027", "Club hill climb · 3 Apr".
    pub text: String,
}

/// A period of the chart. It runs from [`Self::first`] to [`Self::last`], which lies no
/// further ahead of today than the period is long, whatever history there is behind.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartPeriod {
    /// "6 weeks".
    pub label: String,
    /// Its first place.
    pub first: usize,
    /// Its last: what is ahead of it is not shown.
    pub last: usize,
    /// The top of the axis of fitness and fatigue, whose bottom is 0.
    pub load_high: f64,
    /// The marks of that axis.
    pub load_marks: Vec<AxisMark>,
    /// The bottom of the axis of form.
    pub form_low: f64,
    /// Its top.
    pub form_high: f64,
    /// The months that begin in it.
    pub months: Vec<DayMark>,
    /// The goals of the forecast that lie in it.
    pub goals: Vec<DayMark>,
    /// Why the figures shown are lower than they would be; none if they are not.
    pub note_text: Option<String>,
}

/// Where fitness, fatigue and form go if the followed plans are ridden as written.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChartForecast {
    /// The place of its first point, which is where the past was last certain: today, or
    /// yesterday while a session of today is still to ride.
    pub start: usize,
    /// Fitness from there on.
    pub fitness: Vec<f64>,
    /// Fatigue, the same days.
    pub fatigue: Vec<f64>,
    /// Form, cut into stretches of one zone.
    pub form_runs: Vec<ZoneRun>,
    /// "If you ride the plan as written".
    pub ahead_legend_text: String,
    /// What it takes for granted, and what it leaves out.
    pub note_text: String,
}

/// The rider's days from one to another, as the coach is told them.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FitnessPeriod {
    /// Every day of the period up to today, oldest first. Fitness and fatigue start from
    /// zero at the first ride there is: with few weeks of rides they are too low.
    pub days: Arc<[FitnessDay]>,
    /// The best power over each time, shortest first, of the rides of the period.
    pub power_curve: Arc<[CurvePoint]>,
    /// Rides of the period without a load, because nothing measured their power:
    /// they are missing in all of this.
    pub rides_without_load: usize,
    /// That in words; none if there are none.
    pub rides_without_load_text: Option<String>,
    /// The days to come if the followed plans are ridden as written; none with no plan
    /// followed.
    pub forecast: Option<Forecast>,
}

/// The days to come.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Forecast {
    /// From the day after the last certain one.
    pub days: Arc<[FitnessDay]>,
    /// Sessions on the way whose load is unknown: they count as nothing.
    pub sessions_without_load: usize,
}

/// A day.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct FitnessDay {
    /// Which.
    pub date: Date,
    /// Load of its rides; to come, of its sessions.
    pub load: f64,
    /// Long-term average of the load at its end.
    pub fitness: f64,
    /// Short-term average of the load at its end.
    pub fatigue: f64,
    /// Fitness less fatigue.
    pub form: f64,
}

impl FitnessDay {
    fn new(date: Date, load: f64, fitness: Fitness) -> Self {
        Self {
            date,
            load,
            fitness: fitness.fitness,
            fatigue: fitness.fatigue,
            form: fitness.form(),
        }
    }
}

/// A best power.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CurvePoint {
    /// Over how long.
    pub time: Span,
    /// In watts.
    pub power_w: f64,
    /// That in words: "312 W".
    pub power_text: String,
    /// The ride it is from.
    pub ride: Id<Ride>,
    /// Its day.
    pub date: Date,
    /// That in words: "Sun 13 Dec 2026".
    pub date_text: String,
}

/// A ride as the averages count it: its day and its load, if it has one.
#[derive(Debug, Clone, Copy)]
struct Ridden {
    date: Date,
    load: Option<f64>,
}

fn ridden(rides: &[Record<Ride>]) -> Vec<Ridden> {
    rides
        .iter()
        .map(|ride| Ridden {
            date: ride.data.facts.date,
            load: ride.data.facts.load,
        })
        .collect()
}

fn loads(rides: &[Ridden]) -> BTreeMap<Date, f64> {
    let mut loads: BTreeMap<Date, f64> = BTreeMap::new();
    for ride in rides {
        *loads.entry(ride.date).or_default() += ride.load.unwrap_or(0.0);
    }
    loads
}

/// The day after, or the same at the end of time.
fn next(date: Date) -> Date {
    date.tomorrow().unwrap_or(date)
}

/// The averages run forward from `fitness` over every day from `first` to `last`.
fn run(
    mut fitness: Fitness,
    first: Date,
    last: Date,
    load: impl Fn(Date) -> f64,
) -> Vec<FitnessDay> {
    let mut days = Vec::new();
    let mut date = first;
    while date <= last {
        let load = load(date);
        fitness = fitness.after(load);
        days.push(FitnessDay::new(date, load, fitness));
        if date == Date::MAX {
            break;
        }
        date = next(date);
    }
    days
}

/// The fitness from one day to another, built up from the first ride there is.
fn days(rides: &[Ridden], first: Date, last: Date) -> Vec<FitnessDay> {
    let loads = loads(rides);
    let start = loads.keys().next().copied().unwrap_or(first).min(first);
    let mut days = run(Fitness::default(), start, last, |date| {
        loads.get(&date).copied().unwrap_or(0.0)
    });
    days.retain(|day| day.date >= first);
    days
}

/// The highest of the rides' best powers, over each time.
fn curve<'a>(rides: impl Iterator<Item = &'a Record<Ride>> + Clone) -> Vec<CurvePoint> {
    CURVE_SECONDS
        .iter()
        .filter_map(|&seconds| {
            rides
                .clone()
                .filter_map(|ride| {
                    let facts = &ride.data.facts;
                    let best = facts.best_powers.iter().find(|b| b.seconds == seconds)?;
                    Some(CurvePoint {
                        time: Span::length(Duration::from_secs(seconds.into())),
                        power_w: best.watts,
                        power_text: power(best.watts),
                        date_text: day_of_year(facts.date),
                        ride: ride.id,
                        date: facts.date,
                    })
                })
                .reduce(|best, next| {
                    if next.power_w > best.power_w {
                        next
                    } else {
                        best
                    }
                })
        })
        .collect()
}

/// What the followed plans have still to come.
struct Coming {
    /// Every session still to ride, of today and later: its day and the load its card
    /// estimates, if it has one.
    sessions: Vec<(Date, Option<f64>)>,
    /// The goals on the way: their days and names.
    goals: Vec<(Date, String)>,
    /// Followed plans.
    plans: usize,
}

/// The days to come, and what the chart says of them.
struct Ahead {
    /// The last certain day: today, or yesterday while a session of today is to ride.
    anchor: FitnessDay,
    forecast: Forecast,
    /// Followed plans.
    plans: usize,
    /// The goals on the way: their days and names.
    goals: Vec<(Date, String)>,
}

/// None unless a plan is followed and a session is to come.
fn coming(core: &Core, reader: &Reader<'_>, rider: &Rider) -> Result<Option<Coming>> {
    let today = rider.today;
    let plans = reader.all::<Plan>()?;
    let followed: Vec<&Record<Plan>> = plans
        .iter()
        .filter(|plan| Stands::of(&plan.data, today).is_followed())
        .collect();
    if followed.is_empty() {
        return Ok(None);
    }
    let furthest = today.saturating_add(AHEAD_DAYS.days());
    let sessions: Vec<(Date, Option<f64>)> = reader
        .sessions_between(today, furthest)?
        .into_iter()
        .filter(|session| session.data.status == SessionStatus::Planned)
        // The estimate that the session's card shows.
        .map(|session| {
            let load = session_numbers(core, &session.data, rider).load;
            (session.data.date, load)
        })
        .collect();
    let goals = followed
        .iter()
        .filter_map(|plan| plan.data.goal.as_ref())
        .filter_map(|goal| Some((goal.date?, goal.name.clone())))
        .filter(|(date, _)| (today..=furthest).contains(date))
        .collect();
    Ok((!sessions.is_empty()).then_some(Coming {
        sessions,
        goals,
        plans: followed.len(),
    }))
}

/// The averages run on from `past`, which ends today, over what is to come.
fn ahead(past: &[FitnessDay], coming: Coming) -> Option<Ahead> {
    let today = past.last()?.date;
    let done_today = past.last()?.load;
    let mut planned: BTreeMap<Date, f64> = BTreeMap::new();
    let mut without_load = 0;
    for &(date, load) in &coming.sessions {
        match load {
            Some(load) => *planned.entry(date).or_default() += load,
            None => without_load += 1,
        }
    }
    let last_session = coming.sessions.iter().map(|session| session.0).max()?;
    // Up to the evening before the furthest goal, whose own load is not known.
    let before_goal = coming
        .goals
        .iter()
        .filter_map(|(date, _)| date.yesterday().ok())
        .max();
    let last = before_goal.map_or(last_session, |date| date.max(last_session));

    // With a session of today still to ride, today is not certain yet.
    let is_left_today = coming.sessions.iter().any(|session| session.0 == today);
    let certain = past.len().checked_sub(if is_left_today { 2 } else { 1 })?;
    let anchor = *past.get(certain)?;
    let fitness = Fitness {
        fitness: anchor.fitness,
        fatigue: anchor.fatigue,
    };
    let days = run(fitness, next(anchor.date), last, |date| {
        let ridden = if date == today { done_today } else { 0.0 };
        ridden + planned.get(&date).copied().unwrap_or(0.0)
    });
    Some(Ahead {
        anchor,
        forecast: Forecast {
            days: days.into(),
            sessions_without_load: without_load,
        },
        plans: coming.plans,
        goals: coming.goals,
    })
}

/// A figure as it is sent, to a hundredth.
fn hundredth(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// The figures of one kind over some days, as they are sent.
fn series(days: &[FitnessDay], of: fn(&FitnessDay) -> f64) -> Vec<f64> {
    days.iter().map(|day| hundredth(of(day))).collect()
}

/// Today's figures, with what is said under each.
fn figures(today: &FitnessDay, fitness_caption: &str, fatigue_caption: &str) -> Vec<FitnessFigure> {
    let figure = |label: &str, value: f64, caption: &str, colour: Option<&str>| FitnessFigure {
        label: label.to_owned(),
        value: hundredth(value),
        value_text: whole(value),
        note_text: caption.to_owned(),
        colour: colour.map(str::to_owned),
    };
    // The zone of the figure as it is shown, so that the two never disagree.
    let zone = form_band(today.form.round());
    vec![
        figure("Fitness", today.fitness, fitness_caption, None),
        figure("Fatigue", today.fatigue, fatigue_caption, None),
        figure("Form", today.form, zone.name, Some(zone.colour)),
    ]
}

/// Form over the days, at these places, cut into its zones.
fn zone_runs(places: impl Iterator<Item = usize>, days: &[FitnessDay]) -> Vec<ZoneRun> {
    let line: Vec<(f64, f64)> = places
        .zip(days)
        .map(|(at, day)| (at as f64, day.form))
        .collect();
    form_runs(&line)
        .into_iter()
        .map(|run| {
            let (at, form) = run
                .points
                .into_iter()
                .map(|(at, form)| (hundredth(at), hundredth(form)))
                .unzip();
            ZoneRun {
                colour: run.band.colour.to_owned(),
                at,
                form,
            }
        })
        .collect()
}

/// Marks from 0 up to the first that is at least `highest`, at most six of them.
fn load_axis(highest: f64) -> (f64, Vec<AxisMark>) {
    let step = [10.0, 20.0, 25.0, 50.0, 100.0, 200.0]
        .into_iter()
        .find(|step| highest <= step * 5.0)
        .unwrap_or(500.0);
    let steps = (highest / step).ceil().max(1.0);
    let marks = (0..=steps as u32)
        .map(|mark| {
            let value = f64::from(mark) * step;
            AxisMark {
                value,
                label: whole(value),
            }
        })
        .collect();
    (steps * step, marks)
}

/// The months that begin in `first..slots`, thinned so that their names stay apart. `start`
/// is the day of place 0.
fn months(start: Date, first: usize, slots: usize) -> Vec<DayMark> {
    let mut marks = Vec::new();
    for at in first..slots {
        let date = start.saturating_add((at as i64).days());
        if date.day() == 1 {
            let format = if date.month() == 1 { "%b %Y" } else { "%b" };
            marks.push(DayMark {
                at,
                text: date.strftime(format).to_string(),
            });
        }
    }
    let every = marks.len().div_ceil(14).max(1);
    marks.into_iter().step_by(every).collect()
}

/// A period of the chart, over the past from `past_days` before today and what is ahead.
fn period(
    (label, past_days): (&str, i64),
    start: Date,
    slots: usize,
    past: &[FitnessDay],
    ahead: Option<&Ahead>,
    rides: &[Ridden],
) -> ChartPeriod {
    let today = past.len() - 1;
    let first = today.saturating_sub((past_days - 1) as usize);
    let first_date = past[first].date;
    // As far ahead as the period is long, by its name and not by the history there is,
    // and no further than the forecast goes.
    let last = (slots - 1).min(today + (past_days - 1) as usize);
    let coming = ahead.map_or(&[][..], |ahead| {
        let days = &ahead.forecast.days;
        let is_shown = |day: &&FitnessDay| days_between(start, day.date).max(0) as usize <= last;
        &days[..days.iter().take_while(is_shown).count()]
    });
    let goals = ahead.map_or(&[][..], |ahead| &ahead.goals);
    let goals = goals
        .iter()
        .map(|(date, name)| (days_between(start, *date).max(0) as usize, date, name))
        .filter(|(at, ..)| *at <= last)
        .map(|(at, date, name)| DayMark {
            at,
            text: format!("{name} · {}", date.strftime("%-d %b")),
        })
        .collect();
    let shown = || past[first..].iter().chain(coming);
    let highest = shown()
        .flat_map(|day| [day.fitness, day.fatigue])
        .fold(0.0, f64::max);
    let (load_high, load_marks) = load_axis(highest);
    let tens = |value: f64| (value / 10.0).abs().ceil() * 10.0;
    let lowest = shown().map(|day| day.form).fold(FORM_RANGE.0, f64::min);
    let high = shown().map(|day| day.form).fold(FORM_RANGE.1, f64::max);

    let mut notes = Vec::new();
    // The day before the first ride is place 0.
    let first_ride = next(start);
    let is_beginning = rides.iter().map(|ride| ride.date).min() == Some(first_ride);
    if is_beginning && i64::from(days_between(first_ride, first_date)) < EARLY_DAYS {
        notes.push(format!(
            "Your rides start on {} here: early figures are low.",
            first_ride.strftime("%-d %b %Y")
        ));
    }
    let without_load = rides
        .iter()
        .filter(|ride| ride.date >= first_date && ride.load.is_none())
        .count();
    if without_load > 0 {
        notes.push(missing_text(without_load));
    }
    ChartPeriod {
        label: label.to_owned(),
        first,
        last,
        load_high,
        load_marks,
        form_low: -tens(lowest),
        form_high: tens(high),
        months: months(start, first, last + 1),
        goals,
        note_text: (!notes.is_empty()).then(|| notes.join(" ")),
    }
}

fn missing_text(rides: usize) -> String {
    match rides {
        1 => "1 ride without power is missing here.".to_owned(),
        rides => format!("{rides} rides without power are missing here."),
    }
}

fn chart_forecast(ahead: &Ahead, start: Date) -> ChartForecast {
    let from = days_between(start, ahead.anchor.date).max(0) as usize;
    // The anchor is its first point, so that the lines meet.
    let days: Vec<FitnessDay> = std::iter::once(ahead.anchor)
        .chain(ahead.forecast.days.iter().copied())
        .collect();
    let plans = if ahead.plans > 1 { "plans" } else { "plan" };
    let mut notes = vec!["At today's FTP; rides outside the plan are not guessed.".to_owned()];
    if ahead.plans > 1 {
        notes.push("All followed plans add up.".to_owned());
    }
    let missing = ahead.forecast.sessions_without_load;
    if missing > 0 {
        let sessions = count(missing, "session", "sessions");
        let has = if missing == 1 { "has" } else { "have" };
        notes.push(format!("{sessions} {has} no estimated load: not counted."));
    }
    ChartForecast {
        start: from,
        fitness: series(&days, |day| day.fitness),
        fatigue: series(&days, |day| day.fatigue),
        form_runs: zone_runs(from.., &days),
        ahead_legend_text: format!("If you ride the {plans} as written"),
        note_text: notes.join(" "),
    }
}

/// Why there is nothing to show, if there is nothing.
fn empty_text(has_ftp: bool, rides: &[Ridden]) -> Option<&'static str> {
    if !has_ftp {
        Some("Set your FTP to see your fitness.")
    } else if rides.is_empty() {
        Some("Your fitness shows here after your first ride.")
    } else if rides.iter().all(|ride| ride.load.is_none()) {
        Some("Fitness needs a ride with power: there is none yet.")
    } else {
        None
    }
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<FitnessState> {
    let rider = core.rider(reader)?;
    let rides = ridden(&reader.rides_between(Date::MIN, rider.today)?);
    let coming = coming(core, reader, &rider)?;
    let has_ftp = rider.judge().ftp.is_some();
    Ok(screen(rider.today, has_ftp, &rides, coming))
}

/// What the screens show on a day, of the rides up to it and what is still planned.
fn screen(today: Date, has_ftp: bool, rides: &[Ridden], coming: Option<Coming>) -> FitnessState {
    let mut card = FitnessCard {
        title_text: "Fitness".to_owned(),
        open_label: "Full chart".to_owned(),
        ..FitnessCard::default()
    };
    let empty = empty_text(has_ftp, rides);
    let first_ride = rides.iter().map(|ride| ride.date).min();
    let Some(first_ride) = first_ride.filter(|_| empty.is_none()) else {
        card.empty_text = empty.map(str::to_owned);
        return FitnessState {
            card,
            ..FitnessState::default()
        };
    };
    // The day before the first ride, where both averages are zero, or a year back.
    let longest = PERIODS
        .iter()
        .map(|period| period.1)
        .max()
        .unwrap_or(CARD_DAYS);
    let year_back = today.saturating_sub((longest - 1).days());
    let start = first_ride.saturating_sub(1.day()).max(year_back);
    let past = days(rides, start, today);
    let Some(now) = past.last().copied() else {
        return FitnessState::default();
    };
    let ahead = coming.and_then(|coming| ahead(&past, coming));

    card.figures = figures(&now, "6 weeks", "7 days");
    let recent = &past[past.len().saturating_sub(CARD_DAYS as usize)..];
    let values = || recent.iter().flat_map(|day| [day.fitness, day.fatigue]);
    let low = values().fold(f64::MAX, f64::min);
    let high = values().fold(f64::MIN, f64::max);
    card.curve = Some(FitnessCurve {
        fitness: series(recent, |day| day.fitness),
        fatigue: series(recent, |day| day.fatigue),
        low: hundredth(low),
        high: hundredth(high),
        fitness_label: "Fitness".to_owned(),
        fatigue_label: "Fatigue".to_owned(),
        period_label: "6 weeks".to_owned(),
    });

    let zone = form_band(now.form.round());
    let line = FitnessLine {
        text: format!("Fitness {} · Form {},", whole(now.fitness), whole(now.form)),
        zone_name: zone.name.to_owned(),
        colour: zone.colour.to_owned(),
        hint: "Open the fitness chart".to_owned(),
    };

    // The last place with something to show: the end of the forecast, or a goal.
    let last = ahead.as_ref().map_or(today, |ahead| {
        let goal = ahead.goals.iter().map(|goal| goal.0).max();
        let day = ahead.forecast.days.last().map(|day| day.date);
        today.max(day.unwrap_or(today)).max(goal.unwrap_or(today))
    });
    let slots = days_between(start, last).max(0) as usize + 1;
    let chart = FitnessChart {
        title_text: "Fitness".to_owned(),
        heading_text: format!("From the load of your rides · {}", day_of_year(today)),
        figures: figures(&now, "average over 6 weeks", "average over 7 days"),
        slots,
        today: past.len() - 1,
        today_text: "Today".to_owned(),
        fitness: series(&past, |day| day.fitness),
        fatigue: series(&past, |day| day.fatigue),
        form_runs: zone_runs(0.., &past),
        zones: FORM_ZONES
            .iter()
            .map(|band| ZoneBand {
                name: band.name.to_owned(),
                colour: band.colour.to_owned(),
                from: band.from,
                to: band.to,
            })
            .collect(),
        form_marks: FORM_ZONES
            .iter()
            .filter_map(|band| band.from)
            .map(|value| AxisMark {
                value,
                label: whole(value),
            })
            .collect(),
        periods: PERIODS
            .iter()
            .map(|&length| period(length, start, slots, &past, ahead.as_ref(), rides))
            .collect(),
        usual_period: USUAL_PERIOD,
        forecast: ahead.as_ref().map(|ahead| chart_forecast(ahead, start)),
        fitness_label: "Fitness".to_owned(),
        fatigue_label: "Fatigue".to_owned(),
        form_label: "Form".to_owned(),
        about_text: format!(
            "Fitness is your daily load averaged over about {} weeks, fatigue over about one \
             week, and form is fitness less fatigue. Optimal is the usual range for training, \
             Fresh is rested, and the Grey zone lies between. High risk is far more fatigue \
             than you are used to; in Transition you rest long enough to lose fitness.",
            FITNESS_DAYS as u32 / FATIGUE_DAYS as u32
        ),
    };
    FitnessState {
        card,
        line: Some(line),
        chart: Some(Arc::new(chart)),
    }
}

fn over(core: &Core, reader: &Reader<'_>, first: Date, last: Date) -> Result<FitnessPeriod> {
    let rider = core.rider(reader)?;
    let today = rider.today;
    let rides = reader.rides_between(Date::MIN, today.max(last))?;
    let within = rides
        .iter()
        .filter(|ride| (first..=last).contains(&ride.data.facts.date));
    let without_load = within.clone();
    let without_load = without_load.filter(|ride| ride.data.facts.load.is_none());
    let rides_without_load = without_load.count();
    // From yesterday at least, where the days to come begin while today's session is left.
    let before = today.saturating_sub(1.day()).min(first);
    let counted = ridden(&rides);
    let past = days(&counted, before, today);
    let forecast = coming(core, reader, &rider)?
        .and_then(|coming| ahead(&past, coming))
        .map(|ahead| ahead.forecast);
    Ok(FitnessPeriod {
        days: days(&counted, first, last.min(today)).into(),
        rides_without_load,
        rides_without_load_text: (rides_without_load > 0).then(|| missing_text(rides_without_load)),
        forecast,
        power_curve: curve(within).into(),
    })
}

impl App {
    /// The rider's fitness, as the screens show it.
    #[must_use]
    pub fn fitness(&self) -> Watch<FitnessState> {
        self.core().states.fitness.watch()
    }

    /// The fitness from one day to another, without showing it.
    pub fn fitness_between(&self, first: Date, last: Date) -> Reply<FitnessPeriod> {
        self.submit(move |core| {
            core.store
                .read(|reader| Ok(over(core, reader, first, last)))?
        })
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::collections::BTreeMap;

    use jiff::civil::date;

    use super::*;

    /// A day of the invented history, or none without a ride: three or four rides a week,
    /// a fourth week easy, a hard camp in May, two weeks off after it, and in October
    /// three rides without power.
    fn invented(day: Date) -> Option<Option<f64>> {
        let week = days_between(date(2026, 3, 2), day) / 7;
        let usual = match day.weekday().to_monday_one_offset() {
            2 => 62.0,
            4 => 71.0,
            6 => 128.0,
            7 => 66.0,
            _ => 0.0,
        };
        let easy = if week % 4 == 3 { 0.4 } else { 1.0 };
        if (date(2026, 5, 4)..=date(2026, 5, 15)).contains(&day) {
            return Some(Some(175.0));
        }
        if (date(2026, 5, 16)..=date(2026, 6, 6)).contains(&day) {
            return None;
        }
        if [date(2026, 10, 6), date(2026, 10, 13), date(2026, 10, 20)].contains(&day) {
            return Some(None);
        }
        (usual > 0.0).then_some(Some(usual * easy))
    }

    fn history(from: Date, to: Date) -> Vec<Ridden> {
        std::iter::successors(Some(from), |day| day.tomorrow().ok())
            .take_while(|day| *day <= to)
            .filter_map(|date| invented(date).map(|load| Ridden { date, load }))
            .collect()
    }

    /// A plan up to a goal on 3 April: it grows, rests every fourth week and tapers, and
    /// one of its sessions says only how long it is.
    fn planned(today: Date) -> Coming {
        let goal = date(2027, 4, 3);
        let sessions = std::iter::successors(Some(today), |day| day.tomorrow().ok())
            .take_while(|day| *day < goal)
            .filter_map(|day| {
                let week = days_between(today, day) / 7;
                let grown = 1.0 + f64::from(week) * 0.035;
                let part = if days_between(day, goal) <= 12 {
                    0.45
                } else if week % 4 == 3 {
                    0.55
                } else {
                    grown
                };
                let load = match day.weekday().to_monday_one_offset() {
                    2 => 70.0,
                    4 => 66.0,
                    6 => 135.0,
                    7 => 74.0,
                    _ => return None,
                };
                let known = day != date(2027, 1, 9);
                Some((day, known.then_some(load * part)))
            })
            .collect();
        Coming {
            sessions,
            goals: vec![(goal, "Spring hill ride".to_owned())],
            plans: 1,
        }
    }

    /// What the interface is drawn from in its fixtures, made by the core itself:
    /// `COACH_WRITE_GOLDEN=1` writes it.
    #[test]
    fn the_example_of_the_screens_is_as_it_is_made() {
        let today = date(2026, 12, 25);
        let rides = history(date(2026, 3, 3), today);
        let recent = history(date(2026, 11, 24), today);
        let made: BTreeMap<&str, FitnessState> = [
            ("plan", screen(today, true, &rides, Some(planned(today)))),
            ("no_plan", screen(today, true, &rides, None)),
            ("recent", screen(today, true, &recent, None)),
            ("no_rides", screen(today, true, &[], None)),
            ("no_ftp", screen(today, false, &rides, None)),
        ]
        .into();
        let written = serde_json::to_string_pretty(&made).unwrap() + "\n";
        let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden/fitness.json");
        if std::env::var_os("COACH_WRITE_GOLDEN").is_some() {
            std::fs::write(path, written).unwrap();
        } else {
            let kept = std::fs::read_to_string(path).unwrap();
            assert_eq!(
                kept, written,
                "make it again with `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --lib`"
            );
        }
    }

    /// Each period shows at most its own length ahead, and a goal only if it lies in
    /// what is shown.
    #[test]
    fn a_period_shows_no_more_ahead_than_its_length() {
        let today = date(2026, 12, 25);
        let rides = history(date(2025, 6, 1), today);
        let shown = |goal: Date| {
            let mut coming = planned(today);
            coming.goals = vec![(goal, "Spring hill ride".to_owned())];
            let chart = screen(today, true, &rides, Some(coming)).chart.unwrap();
            let periods: Vec<(usize, usize, usize)> = chart
                .periods
                .iter()
                .map(|period| {
                    let back = chart.today - period.first;
                    (back, period.last - chart.today, period.goals.len())
                })
                .collect();
            (periods, chart.slots - 1 - chart.today)
        };
        // A goal 20 days ahead lies in every period. The plan goes on to April.
        let (periods, end) = shown(date(2027, 1, 14));
        assert_eq!(end, 97);
        assert_eq!(periods, [(41, 41, 1), (90, 90, 1), (364, 97, 1)]);
        // One 120 days ahead lies only in the year, which shows the forecast to its end.
        let (periods, end) = shown(date(2027, 4, 24));
        assert_eq!(end, 120);
        assert_eq!(periods, [(41, 41, 0), (90, 90, 0), (364, 120, 1)]);
    }

    /// A rider who began a few days ago sees where a long plan takes him, as far as
    /// the period is long; without a session to come there is nothing ahead.
    #[test]
    fn a_short_history_shortens_nothing_ahead() {
        let today = date(2026, 12, 25);
        let rides = history(date(2026, 12, 22), today);
        let chart = screen(today, true, &rides, Some(planned(today)))
            .chart
            .unwrap();
        let periods: Vec<(usize, usize, usize)> = chart
            .periods
            .iter()
            .map(|period| {
                let back = chart.today - period.first;
                (back, period.last - chart.today, period.goals.len())
            })
            .collect();
        // The goal is 99 days ahead: only the year holds it.
        assert_eq!(chart.slots - 1 - chart.today, 99);
        assert_eq!(periods, [(4, 41, 0), (4, 90, 0), (4, 99, 1)]);

        let without = screen(today, true, &rides, None).chart.unwrap();
        for period in &without.periods {
            assert_eq!(period.last, without.today);
            assert!(period.goals.is_empty());
        }
    }
}
