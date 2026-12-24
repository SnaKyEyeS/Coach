//! The ride: started from what was prepared, shown as it happens, and brought
//! home at the end.

use std::ops::Range;
use std::sync::Arc;
use std::time::Duration;

use coach_core::model::{Id, Ride, RiderOn, SessionStatus};
use coach_core::units::Watts;
use coach_devices::control::{Load, Released};
use coach_record::store::RideDir;
use coach_session::{
    Beginning, KeepAwake, Outcome, PauseCause, Resumption, RideCommand, RideSnapshot, RideState,
    Session, Setup, StepTarget,
};
use serde::{Deserialize, Serialize};
use tokio::sync::{OwnedMutexGuard, mpsc, watch};

use crate::app::{App, Core, lock};
use crate::calendar::fulfil;
use crate::context::{CourseChoice, RideContext};
use crate::course::{Ahead, CourseView, Loaded, ahead};
use crate::error::{AppError, Result};
use crate::prepare::{self, Launch, Origin, RideKind};
use crate::preview::{ZoneTime, zone_times};
use crate::reply::{Reply, Watch};
use crate::rider::zone_reference;
use crate::view::adherence::{Adherence, adherence};
use crate::view::format::length;
use crate::view::strip::{Block, Stretch, ZoneNumber, blocks, power_zone};
use crate::view::zone_bar::{Segment, position, segments};
use crate::wire::Span;
use crate::{measure, proposals, review};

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

/// What of the ride does not change while it is ridden; nothing without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideSetupState {
    /// The ride.
    pub ride: Option<RideSetup>,
}

/// What the ride screen draws once.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSetup {
    /// Its name.
    pub title: String,
    /// What kind it is.
    pub kind: RideKind,
    /// The rider's FTP in this ride.
    pub ftp_w: i16,
    /// The length of its workout, if it has one.
    pub planned: Option<Span>,
    /// The strip of the workout, a block for each step; empty without one.
    pub strip: Arc<[Block]>,
    /// The names of the steps, as the rider counts them.
    pub steps: Vec<String>,
    /// The zone bar: the rider's zones on a scale of power.
    pub zone_bar: Vec<Segment>,
    /// The course, if it goes along one.
    pub course: Option<Arc<CourseView>>,
    /// The virtual world, by its name.
    pub world: Option<String>,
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
    /// The last step is done.
    Finished,
}

/// Something out of the ordinary that lasts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AlertText {
    /// In a few words.
    pub title: String,
    /// What it means, and what to do about it.
    pub explanation: String,
}

/// The ride as it is now. What was not measured is not there.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveRide {
    /// Whether it advances.
    pub progress: Progress,
    /// Time ridden.
    pub elapsed: Span,
    /// Time left in the workout.
    pub remaining: Option<Span>,
    /// How far along the strip of the workout it is, 0 to 1.
    pub strip_position: f32,
    /// The current step, from 0.
    pub step: Option<usize>,
    /// Its name.
    pub step_name: Option<String>,
    /// What it asks for: "171 W · 90 % FTP".
    pub step_target: Option<String>,
    /// Time left in it.
    pub step_left: Option<Span>,
    /// The name of the step after it.
    pub next_name: Option<String>,
    /// Its length and what it asks for: "5 min · 95 W".
    pub next_target: Option<String>,
    /// Power averaged over 3 s.
    pub power_3s_w: Option<i16>,
    /// Power of the last second.
    pub power_w: Option<i16>,
    /// Whose power that is.
    pub power_source: String,
    /// Power according to the other meter.
    pub second_power_w: Option<i16>,
    /// Whose that is.
    pub second_power_source: Option<String>,
    /// Average power of the current step.
    pub step_average_w: Option<i16>,
    /// The target, intensity applied.
    pub target_w: Option<i16>,
    /// How the power compares with it, while there are both.
    pub adherence: Option<Adherence>,
    /// The zone ridden in now; none while nobody pedals.
    pub power_zone: Option<ZoneNumber>,
    /// The zone of the target.
    pub target_zone: Option<ZoneNumber>,
    /// Where the power of the last 3 s is on the zone bar, 0 to 1.
    pub needle: Option<f32>,
    /// Where the target is on it.
    pub target_mark: Option<f32>,
    /// The other view of the bar: the time spent in each zone so far.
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
    /// Distance ridden, every lap included.
    pub distance_m: Option<f64>,
    /// Laps completed, on a road that begins again: in a world.
    pub lap: Option<u32>,
    /// Distance along the course in this lap.
    pub lap_distance_m: Option<f64>,
    /// Temperature.
    pub temperature_c: Option<f32>,
    /// Intensity of the workout.
    pub intensity_percent: u16,
    /// What the trainer holds, in words: "171 W", "3.0 %", "level 40 %". None while
    /// it is free.
    pub resistance: Option<String>,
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
    /// What the rider has to know now, the most important first.
    pub alerts: Vec<AlertText>,
}

