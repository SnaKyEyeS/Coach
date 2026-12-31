//! The home page: what today holds, the three ways into a ride, the week, the goals, the
//! last ride and the coach's word. Which of it leads is decided here, in [`HomeLayout`].
//!
//! The page is made again when the data it shows has changed, when the launch is over, when
//! the worlds were read again and when the trainer it speaks of comes or goes.

mod last;
mod quick;
mod week;

use std::sync::Arc;
use std::time::Duration;

use coach_core::model::settings::FTP_TEST;
use coach_core::model::{
    DeviceRole, Id, Plan, PlannedSession, ProfileField, ProfileValue, Record, Ride, SessionStatus,
};
use coach_devices::hub::DeviceState;
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

pub(crate) use last::Traces;
pub use last::{LastRide, RideTrace, TracePoint};
pub use quick::{QuickKind, QuickStart};
pub use week::{StripDay, WeekStrip};

use crate::app::{App, Core, Rider, lock};
use crate::calendar::{CalendarCard, CardStatus, describe, monday, session_card};
use crate::coach::{self, CoachLine};
use crate::command::Command;
use crate::devices::SearchState;
use crate::error::Result;
use crate::ftp_test::FtpProtocol;
use crate::offer::{Action, Offer};
use crate::plan::{self, GoalLine, Stands};
use crate::prepare::{RideChoice, ftp};
use crate::reply::Watch;
use crate::system::CoachConnection;
use crate::view::format::{count, day, day_of_year, length, power};
use crate::view::strip::Block;
use crate::wire::Span;

/// Which of its parts leads the home page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HomeLayout {
    /// Nothing ridden and nothing planned, and there are steps to get going.
    FirstStart,
    /// A plan or a session says what today holds, and it holds something.
    Today,
    /// The same with nothing on today: today is a line, and the ways into a ride lead.
    Rest,
    /// The ways into a ride.
    Ride,
}

impl HomeLayout {
    /// Whether a plan or a session leads the page, whatever today holds.
    fn has_plan(self) -> bool {
        matches!(self, Self::Today | Self::Rest)
    }
}

/// The home page. It is empty, with no layout, until the launch is over.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct HomeState {
    /// Which of its parts leads; none while it is not known.
    pub layout: Option<HomeLayout>,
    /// Its heading: "Friday 25 December", "Ride" or "Welcome to Coach".
    pub heading_text: String,
    /// The line beside or under it.
    pub line_text: Option<String>,
    /// What today holds, in the layouts `today` and `rest`.
    pub today: Option<HomeToday>,
    /// What is planned for tomorrow, in the layout `rest`.
    pub tomorrow: Option<HomeTomorrow>,
    /// The heading line with every goal in it, where a plan leads and there are more goals
    /// than one: "Week 3 of 17 · Club hill climb in 39 days · Ronde in 101 days". For a window
    /// with no room for the goals themselves.
    pub goals_line_text: Option<String>,
    /// That no plan is followed, or that the followed one is finished, in the layout `ride`.
    pub no_plan_text: Option<String>,
    /// A free ride, a race and a workout, always in this order.
    pub quick_starts: Vec<QuickStart>,
    /// The FTP with the way to a test, in the layout `ride`.
    pub ftp: Option<FtpLine>,
    /// The goals of the followed plans, the nearest first.
    pub goals: Vec<GoalLine>,
    /// What stands over them: "Goal", or "Goals".
    pub goals_title_text: String,
    /// The latest ride there is.
    pub last_ride: Option<LastRide>,
    /// The week of today.
    pub week: Option<WeekStrip>,
    /// What the coach says.
    pub coach: CoachSlot,
    /// The steps to get going, at a first start only.
    pub steps: Vec<FirstStep>,
}

/// What today holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeToday {
    /// The sessions of today, those still to ride first. Skipped ones are not among them.
    pub sessions: Vec<HomeSession>,
    /// How much that is, with more than one: "2 sessions · 2 h 10".
    pub sessions_text: Option<String>,
    /// What stands in place of a session when there is none: "Nothing planned today".
    pub head_text: Option<String>,
    /// More of it: "Rest day", "Session skipped", "Your plan begins Mon 4 Jan."
    pub empty_text: Option<String>,
    /// What is missing to ride what is still to ride: an FTP, a trainer.
    pub missing_text: Option<String>,
}

