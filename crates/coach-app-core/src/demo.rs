//! Example data for work on a front end and for pictures: a plan under way and a short
//! one beside it, a rider, rides of the last weeks, a course and the simulated devices.
//! The rider is invented.
//!
//! The rides are made by the real ride machine from invented readings, so they have
//! everything that a real one has, journal and FIT file included.

use std::borrow::Cow;
use std::sync::Arc;
use std::time::Duration;

use coach_core::ftp_test::FtpProtocol;
use coach_core::model::{
    Bike, Device, DeviceRole, EntityLink, FileSession, GoalEvent, Id, LogEntry, Plan, PlanDay,
    PlanFile, PlannedSession, ProfileEntry, ProfileValue, Record, Ride, SessionStatus, Source,
    date_of,
};
use coach_core::sample::{Capability, Reading, Sample, SourceId};
use coach_core::units::{Bpm, Instant, Rpm, Watts};
use coach_core::workout::Workout;
use coach_devices::control::Load;
use coach_devices::device::{DeviceEvent, Notice};
use coach_devices::transport::sim;
use coach_record::journal::{Athlete, Header};
use coach_record::recover::finalise;
use coach_session::{
    Answer, DeviceInfo, Effect, Input, Order, Reply as TrainerReply, RideCommand, RideConfig,
    RideMachine, RideMode, Roles,
};
use coach_sync::route::import_route;
use jiff::civil::{Date, time};
use jiff::{ToSpan as _, Zoned};

use crate::app::{App, Core};
use crate::calendar::monday;
use crate::context::{Resistance, RideContext};
use crate::devices;
use crate::error::{AppError, Result};
use crate::preview::resolve;
use crate::reply::Reply;
use crate::ride::take_in;

const PLAN: &str = include_str!("../../../examples/plans/ronde-van-vlaanderen.json");

const FTP: Watts = Watts(210);
const WEIGHT_KG: f64 = 68.0;
const MAX_HEART_RATE: u16 = 186;
const THRESHOLD_HEART_RATE: u16 = 169;
/// Full weeks of the plan that lie behind.
const WEEKS_DONE: i64 = 2;
/// How long the short plan is, and how long each of its sessions.
const SHORT_WEEKS: u16 = 6;
const SHORT_SESSION_S: u32 = 30 * 60;
/// The devices of the rides, in this order.
const TRAINER: SourceId = SourceId(0);
const PEDALS: SourceId = SourceId(1);
const STRAP: SourceId = SourceId(2);

/// What was made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DemoData {
    /// The plan under way, followed since two weeks ago.
    pub plan: Id<Plan>,
    /// The short plan beside it, followed from this week.
    pub beside: Id<Plan>,
    /// The rides, oldest first.
    pub rides: Vec<Id<Ride>>,
}

impl App {
    /// Fills an app without plans and rides with example data. Takes some seconds. Not
    /// with an account connected: what is invented must not get there.
    pub fn fill_with_demo(&self) -> Reply<DemoData> {
        self.submit(fill)
    }
}

fn fill(core: &Arc<Core>) -> Result<DemoData> {
    let is_empty = core
        .store
        .read(|reader| Ok(reader.all::<Plan>()?.is_empty() && reader.all::<Ride>()?.is_empty()))?;
    if !is_empty {
        return Err(AppError::NotNow(
            "There are plans or rides already: example data only goes where there is nothing.",
        ));
    }
    if core.sync.is_connected() {
        return Err(AppError::NotNow(
            "An account of intervals.icu is connected: example data must not get there.",
        ));
    }
    let now = core.now();
    let today = now.date();
    let start = monday(today).saturating_sub((WEEKS_DONE * 7).days());
    let plan = shifted_plan(start)?;
    let (plan, beside) = core.store.write(|writer| {
        let plan = writer.import_plan(Source::Coach, &plan)?.plan;
        // As if it had been followed back then: the days gone by are placed too.
        writer.follow_from(plan, start, 1, start)?;
        let beside = follow_beside(writer, plan, today)?;
        let from = monday(today).saturating_sub((WEEKS_DONE * 7 + 30).days());
        for value in [
            ProfileValue::Weight(WEIGHT_KG),
            ProfileValue::Height(178.0),
            ProfileValue::BirthYear(1988),
            ProfileValue::MaxHeartRate(MAX_HEART_RATE),
            ProfileValue::ThresholdHeartRate(THRESHOLD_HEART_RATE),
            ProfileValue::RestingHeartRate(52),
            ProfileValue::Ftp(FTP.0.unsigned_abs() - 10),
        ] {
            set(writer, from, value)?;
        }
        set(writer, start, ProfileValue::Ftp(FTP.0.unsigned_abs()))?;
        writer.insert(
            Source::User,
            Bike {
                is_default: true,
                ..Bike::road("Road bike")
            },
        )?;
        for device in devices(&now) {
            writer.insert(Source::User, device)?;
        }
        Ok((plan, beside))
    })?;
    for device in devices(&now) {
        core.hub.remember(device);
    }
    // As every command does: what it says is in is shown by the time it is answered.
    devices::show(core);
    import_route(&core.store, course().as_bytes(), "Demo loop")?;
    let rides = ride_the_past(core, plan, &now)?;
    core.store.write(|writer| {
        writer.insert(
            Source::Coach,
            LogEntry {
                date: today,
                text: "The first two weeks went well: heart rate stays steady across the \
                       sweet-spot efforts. The long ride may grow by a quarter of an hour."
                    .to_owned(),
                links: rides
                    .last()
                    .map(|ride| EntityLink::Ride(*ride))
                    .into_iter()
                    .collect(),
            },
        )
    })?;
    Ok(DemoData {
        plan,
        beside,
        rides,
    })
}