/// The last minutes of the ride, a value for each second ridden.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RideTrace {
    /// The ride time of each value.
    pub at_s: Vec<f64>,
    /// Power.
    pub power_w: Vec<Option<i16>>,
    /// Target.
    pub target_w: Vec<Option<i16>>,
    /// Heart rate.
    pub heart_rate: Vec<Option<u16>>,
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
    commands: mpsc::UnboundedSender<RideCommand>,
    /// The ride as the session has it, once there is one.
    snapshots: Option<watch::Receiver<Arc<RideSnapshot>>>,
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

/// Turns what the session says into what the screen draws.
struct Stage {
    rider: RiderOn,
    course: Option<Loaded>,
}

impl Stage {
    fn setup(&self, launch: &Launch, snapshot: &RideSnapshot) -> RideSetup {
        let zones = &launch.config.zones;
        let stretches: Vec<Stretch> = snapshot
            .steps
            .iter()
            .map(|step| Stretch {
                duration: step.duration,
                watts: match step.target {
                    StepTarget::Power { from, to } => Some((from, to)),
                    StepTarget::FreeRide => None,
                },
            })
            .collect();
        let planned = coach_session::total_duration(&snapshot.steps);
        RideSetup {
            title: launch.title.clone(),
            kind: launch.context.kind(),
            ftp_w: snapshot.ftp.0,
            planned: (!planned.is_zero()).then(|| Span::length(planned)),
            strip: blocks(&stretches, snapshot.ftp, zones).into(),
            steps: snapshot.steps.iter().map(|s| s.name.to_string()).collect(),
            zone_bar: segments(snapshot.ftp, zones).to_vec(),
            course: self.course.as_ref().map(|course| Arc::clone(&course.view)),
            world: launch.context.world.clone(),
        }
    }