/// A session of today.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeSession {
    /// Which.
    pub id: Id<PlannedSession>,
    /// Its name.
    pub title: String,
    /// Its length and load: "1 h 10 · estimated load 72".
    pub facts_text: String,
    /// What to say about it, in a line; none if there is nothing, or it was ridden.
    pub about_text: Option<String>,
    /// The name of its plan, if it has one.
    pub plan_name: Option<String>,
    /// The small picture of it.
    pub blocks: Arc<[Block]>,
    /// Whether it is still to ride, or was.
    pub status: CardStatus,
    /// That in words: "Planned", "Done".
    pub status_text: String,
    /// Rides it, or opens its ride; none for one marked done without a ride.
    pub offer: Option<Offer>,
}

/// What tomorrow holds, in a line.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HomeTomorrow {
    /// "Tomorrow: Sweet spot 3 × 12 · 1 h 10", "Tomorrow: 2 sessions · 2 h 10".
    pub line_text: String,
    /// The small picture of it; empty with more sessions than one.
    pub blocks: Arc<[Block]>,
}

/// The FTP, with the way to a test.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FtpLine {
    /// "FTP 190 W, set 7 Dec", or that it is not set.
    pub text: String,
    /// Chooses a test.
    pub offer: Offer,
}

/// What the coach says on the home page.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct CoachSlot {
    /// His latest word; none if he has written nothing lately.
    pub line: Option<CoachLine>,
    /// What stands in its place at a first start.
    pub about_text: Option<String>,
    /// What is said when there is neither a word of the coach's, on the page or said last
    /// in a conversation, nor `about_text`: the row is never empty.
    pub fallback_text: Option<String>,
    /// How many changes of his wait for an answer.
    pub proposals: usize,
    /// That in words: "1 proposed change".
    pub proposals_text: Option<String>,
}

/// What a [`FirstStep`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepKind {
    /// Connecting a trainer: the Devices page.
    Trainer,
    /// Weight and FTP: the Rider page.
    Rider,
    /// Finding the FTP with a test.
    FtpTest,
}

/// One thing to do to get going.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FirstStep {
    /// What it is about.
    pub kind: StepKind,
    /// Its name: "Connect a trainer".
    pub title: String,
    /// Where it stands: "None connected yet".
    pub state_text: String,
    /// What it is for, in a sentence.
    pub about_text: String,
    /// Whether it is done.
    pub is_done: bool,
    /// It on its button: "Devices".
    pub label: String,
    /// The command of its button; none if the button leads to a page.
    pub offer: Option<Offer>,
    /// Whether it is the one to do next.
    pub is_advised: bool,
}

/// The trainer the page speaks of and whether one is being looked for: what of the devices the
/// page shows.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct TrainerSeen {
    name: Option<String>,
    is_searching: bool,
}

fn trainer_seen(core: &Core, states: &[DeviceState]) -> TrainerSeen {
    let trainer = states
        .iter()
        .find(|state| state.known.roles.contains(&DeviceRole::Trainer));
    TrainerSeen {
        name: trainer.map(crate::devices::display_name),
        is_searching: core.states.devices.watch().latest().search_state == SearchState::Searching,
    }
}

/// Makes the page again if what it says of the trainer has changed.
pub(crate) fn devices_changed(core: &Core) {
    let seen = trainer_seen(core, &crate::devices::as_they_are(core));
    let changed = *lock(&core.home_seen) != Some(seen);
    if changed {
        refresh(core);
    }
}

/// Makes the page again from the data and the states of now.
pub(crate) fn refresh(core: &Core) {
    match load(core, &crate::devices::as_they_are(core)) {
        Ok(state) => core.states.home.publish(state),
        // What was shown stays.
        Err(error) => core.notice(error.to_string()),
    }
}

/// What the page knows of the data, read once.
struct Seen {
    rider: Rider,
    plans: Vec<Record<Plan>>,
    /// Today's sessions and those after it.
    ahead: Vec<Record<PlannedSession>>,
    /// Every ride, the latest first.
    rides: Vec<Record<Ride>>,
}

impl Seen {
    fn read(core: &Core, reader: &Reader<'_>) -> Result<Self> {
        let rider = core.rider(reader)?;
        let plans = reader.all::<Plan>()?;
        let mut ahead = reader.sessions_between(rider.today, Date::MAX)?;
        crate::calendar::order_sessions(&mut ahead, &plans);
        let mut rides = reader.all::<Ride>()?;
        rides.sort_by_key(|ride| std::cmp::Reverse(ride.data.facts.started_at));
        Ok(Self {
            rider,
            plans,
            ahead,
            rides,
        })
    }

