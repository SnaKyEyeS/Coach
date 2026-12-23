//! A synthetic 20-minute ride: the engine, the power controller and the
//! simulated trainer of `coach-core`, wired as the session will wire them, and
//! journalled.

// Each test binary uses its own part of this.
#![allow(dead_code)]

use core::time::Duration;

use coach_core::control::sim::{Plant, PlantConfig};
use coach_core::control::{Command, Demand, Matching, PowerMatch, PowerMatchConfig};
use coach_core::engine::{Engine, EngineConfig, Input, Phase};
use coach_core::metrics::{MetricsConfig, RideMetrics};
use coach_core::physics::{RidingParameters, VirtualBike};
use coach_core::sample::{BalanceReference, PowerBalance, Reading, Sample, SourceId};
use coach_core::units::{Bpm, Celsius, GradePercent, Instant, MetresPerSecond, Rpm, Watts};
use coach_core::workout::{Limits, Step, Target, Workout};
use coach_record::journal::{
    Athlete, Body, Capability, DeviceRecord, Entry, Header, JournalWriter, Role, TrainerCommand,
    TravelRecord,
};
use coach_record::{Replay, Ride};

pub type AnyError = Box<dyn std::error::Error>;

pub const PEDALS: SourceId = SourceId(1);
pub const TRAINER: SourceId = SourceId(2);
pub const STRAP: SourceId = SourceId(3);
pub const FTP: Watts = Watts(190);
pub const PAUSE_AT_S: u64 = 720;
pub const PAUSE_S: u64 = 30;
pub const STEPS: usize = 7;

pub struct Synthetic {
    pub journal: Vec<u8>,
    /// The ride as replayed while it was written.
    pub live: Ride,
    /// The core's own metrics, fed as the session would feed them for display.
    pub displayed: RideMetrics,
}

fn workout() -> Workout {
    let minutes = |m: u64| Duration::from_secs(m * 60);
    let block = [
        Step::new(minutes(3), Target::percent(100.0)).with_cue("Threshold"),
        Step::new(minutes(2), Target::percent(55.0)),
    ];
    Workout::new("Synthetic 3x3")
        .step(Step::new(minutes(5), Target::percent_ramp(45.0, 75.0)).with_cue("Warm up"))
        .repeat(3, &block)
}

fn device(
    source: SourceId,
    name: &str,
    capabilities: &[Capability],
    roles: &[Role],
) -> DeviceRecord {
    DeviceRecord {
        source: source.0,
        id: format!("00:00:00:00:00:0{}", source.0),
        name: Some(name.to_owned()),
        capabilities: capabilities.to_vec(),
        roles: roles.to_vec(),
    }
}

struct Journal {
    writer: JournalWriter<Vec<u8>>,
    replay: Replay,
}

impl Journal {
    fn entry(&mut self, entry: &Entry) -> Result<(), AnyError> {
        self.writer.append(entry)?;
        self.replay.apply(entry);
        Ok(())
    }

    fn sample(&mut self, source: SourceId, at: Instant, reading: Reading) -> Result<(), AnyError> {
        let sample = Sample {
            source,
            at,
            reading,
        };
        let entry = Entry::from_sample(&sample).ok_or("a sample that is no number")?;
        self.entry(&entry)
    }
}

