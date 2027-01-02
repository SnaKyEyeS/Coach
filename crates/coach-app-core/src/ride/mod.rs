//! The ride: started from what was prepared, shown as it happens (`drawn`), and
//! brought home at the end (`home`). Between rides nothing is left on the trainer
//! (`trainer`).

mod awake;
mod curve;
mod drawn;
mod graph;
mod home;
mod lead_car;
mod offers;
mod race;
mod road;
mod spare;
pub(crate) mod thread;
mod trainer;
mod workout;

use std::ops::Range;
use std::sync::Arc;
use std::sync::atomic::Ordering;
use std::time::Duration;

use coach_core::gears::ShiftMode;
use coach_core::model::{Id, PlannedSession, Ride};
use coach_core::race::resolve::ResolvedRace;
use coach_core::units::Watts;
use coach_devices::control::Load;
use coach_record::store::RideDir;
use coach_session::{
    Backlog, Beginning, Commands, Missing, PauseCause, Refusal, ResumeError, Resumption,
    RideCommand, RideSnapshot, RideState, Session, Setup, StartError, Verdict,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedMutexGuard, mpsc, oneshot, watch};

pub(crate) use spare::{in_hand, would_touch, write_sparing};

use crate::app::{App, Core, lock};
use crate::context::RideContext;
use crate::course::{Ahead, CourseView};
use crate::error::{AppError, Result};
use crate::ftp_test::FtpProtocol;
use crate::offer::Offer;
use crate::plain;
use crate::prepare::{self, KindWord, Launch, Origin, PowerSource, RideKind};
use crate::preview::ZoneTime;
use crate::reply::{Reply, Watch};
use crate::view::adherence::Adherence;
use crate::view::strip::{Block, ZoneNumber};
use crate::view::zone_bar::Segment;
use crate::wire::Span;

use awake::Awake;
use drawn::{Stage, Turn};
use home::bring_home;

pub use curve::RideCurve;
pub use graph::{GraphReason, GraphShows, RideGraph};
pub(crate) use home::{finish_what_was_left, keep, take_in};
pub use lead_car::{LiveCar, LivePace, PaceWord};
pub use race::{
    DistanceMark, FieldRider, LiveGroup, LiveNews, LiveNotice, LiveRace, LiveWheel, NameTag,
    RaceFieldState, RaceNews, RaceNewsKind, RaceNoticeKind, RaceResultLine, RaceStageWord, Racer,
    RankChange, RideRace, RideRaceState, StanceWord,
};
pub(crate) use race::{as_ridden, placing_text, race_text};
pub use road::{ClimbStage, ClimbStretch, LiveClimb, LiveRoad, Profile, RideRoad, RoadClimb};
pub use trainer::ReleaseOffer;
pub(crate) use trainer::{free_as_soon_as_it_is_there, release_offer};
pub use workout::{RideSet, RideStep, RideWorkout};

/// Where the ride is.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RideStage {
    /// There is none.
    #[default]
    Idle,
    /// It is being started.
    Starting,
    /// It is ridden, or waits for the first pedal stroke: see
    /// [`App::ride_setup`] and [`App::live_ride`].
    Riding,
    /// It is over: it is being saved and the trainer released.
    Ending,
    /// It is over and everything is done.
    Over(Arc<RideEnd>),
}

impl RideStage {
    /// Whether a ride occupies the devices.
    #[must_use]
    pub fn is_active(&self) -> bool {
        matches!(self, Self::Starting | Self::Riding | Self::Ending)
    }
}

/// Where the ride is, in a word, and how it ended.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideStageState {
    /// Where it is.
    pub stage: StageWord,
    /// How it ended; none before that.
    pub over: Option<Arc<RideEnd>>,
}

/// Where the ride is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StageWord {
    /// There is none.
    #[default]
    Idle,
    /// It is being started.
    Starting,
    /// It is ridden, or waits for the first pedal stroke.
    Riding,
    /// It is over: it is being saved and the trainer released.
    Ending,
    /// It is over and everything is done.
    Over,
}

/// What became of a ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RideResult {
    /// It is saved.
    Saved,
    /// It is saved, and its FIT file could not be made.
    SavedWithoutFile,
    /// It is recorded and not in the calendar yet.
    NotInCalendar,
    /// It could not be saved. Its recording is safe.
    #[default]
    NotSaved,
    /// The rider has discarded it.
    Discarded,
    /// He has discarded it, and its files could not be deleted.
    NotDeleted,
    /// Nothing of it was worth keeping.
    NotKept,
}

/// What became of the trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainerState {
    /// It was released.
    Released,
    /// It was not held.
    WasFree,
    /// It may still hold a load.
    NotReleased,
}

/// How a ride ended.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideEnd {
    /// The ride, if it was kept: [`App::review`] shows it.
    pub ride: Option<Id<Ride>>,
    /// The path of its directory, if there is one.
    pub directory: Option<String>,
    /// What became of the trainer.
    pub trainer: TrainerEnd,
    /// What went wrong, the most important first. Also among the notices.
    pub problems: Vec<String>,
    /// Why there is no ride, in a sentence, if the rider did not discard it: it ended
    /// within its first second. Also among the notices.
    pub nothing_kept: Option<String>,
    /// What became of the ride, in two words: "Ride saved".
    pub title: String,
    /// What to do about the trainer, if it may still hold a load.
    pub trainer_warning: Option<String>,
    /// What became of the ride, in a word.
    pub result: RideResult,
    /// That in words: "Ride saved".
    pub result_text: String,
    /// The path of its directory, if there is one.
    pub directory_path: Option<String>,
    /// What became of the trainer, in a word.
    pub trainer_state: TrainerState,
    /// What can be done now: make the file that is missing.
    pub offers: Vec<Offer>,
}

/// What became of the trainer at the end of a ride.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TrainerEnd {
    /// It was released, in this way.
    ReleasedBy(String),
    /// It was not held.
    WasFree,
    /// It could not be told, and may still hold a load.
    NotReleased,
}

/// What of the ride changes only with what the rider does and with the steps of its
/// workout; nothing without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideSetupState {
    /// The ride.
    pub ride: Option<RideSetup>,
}