    fn stands(&self, plan: &Plan) -> Stands {
        Stands::of(plan, self.rider.today)
    }

    fn today(&self) -> impl Iterator<Item = &Record<PlannedSession>> {
        let today = self.rider.today;
        self.ahead.iter().filter(move |record| {
            record.data.date == today && record.data.status != SessionStatus::Skipped
        })
    }

    fn has_open_session(&self) -> bool {
        let planned =
            |record: &Record<PlannedSession>| record.data.status == SessionStatus::Planned;
        self.ahead.iter().any(planned)
    }

    /// Whether a followed plan has weeks left.
    fn has_plan_under_way(&self) -> bool {
        self.plans.iter().any(|plan| {
            matches!(
                self.stands(&plan.data),
                Stands::Begins(_) | Stands::Running(_)
            )
        })
    }

    fn weight_and_ftp(&self) -> (bool, bool) {
        let today = self.rider.profile.on(self.rider.today);
        (today.weight_kg.is_some(), today.ftp_indoors().is_some())
    }
}

fn layout(seen: &Seen, has_trainer: bool) -> HomeLayout {
    let (has_weight, has_ftp) = seen.weight_and_ftp();
    let is_followed = seen
        .plans
        .iter()
        .any(|plan| seen.stands(&plan.data).is_followed());
    let is_new = seen.rides.is_empty() && !seen.has_open_session() && !is_followed;
    if is_new && !(has_trainer && has_weight && has_ftp) {
        return HomeLayout::FirstStart;
    }
    if seen.today().next().is_some() {
        HomeLayout::Today
    } else if seen.has_plan_under_way() || seen.has_open_session() {
        HomeLayout::Rest
    } else {
        HomeLayout::Ride
    }
}

fn load(core: &Core, states: &[DeviceState]) -> Result<HomeState> {
    let trainer = trainer_seen(core, states);
    *lock(&core.home_seen) = Some(trainer.clone());
    if !core.states.launch.watch().latest().is_ready {
        return Ok(HomeState::default());
    }
    let (mut state, seen) = core
        .store
        .read(|reader| Ok(page(core, reader, trainer)))??;
    // Outside that read: a route is looked up with reads of its own.
    let layout = state.layout.unwrap_or(HomeLayout::Ride);
    state.quick_starts = quick::load(core, &seen.rider, &seen.rides, layout)?;
    state.last_ride = last::load(core, &seen.rider, &seen.rides)?;
    Ok(state)
}

/// Everything of the page but the quick starts.
fn page(core: &Core, reader: &Reader<'_>, trainer: TrainerSeen) -> Result<(HomeState, Seen)> {
    let seen = Seen::read(core, reader)?;
    // Remembered as a trainer, also while it is away.
    let has_trainer = trainer.name.is_some();
    let layout = layout(&seen, has_trainer);
    let today = seen.rider.today;
    let goals = plan::goals(today, &seen.plans);
    let protocol = FtpProtocol::from_setting(&reader.setting(&FTP_TEST)?);
    let (heading_text, line_text) = heading(&seen, layout, &goals, has_trainer);
    let state = HomeState {
        layout: Some(layout),
        heading_text,
        line_text,
        today: layout
            .has_plan()
            .then(|| today_card(core, reader, &seen, has_trainer))
            .transpose()?,
        tomorrow: (layout == HomeLayout::Rest)
            .then(|| tomorrow(core, &seen))
            .flatten(),
        goals_line_text: layout.has_plan().then(|| goals_line(&goals)).flatten(),
        no_plan_text: (layout == HomeLayout::Ride).then(|| no_plan_text(&seen)),
        quick_starts: Vec::new(),
        ftp: (layout == HomeLayout::Ride).then(|| ftp_line(&seen, protocol)),
        goals_title_text: if goals.len() > 1 { "Goals" } else { "Goal" }.to_owned(),
        goals,
        last_ride: None,
        week: (layout != HomeLayout::FirstStart)
            .then(|| week::load(core, reader, &seen, layout))
            .transpose()?,
        coach: coach_slot(core, reader, layout)?,
        steps: match layout {
            HomeLayout::FirstStart => steps(&seen, trainer, protocol),
            _ => Vec::new(),
        },
    };
    Ok((state, seen))
}

