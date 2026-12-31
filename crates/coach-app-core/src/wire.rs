//! What the states and commands have in common so that they can leave the process:
//! the interface may run in another one and speak to the app over a socket.
//!
//! # Rules
//!
//! Every state, command, answer and failure is plain data that serde writes and reads
//! back the same. A test holds every one of them to that, and keeps an example of each in
//! `tests/golden/`. For the states:
//!
//! 1. A fact has one value and at most one text: `<fact>` and `<fact>_text`.
//! 2. A text does not stand alone if somebody may want to decide by it. Sentences that
//!    only inform may.
//! 3. A length of time is a [`Span`]: seconds, and the text to show. It is the only fact
//!    with its text inside. Two tables have lines for facts of any kind, each with its name,
//!    `value` and `text`: figures ([`FigureLine`](crate::review::FigureLine)) and readings
//!    ([`DeviceReading`](crate::devices::DeviceReading)). A number with limits has `value` and
//!    `value_text`, `min` and `max`, and its `unit`, as the settings do.
//! 4. A number says its unit: `_w`, `_m`, `_s`, `_mps`, `_rpm`, `_percent`. Heart rates
//!    are in beats per minute, loads and shares (0 to 1) have none. An instant is
//!    `<fact>_unix_ms`, in milliseconds since 1970-01-01T00:00:00Z; a day `<fact>_date`,
//!    `"2026-12-25"`; in words both are `<fact>_text`. A time where the rider was is
//!    `"2026-12-25T17:31:00"`.
//! 5. An enumeration is a plain word. What belongs to one of its words is a field beside
//!    it, null with the others.
//! 6. Every field is always there. `null`: it does not apply, or is not known. An empty
//!    list: there are none.
//! 7. What the rider can do is an [`Offer`](crate::offer::Offer): its words, its command,
//!    and why not. Nobody has to work it out.
//! 8. A word means the same in every area. `id` is what commands name a thing by; `kind`,
//!    `status` and `connection` are enumerations; `problem_text` is what is wrong, for the
//!    rider; `text` is the whole of a line; a path ends in `_path`.
//!
//! Fields older than these rules may break them until protocol 2. They are listed in
//! `tests/wire_breaches.txt`, which only gets shorter: the test `reading` fails for a new
//! one. The same test writes the layer through which the interface reads the states.
//!
//! In commands and answers:
//!
//! - A choice between kinds is the kind alone, `"free"`, or an object with one field,
//!   `{"slope": 3.0}`, as everywhere in Coach.
//! - What a file format of Coach defines is written as there: workouts, plans, the
//!   changes of a proposal, values of the profile.
//!
//! # Revisions
//!
//! Each [`Area`] counts its changes from 1. The numbers are those of one run of the
//! app: whoever attaches begins without any, and is sent everything.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use coach_core::model::{Id, Record, Source};
use serde::{Deserialize, Serialize};
use tokio::sync::watch;

use crate::app::App;
use crate::view::format::{clock, countdown, length};
use crate::{
    calendar, coach, devices, fitness, found, gearing, home, launch, library, maps, notices,
    open_plan, plan, plan_grid, prepare, proposals, race_setup, review, ride, ride_link, rider,
    route_preview, settings, strava, strava_post, sync, system, workout_editor, worlds,
};

/// A length of time: the number, and the text to show for it.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Span {
    /// In seconds.
    pub s: f64,
    /// As it is shown: "1:10:12" for what was ridden, "1 h 10" for what is planned.
    pub text: String,
}

impl Span {
    /// Time that was ridden: "1:10:12".
    #[must_use]
    pub fn ridden(time: Duration) -> Self {
        Self {
            s: time.as_secs_f64(),
            text: clock(time),
        }
    }

    /// Time that is left: "0:59", rounded up.
    #[must_use]
    pub fn left(time: Duration) -> Self {
        Self {
            s: time.as_secs_f64(),
            text: countdown(time),
        }
    }

    /// A length in few words, as on a card: "1 h 10".
    #[must_use]
    pub fn length(time: Duration) -> Self {
        Self {
            s: time.as_secs_f64(),
            text: length(time),
        }
    }

    /// The time itself.
    #[must_use]
    pub fn time(&self) -> Duration {
        Duration::try_from_secs_f64(self.s).unwrap_or_default()
    }
}

/// Something of the store with what is needed to change it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(bound(deserialize = "T: Deserialize<'de>"))]
pub struct Stored<T> {
    /// Which.
    pub id: Id<T>,
    /// Its revision, for whoever wants to change what he has seen.
    pub revision: u32,
    /// Who made it.
    pub source: Source,
    /// Its content.
    pub data: T,
}

impl<T> From<Record<T>> for Stored<T> {
    fn from(record: Record<T>) -> Self {
        Self {
            id: record.id,
            revision: record.revision,
            source: record.source,
            data: record.data,
        }
    }
}

