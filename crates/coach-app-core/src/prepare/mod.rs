//! Before the ride: what is chosen, whether everything is there for it, and what
//! the ride is started with.

pub(crate) mod ftp;
mod race;
mod reach;
mod readiness;
mod routes;

use std::sync::Arc;
use std::time::Duration;

use coach_core::gears::{GearsConfig, ShiftMode};
use coach_core::model::settings::{
    AUTO_PAUSE, FTP_TEST, GRADIENT_FELT, POWER_MATCHING, POWER_SOURCE, SHIFTING_MODE,
    VIRTUAL_GEARS, ZONE_BAR,
};
use coach_core::model::{Bike, Id, LibraryWorkout, PlannedSession, ProfileValue, RiderOn};
use coach_core::physics::RidingParameters;
use coach_core::problem::{Problems, Validate as _};
use coach_core::race::resolve::ResolvedRace;
use coach_core::road_load::PlayedShelter;
use coach_core::units::{GradePercent, Watts};
use coach_core::workout::Workout;
use coach_devices::control::ResistanceLevel;
use coach_session::{PositionSource, RideConfig, RideMode, Roles};
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::calendar::describe;
use crate::command::Command;
use crate::context::{CourseChoice, Resistance, RideContext};
use crate::course::{self, CourseView, Loaded};
use crate::error::{AppError, Result};
use crate::ftp_test::{self, FtpProtocol};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::preview::{Judge, WorkoutPreview, asks_for_power, resolve, targets};
use crate::reply::{Reply, Watch};
use crate::rider::{self, default_bike};
use crate::settings::{ChoiceItem, SettingForm};
use crate::view::format::day;
use crate::{maps, race_setup, worlds};

pub use ftp::{TestCard, TestPage};
pub(crate) use race::{Ground, flat_lap, ground};
pub use reach::Reach;
use reach::{Pace, UNASKED};
pub use readiness::DeviceReadiness;
pub(crate) use readiness::readiness;
use readiness::{power_device, remark};
pub(crate) use routes::imported;
pub use routes::{ChosenPlace, RouteChoice, RoutePickerState, WorldChoice};

/// What the intensity can be, in percent: what a ride can be changed to.
const INTENSITIES: std::ops::RangeInclusive<u16> = 50..=150;

/// What to ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RideChoice {
    /// A session of the calendar: its workout, or a free ride if it has none. The
    /// ride fulfils it.
    Session(Id<PlannedSession>),
    /// A workout of the library.
    Workout(Id<LibraryWorkout>),
    /// This workout, kept nowhere.
    Given(Box<Workout>),
    /// An FTP test.
    FtpTest(FtpProtocol),
    /// No plan: a road whose slope the rider changes, flat at first; or, along a
    /// course or in a world, the slope of that.
    Free,
    /// The same, beginning with this slope in percent.
    Slope(f32),
    /// A fixed brake, in percent of what the trainer can do.
    Level(f32),
    /// A course, whose gradient is felt.
    Course(CourseChoice),
    /// A race against simulated riders, along the place that is chosen: the last one, as
    /// [`race_setup`] shows it.
    Race,
}

/// Where a ride goes, which is a choice of its own: along a course a workout keeps
/// its targets, and climbs change only the speed (decision 133).
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Place {
    /// Nowhere in particular: the numbers only.
    #[default]
    Numbers,
    /// A virtual world, by its identifier in [`App::worlds`]; its name does as well.
    /// The ride goes along its road, lap after lap. One that is not in the catalogue
    /// is passed on to whoever draws it and noted with the ride, but has no hills.
    World(String),
    /// A course.
    Course(CourseChoice),
}

/// Whose power counts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerSource {
    /// The power meter: the pedals.
    PowerMeter,
    /// The trainer.
    Trainer,
}

impl PowerSource {
    /// The one of a ride.
    pub(crate) fn of_trainer(is_trainer: bool) -> Self {
        if is_trainer {
            Self::Trainer
        } else {
            Self::PowerMeter
        }
    }

    /// Its name on the screen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::PowerMeter => "Pedals",
            Self::Trainer => "Trainer",
        }
    }

    fn from_setting(value: &str) -> Self {
        Self::of_trainer(value == "trainer")
    }
}

/// Figures and behaviour for one ride in place of the profile's and the settings',
/// for development tools. Nothing of it is kept.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct RideOverrides {
    /// The FTP.
    pub ftp_w: Option<i16>,
    /// The rider's mass in kg.
    pub weight_kg: Option<f32>,
    /// Whether the trainer is matched to the power reference.
    pub matching: Option<bool>,
    /// Whether there are virtual gears.
    pub gears: Option<bool>,
    /// A shelter from the wind to be played as if there were riders around: seconds ridden and
    /// the share of the air drag saved then. The trainer is told; speed and distance are those
    /// of a rider on his own.
    pub shelter: Vec<(f64, f64)>,
    /// Whether the timer stops with the legs.
    pub auto_pause: Option<bool>,
    /// The address of the device whose power counts.
    pub power_reference: Option<String>,
}

impl RideOverrides {
    /// The figures of the rider have the limits they have in the profile.
    fn check(&self) -> Result<()> {
        let ftp = self.ftp_w.map(|watts| match u16::try_from(watts) {
            Ok(watts) => ProfileValue::Ftp(watts).validate(),
            Err(_) => Err(Problems::one("ftp_w", format!("must not be {watts}"))),
        });
        let weight = self.weight_kg.map(f64::from);
        let weight = weight.map(|kg| ProfileValue::Weight(kg).validate());
        for checked in [ftp, weight].into_iter().flatten() {
            checked.map_err(|problems| AppError::Invalid(plain::invalid("figure", &problems)))?;
        }
        Ok(())
    }
}

