//! What the app does when it starts: it takes rides into the index that it does
//! not know yet, finds a ride that was interrupted, and frees a trainer that a
//! crash has left loaded.

use std::collections::BTreeSet;
use std::sync::Arc;
use std::time::Duration;

use coach_core::metrics::mean;
use coach_core::model::{DeviceRole, Id, Ride};
use coach_core::units::Watts;
use coach_record::journal::{Role, StepRecord, TargetRecord};
use coach_record::recover::{Content, FinaliseError, examine};
use coach_record::store::RideDir;
use coach_record::{LONGEST_GAP, Ride as Replayed};
use coach_store::{Area, Reindex};
use jiff::civil::DateTime;
use jiff::tz::Offset;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use tokio::task::spawn_blocking;

use crate::app::{App, Core};
use crate::command::{CarryOnFrom, Command};
use crate::context::RideContext;
use crate::efforts::{self, Effort};
use crate::error::{AppError, Result};
use crate::ftp_test::{self, FtpProtocol};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::prepare::{DeviceReadiness, readiness, usual_source};
use crate::preview::{asks_for_power, resolve};
use crate::reply::{Reply, Watch};
use crate::review::by_step;
use crate::ride::{finish_what_was_left, free_as_soon_as_it_is_there, keep};
use crate::view::format::{clock, length as in_words, power, road_length, when};
use crate::view::strip::{Block, Stretch, blocks, without_zones};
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
    /// What commands name it by.
    pub id: String,
    /// When it was, in words: "Fri 25 Dec 2026, 17:31 to 18:41".
    pub when_text: String,
    /// How far along the strip the ride had come, 0 to 1.
    pub strip_position: f32,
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
    /// That in words: "9.4 km".
    pub distance_text: Option<String>,
    /// Average power in watts.
    pub average_power_w: Option<f64>,
    /// That in words: "171 W".
    pub average_power_text: Option<String>,
    /// What stands beside the time ridden: "of 1 h 05". None without a workout.
    pub planned_text: Option<String>,
    /// How many efforts of the workout were completed.
    pub efforts_done: usize,
    /// How many it has.
    pub efforts_planned: usize,
    /// The strip of the workout; empty without one.
    pub strip: Arc<[Block]>,
    /// How far along the strip the ride had come, 0 to 1.
    pub reached: f32,
    /// The efforts in words: "2 of 3, the third not started". None without any.
    pub efforts_text: Option<String>,
    /// Why it cannot be carried on; none if it can.
    pub cannot_carry_on: Option<String>,
    /// What carrying it on means; none if it cannot be.
    pub carrying_on: Option<CarryingOn>,
    /// What to ask before it is discarded: "Discard 41 minutes of riding? This cannot
    /// be undone."
    pub discard_question: String,
    /// What can be done with it: carry on from one place or another, save it, discard it.
    pub offers: Vec<Offer>,
}

impl UnfinishedRide {
    /// Needs the rest of it, with the devices as they are now.
    fn offers(&self) -> Vec<Offer> {
        let directory = || self.directory.clone();
        let carry_on = |from| Command::CarryOn {
            directory: directory(),
            from,
        };
        let mut offers = Vec::new();
        match &self.carrying_on {
            Some(on) => offers.extend(on.places.iter().map(|place| {
                let label = match place.from {
                    CarryOnFrom::SameSecond => "Carry on where it stopped",
                    CarryOnFrom::StepStart => "Carry on from the beginning of the step",
                };
                let missing = (!on.missing.is_empty()).then(|| on.missing.join(" "));
                Offer {
                    about_text: Some(place.text.clone()),
                    is_advised: place.from == CarryOnFrom::SameSecond,
                    ..Offer::new(Action::GoOn, label, carry_on(place.from))
                }
                .unless(missing)
            })),
            None => offers.push(
                Offer::new(Action::GoOn, "Carry on", carry_on(CarryOnFrom::SameSecond))
                    .unless(self.cannot_carry_on.clone()),
            ),
        }
        let save = Command::SaveUnfinished {
            directory: directory(),
        };
        offers.push(Offer {
            is_advised: self.carrying_on.is_none(),
            ..Offer::new(Action::Save, "Save ride", save)
        });
        let discard = Command::DiscardUnfinished {
            directory: directory(),
        };
        offers.push(Offer {
            confirm_text: Some(self.discard_question.clone()),
            ..Offer::new(Action::Discard, "Discard ride", discard)
        });
        offers
    }
}