/// What the ride screen draws, but for the numbers. It is told again when a step begins,
/// the rider changes something, or the ride pauses.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSetup {
    /// Its name.
    pub title: String,
    /// What kind it is.
    pub kind: RideKind,
    /// The same in a word.
    pub ride_kind: KindWord,
    /// The FTP test it is; none if it is none.
    pub protocol: Option<FtpProtocol>,
    /// The rider's FTP in this ride; none if it is not known.
    pub ftp_w: Option<i16>,
    /// What is missing without it, and what to do: in the place of the zones. None if
    /// it is known.
    pub no_ftp_text: Option<String>,
    /// Its workout as it is now, if it has one.
    pub workout: Option<RideWorkout>,
    /// What the rider can do now.
    pub offers: Vec<Offer>,
    /// What to ask him once before the ride is ended now, above the offers `save` and
    /// `discard`.
    pub end_question: EndQuestion,
    /// Whether the offer `skip` ends the ride and saves it, as on the last step: then the
    /// same is asked before it is sent, and saving means to send it.
    pub skip_ends_ride: bool,
    /// As `workout.length`.
    pub planned: Option<Span>,
    /// That as it is said after the time ridden: "of 1 h 05".
    pub planned_of_text: Option<String>,
    /// As `workout.steps`: the strip, a block for each step; empty without one.
    pub strip: Arc<[Block]>,
    /// As `workout.steps`: their names.
    pub steps: Vec<String>,
    /// The zone bar: the rider's zones on a scale of power. Empty without an FTP.
    pub zone_bar: Vec<Segment>,
    /// Whether the bar starts as the time in each zone instead: the setting "Zone bar" as
    /// it was when the ride started. A click on the bar switches it for this ride.
    pub zone_bar_by_time: bool,
    /// The course, if it goes along one.
    pub course: Option<Arc<CourseView>>,
    /// The virtual world, by its name.
    pub world: Option<String>,
}

/// The question before a ride is ended.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct EndQuestion {
    /// The question itself: "End the ride?".
    pub title: String,
    /// What saving it now means.
    pub explanation: String,
}

/// The road of the ride; nothing without a ride, or without a road.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideRoadState {
    /// The road.
    pub road: Option<Arc<RideRoad>>,
}

/// What was ridden so far, for the graph; nothing without a ride.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideCurveState {
    /// The ride.
    pub ride: Option<RideCurve>,
}

/// The ride as it is now; nothing without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LiveRideState {
    /// The ride.
    pub ride: Option<LiveRide>,
}

/// Whether the ride advances.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Progress {
    /// It waits for the first pedal stroke.
    Ready,
    /// The timer runs.
    Riding,
    /// The rider asked for a pause, and ends it.
    Paused,
    /// The legs stopped; pedalling goes on with it.
    PausedNotPedalling,
    /// The trainer is lost; its return and pedalling go on with it.
    PausedTrainerLost,
    /// In a race no meter tells the power any more; one that does and pedalling go on with it.
    PausedPowerLost,
    /// The computer slept; pedalling goes on with it.
    PausedSlept,
    /// The last step is done.
    Finished,
}

impl Progress {
    /// Why the ride does not advance and how it goes on, for the middle of the screen; none
    /// while it does. `missing` is what a sleep has left behind.
    #[must_use]
    pub fn standstill(self, missing: Missing) -> Option<AlertText> {
        let (title, explanation) = match self {
            Self::Riding => return None,
            Self::Ready => ("Start pedalling", "The clock starts when you pedal."),
            Self::Paused => ("Paused", "The clock waits until you carry on."),
            Self::PausedNotPedalling => ("Paused", "Pedal to carry on."),
            Self::PausedTrainerLost => ("Paused", "Trainer lost. Waiting for it."),
            Self::PausedPowerLost => (
                "Paused",
                "No power. Turn the cranks to wake the power meter.",
            ),
            Self::PausedSlept => (
                "Paused",
                if missing.trainer {
                    "The computer slept. Waiting for the trainer."
                } else {
                    "The computer slept. Pedal to carry on."
                },
            ),
            Self::Finished => ("Workout finished", "Save the ride, or discard it."),
        };
        Some(AlertText::new(title, explanation))
    }

    /// The same in a race, where all the others wait as well. Not in a pause after everybody is
    /// home.
    #[must_use]
    pub fn standstill_of_race(self, missing: Missing) -> Option<AlertText> {
        let (title, explanation) = match self {
            Self::Riding => return None,
            Self::Ready => ("Start pedalling", "The race starts when you pedal."),
            Self::Paused => ("Race paused", "Everybody waits until you carry on."),
            Self::PausedNotPedalling => ("Race paused", "Everybody waits. Pedal to carry on."),
            Self::PausedTrainerLost => (
                "Race paused",
                "Trainer lost. The race resumes when it is back.",
            ),
            Self::PausedPowerLost => (
                "Race paused",
                "No power. Turn the cranks: the race resumes when you pedal.",
            ),
            Self::PausedSlept => (
                "Race paused",
                match (missing.trainer, missing.power) {
                    (false, false) => "The computer slept. Pedal to carry on.",
                    (true, false) => "The computer slept. Waiting for the trainer.",
                    (false, true) => "The computer slept. Turn the cranks to wake the power meter.",
                    (true, true) => {
                        "The computer slept. Waiting for the trainer and the power meter: turn the cranks."
                    }
                },
            ),
            Self::Finished => ("Race over", "Save the ride, or discard it."),
        };
        Some(AlertText::new(title, explanation))
    }

    /// Whether it is a pause, whatever the reason.
    #[must_use]
    pub fn is_paused(self) -> bool {
        matches!(
            self,
            Self::Paused
                | Self::PausedNotPedalling
                | Self::PausedTrainerLost
                | Self::PausedPowerLost
                | Self::PausedSlept
        )
    }
}

/// What has stopped the clock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PauseWord {
    /// The rider asked for it.
    Asked,
    /// Nobody pedals.
    NotPedalling,
    /// The trainer is lost.
    TrainerLost,
    /// No meter tells the power, in a race.
    PowerLost,
    /// The computer slept.
    Slept,
}

/// What a trainer holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum HeldWord {
    /// A power.
    Power,
    /// A slope.
    Slope,
    /// A fixed brake.
    Level,
}

/// How the power compares with the target.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AdherenceWord {
    /// Close enough.
    OnTarget,
    /// Short of it.
    Under,
    /// Over it.
    Over,
}

/// What the matching of trainer and power meter does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MatchingWord {
    /// The trainer is matched to the power meter.
    On,
    /// The rider has turned it off.
    Off,
    /// The trainer is itself the reference.
    NotNeeded,
}