/// What kind of ride it is.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RideKind {
    /// A workout with power targets.
    Workout,
    /// An FTP test.
    FtpTest(FtpProtocol),
    /// A road whose slope is up to the rider, beginning with this one in percent.
    Slope(f32),
    /// A fixed brake, in percent.
    Level(f32),
    /// The gradient of the course.
    Course,
}

impl RideKind {
    /// It in words: what makes the ride hard.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Workout => "ERG: the trainer holds the target",
            Self::FtpTest(FtpProtocol::Ramp) => "FTP test: the trainer holds the target",
            Self::FtpTest(FtpProtocol::TwentyMinutes) => {
                "FTP test: the 20 minutes are yours to pace"
            }
            Self::Slope(_) => "Free ride: you set the slope",
            Self::Level(_) => "Free ride: a fixed brake",
            Self::Course => "The trainer follows the road",
        }
    }
}

/// What kind of ride it is, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KindWord {
    /// A workout with power targets.
    Workout,
    /// An FTP test.
    FtpTest,
    /// A road whose slope is up to the rider.
    Slope,
    /// A fixed brake.
    Level,
    /// The gradient of the course.
    Course,
}

impl RideKind {
    /// The same in a word.
    pub(crate) fn word(self) -> KindWord {
        match self {
            Self::Workout => KindWord::Workout,
            Self::FtpTest(_) => KindWord::FtpTest,
            Self::Slope(_) => KindWord::Slope,
            Self::Level(_) => KindWord::Level,
            Self::Course => KindWord::Course,
        }
    }

    /// The test it is, if it is one.
    pub(crate) fn protocol(self) -> Option<FtpProtocol> {
        match self {
            Self::FtpTest(protocol) => Some(protocol),
            _ => None,
        }
    }
}

/// Which page a ride has before it, in the words of `choose`. There are few of them, and what
/// makes the ride hard is not among them: that is [`KindWord`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RidePage {
    /// A workout with targets.
    Workout,
    /// An FTP test: which one is chosen there.
    FtpTest,
    /// A ride without targets, along whatever road.
    Free,
    /// A race against simulated riders.
    Race,
}

impl RideKind {
    /// The page it has if it is no race, of which the resistance does not tell.
    fn page(self) -> RidePage {
        match self {
            Self::Workout => RidePage::Workout,
            Self::FtpTest(_) => RidePage::FtpTest,
            Self::Slope(_) | Self::Level(_) | Self::Course => RidePage::Free,
        }
    }
}

/// The sources of power, in the words of their setting.
fn power_sources() -> Vec<ChoiceItem> {
    match SettingForm::from(POWER_SOURCE.spec.kind) {
        SettingForm::Choice(items) => items,
        _ => Vec::new(),
    }
}

/// The sources to choose from, with the one that counts now.
fn power_offers(chosen: PowerSource) -> Vec<Offer> {
    let offer = |source: PowerSource| Offer {
        is_chosen: source == chosen,
        ..Offer::new(
            Action::Choose,
            source.label(),
            Command::ChoosePowerSource { source },
        )
    };
    [PowerSource::PowerMeter, PowerSource::Trainer]
        .map(offer)
        .into()
}

/// The ride that is chosen.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ChosenRide {
    /// What kind it is.
    pub kind: RideKind,
    /// That in words: "ERG: the trainer holds the target".
    pub kind_text: String,
    /// Which page it has before it: that of a workout, of an FTP test, of a free ride, or of a
    /// race.
    pub page: RidePage,
    /// What kind it is, in a word.
    pub ride_kind: KindWord,
    /// The FTP test it is; none if it is none.
    pub protocol: Option<FtpProtocol>,
    /// The slope it begins with; none if it is no ride with a slope.
    pub slope_percent: Option<f32>,
    /// The brake; none if it is no ride with a fixed one.
    pub level_percent: Option<f32>,
    /// Its name.
    pub title: String,
    /// What to say about it: the notes of the session, what the workout says of
    /// itself, or the workout in a sentence. Empty for a ride without a plan.
    pub description: String,
    /// The session it would fulfil.
    pub session: Option<Id<PlannedSession>>,
    /// The day that is planned for.
    pub planned_for: Option<Date>,
    /// That in words: "Fri 25 Dec".
    pub planned_day: Option<String>,
    /// The day that is planned for.
    pub planned_date: Option<Date>,
    /// That in words: "Fri 25 Dec".
    pub planned_date_text: Option<String>,
    /// Its workout at the intensity chosen, if it has one.
    pub workout: Option<Arc<WorkoutPreview>>,
}