/// A state with the number of its change.
#[derive(Debug)]
pub(crate) struct Versioned<T> {
    pub(crate) revision: u64,
    pub(crate) state: Arc<T>,
}

impl<T> Clone for Versioned<T> {
    fn clone(&self) -> Self {
        Self {
            revision: self.revision,
            state: Arc::clone(&self.state),
        }
    }
}

macro_rules! areas {
    ($($(#[$doc:meta])* $variant:ident($state:ty) = $field:ident),+ $(,)?) => {
        /// A part of the app's state.
        #[derive(
            Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize,
        )]
        #[serde(rename_all = "snake_case")]
        pub enum Area {
            $($(#[$doc])* $variant,)+
        }

        impl Area {
            /// Every area.
            pub const ALL: &[Self] = &[$(Self::$variant),+];
        }

        /// The state of one area.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        #[serde(rename_all = "snake_case")]
        pub enum AreaState {
            $($(#[$doc])* $variant(Arc<$state>),)+
        }

        impl AreaState {
            /// Which area it is of.
            #[must_use]
            pub fn area(&self) -> Area {
                match self {
                    $(Self::$variant(_) => Area::$variant,)+
                }
            }
        }

        pub(crate) struct States {
            $(pub(crate) $field: State<$state>,)+
            /// Tells that something has changed, whatever it is.
            changes: watch::Sender<u64>,
        }

        impl States {
            pub(crate) fn new() -> Self {
                let changes = watch::Sender::new(0);
                Self {
                    $($field: State::new(changes.clone()),)+
                    changes,
                }
            }

            fn snapshot(&self, area: Area) -> Snapshot {
                match area {
                    $(Area::$variant => {
                        let Versioned { revision, state } = self.$field.versioned();
                        Snapshot { revision, state: AreaState::$variant(state) }
                    })+
                }
            }

            fn revision(&self, area: Area) -> u64 {
                match area {
                    $(Area::$variant => self.$field.versioned().revision,)+
                }
            }
        }
    };
}

areas! {
    /// The calendar ([`calendar`]).
    Calendar(calendar::CalendarState) = calendar,
    /// The home page ([`home`]).
    Home(home::HomeState) = home,
    /// The coaching log ([`coach`]).
    CoachNotes(coach::CoachNotes) = coach_notes,
    /// The devices and how they are connected ([`devices`]).
    Devices(devices::DevicesState) = devices,
    /// What the devices measure, once a second ([`devices`]).
    Readings(devices::ReadingsState) = readings,
    /// Fitness ([`fitness`]).
    Fitness(fitness::FitnessState) = fitness,
    /// What was found when the app started ([`launch`]).
    Launch(launch::LaunchState) = launch,
    /// The library ([`library`]).
    Library(library::LibraryState) = library,
    /// What went wrong in the background ([`notices`]).
    Notices(notices::NoticesState) = notices,
    /// The plans ([`plan`]).
    Plan(plan::PlanState) = plan,
    /// One plan that is open, with one of its weeks ([`open_plan`]).
    OpenPlan(open_plan::OpenPlanState) = open_plan,
    /// The plan that is edited by hand ([`plan_grid`]).
    PlanGrid(plan_grid::PlanGridState) = plan_grid,
    /// Before the ride ([`prepare`]).
    Preparation(prepare::PreparationState) = preparation,
    /// The race that is prepared ([`race_setup`]).
    RaceSetup(race_setup::RaceSetupState) = race_setup,
    /// Proposals ([`proposals`]).
    Proposals(proposals::ProposalsState) = proposals,
    /// The ride that is looked at ([`review`]).
    Review(review::ReviewState) = review,
    /// Where the ride is, from its start to its end ([`ride`]).
    Ride(ride::RideStage) = ride,
    /// What of the ride changes only with its steps and with what the rider does
    /// ([`ride`]).
    RideSetup(ride::RideSetupState) = ride_setup,
    /// Where the ride is, and how it ended ([`ride`]).
    RideStage(ride::RideStageState) = ride_stage,
    /// The ride that is open ([`review`]).
    RideReview(review::RideReviewState) = ride_review,
    /// The route the next ride goes along, with what to draw of it ([`route_preview`]).
    ChosenRoute(route_preview::ChosenRouteState) = chosen_route,
    /// The worlds and routes to choose from, while they are looked at ([`prepare`]).
    RoutePicker(prepare::RoutePickerState) = route_picker,
    /// The routes found in the folder that is watched ([`found`]).
    FoundRoutes(found::FoundRoutesState) = found_routes,
    /// The imported route that is open large, over a map ([`maps`]).
    RouteMap(maps::RouteMapState) = route_map,
    /// The road of the ride, which does not change ([`ride`]).
    RideRoad(ride::RideRoadState) = ride_road,
    /// What was ridden so far, for the graph ([`ride`]).
    RideCurve(ride::RideCurveState) = ride_curve,
    /// The ride as it is now: the only area that changes several times a second
    /// ([`ride`]).
    LiveRide(ride::LiveRideState) = live_ride,
    /// The race of the ride: who takes part, what has happened, who is home ([`ride`]).
    RideRace(ride::RideRaceState) = ride_race,
    /// Where everybody in the race is, several times a second ([`ride`]).
    RaceField(ride::RaceFieldState) = race_field,
    /// The link to Strava, for Settings ([`strava`]).
    Strava(strava::StravaState) = strava,
    /// The ride that is made ready for Strava ([`strava_post`]).
    StravaPost(strava_post::StravaPostState) = strava_post,
    /// The rider ([`rider`]).
    Rider(rider::RiderState) = rider,
    /// The gears of the bicycle ([`gearing`]).
    Gearing(gearing::GearingState) = gearing,
    /// The settings ([`settings`]).
    Settings(settings::SettingsState) = settings,
    /// The connection to intervals.icu ([`sync`]).
    Sync(sync::SyncOverview) = sync,
    /// Whether rides from files were planned sessions ([`ride_link`]).
    LinkQuestion(ride_link::LinkQuestionState) = link_question,
    /// The data directory and the coach's connection ([`system`]).
    System(system::SystemState) = system,
    /// The virtual worlds ([`worlds`]).
    Worlds(worlds::WorldsState) = worlds,
    /// A workout made or changed by hand ([`workout_editor`]).
    WorkoutEditor(workout_editor::WorkoutEditorState) = workout_editor,
}

/// The state of an area with the number of its change.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Snapshot {
    /// Counts the changes of this area in this run of the app, from 1.
    pub revision: u64,
    /// The state.
    pub state: AreaState,
}

/// The revisions somebody has seen, area by area. One that is missing was not seen.
pub type Revisions = BTreeMap<Area, u64>;

/// One area of the state, for whoever writes it.
pub(crate) struct State<T> {
    sender: watch::Sender<Versioned<T>>,
    changes: watch::Sender<u64>,
}

impl<T: PartialEq + Default> State<T> {
    fn new(changes: watch::Sender<u64>) -> Self {
        Self {
            sender: watch::Sender::new(Versioned {
                revision: 1,
                state: Arc::default(),
            }),
            changes,
        }
    }

    pub(crate) fn watch(&self) -> crate::Watch<T> {
        crate::Watch::new(self.sender.subscribe())
    }

    fn versioned(&self) -> Versioned<T> {
        self.sender.borrow().clone()
    }

    pub(crate) fn latest(&self) -> Arc<T> {
        self.versioned().state
    }

    /// Shows a new state, if it is one.
    pub(crate) fn publish(&self, state: T) {
        self.replace(|_| state);
    }

    /// Changes part of the state.
    pub(crate) fn change(&self, change: impl FnOnce(&mut T))
    where
        T: Clone,
    {
        self.replace(|shown| {
            let mut state = shown.clone();
            change(&mut state);
            state
        });
    }

    fn replace(&self, next: impl FnOnce(&T) -> T) {
        let is_new = self.sender.send_if_modified(|shown| {
            let state = next(&shown.state);
            let is_new = *shown.state != state;
            if is_new {
                shown.state = Arc::new(state);
                shown.revision += 1;
            }
            is_new
        });
        if is_new {
            self.changes.send_modify(|count| *count += 1);
        }
    }
}

impl App {
    /// The state of an area with its revision.
    #[must_use]
    pub fn snapshot(&self, area: Area) -> Snapshot {
        self.core().states.snapshot(area)
    }

    /// The areas that are not as somebody has seen them, with their states: what he
    /// has to be sent. Without any revisions that is everything.
    #[must_use]
    pub fn changed_since(&self, seen: &Revisions) -> Vec<Snapshot> {
        let states = &self.core().states;
        Area::ALL
            .iter()
            .filter(|area| seen.get(area) != Some(&states.revision(**area)))
            .map(|area| states.snapshot(*area))
            .collect()
    }

    /// Tells when any area changes, for whoever passes changes on: wait for it, then
    /// ask [`changed_since`](Self::changed_since). Several changes may be told as one.
    #[must_use]
    pub fn changes(&self) -> Changes {
        Changes {
            receiver: self.core().states.changes.subscribe(),
        }
    }
}

/// Tells that something has changed.
#[derive(Debug, Clone)]
pub struct Changes {
    receiver: watch::Receiver<u64>,
}

impl Changes {
    /// Waits, in a task, until something has changed since the last call. `false`
    /// once the app is gone.
    pub async fn next(&mut self) -> bool {
        self.receiver.changed().await.is_ok()
    }
}