/// Something out of the ordinary that lasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertText {
    /// In a few words.
    pub title: String,
    /// What it means, and what to do about it.
    pub explanation: String,
    /// Both in a line: "Paused. Pedal to go on."
    pub text: String,
}

impl AlertText {
    fn new(title: impl Into<String>, explanation: impl Into<String>) -> Self {
        let (title, explanation) = (title.into(), explanation.into());
        Self {
            text: format!("{}. {explanation}", title.trim_end_matches('.')),
            title,
            explanation,
        }
    }
}

/// The ride as it is now. What was not measured is not there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRide {
    /// Whether it advances.
    pub progress: Progress,
    /// Whether it is a pause, whatever the reason.
    pub is_paused: bool,
    /// Why it does not advance, in words; none while it does.
    pub standstill: Option<AlertText>,
    /// What stopped the clock, if it is a pause.
    pub pause: Option<PauseWord>,
    /// Time ridden.
    pub elapsed: Span,
    /// Time left in the workout.
    pub remaining: Option<Span>,
    /// How far along the strip of the workout it is, 0 to 1.
    pub strip_position: f32,
    /// The current step, from 0.
    pub step: Option<usize>,
    /// Which one it is, in words: "Step 3 of 8".
    pub step_text: Option<String>,
    /// Its name.
    pub step_name: Option<String>,
    /// What it asks for: "171 W · 90 % FTP".
    pub step_target: Option<String>,
    /// Time left in it.
    pub step_left: Option<Span>,
    /// Time ridden in it.
    pub step_elapsed: Option<Span>,
    /// That against its length: "4:01 of 12 min".
    pub step_done_text: Option<String>,
    /// How long it is, with what was added.
    pub step_length: Option<Span>,
    /// How much of it is done, 0 to 1.
    pub step_progress: Option<f32>,
    /// The name of the step after it.
    pub next_name: Option<String>,
    /// Its length and what it asks for: "5 min · 95 W".
    pub next_target: Option<String>,
    /// The first half of that: "5 min".
    pub next_length: Option<String>,
    /// The second: "95 W".
    pub next_aim: Option<String>,
    /// Power averaged over 3 s.
    pub power_3s_w: Option<i16>,
    /// Power of the last second.
    pub power_w: Option<i16>,
    /// Whose power that is.
    pub power_source: String,
    /// Which kind of source that is, whatever it is called.
    pub power_source_kind: PowerSource,
    /// That in a word: "Pedals", "Trainer".
    pub power_source_text: String,
    /// The same as `power_source_kind`.
    pub power_from: PowerSource,
    /// That in a word: "Pedals", "Trainer".
    pub power_from_text: String,
    /// Power according to the other meter.
    pub second_power_w: Option<i16>,
    /// Whose that is.
    pub second_power_source: Option<String>,
    /// What kind of source that is.
    pub second_power_from: Option<PowerSource>,
    /// That in a word.
    pub second_power_from_text: Option<String>,
    /// Average power of the current step.
    pub step_average_w: Option<i16>,
    /// The target, intensity applied.
    pub target_w: Option<i16>,
    /// How the power compares with it, while there are both.
    pub adherence: Option<Adherence>,
    /// That in words: "on target", "24 W under".
    pub adherence_text: Option<String>,
    /// The same in a word.
    pub adherence_state: Option<AdherenceWord>,
    /// How many watts it is away from the target; none on it.
    pub adherence_w: Option<u16>,
    /// The zone ridden in now; none while nobody pedals.
    pub power_zone: Option<ZoneNumber>,
    /// The zone of the target.
    pub target_zone: Option<ZoneNumber>,
    /// Where the power of the last 3 s is on the zone bar, 0 to 1.
    pub needle: Option<f32>,
    /// Where the target is on it. In a race, the power that holds the wheel while he holds one.
    pub target_mark: Option<f32>,
    /// The other view of the bar: the time spent in each zone so far. Empty without
    /// an FTP.
    pub zone_times: Vec<ZoneTime>,
    /// Heart rate.
    pub heart_rate: Option<u16>,
    /// The zone of that, if the rider's zones are known.
    pub heart_rate_zone: Option<ZoneNumber>,
    /// Cadence.
    pub cadence_rpm: Option<f32>,
    /// Speed.
    pub speed_kmh: Option<f32>,
    /// The same in metres per second, for whoever moves a scene with it.
    pub speed_mps: Option<f32>,
    /// That in words: "28.3 km/h".
    pub speed_text: Option<String>,
    /// The number of that, where the unit stands apart: "28.3".
    pub speed_number_text: Option<String>,
    /// Distance ridden, every lap included.
    pub distance_m: Option<f64>,
    /// That in words: "9.4 km".
    pub distance_text: Option<String>,
    /// Its number in kilometres, where the unit stands apart: "9.4".
    pub distance_number_text: Option<String>,
    /// Laps completed, on a road that begins again: in a world.
    pub lap: Option<u32>,
    /// The lap ridden now, in words: "lap 2".
    pub lap_text: Option<String>,
    /// Distance along the course in this lap.
    pub lap_distance_m: Option<f64>,
    /// Where the rider is in a world or on a route, in one line: "The Round Hill · lap 2
    /// · 470 m · 28.3 km/h · 40 m climbed". None elsewhere.
    pub place_line: Option<String>,
    /// Temperature.
    pub temperature_c: Option<f32>,
    /// Intensity of the workout.
    pub intensity_percent: u16,
    /// What the trainer holds, in words: "171 W", "3.0 %", "level 40 %". None while
    /// it is free.
    pub resistance: Option<String>,
    /// What kind of load that is.
    pub held_kind: Option<HeldWord>,
    /// How much of it, in the unit of its kind: watts, or percent.
    pub held: Option<f32>,
    /// That in words, as `resistance`.
    pub held_text: Option<String>,
    /// The virtual gear; none where there are none: in a step with a power target, too.
    pub gears: Option<LiveGears>,
    /// Whether the trainer is matched to the power meter; none where that means nothing.
    pub matching_state: Option<MatchingWord>,
    /// What it is doing, in words.
    pub matching_text: Option<String>,
    /// What the matching of trainer and power meter is doing, in words.
    pub matching: Option<String>,
    /// How far along the course it is in this lap, 0 to 1.
    pub course_position: Option<f32>,
    /// Distance to the end of the course, or of this lap.
    pub to_go_m: Option<f64>,
    /// Metres climbed on it.
    pub climbed_m: Option<f64>,
    /// Altitude on it.
    pub altitude_m: Option<f64>,
    /// Gradient there.
    pub gradient_percent: Option<f32>,
    /// The next kilometre of it.
    pub ahead: Vec<Ahead>,
    /// Where on its road the ride is; none in a ride without one.
    pub road: Option<LiveRoad>,
    /// The part of the workout or of the road that the graph shows now; none in a ride that
    /// has neither.
    pub graph: Option<RideGraph>,
    /// The rider's race; none in a ride that is none. Where the others are is in
    /// [`RaceFieldState`], what has happened in [`RideRaceState`].
    pub race: Option<Box<LiveRace>>,
    /// What the rider has to know now, the most important first.
    pub alerts: Vec<AlertText>,
}