/// Before the ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreparationState {
    /// What is chosen; nothing at first.
    pub ride: Option<Arc<ChosenRide>>,
    /// Where it goes.
    pub place: Place,
    /// That by name: the world and the route. None if they are not there any more. What
    /// there is to choose from is in [`RoutePickerState`].
    pub chosen_place: Option<ChosenPlace>,
    /// The course, if it goes along one, in an older shape: the area `chosen_route` has it
    /// with everything to draw.
    pub course: Option<Arc<CourseView>>,
    /// Whose power counts.
    pub power_source: PowerSource,
    /// The sources to choose from, with their words.
    pub power_sources: Vec<ChoiceItem>,
    /// Whose power counts.
    pub power_from: PowerSource,
    /// That in a word: "Pedals", "Trainer".
    pub power_from_text: String,
    /// The sources to choose from, each to be pressed.
    pub power_offers: Vec<Offer>,
    /// The page of the FTP tests, with those to choose from; none before any other ride.
    pub test_page: Option<Arc<TestPage>>,
    /// The ways into a ride, for any screen: the session that is next, a free ride, an FTP
    /// test, a workout to choose.
    pub ride_offers: Vec<Offer>,
    /// Starts the ride. While something is missing it says what.
    pub start_offer: Option<Offer>,
    /// Why the last start failed.
    pub failure_text: Option<String>,
    /// The intensity in percent.
    pub intensity_percent: u16,
    /// The devices the ride would use.
    pub devices: Arc<[DeviceReadiness]>,
    /// Whether the ride can start now.
    pub can_start: bool,
    /// What keeps the ride from starting, a sentence each. Nothing: it can start.
    pub missing: Arc<[String]>,
    /// What is good to know before starting, a sentence each.
    pub remarks: Arc<[String]>,
    /// Why the last start failed.
    pub failure: Option<String>,
    /// With the pedals chosen and no power meter: that the trainer's power counts.
    pub stand_in_text: Option<String>,
    /// Whether what is missing or remarked asks for the FTP, which is set on the Rider
    /// page.
    pub is_ftp_asked: bool,
    /// What the loading screen of a world says it is doing.
    pub loading_text: String,
    /// And what the rider does once the world is there.
    pub set_off_text: String,
    /// And in its place once the start is asked, until it is answered.
    pub starting_text: String,
}

impl Default for PreparationState {
    fn default() -> Self {
        Self {
            ride: None,
            place: Place::Numbers,
            chosen_place: None,
            course: None,
            power_source: PowerSource::PowerMeter,
            power_sources: power_sources(),
            power_from: PowerSource::PowerMeter,
            power_from_text: PowerSource::PowerMeter.label().to_owned(),
            power_offers: power_offers(PowerSource::PowerMeter),
            test_page: None,
            ride_offers: Vec::new(),
            start_offer: None,
            failure_text: None,
            intensity_percent: 100,
            devices: Arc::default(),
            can_start: false,
            stand_in_text: None,
            is_ftp_asked: false,
            loading_text: LOADING.to_owned(),
            set_off_text: SET_OFF.to_owned(),
            starting_text: STARTING.to_owned(),
            missing: Arc::default(),
            remarks: Arc::default(),
            failure: None,
        }
    }
}

/// The choices, and what was made of them.
#[derive(Default)]
pub(crate) struct Prepared {
    choice: Option<RideChoice>,
    place: Place,
    /// None: as the setting says.
    power_source: Option<PowerSource>,
    /// None: 100.
    intensity: Option<u16>,
    overrides: RideOverrides,
    failure: Option<String>,
    /// The route he had chosen was removed, and he has not chosen another yet.
    was_removed: bool,
    made: Made,
    /// The course that was read last, with the smoothing it was read with, or what the rider is
    /// told if it cannot be read.
    course: Option<(CourseChoice, i64, std::result::Result<Loaded, String>)>,
    previews: routes::Previews,
}

/// What the choices amount to with the data of now.
#[derive(Default, Clone)]
struct Made {
    ride: Option<Arc<ChosenRide>>,
    course: Option<Arc<CourseView>>,
    chosen_place: Option<ChosenPlace>,
    ride_offers: Vec<Offer>,
    test_page: Option<Arc<TestPage>>,
    /// Of its workout, if it has one.
    pace: Option<Pace>,
    needs_trainer: bool,
    default_source: Option<PowerSource>,
    problems: Vec<String>,
    remarks: Vec<String>,
}

/// Everything a session is started with.
pub(crate) struct Launch {
    pub(crate) mode: RideMode,
    pub(crate) roles: Roles,
    pub(crate) config: RideConfig,
    pub(crate) context: RideContext,
    pub(crate) course: Option<Loaded>,
    pub(crate) title: String,
    pub(crate) intensity: u16,
    pub(crate) protocol: Option<FtpProtocol>,
    pub(crate) rider: RiderOn,
    pub(crate) zone_bar_by_time: bool,
}

impl Launch {
    /// The race, if it is one.
    pub(crate) fn race(&self) -> Option<&ResolvedRace> {
        match &self.mode.position {
            PositionSource::Race(ride) => Some(&ride.race),
            _ => None,
        }
    }
}

/// What a choice means: how the ride is made hard, and what is noted with it.
struct Meaning {
    context: RideContext,
    title: String,
    notes: String,
    date: Option<Date>,
}