fn set(
    writer: &mut coach_store::Writer<'_>,
    from: Date,
    value: ProfileValue,
) -> std::result::Result<(), coach_store::Error> {
    let note = String::new();
    writer.set_profile(Source::User, ProfileEntry { from, value, note })?;
    Ok(())
}

/// The example plan, its goal moved so that it falls in the plan's last week when the
/// plan is followed from the Monday `start`.
fn shifted_plan(start: Date) -> Result<PlanFile> {
    let mut plan = PlanFile::from_json(PLAN).map_err(|problems| AppError::File {
        name: "the example plan".to_owned(),
        problems,
    })?;
    let weeks = plan.weeks;
    if let Some(date) = plan.goal.as_mut().and_then(|goal| goal.date.as_mut())
        && let Some(moved) = date_of(start, 1, weeks, PlanDay::of(*date))
    {
        *date = moved;
    }
    Ok(plan)
}

/// A short plan with a goal of its own, followed from this week: one session a week, on
/// the weekday of the next session of `plan`, so that a day has one of each.
fn follow_beside(
    writer: &mut coach_store::Writer<'_>,
    plan: Id<Plan>,
    today: Date,
) -> std::result::Result<Id<Plan>, coach_store::Error> {
    let next = writer
        .sessions_of(plan)?
        .into_iter()
        .map(|session| session.data.date)
        .filter(|date| *date >= today)
        .min()
        .unwrap_or(today);
    let day = PlanDay::of(next);
    let starts = monday(today);
    let file = PlanFile {
        name: "Club hill climb".to_owned(),
        goal: Some(GoalEvent {
            name: "Club hill climb".to_owned(),
            date: date_of(starts, 1, SHORT_WEEKS, PlanDay::Sunday),
            notes: "Eight minutes, as hard as they go.".to_owned(),
        }),
        weeks: SHORT_WEEKS,
        sessions: (1..=SHORT_WEEKS)
            .map(|week| FileSession {
                week,
                day,
                title: Some("Core and balance".to_owned()),
                workout: None,
                test: None,
                duration_s: Some(SHORT_SESSION_S),
                notes: String::new(),
            })
            .collect(),
        ..PlanFile::default()
    };
    let beside = writer.import_plan(Source::Coach, &file)?.plan;
    writer.follow_from(beside, starts, 1, today)?;
    Ok(beside)
}

/// The devices of the simulator, so that an app on it finds them.
fn devices(now: &Zoned) -> Vec<Device> {
    let device =
        |address: &str, name: &str, capabilities: &[Capability], roles: &[DeviceRole]| Device {
            address: address.to_owned(),
            name: name.to_owned(),
            label: None,
            capabilities: capabilities.to_vec(),
            roles: roles.to_vec(),
            last_seen: Some(now.timestamp()),
            battery_percent: None,
        };
    let [trainer, pedals, strap] = capabilities();
    vec![
        device(
            sim::TRAINER_ADDRESS,
            sim::TRAINER,
            trainer,
            &[DeviceRole::Trainer],
        ),
        device(
            sim::PEDALS_ADDRESS,
            sim::PEDALS,
            pedals,
            &[DeviceRole::PowerReference],
        ),
        device(
            sim::HEART_RATE_ADDRESS,
            sim::HEART_RATE,
            strap,
            &[DeviceRole::HeartRate],
        ),
    ]
}

fn capabilities() -> [&'static [Capability]; 3] {
    [
        &[
            Capability::Power,
            Capability::Cadence,
            Capability::TrainerControl,
        ],
        &[Capability::Power, Capability::Cadence],
        &[Capability::HeartRate],
    ]
}