/// The day, or what the page is for, and the line with it.
fn heading(
    seen: &Seen,
    layout: HomeLayout,
    goals: &[GoalLine],
    has_trainer: bool,
) -> (String, Option<String>) {
    let today = seen.rider.today.strftime("%A %-d %B").to_string();
    match layout {
        HomeLayout::FirstStart => {
            let line = if has_trainer {
                "You can ride. Everything else can wait."
            } else {
                "Connect a trainer to ride. The rest can wait."
            };
            ("Welcome to Coach".to_owned(), Some(line.to_owned()))
        }
        HomeLayout::Ride => ("Ride".to_owned(), Some(today)),
        HomeLayout::Today | HomeLayout::Rest => (today, plan_line(seen, goals)),
    }
}

/// Where the plan of the nearest goal stands: "Week 3 of 17 · 99 days to Ronde".
fn plan_line(seen: &Seen, goals: &[GoalLine]) -> Option<String> {
    let goal = goals.first();
    let week = match goal {
        Some(goal) => goal.week_text.clone(),
        None => seen
            .plans
            .iter()
            .find_map(|plan| seen.stands(&plan.data).progress(plan.data.weeks))
            .map(|progress| progress.text),
    };
    let away = goal.map(|goal| match goal.days_to_goal {
        0 => format!("{} is today", goal.name),
        1 => format!("{} is tomorrow", goal.name),
        days => format!("{days} days to {}", goal.name),
    });
    let line: Vec<String> = [week, away].into_iter().flatten().collect();
    (!line.is_empty()).then(|| line.join(" · "))
}

/// A session with its ride, as the calendar shows it.
fn card(
    core: &Core,
    reader: &Reader<'_>,
    seen: &Seen,
    record: &Record<PlannedSession>,
) -> Result<CalendarCard> {
    let ride = match record.data.ride {
        Some(id) => reader.find(id)?,
        None => None,
    };
    Ok(session_card(core, record, ride.as_ref(), &seen.rider))
}

/// The length and the load of a card: "1 h 10 · estimated load 72".
fn length_and_load(card: &CalendarCard) -> String {
    let is_ridden = card.ride.is_some();
    let load = card.numbers.load_text.as_ref().map(|load| match is_ridden {
        true => format!("load {load}"),
        false => crate::calendar::estimated(card.numbers.load.unwrap_or(0.0)),
    });
    let duration = card.numbers.duration.as_ref().map(|span| span.text.clone());
    let facts: Vec<String> = [duration, load].into_iter().flatten().collect();
    facts.join(" · ")
}

/// What is missing to ride the sessions of today that are still to ride, in a line.
fn missing_to_ride(core: &Core, seen: &Seen, has_trainer: bool) -> Option<String> {
    let has_ftp = seen.rider.judge().ftp.is_some();
    let workouts: Vec<_> = seen
        .today()
        .filter(|record| record.data.status != SessionStatus::Done)
        .map(|record| core.workout_of(&record.data, &seen.rider))
        .collect();
    if workouts.is_empty() {
        return None;
    }
    // The ramp test is ridden without an FTP.
    let needs_ftp = !has_ftp
        && workouts.iter().flatten().any(|workout| {
            FtpProtocol::of(workout)
                .and_then(FtpProtocol::assumed_ftp)
                .is_none()
        });
    let missing = match (needs_ftp, has_trainer) {
        (true, false) => "To ride it: FTP not set and no trainer connected.",
        (true, true) => "To ride it: FTP not set, and its targets are shares of it.",
        (false, false) => "To ride it: no trainer connected.",
        (false, true) => return None,
    };
    Some(missing.to_owned())
}