/// Reads what was chosen. `None` if it is not there any more.
fn meaning(core: &Core, choice: &RideChoice, place: &Place) -> Result<Option<Meaning>> {
    let course = match (choice, place) {
        (RideChoice::Course(course), _) | (_, Place::Course(course)) => Some(course.clone()),
        _ => None,
    };
    let world = match place {
        Place::World(name) => Some(name.clone()),
        Place::Numbers | Place::Course(_) => None,
    };
    let has_road = course.is_some()
        || matches!(place, Place::World(world) if worlds::road_of(core, world).is_some());
    // Without a plan the hills are felt, where there are any.
    let free = if has_road {
        Resistance::Course
    } else {
        Resistance::Slope(coach_session::FREE_RIDE_SLOPE.0)
    };
    let context = move |resistance, workout| RideContext {
        resistance,
        session: None,
        workout,
        course,
        world,
    };
    let plain = |resistance, title: &str| Meaning {
        context: context.clone()(resistance, None),
        title: title.to_owned(),
        notes: String::new(),
        date: None,
    };
    let of_workout = |workout: Workout| Meaning {
        title: workout.name.clone(),
        notes: workout.description.clone(),
        context: context.clone()(Resistance::Workout, Some(workout)),
        date: None,
    };
    Ok(Some(match choice {
        RideChoice::Session(id) => {
            let Some(session) = core.store.read(|reader| reader.find(*id))? else {
                return Ok(None);
            };
            let session = session.data;
            let rider = core.store.read(|reader| Ok(core.rider(reader)))??;
            let base = match core.workout_of(&session, &rider) {
                Some(workout) => of_workout(workout.into_owned()),
                None => plain(free, ""),
            };
            Meaning {
                title: session.title,
                notes: session.notes,
                date: Some(session.date),
                context: RideContext {
                    session: Some(*id),
                    ..base.context
                },
            }
        }
        RideChoice::Workout(id) => match core.store.read(|reader| reader.find(*id))? {
            Some(workout) => of_workout(workout.data.workout),
            None => return Ok(None),
        },
        RideChoice::Given(workout) => of_workout(Workout::clone(workout)),
        RideChoice::FtpTest(protocol) => of_workout(protocol.workout()),
        RideChoice::Free => plain(free, "Free ride"),
        RideChoice::Slope(slope) => plain(Resistance::Slope(*slope), "Free ride"),
        RideChoice::Level(level) => plain(Resistance::Level(*level), "Free ride"),
        // The road is felt, also where it is flat.
        RideChoice::Race => plain(Resistance::Course, RACE),
        RideChoice::Course(course) => {
            let title = course::name_of(core, course)?;
            plain(Resistance::Course, title.as_deref().unwrap_or("Course"))
        }
    }))
}

impl RideContext {
    /// What kind of ride it is.
    pub(crate) fn kind(&self) -> RideKind {
        match self.resistance {
            Resistance::Workout => self
                .workout
                .as_ref()
                .and_then(FtpProtocol::of)
                .map_or(RideKind::Workout, RideKind::FtpTest),
            Resistance::Slope(slope) => RideKind::Slope(slope),
            Resistance::Level(level) => RideKind::Level(level),
            Resistance::Course => RideKind::Course,
        }
    }
}

/// What a race is called that has no other name.
const RACE: &str = "Race";
/// The road without a route, as it is named.
pub(crate) const FLAT_ROAD: &str = "Flat road";
pub(crate) const NO_FTP: &str = "FTP not set: set it, or ride the ramp test.";

/// Looks at the choices again after a change of them or of the data.
pub(crate) fn refresh(core: &Arc<Core>) {
    let place = lock(&core.prepared).place.clone();
    // What cannot be read now is told where the road is read.
    if routes::is_gone(core, &place).unwrap_or(false) {
        let mut prepared = lock(&core.prepared);
        prepared.place = Place::Numbers;
        prepared.was_removed = true;
    }
    let mut made = make(core).unwrap_or_else(|error| Made {
        problems: vec![error.to_string()],
        ..Made::default()
    });
    if made.ride.is_none() && made.problems.is_empty() {
        // Nothing chosen, or it is gone.
        lock(&core.prepared).choice = None;
        made.problems.push("Nothing is chosen yet.".to_owned());
    }
    match routes::chosen(core) {
        Ok(chosen) => made.chosen_place = chosen,
        Err(error) => made.problems.push(error.to_string()),
    }
    made.problems.extend(race_setup::refresh(core));
    let preferred = core.store.read(|reader| reader.setting(&FTP_TEST));
    // The usual one if that cannot be read.
    let preferred = FtpProtocol::from_setting(&preferred.unwrap_or_default());
    made.ride_offers = ride_offers(core, preferred);
    if lock(&core.prepared).was_removed {
        made.remarks
            .push("Your route was removed: using the flat road.".to_owned());
    }
    lock(&core.prepared).made = made;
    show(core);
    routes::show(core);
    maps::refresh(core);
}

/// The ways into a ride, each with an action of its own. The session that is next leads,
/// whichever day it is of; its line says which.
fn ride_offers(core: &Core, test: FtpProtocol) -> Vec<Offer> {
    let calendar = core.states.calendar.watch().latest();
    let next = calendar.next.as_ref().map(|next| {
        let ride = RideChoice::Session(next.id);
        let words = [
            Some(&next.title),
            next.duration.as_ref().map(|span| &span.text),
        ];
        let words: Vec<&str> = words.into_iter().flatten().map(|text| &**text).collect();
        Offer {
            is_advised: true,
            about_text: Some(next.heading_text.clone()),
            ..Offer::new(
                Action::Ride,
                words.join(" · "),
                Command::Choose { ride, place: None },
            )
        }
    });
    let ride = RideChoice::Free;
    let free = Offer::new(
        Action::RideFree,
        "Free ride",
        Command::Choose { ride, place: None },
    );
    let ride = RideChoice::Race;
    let race = Offer::new(
        Action::RideRace,
        "Race",
        Command::Choose { ride, place: None },
    );
    let workout = Offer::to_ask(Action::ChooseWorkout, "Workout");
    let test = ftp::way(test);
    next.into_iter()
        .chain([free, race, test, workout])
        .collect()
}