/// Rides the sessions before today: all but one, which is skipped, and one that is
/// missed.
fn ride_the_past(core: &Arc<Core>, plan: Id<Plan>, now: &Zoned) -> Result<Vec<Id<Ride>>> {
    let today = now.date();
    let sessions: Vec<Record<PlannedSession>> = core
        .store
        .read(|reader| reader.sessions_of(plan))?
        .into_iter()
        .filter(|session| session.data.date < today)
        .collect();
    let last = sessions.len().saturating_sub(1);
    let mut rides = Vec::new();
    for (index, session) in (0..).zip(&sessions) {
        match index {
            2 => {
                core.store.write(|writer| {
                    writer.edit(session.id, |s| s.status = SessionStatus::Skipped)
                })?;
                continue;
            }
            5 => continue,
            _ => {}
        }
        let started = session
            .data
            .date
            .to_datetime(time(17, 30, 0, 0))
            .to_zoned(now.time_zone().clone())
            .unwrap_or_else(|_| now.clone());
        let is_last = index == last;
        rides.push(ride(core, session, &started, index as u64, is_last)?);
    }
    Ok(rides)
}

/// Makes one ride of a session. In the last one the rider ends with a sprint, which
/// takes his heart rate above his maximum.
fn ride(
    core: &Arc<Core>,
    session: &Record<PlannedSession>,
    started: &Zoned,
    seed: u64,
    has_sprint: bool,
) -> Result<Id<Ride>> {
    let fail = |error: &dyn std::fmt::Display| AppError::Ride {
        cause: None,
        reason: error.to_string(),
        is_passing: false,
    };
    let protocol = FtpProtocol::default();
    let workout: Option<Workout> = session.data.workout_by(protocol).map(Cow::into_owned);
    let mode = match &workout {
        Some(workout) => RideMode::workout(resolve(workout, FTP).map_err(|e| fail(&e))?),
        None => RideMode::free(),
    };
    let length = session
        .data
        .planned_duration(protocol)
        .unwrap_or_default()
        .as_secs();
    let config = RideConfig {
        weight_kg: Some(WEIGHT_KG as f32),
        ftp: Some(FTP),
        ..RideConfig::default()
    };
    let addresses = [
        (sim::TRAINER_ADDRESS, sim::TRAINER),
        (sim::PEDALS_ADDRESS, sim::PEDALS),
        (sim::HEART_RATE_ADDRESS, sim::HEART_RATE),
    ];
    let devices = [TRAINER, PEDALS, STRAP]
        .into_iter()
        .zip(addresses)
        .zip(capabilities())
        .map(|((source, (id, name)), can)| DeviceInfo::new(source, id, name, can))
        .collect();
    let mut machine = RideMachine::new(mode, devices, Roles::default(), config, Instant(0))
        .map_err(|error| fail(&error))?;
    let athlete = Athlete {
        ftp_w: FTP.0,
        weight_kg: Some(WEIGHT_KG as f32),
    };
    let header = Header {
        utc_offset_s: Some(started.offset().seconds()),
        workout: machine.workout().map(Into::into),
        mode: Some(machine.mode()),
        devices: machine.device_records(),
        ..Header::new(env!("CARGO_PKG_VERSION"), started.timestamp(), athlete)
    };
    let (dir, mut writer) = core
        .store
        .ride_store()
        .create(&header)
        .map_err(|error| fail(&error))?;
    // Nothing is lost if this is interrupted: it can be made again.
    writer.set_sync_interval(Duration::MAX);
    let mut body = Body::new(seed);
    let mut inputs: Vec<Input> = [TRAINER, PEDALS, STRAP]
        .map(|source| {
            Input::Device(DeviceEvent::Notice {
                source,
                at: Instant(0),
                notice: Notice::Connected,
            })
        })
        .into();
    'ride: for second in 0..length + 60 {
        let at = Instant(second * 1000);
        let is_sprinting = has_sprint && (length - 200..length - 160).contains(&second);
        inputs.extend(body.readings(machine_load(&machine), is_sprinting, at));
        inputs.push(Input::Tick);
        if workout.is_none() && second >= length {
            inputs.push(Input::Command(RideCommand::Finish));
        }
        while !inputs.is_empty() {
            for input in std::mem::take(&mut inputs) {
                for effect in machine.handle(input, at) {
                    match effect {
                        Effect::Record(entry) => {
                            writer.append(&entry).map_err(|error| fail(&error))?;
                        }
                        Effect::Trainer { number, order } => {
                            inputs.push(Input::TrainerAnswer(Answer {
                                number,
                                order,
                                reply: TrainerReply::Done(match order {
                                    Order::Hold(_) => None,
                                    Order::Release => Some("level-road"),
                                }),
                            }))
                        }
                        Effect::End(_) => break 'ride,
                        Effect::Refuse(_) => {}
                    }
                }
            }
        }
    }
    drop(writer);
    finalise(&dir).map_err(|error| fail(&error))?;
    let context = RideContext {
        resistance: if workout.is_some() {
            Resistance::Workout
        } else {
            Resistance::Slope(0.0)
        },
        session: Some(session.id),
        workout,
        course: None,
        world: None,
    };
    context.write(&dir).map_err(|error| fail(&error))?;
    take_in(core, &dir, Some(&context))
}