pub fn ride() -> Result<Synthetic, AnyError> {
    let resolved = workout().resolve(FTP, &Limits::default())?;
    let athlete = Athlete {
        ftp_w: FTP.0,
        weight_kg: Some(60.0),
    };
    let mut header = Header::new("0.1.0", "2026-12-22T17:00:00Z".parse()?, athlete);
    header.utc_offset_s = Some(3600);
    header.workout = Some((&resolved).into());
    header.devices = vec![
        device(
            PEDALS,
            "Simulated pedals",
            &[
                Capability::Power,
                Capability::Cadence,
                Capability::Temperature,
            ],
            &[Role::PowerReference],
        ),
        device(
            TRAINER,
            "Simulated trainer",
            &[
                Capability::Power,
                Capability::Speed,
                Capability::TrainerControl,
            ],
            &[Role::ControlledTrainer],
        ),
        device(STRAP, "Simulated strap", &[Capability::HeartRate], &[]),
    ];

    let mut journal = Journal {
        writer: JournalWriter::create(Vec::new(), &header)?,
        replay: Replay::new(header),
    };
    let mut engine = Engine::new(resolved, EngineConfig::default());
    let mut plant = Plant::new(PlantConfig::default(), 7);
    let mut controller = PowerMatch::new(PowerMatchConfig::default(), Matching::On)?;
    let mut displayed = RideMetrics::new(MetricsConfig::new(FTP), Instant(0));
    let mut bike = VirtualBike::new(RidingParameters::default());
    let mut heart_rate: f64 = 75.0;
    let mut beat_at = 0.0;
    let mut now = Instant(0);
    let mut update = engine.handle(Input::Start, now);
    let mut target = None;
    let mut commanded = 0.0;
    loop {
        for event in &update.events {
            journal.entry(&Entry::from_event(event))?;
            if matches!(event.kind, coach_core::engine::EventKind::Paused(_)) {
                displayed.pause(event.at);
            }
            if event.kind == coach_core::engine::EventKind::Resumed {
                displayed.resume(event.at);
            }
        }
        if matches!(update.snapshot.phase, Phase::Finished(_)) {
            displayed.advance(now);
            break;
        }
        if target != Some(update.snapshot.setpoint) {
            target = Some(update.snapshot.setpoint);
            journal.entry(&Entry::new(
                now,
                Body::Target(update.snapshot.setpoint.into()),
            ))?;
        }
        let demand = Demand::from_engine(&engine);
        let decision = controller.update(demand, now);
        let sent = match decision.command {
            Command::Hold => None,
            Command::SetPower(watts) => {
                plant.command(watts);
                commanded = watts.as_f64();
                Some(TrainerCommand::TargetPower { watts: watts.0 })
            }
            Command::Release => {
                plant.release();
                Some(TrainerCommand::ErgOff)
            }
        };
        if let Some(command) = sent {
            journal.entry(&Entry::new(now, Body::Command(command)))?;
            let diagnostics = (&decision.diagnostics).into();
            journal.entry(&Entry::new(now, Body::Controller(diagnostics)))?;
        }

        now.0 += 1000;
        for report in plant.advance(now) {
            // Stamped a little inside the second, as radio packets arrive.
            let at = Instant(report.at.0 - 400);
            let measured = report.trainer.unwrap_or_default();
            controller.trainer_power(measured, at);
            journal.sample(TRAINER, at, Reading::Power(measured))?;
            // The flywheel is in too big a gear; the bicycle is what counts.
            journal.sample(TRAINER, at, Reading::Speed(MetresPerSecond(11.1)))?;
            bike.advance(measured, GradePercent(0.0), Duration::from_secs(1));
            let travel = TravelRecord {
                distance_m: bike.distance().0,
                speed_mps: bike.speed().0,
            };
            if update.snapshot.phase == Phase::Running {
                journal.entry(&Entry::new(at, Body::Travel(travel)))?;
            }
            if let Some((watts, cadence)) = report.pedals {
                controller.reference_power(watts, at);
                controller.reference_cadence(cadence, at);
                displayed.power(watts, at);
                displayed.cadence(cadence, at);
                journal.sample(PEDALS, at, Reading::Power(watts))?;
                journal.sample(PEDALS, at, Reading::Cadence(Rpm(cadence.0.round())))?;
                let balance = PowerBalance {
                    percent: 50.0 + ((at.0 / 1000) % 5) as f32 - 2.0,
                    reference: BalanceReference::Right,
                };
                journal.sample(PEDALS, at, Reading::Balance(balance))?;
            }
            // The heart follows the effort with a minute's lag.
            let aim = 75.0 + 0.45 * commanded;
            heart_rate += (aim - heart_rate) / 60.0;
            let bpm = Bpm(heart_rate.round() as u16);
            displayed.heart_rate(bpm, at);
            journal.sample(STRAP, at, Reading::HeartRate(bpm))?;
            let mut beats = Vec::new();
            while beat_at < at.0 as f64 {
                let jitter = f64::from((beats.len() % 3) as u8) * 4.0;
                let interval = 60_000.0 / heart_rate + jitter;
                beat_at += interval;
                beats.push(interval as f32);
            }
            journal.sample(STRAP, at, Reading::RrIntervals(beats))?;
            if (at.0 / 1000).is_multiple_of(10) {
                let celsius = Celsius(18.0 + (at.0 / 240_000) as f32);
                journal.sample(PEDALS, at, Reading::Temperature(celsius))?;
            }
        }
        let input = if now.0 == PAUSE_AT_S * 1000 {
            Input::Pause
        } else if now.0 == (PAUSE_AT_S + PAUSE_S) * 1000 {
            Input::Resume
        } else {
            Input::Tick
        };
        update = engine.handle(input, now);
        journal.writer.tick(now)?;
    }
    Ok(Synthetic {
        journal: journal.writer.into_sink(),
        live: journal.replay.finish()?,
        displayed,
    })
}