fn make(core: &Core) -> Result<Made> {
    let (choice, place, intensity, overrides) = {
        let prepared = lock(&core.prepared);
        (
            prepared.choice.clone(),
            prepared.place.clone(),
            prepared.intensity.unwrap_or(100),
            prepared.overrides.clone(),
        )
    };
    let ftp = overrides.ftp_w.map(Watts);
    let (rider, default_source, has_gears) = core.store.read(|reader| {
        let source = reader.setting(&POWER_SOURCE)?;
        let has_gears = reader.setting(&VIRTUAL_GEARS)?;
        Ok((
            core.rider(reader),
            PowerSource::from_setting(&source),
            overrides.gears.unwrap_or(has_gears),
        ))
    })?;
    let on = rider?;
    let mut made = Made {
        default_source: Some(default_source),
        ..Made::default()
    };
    let Some(choice) = choice else {
        return Ok(made);
    };
    let Some(meaning) = meaning(core, &choice, &place)? else {
        return Ok(made);
    };
    let context = &meaning.context;
    let protocol = context.workout.as_ref().and_then(FtpProtocol::of);
    let known = ftp.or(on.judge().ftp);
    // The ramp can be ridden without one: by a stand-in that nothing is judged by.
    let stand_in = protocol
        .and_then(FtpProtocol::assumed_ftp)
        .filter(|_| known.is_none());
    let judge = Judge {
        ftp: known.or(stand_in),
        zones: on.judge().zones,
    };
    let workout = context.workout.as_ref();
    if judge.ftp.is_none() {
        // Only a workout has targets that need one.
        match workout {
            Some(_) => made.problems.push(NO_FTP.to_owned()),
            // A race says itself what it needs one for.
            None if choice.is_race() => {}
            None => made.remarks.push(PREPARED_WITHOUT_FTP.to_owned()),
        }
    }
    let preview_of =
        |workout: &coach_core::workout::Workout, stand_in: Option<Watts>| match stand_in {
            Some(ftp) => WorkoutPreview::stand_in(workout, ftp, judge.zones, intensity),
            None => WorkoutPreview::of(workout, &judge, intensity),
        };
    let preview = workout.map(|workout| Arc::new(preview_of(workout, stand_in)));
    if let (Some(protocol), Some(ftp)) = (protocol, stand_in) {
        made.remarks
            .extend(ftp::first_watts(protocol, ftp, intensity));
    }
    if let Some(protocol) = protocol {
        let preview = |protocol: FtpProtocol| {
            let workout = protocol.workout();
            match protocol.assumed_ftp().filter(|_| known.is_none()) {
                Some(stand_in) => preview_of(&workout, Some(stand_in)),
                None => WorkoutPreview::of(
                    &workout,
                    &Judge {
                        ftp: known,
                        zones: judge.zones,
                    },
                    intensity,
                ),
            }
        };
        made.test_page = Some(Arc::new(TestPage {
            head_text: core
                .store
                .read(|reader| Ok(rider::test_text(core, reader)))??,
            past_tests: core
                .store
                .read(|reader| Ok(ftp_test::past(core, reader, core.today())))??,
            tests: ftp::cards(&choice, protocol, has_gears, preview),
        }));
        let why = protocol.unavailable(has_gears);
        made.problems.extend(why.map(str::to_owned));
    }
    if let Some(problem) = preview
        .as_ref()
        .and_then(|preview| preview.problem.as_ref())
    {
        made.problems
            .push(format!("This workout cannot be ridden: {problem}."));
    }
    let resolved = workout
        .zip(judge.ftp)
        .and_then(|(workout, ftp)| Some((resolve(workout, ftp).ok()?, ftp)));
    made.needs_trainer = resolved
        .as_ref()
        .is_none_or(|(workout, _)| asks_for_power(workout));
    if let Some((workout, ftp)) = &resolved {
        let share = f64::from(intensity) / 100.0;
        let watts = targets(workout, share).map(|watts| watts.unwrap_or(ftp.as_f64() * UNASKED));
        let weight = on.profile.on(on.today).weight_kg;
        made.pace = Some(Pace {
            watts: watts.collect(),
            riding: riding(core, weight)?,
        });
    }
    match road_of(core, context) {
        Ok(road) => made.course = road.map(|road| road.view),
        Err(error) => made.problems.push(error.to_string()),
    }
    if let (Some(world), None) = (&context.world, &made.course) {
        made.remarks
            .push(format!("Unknown world \"{world}\": its hills are ignored."));
    }
    if on.profile.on(on.today).weight_kg.is_none() {
        made.remarks
            .push("Weight not set: speed and distance assume 70 kg.".to_owned());
    }
    made.ride = Some(Arc::new(ChosenRide {
        kind: context.kind(),
        kind_text: context.kind().label().to_owned(),
        page: if choice.is_race() {
            RidePage::Race
        } else {
            context.kind().page()
        },
        ride_kind: context.kind().word(),
        protocol: context.kind().protocol(),
        slope_percent: match context.kind() {
            RideKind::Slope(slope) => Some(slope),
            _ => None,
        },
        level_percent: match context.kind() {
            RideKind::Level(level) => Some(level),
            _ => None,
        },
        planned_date: meaning.date,
        planned_date_text: meaning.date.map(day),
        session: context.session,
        planned_for: meaning.date,
        planned_day: meaning.date.map(day),
        title: meaning.title,
        description: describe(&meaning.notes, preview.as_deref()),
        workout: preview,
    }));
    Ok(made)
}