/// The virtual gear of the ride.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LiveGears {
    /// It in words: "50 × 17".
    pub text: String,
    /// Teeth of the chainring.
    pub front: u8,
    /// Teeth of the sprocket.
    pub rear: u8,
    /// Its place in the sequence that is shifted through, 1 being the easiest. None for a
    /// combination, chosen by hand, that is not part of it.
    pub index: Option<usize>,
    /// How many gears that sequence has. None where `index` is.
    pub count: Option<usize>,
    /// Who decides on the gear.
    pub mode: ShiftingWord,
    /// That in a word: "Synchro".
    pub mode_text: String,
    /// Whether there is a harder gear to shift to: of the sequence, or in manual mode the
    /// next sprocket.
    pub can_shift_up: bool,
    /// Whether there is an easier one.
    pub can_shift_down: bool,
    /// Whether the rider can go to a larger chainring: in manual mode only.
    pub can_shift_front_up: bool,
    /// Whether he can go to a smaller one.
    pub can_shift_front_down: bool,
    /// What can be done: a harder gear, an easier one, and on a bicycle with several
    /// chainrings the way of shifting and, in manual mode, the chainring.
    pub offers: Vec<Offer>,
    /// That the trainer cannot make this gear as hard as it should be here, in a sentence.
    pub limit_text: Option<String>,
}

/// Who decides on the virtual gear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ShiftingWord {
    /// The rider, chainrings and sprockets separately.
    Manual,
    /// The rider, up and down one sequence; the chainring follows.
    Synchro,
}

/// What the rider can ask for in a ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RideAction {
    /// Start without waiting for the first pedal stroke.
    Start,
    /// Stop the timer.
    Pause,
    /// Go on.
    Resume,
    /// Start, pause or go on, whichever makes sense now.
    TogglePause,
    /// Go to the next step.
    SkipStep,
    /// Begin the step again, or go to the one before if it has just begun.
    Back,
    /// Make the step longer by so many seconds.
    ExtendStep(u32),
    /// Make the ride harder by so many steps, or easier: a step is 1 % of a workout
    /// or of the brake, or a tenth of a percent of slope.
    Harder(i16),
    /// Shift the virtual gears: up if positive. Through the sequence, or in manual mode
    /// through the sprockets.
    Shift {
        /// By so many gears.
        by: i8,
    },
    /// Go to a larger chainring, or to a smaller one if negative. In manual mode only.
    ShiftFront {
        /// 1 or -1.
        by: i8,
    },
    /// Choose who decides on the virtual gear.
    SetShifting {
        /// Who.
        mode: ShiftingWord,
    },
    /// Use the next power meter as the reference.
    SwitchPowerSource,
    /// Match the trainer to the power reference, or stop that.
    ToggleMatching,
    /// Put a note in the recording.
    Mark(String),
    /// End the ride and keep it.
    Save,
    /// End the ride and delete it.
    Discard,
}

/// The ride that occupies the devices.
pub(crate) struct Current {
    ride: Reached,
    /// The session of the calendar it is ridden for, if it is.
    session: Option<Id<PlannedSession>>,
}

/// How the ride is reached.
enum Reached {
    /// It is being started. What was asked meanwhile, in order.
    NotYet(Vec<Asked>),
    /// It is on. It hears its commands from whoever gives them, on that thread, and nobody
    /// stands in between: neither the task that shows the ride nor anything it waits for.
    On {
        commands: Commands,
        /// The ride as the session has it.
        snapshots: watch::Receiver<Arc<RideSnapshot>>,
        /// What of it is not in its journal yet.
        backlog: Backlog,
        /// To whoever shows the ride: what it was asked, for the answer comes when that shows.
        asked: mpsc::UnboundedSender<Given>,
    },
}

/// A command for the ride, and who hears what became of it.
struct Asked {
    command: RideCommand,
    answer: Verdict,
}

/// A command that the ride has been given.
struct Given {
    command: RideCommand,
    /// What the ride says to it.
    verdict: Answered,
    /// Who hears that once it shows.
    answer: Verdict,
}

type Answered = oneshot::Receiver<std::result::Result<(), Refusal>>;

impl Current {
    fn ask(&mut self, asked: Asked) {
        match &mut self.ride {
            Reached::NotYet(waiting) => waiting.push(asked),
            Reached::On {
                commands,
                asked: given,
                ..
            } => {
                let Asked { command, answer } = asked;
                let (heard, verdict) = oneshot::channel();
                // First, for the command may end the ride. Nobody shows it any more: the ride
                // hears it all the same.
                let _ = given.send(Given {
                    command: command.clone(),
                    verdict,
                    answer,
                });
                commands.give(command, heard);
            }
        }
    }

    /// The ride is there: it is told at once what was asked while it was being started.
    fn is_on(&mut self, session: &Session) -> mpsc::UnboundedReceiver<Given> {
        let (asked, given) = mpsc::unbounded_channel();
        let on = Reached::On {
            commands: session.commands(),
            snapshots: session.snapshots(),
            backlog: session.backlog(),
            asked,
        };
        if let Reached::NotYet(waiting) = std::mem::replace(&mut self.ride, on) {
            waiting.into_iter().for_each(|asked| self.ask(asked));
        }
        given
    }

    fn snapshots(&self) -> Option<&watch::Receiver<Arc<RideSnapshot>>> {
        match &self.ride {
            Reached::NotYet(_) => None,
            Reached::On { snapshots, .. } => Some(snapshots),
        }
    }
}