/// What carrying an interrupted ride on means.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CarryingOn {
    /// Where the ride can go on, the usual place first.
    pub places: Vec<CarryOnPlace>,
    /// The devices it would use, as before any ride.
    pub devices: Arc<[DeviceReadiness]>,
    /// Which of them have to be there first, a sentence each. The others may come
    /// later. Nothing: it can go on now.
    pub missing: Arc<[String]>,
}

/// Where a ride can go on.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CarryOnPlace {
    /// What the command takes.
    pub from: CarryOnFrom,
    /// It on a button: "At 41:12, where it stopped".
    pub label: String,
    /// What happens then, for the rider.
    pub text: String,
}

/// Starts all of it in the background.
pub(crate) fn start(app: &App) {
    find_unfinished(app);
    let core = Arc::downgrade(app.core());
    tokio::spawn(async move {
        let Some(this) = core.upgrade() else { return };
        // Beside the queue of commands: with many new rides it takes a while.
        let indexed = spawn_blocking(move || {
            if this.options.index_rides {
                index(&this);
            }
            this.measure_data();
            if let Err(error) = ftp_test::find_past(&this) {
                this.notice(format!("Your past tests cannot be read. {error}"));
            }
            this.touch(&[Area::Rides]);
        });
        let _ = indexed.await;
        let Some(this) = core.upgrade() else { return };
        // Behind whatever the index has set off, so that the states have it.
        let app = App::of(&this);
        drop(this);
        app.submit(|core| {
            core.states.launch.change(|state| state.is_ready = true);
            crate::home::refresh(core);
            Ok(())
        })
        .forget();
    });
}

/// Brings the index in line with the rides on disk, and what hangs on it.
fn index(core: &Core) {
    let report = match core.store.index_rides(Reindex::Changed) {
        Ok(report) => report,
        Err(error) => {
            let why = plain::store(&error);
            core.notice(format!("The rides cannot be looked at. {why}"));
            return;
        }
    };
    for (ride, reason) in report.unreadable {
        (core.options.log)(&format!("a ride cannot be read: {reason}"));
        core.notice(format!("The ride {ride} cannot be read."));
    }
    if let Err(error) = finish_what_was_left(core, &report.added) {
        core.notice(error.to_string());
    }
}

/// Looks for interrupted rides now: before anything else can start one.
fn find_unfinished(app: &App) {
    let core = app.core();
    let dirs = match core.store.ride_store().unfinished() {
        Ok(dirs) => dirs,
        Err(error) => {
            let why = plain::io(&error);
            core.notice(format!("The rides cannot be looked at: {why}."));
            return;
        }
    };
    let mut unfinished = Vec::new();
    // Those that are known to be owed a release. The journal of the last ride names
    // one as well, should the file with them be lost.
    let debts = core.hub.debts().all();
    let mut trainers: BTreeSet<String> = debts.into_iter().map(|debt| debt.address).collect();
    let mut is_latest = true;
    for dir in dirs.into_iter().rev() {
        match look_at(core, &dir) {
            Ok(Some(found)) => {
                if std::mem::take(&mut is_latest) {
                    trainers.extend(found.trainer);
                }
                if found.is_over {
                    save_what_is_over(app, dir);
                } else {
                    unfinished.push(found.ride);
                }
            }
            // Not a second was ridden: as a ride that ends so, it leaves nothing.
            Ok(None) => match delete(&dir) {
                Ok(()) => core.notice("Nothing was recorded before the app stopped."),
                Err(error) => core.notice(error.to_string()),
            },
            Err(error) => {
                let name = name_of(&dir);
                core.notice(format!(
                    "The interrupted ride {name} cannot be read. {error}"
                ));
            }
        }
    }
    core.states.launch.change(|state| {
        state.unfinished = unfinished.into();
        with_devices_now(core, state);
    });
    core.ride_in_hand_changed();
    for address in trainers {
        tokio::spawn(free_as_soon_as_it_is_there(Arc::downgrade(core), address));
    }
}