/// The bicycle that a ride moves, with its rider.
fn riding(core: &Core, weight_kg: Option<f64>) -> Result<RidingParameters> {
    let bike = core.store.read(|reader| Ok(default_bike(reader)))??;
    let rider = weight_kg.unwrap_or(coach_core::physics::DEFAULT_RIDER_MASS);
    Ok(bike.map_or_else(
        || RidingParameters::default().with_rider(rider),
        |bike| bike.data.riding_parameters(rider),
    ))
}

/// The road of a ride: its course, or that of its world.
fn road_of(core: &Core, context: &RideContext) -> Result<Option<Loaded>> {
    match (&context.course, &context.world) {
        (Some(course), _) => course_of(core, course).map(Some),
        (None, Some(world)) => Ok(worlds::road_of(core, world)),
        (None, None) => Ok(None),
    }
}

/// A course, read once for as long as it is chosen and the smoothing stays. One that cannot be
/// read is tried again each time: its file may be back.
fn course_of(core: &Core, choice: &CourseChoice) -> Result<Loaded> {
    let smoothing = core
        .store
        .read(|reader| reader.setting(&coach_core::model::settings::ROUTE_SMOOTHING))?;
    let known = lock(&core.prepared).course.clone();
    let known = known.filter(|(known, reach, _)| (known, *reach) == (choice, smoothing));
    let told = match known {
        Some((.., Ok(loaded))) => return Ok(loaded),
        Some((.., Err(told))) => Some(told),
        None => None,
    };
    // The log has the cause once.
    let read = course::load(core, choice)
        .map_err(|error| told.unwrap_or_else(|| course::unreadable(core, choice, &error)));
    lock(&core.prepared).course = Some((choice.clone(), smoothing, read.clone()));
    read.map_err(AppError::Conflict)
}

/// Whose power counts unless something else is chosen.
pub(crate) fn usual_source(core: &Core) -> PowerSource {
    let source = lock(&core.prepared).made.default_source;
    source.unwrap_or(PowerSource::PowerMeter)
}

/// Shows the choices with the devices as they are now.
pub(crate) fn show(core: &Core) {
    let states = &*crate::devices::as_they_are(core);
    let prepared = lock(&core.prepared);
    let made = &prepared.made;
    let source = prepared
        .power_source
        .or(made.default_source)
        .unwrap_or(PowerSource::PowerMeter);
    let (devices, missing) = readiness(states, made.needs_trainer, source);
    let mut remarks = made.remarks.clone();
    remarks.extend(devices.iter().filter_map(remark));
    let missing: Arc<[String]> = made.problems.iter().cloned().chain(missing).collect();
    let state = PreparationState {
        loading_text: LOADING.to_owned(),
        set_off_text: SET_OFF.to_owned(),
        starting_text: STARTING.to_owned(),
        stand_in_text: (source == PowerSource::PowerMeter)
            .then(|| crate::devices::stand_in(states))
            .flatten(),
        is_ftp_asked: missing.iter().any(|sentence| sentence == NO_FTP)
            || remarks
                .iter()
                .any(|sentence| sentence == PREPARED_WITHOUT_FTP),
        can_start: made.ride.is_some() && missing.is_empty(),
        ride: made.ride.clone(),
        place: prepared.place.clone(),
        chosen_place: made.chosen_place.clone(),
        course: made.course.clone(),
        power_source: source,
        power_sources: power_sources(),
        power_from: source,
        power_from_text: source.label().to_owned(),
        power_offers: power_offers(source),
        test_page: made.test_page.clone(),
        ride_offers: made.ride_offers.clone(),
        start_offer: made.ride.is_some().then(|| {
            let why = (!missing.is_empty()).then(|| missing.join(" "));
            let is_race = prepared.choice.as_ref().is_some_and(RideChoice::is_race);
            let label = if is_race {
                "Start the race"
            } else {
                "Start the ride"
            };
            let start = Offer::new(Action::Start, label, Command::StartRide);
            start.unless(why)
        }),
        failure_text: prepared.failure.clone(),
        intensity_percent: prepared.intensity.unwrap_or(100),
        missing,
        devices: devices.into(),
        remarks: remarks.into(),
        failure: prepared.failure.clone(),
    };
    drop(prepared);
    core.states.preparation.publish(state);
}

const LOADING: &str = "Loading the world";
/// True of a ride and of a race, whose neutral start the pedals set off as well.
const SET_OFF: &str = "Once the world is ready, pedal to set off.";
const STARTING: &str = "Starting…";

/// Said before a ride without a workout of a rider without an FTP, above the button
/// that goes to set it.
pub(crate) const PREPARED_WITHOUT_FTP: &str = "FTP not set: no zones or load.";

/// Said during such a ride.
pub(crate) const RIDDEN_WITHOUT_FTP: &str =
    "FTP not set: no zones or load. Set it on the Rider page.";

/// Said during the ramp test of such a rider.
pub(crate) const TESTED_WITHOUT_FTP: &str =
    "FTP not set: no zones or load. This test finds your FTP.";

/// How an interrupted ride is taken up: as it was started, or as what is chosen
/// now.
pub(crate) enum Origin {
    Prepared,
    /// With the FTP it was ridden at, if there was one, and the race as it was ridden.
    Started(Box<RideContext>, Option<Watts>, Option<ResolvedRace>),
}