/// Which ride to start.
enum Begin {
    New,
    CarryOn {
        dir: RideDir,
        how: Resumption,
        as_prepared: bool,
    },
}

impl App {
    /// Where the ride is.
    ///
    /// Whoever attaches in the middle of a ride draws the ride screen from this,
    /// [`ride_setup`](Self::ride_setup) and [`live_ride`](Self::live_ride) as they
    /// are at that moment, and its chart from
    /// [`ride_curve`](Self::ride_curve). A ride does not need anybody who looks.
    #[must_use]
    pub fn ride(&self) -> Watch<RideStage> {
        self.core().states.ride.watch()
    }

    /// What of the ride changes only with its steps and with what the rider does.
    #[must_use]
    pub fn ride_setup(&self) -> Watch<RideSetupState> {
        self.core().states.ride_setup.watch()
    }

    /// The road of the ride: its profile and its climbs. It does not change.
    #[must_use]
    pub fn ride_road(&self) -> Watch<RideRoadState> {
        self.core().states.ride_road.watch()
    }

    /// What was ridden so far, for the graph and the times in the zones.
    #[must_use]
    pub fn ride_curve(&self) -> Watch<RideCurveState> {
        self.core().states.ride_curve.watch()
    }

    /// The ride as it is now: the only state that changes several times a second.
    #[must_use]
    pub fn live_ride(&self) -> Watch<LiveRideState> {
        self.core().states.live_ride.watch()
    }

    /// The race of the ride: who takes part, what has happened, who is home.
    #[must_use]
    pub fn ride_race(&self) -> Watch<RideRaceState> {
        self.core().states.ride_race.watch()
    }

    /// Where everybody in the race is, for whoever draws them.
    #[must_use]
    pub fn race_field(&self) -> Watch<RaceFieldState> {
        self.core().states.race_field.watch()
    }

    /// The ride as the session itself tells it, for development tools; `None`
    /// without one.
    #[must_use]
    pub fn session_snapshots(&self) -> Option<watch::Receiver<Arc<RideSnapshot>>> {
        lock(&self.core().ride).as_ref()?.snapshots().cloned()
    }

    /// Whether everything of the ride so far is in its journal, for tests and development
    /// tools: a crash of the app at this moment would lose nothing of it. Also without a ride;
    /// not while one is being started.
    #[must_use]
    pub fn is_ride_written(&self) -> bool {
        match lock(&self.core().ride).as_ref().map(|ride| &ride.ride) {
            None => true,
            Some(Reached::NotYet(_)) => false,
            Some(Reached::On { backlog, .. }) => backlog.is_empty(),
        }
    }

    /// Starts the ride that was prepared. It is recorded from here on and begins
    /// with the first pedal stroke. If it cannot start, everything is as it was:
    /// the devices connected, the trainer free.
    pub fn start_ride(&self) -> Reply<()> {
        self.begin(Begin::New)
    }

    /// Carries an interrupted ride on (see [`App::launched`]), as what it was
    /// started as. It waits in a pause until the rider resumes.
    pub fn carry_on(&self, directory: &str, how: Resumption) -> Reply<()> {
        self.begin(Begin::CarryOn {
            dir: self.ride_directory(directory),
            how,
            as_prepared: false,
        })
    }

    /// As [`carry_on`](Self::carry_on), but as what is prepared now, which has to
    /// be the same: for development tools, whose rides are told in full each time.
    pub fn carry_on_as_prepared(&self, directory: &str, how: Resumption) -> Reply<()> {
        self.begin(Begin::CarryOn {
            dir: self.ride_directory(directory),
            how,
            as_prepared: true,
        })
    }

    pub(crate) fn ride_directory(&self, name: &str) -> RideDir {
        RideDir::open(self.core().store.data_dir().rides().join(name))
    }

    /// Asks for something in the ride, for whoever need not know what comes of it.
    pub fn act(&self, action: RideAction) {
        self.ask(action).forget();
    }

    /// Asks for something in the ride. When the answer is there the live ride shows
    /// it. What did nothing is an error that says why, in a sentence for the rider.
    pub fn ask(&self, action: RideAction) -> Reply<()> {
        let answer = self.command(match action {
            RideAction::Start => RideCommand::Start,
            RideAction::Pause => RideCommand::Pause,
            RideAction::Resume => RideCommand::Resume,
            RideAction::TogglePause => RideCommand::TogglePause,
            RideAction::SkipStep => RideCommand::SkipStep,
            RideAction::Back => RideCommand::Back,
            RideAction::ExtendStep(s) => RideCommand::ExtendStep(Duration::from_secs(s.into())),
            RideAction::Harder(steps) => self.harder(steps),
            RideAction::Shift { by } => RideCommand::Shift(by),
            RideAction::ShiftFront { by } => RideCommand::ShiftFront(by),
            RideAction::SetShifting { mode } => RideCommand::SetShifting(match mode {
                ShiftingWord::Manual => ShiftMode::Manual,
                ShiftingWord::Synchro => ShiftMode::Synchro,
            }),
            RideAction::SwitchPowerSource => RideCommand::SwitchReference,
            RideAction::ToggleMatching => RideCommand::ToggleMatching,
            RideAction::Mark(text) => RideCommand::Mark(text),
            RideAction::Save => RideCommand::Finish,
            RideAction::Discard => RideCommand::Discard,
        });
        self.spawn(async move {
            // Not answered: there is no ride, or it has ended before.
            let verdict = answer.await.unwrap_or(Err(Refusal::RideIsOver));
            verdict.map_err(|refusal| AppError::NotNow(refusal.text()))
        })
    }

    fn command(&self, command: RideCommand) -> Answered {
        let (answer, answered) = oneshot::channel();
        if let Some(ride) = lock(&self.core().ride).as_mut() {
            ride.ask(Asked { command, answer });
        }
        answered
    }

    fn harder(&self, steps: i16) -> RideCommand {
        let resistance = raw(self.core()).and_then(|ride| ride.resistance);
        match resistance.and_then(|resistance| resistance.aim) {
            Some(Load::Road(_)) => RideCommand::AdjustSlope(f32::from(steps) / 10.0),
            Some(Load::Level(_)) => RideCommand::AdjustLevel(f32::from(steps)),
            Some(Load::Power(_)) | None => RideCommand::AdjustIntensity(steps),
        }
    }