fn today_card(
    core: &Core,
    reader: &Reader<'_>,
    seen: &Seen,
    has_trainer: bool,
) -> Result<HomeToday> {
    let mut sessions = Vec::new();
    let mut time = Duration::ZERO;
    for record in seen.today() {
        let card = card(core, reader, seen, record)?;
        let is_done = record.data.status == SessionStatus::Done;
        time += card
            .numbers
            .duration
            .as_ref()
            .map_or(Duration::ZERO, Span::time);
        let offer = match (is_done, card.ride) {
            (false, _) => {
                let ride = RideChoice::Session(record.id);
                let command = Command::Choose { ride, place: None };
                Some(Offer::new(Action::Ride, "Ride", command))
            }
            (true, Some(id)) => {
                let command = Command::OpenRide { id };
                Some(Offer::new(Action::Open, "Open the ride", command))
            }
            (true, None) => None,
        };
        let about = describe(&record.data.notes, None);
        let about = match about.lines().next().filter(|line| !line.is_empty()) {
            Some(line) => Some(line.to_owned()),
            None => workout_sentence(core, seen, record),
        };
        let plan = record.data.plan;
        let plan = plan.and_then(|id| seen.plans.iter().find(|plan| plan.id == id));
        sessions.push(HomeSession {
            id: record.id,
            facts_text: length_and_load(&card),
            about_text: about.filter(|about| !is_done && *about != card.title),
            plan_name: plan.map(|plan| plan.data.name.clone()),
            status: card.status,
            status_text: card.status_text.clone(),
            offer,
            title: card.title,
            blocks: card.blocks,
        });
    }
    // One button at most leads: that of the first still to ride.
    if let Some(offer) = sessions
        .iter_mut()
        .filter(|session| session.status != CardStatus::Done)
        .find_map(|session| session.offer.as_mut())
    {
        offer.is_advised = true;
    }
    let is_empty = sessions.is_empty();
    let begins = seen
        .plans
        .iter()
        .find_map(|plan| match seen.stands(&plan.data) {
            Stands::Begins(starts) => Some(format!("Your plan begins {}.", day(starts))),
            _ => None,
        });
    let is_running = seen
        .plans
        .iter()
        .any(|plan| matches!(seen.stands(&plan.data), Stands::Running(_)));
    let skipped = seen.ahead.iter().any(|record| {
        record.data.date == seen.rider.today && record.data.status == SessionStatus::Skipped
    });
    let rest = match skipped {
        true => Some("Session skipped".to_owned()),
        false => is_running.then(|| "Rest day".to_owned()),
    };
    Ok(HomeToday {
        missing_text: missing_to_ride(core, seen, has_trainer),
        sessions_text: (sessions.len() > 1).then(|| {
            let sessions = count(sessions.len(), "session", "sessions");
            format!("{sessions} · {}", length(time))
        }),
        head_text: is_empty.then(|| "Nothing planned today".to_owned()),
        empty_text: is_empty.then(|| rest.or(begins)).flatten(),
        sessions,
    })
}

/// The sentence a workout of a session says of itself.
fn workout_sentence(core: &Core, seen: &Seen, record: &Record<PlannedSession>) -> Option<String> {
    let judge = seen.rider.judge_on(record.data.date.min(seen.rider.today));
    let workout = core.workout_of(&record.data, &seen.rider)?;
    Some(core.preview(&workout, &judge).sentence.clone())
}

fn tomorrow(core: &Core, seen: &Seen) -> Option<HomeTomorrow> {
    let tomorrow = seen.rider.today.checked_add(1.day()).ok()?;
    let cards: Vec<CalendarCard> = seen
        .ahead
        .iter()
        .filter(|record| {
            record.data.date == tomorrow && record.data.status == SessionStatus::Planned
        })
        .map(|record| session_card(core, record, None, &seen.rider))
        .collect();
    let time: Duration = cards
        .iter()
        .filter_map(|card| card.numbers.duration.as_ref())
        .map(Span::time)
        .sum();
    let (what, blocks) = match &cards[..] {
        [] => return None,
        [card] => (card.title.clone(), Arc::clone(&card.blocks)),
        cards => (count(cards.len(), "session", "sessions"), Arc::default()),
    };
    let time = (!time.is_zero()).then(|| length(time));
    let words: Vec<String> = [Some(format!("Tomorrow: {what}")), time]
        .into_iter()
        .flatten()
        .collect();
    Some(HomeTomorrow {
        line_text: words.join(" · "),
        blocks,
    })
}

/// The heading line with every goal in it; none where the line says the only one.
fn goals_line(goals: &[GoalLine]) -> Option<String> {
    let first = goals.first().filter(|_| goals.len() > 1)?;
    let each = goals
        .iter()
        .map(|goal| format!("{} {}", goal.name, goal.days_to_goal_text));
    let parts: Vec<String> = first.week_text.clone().into_iter().chain(each).collect();
    Some(parts.join(" · "))
}

fn no_plan_text(seen: &Seen) -> String {
    let finished = seen
        .plans
        .iter()
        .find(|plan| seen.stands(&plan.data) == Stands::Finished);
    match finished {
        Some(plan) => format!("{} is finished.", plan.data.name),
        None => "No plan followed.".to_owned(),
    }
}

