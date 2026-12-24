//! What the app does when it starts: it takes rides into the index that it does
//! not know yet, finds a ride that was interrupted, and frees a trainer that a
//! crash has left loaded.

use std::sync::Arc;
use std::time::Duration;

use coach_core::metrics::mean;
use coach_core::model::{Id, Ride};
use coach_core::sample::Capability;
use coach_core::units::Watts;
use coach_devices::hub::{DeviceState, Link};
use coach_record::journal::{Role, StepRecord, TargetRecord};
use coach_record::recover::{FinaliseError, finalise};
use coach_record::store::RideDir;
use coach_record::{LONGEST_GAP, ReplayError, Ride as Replayed};
use coach_store::{IndexReport, Reindex};
use jiff::civil::DateTime;
use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;

use crate::app::{App, Core, lock};
use crate::context::RideContext;
use crate::efforts;
use crate::error::{AppError, Result};
use crate::reply::{Reply, Watch};
use crate::review::by_step;
use crate::ride::take_in;
use crate::view::format::when;
use crate::view::strip::{Block, Stretch, blocks};
use crate::wire::Span;

/// What was found when the app started.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct LaunchState {
    /// Whether the rides on disk have been looked at. The calendar may lack some
    /// before.
    pub is_ready: bool,
    /// Rides that a crash or a power cut interrupted, the latest first. The rider
    /// decides on each: carry on, save it as it is, or discard it.
    pub unfinished: Arc<[UnfinishedRide]>,
}

/// A ride that was interrupted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UnfinishedRide {
    /// Its directory, by which commands name it.
    pub directory: String,
    /// Its name.
    pub title: String,
    /// When it began, where the rider was.
    pub started_at: DateTime,
    /// When the recording stops.
    pub interrupted_at: DateTime,
    /// That in words: "Fri 25 Dec, 17:31 to 18:12".
    pub when: String,
    /// Time ridden.
    pub ridden: Span,
    /// Length of its workout, if it has one.
    pub planned: Option<Span>,
    /// Distance in metres.
    pub distance_m: Option<f64>,
    /// Average power in watts.
    pub average_power_w: Option<f64>,
    /// How many efforts of the workout were completed.
    pub efforts_done: usize,
    /// How many it has.
    pub efforts_planned: usize,
    /// The strip of the workout; empty without one.
    pub strip: Arc<[Block]>,
    /// How far along the strip the ride had come, 0 to 1.
    pub reached: f32,
    /// Why it cannot be carried on; none if it can.
    pub cannot_carry_on: Option<String>,
}

/// Starts all of it in the background.
pub(crate) fn start(app: &App) {
    find_unfinished(app);
    let core = Arc::downgrade(app.core());
    tokio::spawn(async move {
        let Some(this) = core.upgrade() else { return };
        // Beside the queue of commands: with many new rides it takes a while.
        let which = this.options.index_rides.then_some(Reindex::Changed);
        let indexed = spawn_blocking(move || {
            let report = which.map_or_else(
                || Ok(IndexReport::default()),
                |which| this.store.index_rides(which),
            );
            match report {
                Ok(report) => {
                    for (ride, reason) in report.unreadable {
                        this.notice(format!("The ride {ride} cannot be read: {reason}"));
                    }
                }
                Err(error) => this.notice(format!("The rides cannot be looked at: {error}")),
            }
            this.measure_data();
        });
        let _ = indexed.await;
        let Some(this) = core.upgrade() else { return };
        // Behind whatever the index has set off, so that the states have it.
        let app = App::of(&this);
        drop(this);
        app.submit(|core| {
            core.states.launch.change(|state| state.is_ready = true);
            Ok(())
        })
        .forget();
    });
}