    /// Puts the end of the last ride away.
    pub fn leave_ride(&self) {
        let core = self.core();
        if matches!(*core.states.ride.watch().latest(), RideStage::Over(_)) {
            show_stage(core, RideStage::Idle);
        }
    }

    /// Waits until no ride is on, and the last one has been brought home.
    pub(crate) async fn without_a_ride(&self) {
        let mut ride = self.ride();
        ride.until(|stage| !stage.is_active()).await;
    }

    fn begin(&self, what: Begin) -> Reply<()> {
        let core = self.core();
        {
            let mut ride = lock(&core.ride);
            if core.is_closing.load(Ordering::Relaxed) {
                return self.submit(|_| Err(AppError::Closed));
            }
            if ride.is_some() {
                return self.submit(|_| Err(AppError::NotNow("A ride is in progress.")));
            }
            *ride = Some(Current {
                ride: Reached::NotYet(Vec::new()),
                session: None,
            });
        }
        show_stage(core, RideStage::Starting);
        let app = self.clone();
        self.spawn(async move {
            let started = app.start(what).await;
            let failure = started.as_ref().err().map(ToString::to_string);
            if failure.is_some() {
                *lock(&app.core().ride) = None;
                app.core().ride_in_hand_changed();
                show_stage(app.core(), RideStage::Idle);
            }
            // The answer comes when the page says it.
            let told = app.submit(move |core| {
                prepare::failed(core, failure);
                Ok(())
            });
            let _ = told.await;
            started
        })
    }

    async fn start(&self, what: Begin) -> Result<()> {
        let core = self.core();
        let is_new = matches!(what, Begin::New);
        let (launch, beginning) = self
            .submit(move |core| {
                let (launch, beginning) = match what {
                    Begin::New => {
                        prepare::show(core);
                        let missing = &core.states.preparation.latest().missing;
                        if missing.is_empty() {
                            Ok((prepare::launch(core, Origin::Prepared)?, Beginning::New))
                        } else {
                            Err(AppError::NotReady(missing.to_vec()))
                        }
                    }
                    Begin::CarryOn {
                        dir,
                        how,
                        as_prepared,
                    } => {
                        let origin = if as_prepared {
                            Origin::Prepared
                        } else {
                            started_as(core, &dir)?
                        };
                        let beginning = Beginning::CarryOn { ride: dir, how };
                        Ok((prepare::launch(core, origin)?, beginning))
                    }
                }?;
                // Here, among the commands: none comes between this and what it forbids.
                if let Some(ride) = lock(&core.ride).as_mut() {
                    ride.session = launch.context.session;
                }
                core.ride_in_hand_changed();
                Ok((launch, beginning))
            })
            .await?;
        // Not while the trainer is being freed of what a crash has left.
        let trainer = Arc::clone(&core.trainer).lock_owned().await;
        let setup = Setup {
            beginning,
            mode: launch.mode.clone(),
            roles: launch.roles,
            config: launch.config.clone(),
            wall_clock: core.wall_clock(),
            sleep: Arc::clone(&core.options.sleep),
            store: core.store.ride_store(),
        };
        let carried_on = match &setup.beginning {
            Beginning::CarryOn { ride, .. } => Some(ride.clone()),
            Beginning::New => None,
        };
        // Beside the journal from its first moment: whatever ends the ride, it is there.
        let (this, context) = (Arc::clone(core), launch.context.clone());
        let beside = move |dir: &RideDir| {
            if let Err(error) = context.write(dir) {
                let error = this.ride_fault(Some(plain::io(&error)), &error);
                this.notice(format!(
                    "The ride could not be carried on after a crash. {error}"
                ));
            }
        };
        let session = match Session::start_beside(&core.hub, setup, beside).await {
            Err(StartError::Resume(error)) => {
                let Some(why) = why_no_race(&error, launch.race().is_some()) else {
                    return Err(StartError::Resume(error).into());
                };
                (core.options.log)(&format!("a race cannot be carried on: {error}"));
                if let Some(dir) = carried_on {
                    let told = self.submit(move |core| {
                        crate::launch::cannot_carry_on(core, &dir, why);
                        Ok(())
                    });
                    told.forget();
                }
                return Err(AppError::Conflict(why.to_owned()));
            }
            started => started?,
        };
        // The ride is on, and the trainer its own: from here on it hears the rider, whatever
        // is still to be done around it.
        if is_new && launch.intensity != 100 {
            let change = i32::from(launch.intensity) - 100;
            session.send(RideCommand::AdjustIntensity(change as i16));
        }
        let given = match lock(&core.ride).as_mut() {
            Some(ride) => ride.is_on(&session),
            // It is there until it has ended.
            None => mpsc::unbounded_channel().1,
        };
        // Not waited for.
        let dir = session.dir().clone();
        let decided = self.submit(move |core| {
            crate::launch::decided(core, &dir);
            Ok(())
        });
        decided.forget();
        let awake = core
            .options
            .keep_awake
            .then(|| Awake::during(core, session.snapshots()));
        let (app, dir) = (self.clone(), session.dir().clone());
        tokio::spawn(async move {
            let held = (trainer, awake);
            let ride = tokio::spawn(accompany(app.clone(), session, launch, given, held));
            if ride.await.is_err() {
                after_a_defect(&app, dir).await;
            }
        });
        Ok(())
    }
}

/// Why an interrupted race cannot be carried on any more, however often it is tried; none if it
/// is no race, or something else is in the way.
fn why_no_race(error: &ResumeError, is_race: bool) -> Option<&'static str> {
    match error {
        ResumeError::RaceDiffers { .. } => Some(RACE_DIFFERS),
        // The riders are those that were noted when it started: only its road can be another.
        ResumeError::DifferentRide if is_race => Some(ROAD_DIFFERS),
        _ => None,
    }
}

/// Said of an interrupted race whose road is not what it was: the others would not come out
/// where they were.
const ROAD_DIFFERS: &str =
    "The road has changed, so this race cannot go on. You can still save it.";

/// Said of an interrupted race whose journal does not lead to where it stopped.
const RACE_DIFFERS: &str = "This race cannot be resumed. You can still save it.";

/// What an interrupted ride was, from what was noted when it started.
fn started_as(core: &Core, dir: &RideDir) -> Result<Origin> {
    let context = RideContext::of(dir).ok_or(AppError::NotNow(
        "This ride cannot be resumed. You can still save it.",
    ))?;
    let journal = dir
        .read_journal()
        .map_err(|error| core.ride_fault(Some(plain::journal(&error)), &error))?;
    let ftp = Watts(journal.header().athlete.ftp_w);
    let race = journal.header().race.as_ref().map(ResolvedRace::from);
    let ftp = Some(ftp).filter(|ftp| ftp.0 > 0);
    Ok(Origin::Started(Box::new(context), ftp, race))
}