    fn live(&self, ride: &RideSnapshot) -> LiveRide {
        let zones = &self.rider.power_zones;
        let on_bar = |watts: Watts| position(watts, ride.ftp, zones);
        let zone = |watts: Watts| power_zone(zones, watts.as_f64(), ride.ftp);
        let pedalled = ride.power_3s.filter(|watts| watts.0 > 0);
        let planned = coach_session::total_duration(&ride.steps);
        let has_workout = !ride.steps.is_empty();
        let heart_rate_zone =
            ride.heart_rate
                .zip(zone_reference(&self.rider))
                .map(|(bpm, reference)| {
                    let zones = &self.rider.heart_rate_zones;
                    zones.index_of(f64::from(bpm.0), reference) as ZoneNumber + 1
                });
        // Past the end of the course the road goes on, but not the course.
        let place = self.course.as_ref().map(|course| {
            let length = course.view.length_m;
            let (_, done) = course.course.lap_at(ride.distance.unwrap_or_default());
            (done.0, length, ahead(&course.course, done.0))
        });
        let laps = ride.course.filter(|_| {
            let course = self.course.as_ref();
            course.is_some_and(|course| course.view.is_repeating)
        });
        let (step, next) = (ride.current_step(), ride.next_step());
        LiveRide {
            progress: progress(ride.state),
            elapsed: Span::ridden(ride.elapsed),
            remaining: has_workout.then(|| Span::left(ride.remaining)),
            strip_position: if has_workout {
                ride.position().div_duration_f32(planned)
            } else {
                0.0
            },
            step: ride.step.map(|step| step.index),
            step_name: step.map(|step| step.name.to_string()),
            step_target: step.map(|step| target_text(ride, step.target, true)),
            step_left: ride.step.map(|step| Span::left(step.remaining)),
            next_name: next.map(|step| step.name.to_string()),
            next_target: next.map(|step| {
                let target = target_text(ride, step.target, false);
                format!("{} · {target}", length(step.duration))
            }),
            power_3s_w: ride.power_3s.map(|watts| watts.0),
            power_w: ride.power.watts.map(|watts| watts.0),
            power_source: ride.power.source.to_string(),
            second_power_w: ride
                .second_power
                .as_ref()
                .and_then(|power| Some(power.watts?.0)),
            second_power_source: ride.second_power.as_ref().map(|p| p.source.to_string()),
            step_average_w: ride.step_average.map(|watts| watts.0),
            target_w: ride.target.map(|watts| watts.0),
            adherence: pedalled
                .zip(ride.target)
                .map(|(power, target)| adherence(power, target)),
            power_zone: pedalled.and_then(zone),
            target_zone: ride.target.and_then(zone),
            needle: ride.power_3s.map(on_bar),
            target_mark: ride.target.map(on_bar),
            zone_times: zone_times(&ride.time_in_zones),
            heart_rate: ride.heart_rate.map(|bpm| bpm.0),
            heart_rate_zone,
            cadence_rpm: ride.cadence.map(|rpm| rpm.0),
            speed_kmh: ride.speed.map(|speed| speed.0 * 3.6),
            speed_mps: ride.speed.map(|speed| speed.0),
            distance_m: ride.distance.map(|metres| metres.0),
            lap: laps.map(|course| course.lap),
            lap_distance_m: ride.course.map(|course| course.distance_in_lap.0),
            temperature_c: ride.temperature.map(|celsius| celsius.0),
            intensity_percent: ride.intensity_percent,
            resistance: ride.resistance.and_then(|r| r.held).map(load_text),
            matching: ride.control.map(|control| control.describe().to_owned()),
            course_position: place
                .as_ref()
                .map(|(done, length, _)| (done / length) as f32),
            to_go_m: place.as_ref().map(|(done, length, _)| length - done),
            climbed_m: ride.course.map(|course| course.climbed.0),
            altitude_m: ride.course.map(|course| course.altitude.0),
            gradient_percent: ride.course.map(|course| course.gradient.0),
            ahead: place.map(|(_, _, ahead)| ahead).unwrap_or_default(),
            alerts: ride
                .alerts
                .iter()
                .map(|alert| AlertText {
                    title: alert.title(),
                    explanation: alert.explanation(),
                })
                .collect(),
        }
    }
}

fn progress(state: RideState) -> Progress {
    match state {
        RideState::Ready => Progress::Ready,
        RideState::Riding => Progress::Riding,
        RideState::Paused(PauseCause::Rider) => Progress::Paused,
        RideState::Paused(PauseCause::NotPedalling) => Progress::PausedNotPedalling,
        RideState::Paused(PauseCause::TrainerLost) => Progress::PausedTrainerLost,
        RideState::Finished => Progress::Finished,
    }
}

/// A target at the intensity of the ride, if wanted with its share of FTP.
fn target_text(ride: &RideSnapshot, target: StepTarget, with_share: bool) -> String {
    let StepTarget::Power { from, to } = target else {
        return "your choice".to_owned();
    };
    let (from, to) = (ride.at_intensity(from).0, ride.at_intensity(to).0);
    if from != to {
        return format!("{from} → {to} W");
    }
    if with_share && ride.ftp.0 > 0 {
        let share = f64::from(from) / ride.ftp.as_f64() * 100.0;
        format!("{from} W · {share:.0} % FTP")
    } else {
        format!("{from} W")
    }
}

/// What a trainer holds, in words.
fn load_text(load: Load) -> String {
    match load {
        Load::Power(watts) => format!("{} W", watts.0),
        Load::Road(road) => format!("{:.1} %", road.grade.0),
        Load::Level(level) => format!("level {:.0} %", level.as_percent()),
    }
}

impl App {
    /// Where the ride is.
    ///
    /// Whoever attaches in the middle of a ride draws the ride screen from this,
    /// [`ride_setup`](Self::ride_setup) and [`live_ride`](Self::live_ride) as they
    /// are at that moment, and its chart of the last minutes from
    /// [`ride_trace`](Self::ride_trace). A ride does not need anybody who looks.
    #[must_use]
    pub fn ride(&self) -> Watch<RideStage> {
        self.core().states.ride.watch()
    }