/// A ride that had come to its end when the app stopped: there is nothing to decide.
fn save_what_is_over(app: &App, dir: RideDir) {
    let saved = app.submit(move |core| {
        if let Err(error) = keep(core, &dir) {
            core.notice(format!(
                "The ride {} is over and could not be saved. {error}",
                name_of(&dir)
            ));
            offer(core, &dir);
        }
        Ok(())
    });
    saved.forget();
}

/// Has the rider decide on a ride that could not be brought to its end, as on one
/// that was interrupted.
pub(crate) fn offer(core: &Core, dir: &RideDir) {
    match look_at(core, dir) {
        Ok(Some(found)) => core.states.launch.change(|state| {
            let others = state.unfinished.iter();
            let others = others.filter(|ride| ride.directory != found.ride.directory);
            state.unfinished = std::iter::once(&found.ride)
                .chain(others)
                .cloned()
                .collect();
            with_devices_now(core, state);
        }),
        // Its files stay where they are, and are looked at again at the next start.
        Ok(None) => {}
        Err(error) => core.notice(format!("The ride {} cannot be read. {error}", name_of(dir))),
    }
    core.ride_in_hand_changed();
}

/// Notes that a ride which was offered cannot be carried on, and why. It can still be saved.
pub(crate) fn cannot_carry_on(core: &Core, dir: &RideDir, why: &str) {
    let name = name_of(dir);
    core.states.launch.change(|state| {
        let rides = state.unfinished.iter().cloned().map(|mut ride| {
            if ride.directory == name {
                ride.cannot_carry_on = Some(why.to_owned());
                ride.carrying_on = None;
                ride.offers = ride.offers();
            }
            ride
        });
        state.unfinished = rides.collect();
    });
    core.ride_in_hand_changed();
}

fn sentence_of_recording(error: &FinaliseError) -> String {
    plain::sentence(plain::recording(error))
}

fn name_of(dir: &RideDir) -> String {
    let name = dir.path().file_name().unwrap_or_default();
    name.to_string_lossy().into_owned()
}

fn delete(dir: &RideDir) -> Result<()> {
    let fail = |error: std::io::Error| {
        let why = plain::io(&error);
        AppError::Unwritten(format!("The ride's files cannot be deleted: {why}."))
    };
    dir.clone().delete().map_err(fail)?;
    RideContext::delete(dir).map_err(fail)
}

/// A ride that was not brought to its end.
struct Found {
    ride: UnfinishedRide,
    /// The address of the trainer it commanded.
    trainer: Option<String>,
    /// Nothing more is to come: only what the app does afterwards is missing.
    is_over: bool,
}