/// Shows the ride, and answers for it, until it is over; then brings it home. The ride needs
/// none of it meanwhile.
async fn accompany(
    app: App,
    session: Session,
    launch: Launch,
    mut given: mpsc::UnboundedReceiver<Given>,
    held: (OwnedMutexGuard<()>, Option<Awake>),
) {
    let core = app.core();
    let states = &core.states;
    let mut snapshots = session.snapshots();
    let stage = Stage {
        rider: launch.rider.clone(),
        course: launch.course.clone(),
    };
    states.ride_road.publish(RideRoadState {
        road: stage.road(&launch).map(Arc::new),
    });
    let aim = launch.protocol.and_then(FtpProtocol::aim);
    let mut set_up_for = None;
    let mut told = None;
    let mut graph = graph::Graph::default();
    let mut teller = launch.race().map(race::Teller::new);
    let mut was_discarded = false;
    let mut verdict = None;
    let gives_up = launch.protocol.and_then(|protocol| protocol.gives_up());
    loop {
        let snapshot = Arc::clone(&snapshots.borrow_and_update());
        if let Some(step) = gives_up.as_ref().and_then(|test| given_up(test, &snapshot)) {
            session.send(RideCommand::SkipTo(step));
        }
        let turn = Turn::of(&snapshot);
        if set_up_for.as_ref() != Some(&turn) {
            states.ride_setup.publish(RideSetupState {
                ride: Some(stage.setup(&launch, &snapshot)),
            });
            set_up_for = Some(turn);
        }
        let now = curve::Told::of(&snapshot, aim);
        if told.as_ref() != Some(&now) {
            states.ride_curve.publish(RideCurveState {
                ride: Some(curve::curve(&snapshot, aim)),
            });
            told = Some(now);
        }
        let race = snapshot.race.as_deref().zip(teller.as_mut());
        let race = race.map(|(race, teller)| {
            if let Some(news) = teller.news(race) {
                states.ride_race.publish(RideRaceState {
                    race: Some(Box::new(news)),
                });
            }
            states.race_field.publish(teller.field(&snapshot, race));
            Box::new(teller.live(&snapshot, race))
        });
        states.live_ride.publish(LiveRideState {
            ride: Some(LiveRide {
                race,
                ..stage.live(&snapshot, &mut graph)
            }),
        });
        // Last: who sees it finds the other two.
        show_stage(core, RideStage::Riding);
        // Whoever has the answer sees the effect.
        if let Some((answer, result)) = verdict.take() {
            let answer: Verdict = answer;
            // Nobody has to look.
            let _ = answer.send(result);
        }
        tokio::select! {
            biased;
            // The other end is in the core, which this task keeps alive.
            Some(Given { command, verdict: said, answer }) = given.recv() => {
                #[cfg(test)]
                assert!(command != tests::DEFECT(), "asked for by a test");
                was_discarded |= matches!(command, RideCommand::Discard);
                // The session answers at once: it waits for nothing. Not answered: the ride has
                // ended before it.
                let said = said.await.unwrap_or(Err(Refusal::RideIsOver));
                verdict = Some((answer, said));
            }
            changed = snapshots.changed() => if changed.is_err() { break },
        }
    }
    show_stage(core, RideStage::Ending);
    let dir = session.dir().clone();
    let outcome = session.outcome().await;
    drop(held);
    let end = app.submit(move |core| {
        let context = &launch.context;
        Ok(bring_home(core, outcome, &dir, context, was_discarded))
    });
    // Told only when every state has it.
    let stage = match end.await {
        Ok(end) => RideStage::Over(Arc::new(end)),
        // A defect while saving: the recording is there, and found at the next
        // launch.
        Err(_) => {
            core.urgent("Not saved yet: offered again at the next start.");
            RideStage::Idle
        }
    };
    let measured = Arc::clone(core);
    tokio::task::spawn_blocking(move || measured.measure_data());
    has_ended(core, stage);
}

/// What accompanied the ride has died of a defect. The session, which nobody holds any
/// more, then ends the ride and releases the trainer by itself; what is left is to
/// keep the ride and to be ready for the next.
async fn after_a_defect(app: &App, dir: RideDir) {
    const LOOK: Duration = Duration::from_millis(250);
    /// Longer than the session takes to close the journal and make the FIT file.
    const PATIENCE: Duration = Duration::from_secs(30);
    let core = app.core();
    show_stage(core, RideStage::Ending);
    // In real time: that is a thread's work, not a task's.
    let started = std::time::Instant::now();
    // Without a journal there was no ride.
    let is_at_work = |dir: RideDir| {
        dir.is_being_recorded()
            .is_ok_and(|is_being_recorded| is_being_recorded || !dir.state().exported)
    };
    while started.elapsed() < PATIENCE {
        let dir = dir.clone();
        let looked = tokio::task::spawn_blocking(move || is_at_work(dir));
        if !looked.await.unwrap_or(false) {
            break;
        }
        tokio::time::sleep(LOOK).await;
    }
    let kept = app.submit(move |core| {
        let kept = keep(core, &dir);
        if kept.is_err() {
            crate::launch::offer(core, &dir);
        }
        kept
    });
    core.urgent(match kept.await {
        Ok(_) => "Coach crashed and ended the ride. It is saved.".to_owned(),
        Err(error) => format!("Coach had a defect and ended the ride. {error}"),
    });
    has_ended(core, RideStage::Idle);
    // Nobody has heard whether the trainer took its release.
    for debt in core.hub.debts().all() {
        tokio::spawn(free_as_soon_as_it_is_there(
            Arc::downgrade(core),
            debt.address,
        ));
    }
}

/// Shows where the ride is.
fn show_stage(core: &Core, stage: RideStage) {
    let (word, over) = match &stage {
        RideStage::Idle => (StageWord::Idle, None),
        RideStage::Starting => (StageWord::Starting, None),
        RideStage::Riding => (StageWord::Riding, None),
        RideStage::Ending => (StageWord::Ending, None),
        RideStage::Over(end) => (StageWord::Over, Some(Arc::clone(end))),
    };
    let state = RideStageState { stage: word, over };
    core.states.ride_stage.publish(state);
    core.states.ride.publish(stage);
}