/// Looks for interrupted rides now: before anything else can start one.
fn find_unfinished(app: &App) {
    let core = app.core();
    let dirs = match core.store.ride_store().unfinished() {
        Ok(dirs) => dirs,
        Err(error) => {
            core.notice(format!("The rides cannot be looked at: {error}"));
            return;
        }
    };
    let mut unfinished = Vec::new();
    let mut trainer = None;
    for dir in dirs.into_iter().rev() {
        match look_at(core, &dir) {
            Ok(Some((ride, commanded))) => {
                unfinished.push(ride);
                trainer = trainer.or(commanded);
            }
            // Not a second was ridden: as a ride that ends so, it leaves nothing.
            Ok(None) => {
                if let Err(error) = delete(&dir) {
                    core.notice(error.to_string());
                }
            }
            Err(error) => {
                let name = name_of(&dir);
                core.notice(format!(
                    "The interrupted ride {name} cannot be read: {error}"
                ));
            }
        }
    }
    core.states
        .launch
        .change(|state| state.unfinished = unfinished.into());
    if let Some(address) = trainer {
        tokio::spawn(free_trainer(Arc::downgrade(core), address));
    }
}

fn name_of(dir: &RideDir) -> String {
    let name = dir.path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn delete(dir: &RideDir) -> Result<()> {
    let fail = |error: std::io::Error| AppError::Ride(error.to_string());
    dir.clone().delete().map_err(fail)?;
    RideContext::delete(dir).map_err(fail)
}

/// The ride in a directory with the address of the trainer it commanded; `None`
/// if nothing was ridden.
fn look_at(core: &Core, dir: &RideDir) -> Result<Option<(UnfinishedRide, Option<String>)>> {
    let fail = |error: &dyn std::fmt::Display| AppError::Ride(error.to_string());
    let mut journal = dir.read_journal().map_err(|error| fail(&error))?;
    let ride = match Replayed::read(&mut journal) {
        Ok(ride) => ride,
        Err(ReplayError::NothingRecorded) => return Ok(None),
        Err(error) => return Err(fail(&error)),
    };
    let header = &ride.header;
    let trainer = header
        .devices
        .iter()
        .find(|device| device.roles.contains(&Role::ControlledTrainer))
        .map(|device| device.id.clone());
    let offset = header
        .utc_offset_s
        .and_then(|seconds| Offset::from_seconds(seconds).ok())
        .unwrap_or(Offset::UTC);
    let at = |session_time| {
        let unix = header.unix_ms(session_time);
        Timestamp::from_millisecond(unix).unwrap_or(header.started_at)
    };
    let interrupted_at = at(ride.ended_at);
    let since = core.now().timestamp().duration_since(interrupted_at);
    let longest = SignedDuration::try_from(LONGEST_GAP).unwrap_or(SignedDuration::MAX);
    let cannot_carry_on = if RideContext::of(dir).is_none() {
        Some("It is not known what was ridden.".to_owned())
    } else if since > longest {
        Some("It was interrupted more than a day ago.".to_owned())
    } else {
        None
    };
    let zones = {
        let date = offset.to_datetime(header.started_at).date();
        core.store
            .read(|reader| reader.profile())?
            .on(date)
            .power_zones
    };
    let workout = header.workout.as_ref();
    let steps = workout.map(|workout| &*workout.steps).unwrap_or_default();
    let planned: Duration = steps.iter().map(length).sum();
    let efforts = workout
        .map(|workout| efforts::of_ride(workout, &zones, &by_step(&ride)))
        .unwrap_or_default();
    let summary = ride.summary();
    let powers: Vec<_> = ride.seconds().map(|second| second.power).collect();
    let strip: Vec<Stretch> = steps.iter().map(stretch).collect();
    let started_at = offset.to_datetime(at(ride.started_at));
    Ok(Some((
        UnfinishedRide {
            directory: name_of(dir),
            title: workout.map_or_else(|| "Free ride".to_owned(), |w| w.name.clone()),
            when: when(started_at, offset.to_datetime(interrupted_at)),
            started_at,
            interrupted_at: offset.to_datetime(interrupted_at),
            ridden: Span::ridden(ride.timer),
            planned: (!planned.is_zero()).then(|| Span::length(planned)),
            distance_m: summary.distance_m,
            average_power_w: mean(&powers),
            efforts_done: efforts.iter().filter(|e| e.is_completed).count(),
            efforts_planned: efforts.len(),
            strip: blocks(&strip, Watts(ride.ftp()), &zones).into(),
            reached: reached(&ride, steps, planned),
            cannot_carry_on,
        },
        trainer,
    )))
}

fn length(step: &StepRecord) -> Duration {
    Duration::from_millis(step.duration_ms)
}

fn stretch(step: &StepRecord) -> Stretch {
    let watts = match step.target {
        TargetRecord::Steady { watts } => Some((watts, watts)),
        TargetRecord::Range { low, high } => {
            let middle = i16::midpoint(low, high);
            Some((middle, middle))
        }
        TargetRecord::Ramp { from, to } => Some((from, to)),
        TargetRecord::FreeRide => None,
    };
    Stretch {
        duration: length(step),
        watts: watts.map(|(from, to)| (from.into(), to.into())),
    }
}

/// Where in the workout the ride had come: the steps before the last lap's, and
/// what was ridden of that.
fn reached(ride: &Replayed, steps: &[StepRecord], planned: Duration) -> f32 {
    let last = ride.laps().last();
    let Some((lap, step)) = last.and_then(|lap| Some((lap, lap.step?))) else {
        return 0.0;
    };
    if planned.is_zero() || step >= steps.len() {
        return 0.0;
    }
    let before: Duration = steps[..step].iter().map(length).sum();
    let within = lap.timer.min(length(&steps[step]));
    (before + within).div_duration_f32(planned)
}

/// Frees the trainer of an interrupted ride as soon as it is connected: it still
/// holds what it was told, and the new process does not know (decision 162).
async fn free_trainer(core: std::sync::Weak<Core>, address: String) {
    let is_it = |state: &DeviceState| {
        state.known.address == address
            && state.link == Link::Connected
            && state.can(Capability::TrainerControl)
    };
    let source = {
        let Some(mut states) = core.upgrade().map(|core| core.hub.states()) else {
            return;
        };
        let Ok(states) = states.wait_for(|states| states.iter().any(is_it)).await else {
            return;
        };
        let state = states.iter().find(|state| is_it(state));
        let Some(source) = state.map(|state| state.source) else {
            return;
        };
        source
    };
    let Some(core) = core.upgrade() else { return };
    let _held = core.trainer.lock().await;
    if lock(&core.ride).is_some() {
        // A ride has the trainer, or will in a moment: it frees it itself.
        return;
    }
    let Ok(lease) = core.hub.lease(source).await else {
        return;
    };
    // Without the control a release would be taken for needless.
    let asked = lease.control().request_control().await;
    let released = lease.release().await;
    if let Err(error) = asked.and(released.map(|_| ())) {
        core.urgent(format!(
            "The trainer may still hold the power of the interrupted ride, it could not be \
             released: {error}. Unplug it for a moment."
        ));
    }
}

impl App {
    /// What was found when the app started.
    #[must_use]
    pub fn launched(&self) -> Watch<LaunchState> {
        self.core().states.launch.watch()
    }

    /// Saves an interrupted ride as it is. It goes to the calendar like any other.
    pub fn save_unfinished(&self, directory: &str) -> Reply<Id<Ride>> {
        let dir = self.ride_directory(directory);
        self.submit(move |core| {
            match finalise(&dir) {
                Ok(_) => {}
                Err(FinaliseError::StillRecording) => {
                    return Err(AppError::NotNow("The ride is being recorded."));
                }
                Err(error) => return Err(AppError::Ride(error.to_string())),
            }
            let id = take_in(core, &dir, RideContext::of(&dir).as_ref())?;
            decided(core, &dir);
            Ok(id)
        })
    }

    /// Deletes an interrupted ride. This cannot be undone.
    pub fn discard_unfinished(&self, directory: &str) -> Reply<()> {
        let dir = self.ride_directory(directory);
        self.submit(move |core| {
            let is_known = |state: &LaunchState| {
                let name = name_of(&dir);
                state.unfinished.iter().any(|ride| ride.directory == name)
            };
            if !is_known(&core.states.launch.latest()) || dir.is_being_recorded().unwrap_or(false) {
                return Err(AppError::NotNow("This ride is not waiting for a decision."));
            }
            delete(&dir)?;
            decided(core, &dir);
            Ok(())
        })
    }
}

/// A ride no longer waits for a decision.
pub(crate) fn decided(core: &Core, dir: &RideDir) {
    let name = name_of(dir);
    core.states.launch.change(|state| {
        let left = state
            .unfinished
            .iter()
            .filter(|ride| ride.directory != name);
        state.unfinished = left.cloned().collect();
    });
}