    /// What of the ride does not change while it is ridden.
    #[must_use]
    pub fn ride_setup(&self) -> Watch<RideSetupState> {
        self.core().states.ride_setup.watch()
    }

    /// The ride as it is now: the only state that changes several times a second.
    #[must_use]
    pub fn live_ride(&self) -> Watch<LiveRideState> {
        self.core().states.live_ride.watch()
    }

    /// The last ten minutes of the ride, second by second; empty without one.
    pub fn ride_trace(&self) -> Reply<RideTrace> {
        self.submit(|core| {
            let Some(ride) = raw(core) else {
                return Ok(RideTrace::default());
            };
            let samples = ride.history.iter();
            Ok(RideTrace {
                at_s: samples.clone().map(|s| s.at.as_secs_f64()).collect(),
                power_w: samples.clone().map(|s| Some(s.power?.0)).collect(),
                target_w: samples.clone().map(|s| Some(s.target?.0)).collect(),
                heart_rate: samples.map(|s| Some(s.heart_rate?.0)).collect(),
            })
        })
    }

    /// The ride as the session itself tells it, for development tools; `None`
    /// without one.
    #[must_use]
    pub fn session_snapshots(&self) -> Option<watch::Receiver<Arc<RideSnapshot>>> {
        lock(&self.core().ride).as_ref()?.snapshots.clone()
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

    /// Asks for something in the ride. Ignored without one.
    pub fn act(&self, action: RideAction) {
        self.command(match action {
            RideAction::Start => RideCommand::Start,
            RideAction::Pause => RideCommand::Pause,
            RideAction::Resume => RideCommand::Resume,
            RideAction::TogglePause => RideCommand::TogglePause,
            RideAction::SkipStep => RideCommand::SkipStep,
            RideAction::Back => RideCommand::Back,
            RideAction::ExtendStep(s) => RideCommand::ExtendStep(Duration::from_secs(s.into())),
            RideAction::Harder(steps) => self.harder(steps),
            RideAction::SwitchPowerSource => RideCommand::SwitchReference,
            RideAction::ToggleMatching => RideCommand::ToggleMatching,
            RideAction::Mark(text) => RideCommand::Mark(text),
            RideAction::Save => RideCommand::Finish,
            RideAction::Discard => RideCommand::Discard,
        });
    }

    fn command(&self, command: RideCommand) {
        if let Some(ride) = lock(&self.core().ride).as_ref() {
            // The ride may just have ended.
            let _ = ride.commands.send(command);
        }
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
        self.core().states.ride.change(|stage| {
            if matches!(stage, RideStage::Over(_)) {
                *stage = RideStage::Idle;
            }
        });
    }

    pub(crate) async fn end_ride_and_wait(&self) {
        self.act(RideAction::Save);
        let mut ride = self.ride();
        ride.until(|stage| !stage.is_active()).await;
    }

    fn begin(&self, what: Begin) -> Reply<()> {
        let core = self.core();
        let commands = {
            let mut ride = lock(&core.ride);
            if ride.is_some() {
                return self.submit(|_| Err(AppError::NotNow("A ride is in progress.")));
            }
            let (sender, commands) = mpsc::unbounded_channel();
            *ride = Some(Current {
                commands: sender,
                snapshots: None,
            });
            commands
        };
        core.states.ride.publish(RideStage::Starting);
        let app = self.clone();
        self.spawn(async move {
            let started = app.start(what, commands).await;
            let failure = started.as_ref().err().map(ToString::to_string);
            if failure.is_some() {
                *lock(&app.core().ride) = None;
                app.core().states.ride.publish(RideStage::Idle);
            }
            prepare::failed(app.core(), failure);
            started
        })
    }

    async fn start(
        &self,
        what: Begin,
        commands: mpsc::UnboundedReceiver<RideCommand>,
    ) -> Result<()> {
        let core = self.core();
        let is_new = matches!(what, Begin::New);
        let (launch, beginning) = self
            .submit(move |core| match what {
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
                        started_as(&dir)?
                    };
                    let beginning = Beginning::CarryOn { ride: dir, how };
                    Ok((prepare::launch(core, origin)?, beginning))
                }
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
        let session = Session::start(&core.hub, setup).await?;
        crate::launch::decided(core, session.dir());
        if is_new {
            if launch.intensity != 100 {
                let change = i32::from(launch.intensity) - 100;
                session.send(RideCommand::AdjustIntensity(change as i16));
            }
            let (context, dir) = (launch.context.clone(), session.dir().clone());
            let written = self.submit(move |_| {
                context
                    .write(&dir)
                    .map_err(|error| AppError::Ride(error.to_string()))
            });
            if let Err(error) = written.await {
                core.notice(format!(
                    "The ride could not be carried on after a crash: {error}"
                ));
            }
        }
        let awake = self.keep_awake().await;
        tokio::spawn(accompany(
            self.clone(),
            session,
            launch,
            commands,
            (trainer, awake),
        ));
        Ok(())
    }

    /// Keeps the computer from sleeping during the ride, or says that it may.
    async fn keep_awake(&self) -> Option<KeepAwake> {
        let core = self.core();
        if !core.options.keep_awake {
            return None;
        }
        match KeepAwake::start().await {
            Ok(awake) => {
                if !awake.covers_lid() {
                    core.notice(
                        "The computer stays awake during the ride, but not with the lid closed.",
                    );
                }
                Some(awake)
            }
            Err(error) => {
                core.notice(format!(
                    "The computer cannot be kept awake ({error}): leave the lid open, and see \
                     that it does not go to sleep."
                ));
                None
            }
        }
    }
}

/// What an interrupted ride was, from what was noted when it started.
fn started_as(dir: &RideDir) -> Result<Origin> {
    let context = RideContext::of(dir).ok_or(AppError::NotNow(
        "It is not known what was ridden, so it cannot be carried on. It can still be saved.",
    ))?;
    let journal = dir
        .read_journal()
        .map_err(|error| AppError::Ride(error.to_string()))?;
    let ftp = Watts(journal.header().athlete.ftp_w);
    Ok(Origin::Started(context, ftp))
}

/// Shows the ride and passes commands on until it is over, then brings it home.
async fn accompany(
    app: App,
    session: Session,
    launch: Launch,
    mut commands: mpsc::UnboundedReceiver<RideCommand>,
    held: (OwnedMutexGuard<()>, Option<KeepAwake>),
) {
    let core = app.core();
    let states = &core.states;
    let mut snapshots = session.snapshots();
    if let Some(ride) = lock(&core.ride).as_mut() {
        ride.snapshots = Some(snapshots.clone());
    }
    let stage = Stage {
        rider: launch.rider.clone(),
        course: launch.course.clone(),
    };
    states.ride_setup.publish(RideSetupState {
        ride: Some(stage.setup(&launch, &session.snapshot())),
    });
    let gives_up = launch.protocol.and_then(|protocol| protocol.gives_up());
    loop {
        let snapshot = Arc::clone(&snapshots.borrow_and_update());
        if let Some(step) = gives_up.as_ref().and_then(|test| given_up(test, &snapshot)) {
            session.send(RideCommand::SkipTo(step));
        }
        states.live_ride.publish(LiveRideState {
            ride: Some(stage.live(&snapshot)),
        });
        // Last: who sees it finds the other two.
        states.ride.publish(RideStage::Riding);
        tokio::select! {
            biased;
            // The other end is in the core, which this task keeps alive.
            Some(command) = commands.recv() => session.send(command),
            changed = snapshots.changed() => if changed.is_err() { break },
        }
    }
    states.ride.publish(RideStage::Ending);
    let dir = session.dir().clone();
    let outcome = session.outcome().await;
    drop(held);
    let end = app.submit(move |core| Ok(bring_home(core, outcome, &dir, &launch.context)));
    // Told only when every state has it.
    let stage = match end.await {
        Ok(end) => RideStage::Over(Arc::new(end)),
        // A defect while saving: the recording is there, and found at the next
        // launch.
        Err(_) => {
            core.urgent("The ride could not be saved now: it is found when the app starts again.");
            RideStage::Idle
        }
    };
    let measured = Arc::clone(core);
    tokio::task::spawn_blocking(move || measured.measure_data());
    *lock(&core.ride) = None;
    core.states.ride_setup.publish(RideSetupState::default());
    core.states.live_ride.publish(LiveRideState::default());
    core.states.ride.publish(stage);
}

/// The ride as the session has it now.
fn raw(core: &Core) -> Option<Arc<RideSnapshot>> {
    let ride = lock(&core.ride);
    let snapshots = ride.as_ref()?.snapshots.as_ref()?;
    Some(Arc::clone(&snapshots.borrow()))
}

/// The step to go to if the rider has given up the test.
fn given_up((steps, next): &(Range<usize>, usize), ride: &RideSnapshot) -> Option<usize> {
    let has_stopped = ride.state == RideState::Paused(PauseCause::NotPedalling);
    let is_within = ride.step.is_some_and(|step| steps.contains(&step.index));
    (has_stopped && is_within).then_some(*next)
}

/// What is left to do with a ride that is over: the index, the session it was for,
/// what it says about the rider.
fn bring_home(core: &Arc<Core>, outcome: Outcome, dir: &RideDir, context: &RideContext) -> RideEnd {
    let mut end = RideEnd {
        ride: None,
        directory: None,
        trainer: TrainerEnd::NotReleased,
        problems: Vec::new(),
    };
    match outcome.trainer {
        Ok(Released::By(step)) => end.trainer = TrainerEnd::ReleasedBy(step.name().to_owned()),
        Ok(Released::NotHeld) => end.trainer = TrainerEnd::WasFree,
        // First: it matters most to somebody on the bike.
        Err(error) => end.problems.push(format!(
            "THE TRAINER MAY STILL HOLD THE LAST POWER, it could not be released: {error}. \
             Unplug it for a moment."
        )),
    }
    match outcome.ride {
        Ok(Some(_)) => {
            end.directory = Some(dir.path().display().to_string());
            match take_in(core, dir, Some(context)) {
                Ok(ride) => {
                    end.ride = Some(ride);
                    core.looks().review = Some(review::Open { id: ride });
                }
                Err(error) => end.problems.push(error.to_string()),
            }
        }
        Ok(None) => {
            if let Err(error) = RideContext::delete(dir) {
                end.problems.push(error.to_string());
            }
        }
        Err(error) => end.problems.push(error.to_string()),
    }
    for problem in &end.problems {
        core.urgent(problem.clone());
    }
    end
}

/// Takes a finished ride into the index and draws the conclusions from it.
pub(crate) fn take_in(
    core: &Arc<Core>,
    dir: &RideDir,
    context: Option<&RideContext>,
) -> Result<Id<Ride>> {
    let record = core.store.index_ride(dir)?;
    let id = record.id;
    if let Some(context) = context {
        core.store.write(|writer| {
            let mut annotations = writer.get(id)?.data.annotations;
            annotations.world.clone_from(&context.world);
            // A course may have been deleted meanwhile.
            annotations.course = match &context.course {
                Some(CourseChoice::Library(course)) => writer.find(*course)?.map(|c| c.id),
                _ => None,
            };
            writer.annotate_ride(id, annotations)?;
            // So may the session, or it was done by another ride.
            if let Some(session) = context.session
                && let Some(session) = writer.find(session)?
                && session.data.status != SessionStatus::Done
            {
                fulfil(writer, session.id, id)?;
            }
            Ok(())
        })?;
    }
    if let Err(error) = crate::sync::ride_saved(core, id) {
        core.notice(error.to_string());
    }
    // The ride is saved: what cannot be concluded from it is no failure of that.
    if let Err(error) = propose(core, id) {
        core.notice(error.to_string());
    }
    Ok(id)
}

/// Proposes what the ride has measured about the rider.
fn propose(core: &Arc<Core>, id: Id<Ride>) -> Result<()> {
    let record = core.store.read(|reader| reader.get(id))?;
    let ride = review::replay(core, &record.data)?;
    let date = record.data.facts.date;
    let rider = core.store.read(|reader| reader.profile())?.on(date);
    let heart_rates: Vec<_> = ride.seconds().map(|second| second.heart_rate).collect();
    let test = review::test_result(core, &record.data, &ride);
    let drafts = [
        test.and_then(|result| measure::ftp(&result, &rider, id, date)),
        measure::maximum_heart_rate(&heart_rates, &rider, id, date),
    ];
    for draft in drafts.into_iter().flatten() {
        core.store
            .write(|writer| proposals::propose_measured(writer, draft))?;
    }
    Ok(())
}