fn machine_load(machine: &RideMachine) -> Option<Load> {
    machine.snapshot().resistance.and_then(|r| r.held)
}

/// The invented rider: his power follows the load, his heart the power.
struct Body {
    noise: u64,
    power: f64,
    heart_rate: f64,
    seconds: f64,
}

impl Body {
    fn new(seed: u64) -> Self {
        Self {
            noise: seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1,
            power: 90.0,
            heart_rate: 92.0,
            seconds: 0.0,
        }
    }

    /// From −1 to 1, the same for the same seed.
    fn jitter(&mut self) -> f64 {
        // xorshift64: more than enough for this.
        self.noise ^= self.noise << 13;
        self.noise ^= self.noise >> 7;
        self.noise ^= self.noise << 17;
        (self.noise % 2001) as f64 / 1000.0 - 1.0
    }

    fn readings(&mut self, load: Option<Load>, is_sprinting: bool, at: Instant) -> Vec<Input> {
        self.seconds += 1.0;
        let wanted = match load {
            _ if is_sprinting => 480.0,
            Some(Load::Power(watts)) => watts.as_f64(),
            // Up to himself: an easy ride with some life in it.
            _ => 140.0 + 14.0 * (self.seconds / 310.0).sin() + 6.0 * (self.seconds / 47.0).sin(),
        };
        self.power += (wanted - self.power) * 0.4;
        // Drifts up over the hours, as it does.
        let drift = self.seconds / 3600.0 * 4.0;
        let steady = 74.0 + self.power / FTP.as_f64() * 92.0 + drift;
        let pace = if is_sprinting { 0.09 } else { 0.022 };
        self.heart_rate += (steady - self.heart_rate) * pace;
        self.heart_rate = self.heart_rate.min(f64::from(MAX_HEART_RATE) + 3.0);
        let trainer = self.power + 2.0 * self.jitter();
        let pedals = self.power * 0.98 + 5.0 * self.jitter();
        let cadence = 88.0 + 2.0 * self.jitter() + if is_sprinting { 16.0 } else { 0.0 };
        let heart_rate = self.heart_rate + 0.8 * self.jitter();
        [
            (TRAINER, Reading::Power(Watts::rounded(trainer))),
            (PEDALS, Reading::Power(Watts::rounded(pedals))),
            (PEDALS, Reading::Cadence(Rpm(cadence as f32))),
            (STRAP, Reading::HeartRate(Bpm(heart_rate.round() as u16))),
        ]
        .into_iter()
        .map(|(source, reading)| {
            let sample = Sample {
                source,
                at,
                reading,
            };
            Input::Device(DeviceEvent::Sample(sample))
        })
        .collect()
    }
}

/// A hilly loop somewhere in the Flemish Ardennes that no road follows.
fn course() -> String {
    const POINTS: u32 = 600;
    let mut gpx = String::from(
        "<?xml version=\"1.0\"?>\n<gpx version=\"1.1\" creator=\"Coach\" \
         xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><name>Demo loop</name><trkseg>\n",
    );
    for i in 0..=POINTS {
        let turn = std::f64::consts::TAU * f64::from(i) / f64::from(POINTS);
        let radius = 1.0 + 0.22 * (3.0 * turn).sin() + 0.1 * (7.0 * turn + 1.0).sin();
        let latitude = 50.80 + 0.035 * radius * turn.sin();
        let longitude = 3.65 + 0.055 * radius * turn.cos();
        let hill =
            |at: f64, width: f64, height: f64| height * (-((turn - at) / width).powi(2)).exp();
        let altitude = 25.0
            + hill(1.2, 0.08, 55.0)
            + hill(2.4, 0.10, 80.0)
            + hill(3.9, 0.06, 45.0)
            + hill(5.1, 0.12, 95.0);
        gpx += &format!(
            "<trkpt lat=\"{latitude:.6}\" lon=\"{longitude:.6}\"><ele>{altitude:.1}</ele></trkpt>\n"
        );
    }
    gpx + "</trkseg></trk></gpx>\n"
}