/// Puts together what a ride is started with.
pub(crate) fn launch(core: &Core, origin: Origin) -> Result<Launch> {
    let (choice, place, source, intensity, overrides) = {
        let prepared = lock(&core.prepared);
        (
            prepared.choice.clone(),
            prepared.place.clone(),
            prepared.power_source,
            prepared.intensity.unwrap_or(100),
            prepared.overrides.clone(),
        )
    };
    let is_carried_on = matches!(origin, Origin::Started(..));
    let mut race = None;
    let (context, title, ftp) = match origin {
        Origin::Started(context, ftp, ridden) => {
            let title = context.workout.as_ref().map(|workout| workout.name.clone());
            if let Some(ridden) = ridden {
                // The flat road is the only one that a ride has no name for.
                let road = match road_of(core, &context)? {
                    Some(road) => road,
                    None => race::flat_lap().map_err(|error| AppError::Ride {
                        cause: None,
                        reason: error.to_string(),
                        is_passing: false,
                    })?,
                };
                race = Some((ridden, road));
            }
            let plain = if race.is_some() { RACE } else { "Free ride" };
            (*context, title.unwrap_or_else(|| plain.to_owned()), ftp)
        }
        Origin::Prepared => {
            let nothing = AppError::NotNow("Nothing is chosen yet.");
            let choice = choice.ok_or(nothing)?;
            let gone = AppError::NotNow("What was chosen is not there any more.");
            let meaning = meaning(core, &choice, &place)?.ok_or(gone)?;
            if choice.is_race() {
                race = Some(race_setup::ready(core)?);
            }
            (meaning.context, meaning.title, overrides.ftp_w.map(Watts))
        }
    };
    let on = core.store.read(|reader| {
        let settings = (
            reader.setting(&POWER_MATCHING)?,
            reader.setting(&AUTO_PAUSE)?,
            reader.setting(&POWER_SOURCE)?,
            reader.setting(&GRADIENT_FELT)?,
        );
        let gears = GearsConfig {
            mode: match reader.setting(&SHIFTING_MODE)?.as_str() {
                "manual" => ShiftMode::Manual,
                _ => ShiftMode::Synchro,
            },
            ..GearsConfig::default()
        };
        let gears = (gears, reader.setting(&VIRTUAL_GEARS)?);
        let by_time = reader.setting(&ZONE_BAR)? == "time";
        Ok((
            core.rider(reader),
            default_bike(reader),
            settings,
            gears,
            by_time,
        ))
    })?;
    let (rider, bike, settings, (gears, has_gears), zone_bar_by_time) = on;
    let (matching, auto_pause, default_source, felt) = settings;
    let rider = rider?;
    let today = rider.profile.on(rider.today);
    let protocol = context.workout.as_ref().and_then(FtpProtocol::of);
    let known = if is_carried_on {
        // One he has set since is not that of this ride.
        ftp
    } else {
        ftp.or_else(|| today.ftp_indoors())
    };
    // The ramp without one is ridden by a stand-in, which gives the orders and nothing else.
    let stand_in = protocol
        .and_then(FtpProtocol::assumed_ftp)
        .filter(|_| known.is_none());
    let ftp = known.or(stand_in);
    let has_gears = overrides.gears.unwrap_or(has_gears);
    let base = &core.options.ride;
    let mut config = RideConfig {
        matching: overrides.matching.unwrap_or(base.matching && matching),
        weight_kg: overrides
            .weight_kg
            .or_else(|| today.weight_kg.map(|kg| kg as f32)),
        ftp,
        is_ftp_assumed: stand_in.is_some(),
        zones: today.power_zones,
        gears: has_gears.then_some(gears),
        shelter: PlayedShelter::new(overrides.shelter.iter().copied()),
        ..base.clone()
    };
    config.resistance.gradient_share *= felt as f32 / 100.0;
    if !overrides.auto_pause.unwrap_or(auto_pause) {
        config.auto_pause = None;
    }
    if protocol.is_some_and(|protocol| protocol.gives_up().is_some()) {
        // Legs that stop are how it ends.
        config.auto_pause = config.auto_pause.or(Some(Duration::from_secs(2)));
    }
    if let Some(bike) = bike? {
        config.riding = bike.data.riding_parameters(0.0);
        config.equipment_kg = bike.data.mass_kg;
        if let Some(gears) = &mut config.gears {
            fit_gears(gears, &bike.data);
        }
        // Without the rider's mass there is still one to move.
        config.riding.mass += coach_core::physics::DEFAULT_RIDER_MASS;
    }
    let is_race = race.is_some();
    let (mode, course) = match race {
        Some((race, road)) => (RideMode::race(race, Arc::clone(&road.course)), Some(road)),
        None => {
            let course = road_of(core, &context)?;
            (mode(&context, ftp, course.as_ref())?, course)
        }
    };
    let source = source.unwrap_or_else(|| PowerSource::from_setting(&default_source));
    Ok(Launch {
        roles: roles(core, source, overrides.power_reference.as_deref())?,
        mode,
        config,
        title: match (&course, context.resistance) {
            // Carried on, it has only what was noted.
            (Some(course), Resistance::Course)
                if is_carried_on && context.course.is_some() && !is_race =>
            {
                course.view.name.clone()
            }
            _ => title,
        },
        course,
        context,
        intensity,
        protocol,
        rider: today,
        zone_bar_by_time,
    })
}