fn ftp_line(seen: &Seen, protocol: FtpProtocol) -> FtpLine {
    // The figure that targets use: the indoor one where there is one.
    let field = match seen.rider.profile.on(seen.rider.today).indoor_ftp {
        Some(_) => ProfileField::IndoorFtp,
        None => ProfileField::Ftp,
    };
    let latest = seen
        .rider
        .profile
        .series(field)
        .take_while(|entry| entry.from <= seen.rider.today)
        .last();
    let text = match latest.map(|entry| (&entry.value, entry.from)) {
        Some((ProfileValue::Ftp(watts) | ProfileValue::IndoorFtp(Some(watts)), from)) => {
            let set = if from.year() == seen.rider.today.year() {
                from.strftime("%-d %b").to_string()
            } else {
                day_of_year(from)
            };
            format!("FTP {}, set {set}", power(f64::from(*watts)))
        }
        _ => "FTP not set".to_owned(),
    };
    FtpLine {
        text,
        offer: ftp::way(protocol),
    }
}

fn coach_slot(core: &Core, reader: &Reader<'_>, layout: HomeLayout) -> Result<CoachSlot> {
    let line = coach::line(core, reader)?;
    let waiting: usize = core
        .states
        .proposals
        .latest()
        .pending
        .iter()
        .filter(|card| card.source == coach_core::model::Source::Coach)
        .map(|card| card.changes.len())
        .sum();
    let is_silent = line.is_none() && layout == HomeLayout::FirstStart;
    // With no Claude on this computer nothing is promised: what works is said instead.
    let has_no_claude = core.states.system.latest().coach == CoachConnection::NotInstalled;
    let about = if has_no_claude {
        line.is_none()
            .then_some("Make a plan or import one on the Plans page. Or just ride.")
    } else {
        is_silent.then_some("Tell me your goal and I'll plan it. Or just ride.")
    };
    let fallback = (line.is_none() && about.is_none())
        .then(|| "Ask about your rides, your form or a plan.".to_owned());
    Ok(CoachSlot {
        line,
        about_text: about.map(str::to_owned),
        fallback_text: fallback,
        proposals: waiting,
        proposals_text: (waiting > 0)
            .then(|| count(waiting, "proposed change", "proposed changes")),
    })
}

fn steps(seen: &Seen, trainer: TrainerSeen, protocol: FtpProtocol) -> Vec<FirstStep> {
    let has_trainer = trainer.name.is_some();
    let (has_weight, has_ftp) = seen.weight_and_ftp();
    let step =
        |kind, title: &str, state_text: String, about: &str, label: &str, is_done| FirstStep {
            kind,
            title: title.to_owned(),
            state_text,
            about_text: about.to_owned(),
            is_done,
            label: label.to_owned(),
            offer: None,
            is_advised: false,
        };
    let trainer_text = match (trainer.name, trainer.is_searching) {
        (Some(name), _) => name,
        (None, true) => "Searching, none found yet".to_owned(),
        (None, false) => "None connected yet".to_owned(),
    };
    let rider_text = match (has_weight, has_ftp) {
        (false, false) => "Weight and FTP not set",
        (false, true) => "Weight not set",
        (true, false) => "FTP not set",
        (true, true) => "Weight and FTP set",
    };
    let ftp = seen.rider.profile.on(seen.rider.today).ftp_indoors();
    let ftp_text = match ftp {
        Some(watts) => format!("FTP {}", power(watts.as_f64())),
        None => "Optional, needs a trainer".to_owned(),
    };
    let test = FirstStep {
        offer: Some(ftp::way(protocol)),
        ..step(
            StepKind::FtpTest,
            "No FTP yet?",
            ftp_text,
            "A test finds it, any day.",
            "FTP test",
            has_ftp,
        )
    };
    let mut steps = vec![
        step(
            StepKind::Trainer,
            "Connect a trainer",
            trainer_text,
            if has_trainer {
                "It is ready to ride."
            } else {
                "Turn it on and pedal a little."
            },
            "Devices",
            has_trainer,
        ),
        step(
            StepKind::Rider,
            "Say who you are",
            rider_text.to_owned(),
            "For speed, zones and load.",
            "Rider",
            has_weight && has_ftp,
        ),
        test,
    ];
    let next = steps
        .iter_mut()
        .find(|step| step.kind != StepKind::FtpTest && !step.is_done);
    if let Some(next) = next {
        next.is_advised = true;
    }
    steps
}

/// The Monday of the week of today.
fn this_week(seen: &Seen) -> Date {
    monday(seen.rider.today)
}

impl App {
    /// The home page.
    #[must_use]
    pub fn home(&self) -> Watch<HomeState> {
        self.core().states.home.watch()
    }
}