/// Nothing of the ride is shown any more, and another can begin.
fn has_ended(core: &Arc<Core>, stage: RideStage) {
    *lock(&core.ride) = None;
    // The trainer is nobody's now, and can be offered a release: no device says so.
    crate::devices::have_shown(core);
    core.ride_in_hand_changed();
    core.states.ride_setup.publish(RideSetupState::default());
    core.states.ride_curve.publish(RideCurveState::default());
    core.states.ride_road.publish(RideRoadState::default());
    core.states.live_ride.publish(LiveRideState::default());
    core.states.ride_race.publish(RideRaceState::default());
    core.states.race_field.publish(RaceFieldState::default());
    show_stage(core, stage);
}

/// The ride as the session has it now.
fn raw(core: &Core) -> Option<Arc<RideSnapshot>> {
    let ride = lock(&core.ride);
    let snapshots = ride.as_ref()?.snapshots()?;
    Some(Arc::clone(&snapshots.borrow()))
}

/// Where on its road the ride is, in metres from the beginning of the course, every lap counted:
/// what profile, map and graph go by. In a race that is not the distance ridden, for the riders
/// line up along the road.
fn on_the_road(ride: &RideSnapshot) -> f64 {
    let raced = ride.race.as_ref().map(|race| race.place);
    raced.or(ride.distance).unwrap_or_default().0
}

/// The step to go to if the rider has given up the test.
fn given_up((steps, next): &(Range<usize>, usize), ride: &RideSnapshot) -> Option<usize> {
    let has_stopped = ride.state == RideState::Paused(PauseCause::NotPedalling);
    let is_within = ride.step.is_some_and(|step| steps.contains(&step.index));
    (has_stopped && is_within).then_some(*next)
}

#[cfg(test)]
#[expect(clippy::unwrap_used, clippy::panic, reason = "tests")]
mod tests {
    use coach_core::model::ProfileValue;
    use coach_devices::transport::sim::SimTransport;

    use super::*;
    use crate::prepare::RideChoice;
    use crate::{DataDir, DeviceSource, Options};

    /// The command at which whatever accompanies the ride dies.
    pub(super) const DEFECT: fn() -> RideCommand = || RideCommand::Mark("a defect".to_owned());

    #[tokio::test(start_paused = true)]
    async fn a_defect_costs_neither_the_ride_nor_the_next_one() {
        let root = tempfile::tempdir().unwrap();
        let sim = SimTransport::new(3);
        let source = DeviceSource::Other(Arc::new(sim.clone()));
        let app = App::attach(Options::new(DataDir::at(root.path()), source)).unwrap();
        for figure in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
            app.set_figure(figure, None).await.unwrap();
        }
        app.search_devices().await.unwrap();
        let mut devices = app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        for device in found.unwrap().nearby.iter() {
            app.remember_device(&*device.address).await.unwrap();
        }
        tokio::time::sleep(Duration::from_secs(5)).await;
        let mut stage = app.ride();
        for rides in 1..=2 {
            app.choose(RideChoice::Slope(3.0)).await.unwrap();
            app.start_ride().await.unwrap();
            tokio::time::sleep(Duration::from_secs(60)).await;
            assert!(sim.load().is_some());
            drop(app.command(DEFECT()));
            let over = async {
                stage.until(|stage| *stage != RideStage::Riding).await;
                stage.until(|stage| !stage.is_active()).await;
            };
            // The simulated time runs ahead of the thread that writes the journal.
            let limit = Duration::from_secs(30 * 24 * 3600);
            assert!(tokio::time::timeout(limit, over).await.is_ok());
            assert_eq!(*stage.latest(), RideStage::Idle);
            tokio::time::sleep(Duration::from_secs(5)).await;
            assert_eq!(sim.load(), None);
            let known = app.store().read(|r| r.all::<Ride>()).unwrap();
            assert_eq!(known.len(), rides);
            let notices = app.notices().latest();
            assert!(notices.notices[0].text.contains("It is saved"));
        }
        app.close().await;
    }

    /// On the thread that the host gives it: another task that dies there takes nothing with
    /// it, and when what shows the ride dies, the ride ends, frees the trainer and is kept, and
    /// the next one starts. In real time, which is the thread's.
    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn a_defect_on_the_rides_own_thread_costs_neither() {
        let soon = Duration::from_secs(20);
        let root = tempfile::tempdir().unwrap();
        let sim = SimTransport::new(3);
        let source = DeviceSource::Other(Arc::new(sim.clone()));
        let rides = crate::RideThread::start().unwrap();
        let mut options = Options::new(DataDir::at(root.path()), source);
        options.rides = Some(rides.handle().clone());
        let app = App::attach(options).unwrap();
        for figure in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
            app.set_figure(figure, None).await.unwrap();
        }
        app.search_devices().await.unwrap();
        let mut devices = app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        for device in found.unwrap().nearby.iter() {
            app.remember_device(&*device.address).await.unwrap();
        }
        let mut states = app.hub().states();
        let is_there =
            |s: &coach_devices::hub::DeviceState| s.link == coach_devices::hub::Link::Connected;
        let all = states.wait_for(|states| states.iter().all(is_there));
        drop(all.await.unwrap());
        app.choose(RideChoice::Slope(3.0)).await.unwrap();
        for kept in 1..=2 {
            app.start_ride().await.unwrap();
            let mut live = app.live_ride();
            let died = rides
                .handle()
                .spawn(async { panic!("asked for by a test") });
            assert!(died.await.is_err());
            let ridden = live.until(|state| {
                let ride = state.ride.as_ref();
                ride.is_some_and(|ride| ride.elapsed.time() >= Duration::from_secs(2))
            });
            tokio::time::timeout(soon, ridden).await.unwrap().unwrap();
            assert!(sim.load().is_some());
            drop(app.command(DEFECT()));
            let mut stage = app.ride();
            let over = async {
                stage.until(|stage| *stage != RideStage::Riding).await;
                stage.until(|stage| !stage.is_active()).await;
            };
            tokio::time::timeout(soon, over).await.unwrap();
            assert_eq!(sim.load(), None);
            let known = app.store().read(|r| r.all::<Ride>()).unwrap();
            assert_eq!(known.len(), kept);
        }
        app.close().await;
    }
}