/// The ride in a directory; `None` if nothing was ridden.
fn look_at(core: &Core, dir: &RideDir) -> Result<Option<Found>> {
    let examined =
        examine(dir).map_err(|error| AppError::Unwritten(sentence_of_recording(&error)))?;
    let ride = match examined {
        Content::Ride(ride) => ride,
        Content::Nothing => return Ok(None),
    };
    // The result of a race is written as the rider ends the ride: the end itself is missing.
    let has_result = ride.race.as_ref().is_some_and(|race| race.is_whole);
    let is_over = ride.finished.is_some() || has_result;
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
    let context = RideContext::of(dir);
    let cannot_carry_on = if is_over {
        Some("It had come to its end.".to_owned())
    } else if ride.is_start_missing {
        Some("The beginning of its recording is missing.".to_owned())
    } else if context.is_none() {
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
    let protocol = context
        .as_ref()
        .and_then(|context| FtpProtocol::of(context.workout.as_ref()?));
    let aim = protocol.and_then(FtpProtocol::aim).zip(ride.ftp());
    let aim_w = aim.map(|(share, ftp)| share * f64::from(ftp));
    let strip: Vec<Stretch> = steps.iter().map(|step| stretch(step, aim_w)).collect();
    let started_at = offset.to_datetime(at(ride.started_at));
    let mut found = Found {
        ride: UnfinishedRide {
            offers: Vec::new(),
            id: name_of(dir),
            when_text: when(started_at, offset.to_datetime(interrupted_at)),
            strip_position: reached(&ride, steps, planned),
            directory: name_of(dir),
            title: workout.map_or_else(
                || {
                    header
                        .race
                        .as_ref()
                        .map_or("Free ride", |_| "Race")
                        .to_owned()
                },
                |workout| workout.name.clone(),
            ),
            when: when(started_at, offset.to_datetime(interrupted_at)),
            started_at,
            interrupted_at: offset.to_datetime(interrupted_at),
            ridden: Span::ridden(ride.timer),
            planned: (!planned.is_zero()).then(|| Span::length(planned)),
            planned_text: (!planned.is_zero())
                .then(|| format!("of {}", Span::length(planned).text)),
            distance_m: summary.distance_m,
            distance_text: summary.distance_m.map(road_length),
            average_power_w: mean(&powers),
            average_power_text: mean(&powers).map(power),
            efforts_done: efforts.iter().filter(|e| e.is_completed).count(),
            efforts_planned: efforts.len(),
            strip: match ride.ftp() {
                Some(ftp) => blocks(&strip, Watts(ftp), &zones),
                // The ramp without one has its shape, by the stand-in it was ridden by.
                None => protocol
                    .and_then(FtpProtocol::assumed_ftp)
                    .map(|ftp| without_zones(blocks(&strip, ftp, &zones)))
                    .unwrap_or_default(),
            }
            .into(),
            reached: reached(&ride, steps, planned),
            efforts_text: efforts_text(&efforts),
            carrying_on: cannot_carry_on.is_none().then(|| CarryingOn {
                places: places(&ride, steps),
                ..carrying_on(
                    core,
                    needs_trainer(context.as_ref(), ride.ftp().unwrap_or(0)),
                )
            }),
            cannot_carry_on,
            discard_question: format!(
                "Discard {} of riding? This cannot be undone.",
                in_minutes(ride.timer)
            ),
        },
        trainer,
        is_over,
    };
    found.ride.offers = found.ride.offers();
    Ok(Some(found))
}

fn needs_trainer(context: Option<&RideContext>, ftp: i16) -> bool {
    context
        .and_then(|context| context.workout.as_ref())
        .and_then(|workout| resolve(workout, Watts(ftp)).ok())
        .is_none_or(|workout| asks_for_power(&workout))
}

/// The devices of an interrupted ride as they are now.
fn carrying_on(core: &Core, needs_trainer: bool) -> CarryingOn {
    let states = Arc::clone(&core.hub.states().borrow());
    let (devices, missing) = readiness(&states, needs_trainer, usual_source(core));
    CarryingOn {
        places: Vec::new(),
        devices: devices.into(),
        missing: missing.into(),
    }
}

/// Shows the interrupted rides with the devices as they are now.
pub(crate) fn show_devices(core: &Core) {
    core.states
        .launch
        .change(|state| with_devices_now(core, state));
}

/// Has every ride that can be carried on say what the devices are now. Called inside the
/// write of the area, so that a look at the hub never replaces a later one: a ride may
/// have been looked at a while before it is shown.
fn with_devices_now(core: &Core, state: &mut LaunchState) {
    let is_trainer = |device: &DeviceReadiness| device.role == DeviceRole::Trainer;
    if state
        .unfinished
        .iter()
        .all(|ride| ride.carrying_on.is_none())
    {
        return;
    }
    let shown = state.unfinished.iter().cloned().map(|mut ride| {
        if let Some(shown) = &mut ride.carrying_on {
            let trainer = shown.devices.iter().find(|device| is_trainer(device));
            let now = carrying_on(core, trainer.is_none_or(|trainer| trainer.is_required));
            (shown.devices, shown.missing) = (now.devices, now.missing);
        }
        ride.offers = ride.offers();
        ride
    });
    state.unfinished = shown.collect();
}

/// Where it can go on. The words are those of `coach_session`'s `restore`: the time in
/// between is a pause of the same ride, and the power comes back as after any pause.
fn places(ride: &Replayed, steps: &[StepRecord]) -> Vec<CarryOnPlace> {
    let at = clock(ride.timer);
    let mut places = vec![CarryOnPlace {
        from: CarryOnFrom::SameSecond,
        label: format!("At {at}, where it stopped"),
        text: format!(
            "The ride goes on where the recording stops, {at} in, as soon as you pedal, and the \
             power comes back gently. The time in between is kept as a pause in the same ride."
        ),
    }];
    let last = ride.laps().last();
    let step = last.and_then(|lap| Some((lap, steps.get(lap.step?)?)));
    if let Some((lap, step)) = step {
        let name = step.cue.as_deref().unwrap_or("the step");
        places.push(CarryOnPlace {
            from: CarryOnFrom::StepStart,
            label: "At the beginning of the step".to_owned(),
            text: format!(
                "Restart \"{name}\" ({}). The {} already ridden stay in the ride.",
                in_words(length(step)),
                clock(lap.timer)
            ),
        });
    }
    places
}

/// "2 of 3, the third not started".
fn efforts_text(efforts: &[Effort]) -> Option<String> {
    const ORDINALS: [&str; 10] = [
        "first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth",
        "tenth",
    ];
    let done = efforts.iter().filter(|effort| effort.is_completed).count();
    let count = format!("{done} of {}", efforts.len());
    // The last one that was begun, or the first that was not.
    let next = efforts.iter().position(|effort| !effort.is_completed);
    let Some(next) = next else {
        return (!efforts.is_empty()).then_some(count);
    };
    let which = ORDINALS.get(next).map_or_else(
        || format!("number {}", next + 1),
        |ordinal| format!("the {ordinal}"),
    );
    let how = match efforts[next].start_s {
        Some(_) => "not finished",
        None => "not started",
    };
    Some(format!("{count}, {which} {how}"))
}

fn in_minutes(time: Duration) -> String {
    match time.as_secs() / 60 {
        0 => format!("{} seconds", time.as_secs()),
        1 => "1 minute".to_owned(),
        minutes => format!("{minutes} minutes"),
    }
}

fn length(step: &StepRecord) -> Duration {
    Duration::from_millis(step.duration_ms)
}

fn stretch(step: &StepRecord, aim_w: Option<f64>) -> Stretch {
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
        is_free: watts.is_none(),
        aim_w: aim_w.filter(|_| watts.is_none()),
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
            let id = keep(core, &dir)?;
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
    core.ride_in_hand_changed();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn times_and_efforts_are_told_as_a_rider_would() {
        let minutes = |minutes: u64| in_minutes(Duration::from_secs(minutes * 60 + 12));
        assert_eq!(
            (&*minutes(41), &*minutes(1), &*minutes(0)),
            ("41 minutes", "1 minute", "12 seconds")
        );
        let effort = |start_s: Option<f64>, is_completed| Effort {
            name: String::new(),
            start_s,
            ridden: Span::default(),
            planned: Span::default(),
            is_completed,
            target_w: None,
            average_power_w: None,
            average_heart_rate: None,
            max_heart_rate: None,
            average_cadence: None,
            on_target: None,
            head_text: String::new(),
            average_power_text: None,
            target_text: None,
            average_heart_rate_text: None,
        };
        let (done, begun, not) = (
            effort(Some(1.0), true),
            effort(Some(2.0), false),
            effort(None, false),
        );
        let text = |efforts: &[&Effort]| {
            let efforts: Vec<Effort> = efforts.iter().copied().cloned().collect();
            efforts_text(&efforts)
        };
        assert_eq!(text(&[]), None);
        assert_eq!(
            text(&[&done, &done, &not]).as_deref(),
            Some("2 of 3, the third not started")
        );
        assert_eq!(
            text(&[&done, &begun]).as_deref(),
            Some("1 of 2, the second not finished")
        );
        assert_eq!(text(&[&done]).as_deref(), Some("1 of 1"));
    }
}