fn mode(context: &RideContext, ftp: Option<Watts>, course: Option<&Loaded>) -> Result<RideMode> {
    let cannot = |why: String| AppError::NotReady(vec![format!("It cannot be ridden: {why}.")]);
    let mode = match (context.resistance, &context.workout) {
        (Resistance::Workout, Some(workout)) => {
            let ftp = ftp.ok_or_else(|| AppError::NotReady(vec![NO_FTP.to_owned()]))?;
            let workout = resolve(workout, ftp).map_err(|error| cannot(error.to_string()))?;
            RideMode::workout(workout)
        }
        (Resistance::Workout, None) => return Err(cannot("its workout is not known".to_owned())),
        (Resistance::Slope(slope), _) => RideMode::slope(GradePercent(slope)),
        (Resistance::Level(level), _) => RideMode::level(ResistanceLevel::percent(level)),
        (Resistance::Course, _) => {
            let course = course.ok_or_else(|| cannot("its course is not known".to_owned()))?;
            return Ok(RideMode::route(Arc::clone(&course.course)));
        }
    };
    Ok(match course {
        Some(course) => mode.along(Arc::clone(&course.course)),
        None => mode,
    })
}

fn roles(core: &Core, source: PowerSource, reference: Option<&str>) -> Result<Roles> {
    let states = Arc::clone(&core.hub.states().borrow());
    let mut roles = Roles::of(&states);
    if let Some(address) = reference {
        let state = crate::devices::state_of(core, address)?;
        roles.power_reference = Some(state.source);
    } else if let Some(device) = power_device(&states, source) {
        roles.power_reference = Some(device.source);
    }
    Ok(roles)
}

impl App {
    /// Before the ride: what is chosen, and whether it can start.
    #[must_use]
    pub fn preparation(&self) -> Watch<PreparationState> {
        self.core().states.preparation.watch()
    }

    /// Chooses what to ride, with the usual power source, at 100 %.
    /// Its devices are tried at once.
    pub fn choose(&self, choice: RideChoice) -> Reply<()> {
        self.choose_at(choice, None)
    }

    /// The same, and where it goes in the same step, as [`choose_place`](Self::choose_place)
    /// would; `None` keeps the place.
    pub fn choose_at(&self, choice: RideChoice, place: Option<Place>) -> Reply<()> {
        self.core().hub.try_now();
        self.prepare(move |prepared| {
            if let Some(place) = place {
                prepared.place = place;
                prepared.was_removed = false;
            }
            prepared.choice = Some(choice);
            prepared.power_source = None;
            prepared.intensity = None;
            prepared.failure = None;
        })
    }

    /// Chooses where to ride.
    pub fn choose_place(&self, place: Place) -> Reply<()> {
        self.prepare(move |prepared| {
            prepared.place = place;
            prepared.was_removed = false;
        })
    }

    /// The worlds and routes to choose from, while they are looked at.
    #[must_use]
    pub fn route_picker(&self) -> Watch<RoutePickerState> {
        self.core().states.route_picker.watch()
    }

    /// Shows the worlds and routes to choose from, with their previews, until
    /// [`close_routes`](Self::close_routes).
    pub fn open_routes(&self) -> Reply<()> {
        self.look_at_routes(true)
    }

    /// Puts them away again.
    pub fn close_routes(&self) -> Reply<()> {
        self.look_at_routes(false)
    }

    fn look_at_routes(&self, is_open: bool) -> Reply<()> {
        self.submit(move |core| {
            core.looks().routes = is_open;
            if !is_open {
                // The page before the ride may show that of the chosen route.
                let chosen = routes::chosen(core)?.map(|chosen| chosen.route_id);
                maps::close_unless(core, chosen.as_deref());
            }
            routes::show(core);
            Ok(())
        })
    }

    /// Chooses the route to ride along and the world it goes through, by the identifiers
    /// they have in [`RoutePickerState`]. A course that was chosen as the ride
    /// itself gives way to a free ride along the new route.
    pub fn choose_route(&self, world_id: Option<String>, route_id: String) -> Reply<()> {
        self.submit(move |core| {
            let place = routes::find(core, world_id.as_deref(), &route_id)?;
            {
                let mut prepared = lock(&core.prepared);
                prepared.place = place;
                prepared.was_removed = false;
                if matches!(prepared.choice, Some(RideChoice::Course(_))) {
                    prepared.choice = Some(RideChoice::Free);
                }
            }
            refresh(core);
            Ok(())
        })
    }

    /// Chooses whose power counts in the next ride.
    pub fn choose_power_source(&self, source: PowerSource) -> Reply<()> {
        self.prepare(move |prepared| prepared.power_source = Some(source))
    }

    /// Makes the workout harder or easier before it starts, in percent of its
    /// targets, from 50 to 150.
    pub fn choose_intensity(&self, percent: u16) -> Reply<()> {
        let percent = percent.clamp(*INTENSITIES.start(), *INTENSITIES.end());
        self.prepare(move |prepared| prepared.intensity = Some(percent))
    }

    /// Replaces the profile's figures and the settings for the rides of this run,
    /// for development tools.
    pub fn override_ride(&self, overrides: RideOverrides) -> Reply<()> {
        self.submit(move |core| {
            overrides.check()?;
            lock(&core.prepared).overrides = overrides;
            refresh(core);
            Ok(())
        })
    }

    fn prepare(&self, change: impl FnOnce(&mut Prepared) + Send + 'static) -> Reply<()> {
        self.submit(move |core| {
            change(&mut lock(&core.prepared));
            refresh(core);
            Ok(())
        })
    }
}

/// Notes why a start failed, for the screen.
pub(crate) fn failed(core: &Core, why: Option<String>) {
    lock(&core.prepared).failure = why;
    show(core);
}

/// The virtual gears of this bicycle.
fn fit_gears(gears: &mut GearsConfig, bike: &Bike) {
    gears.circumference = f64::from(bike.wheel_circumference_mm) / 1000.0;
    if let Some(gearing) = &bike.gearing {
        gears.gearing = gearing.clone();
    }
}
