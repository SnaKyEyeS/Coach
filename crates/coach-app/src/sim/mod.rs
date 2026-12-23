//! A ride without devices: the real ride logic of `coach-session`, fed by the
//! core's simulated trainer, pedals and rider instead of Bluetooth.
//!
//! It advances in fixed steps of one second, so the same commands at the same
//! times always give the same ride.

mod noise;
mod workout;

use std::error::Error;
use std::time::Duration;

use coach_core::control::sim::{Plant, PlantConfig};
use coach_core::sample::{Capability, Reading, Sample, SourceId};
use coach_core::units::{Bpm, Celsius, Instant, Rpm, Watts};
use coach_core::workout::Limits;
use coach_devices::device::{DeviceEvent, Notice};
use coach_session::{
    DeviceInfo, Effect, Input, Order, PauseCause, RideCommand, RideConfig, RideMachine,
    RideSnapshot, RideState, Roles,
};

use crate::feed::RideFeed;
use noise::Noise;

const STEP: Duration = Duration::from_secs(1);
const FTP: Watts = Watts(190);
const PEDALS: SourceId = SourceId(0);
const TRAINER: SourceId = SourceId(1);
const STRAP: SourceId = SourceId(2);
const RESTING_HEART_RATE: f32 = 62.0;
/// The devices take this long to connect, in milliseconds.
const CONNECTED_AT: u64 = 3000;
/// The heart-rate strap drops out once, at this ride time in seconds, so that
/// the screen shows a lost link.
const DROPOUT: std::ops::Range<u64> = 27 * 60..27 * 60 + 12;

/// The simulated ride.
#[derive(Debug, Clone)]
pub struct Simulator {
    machine: RideMachine,
    plant: Plant,
    noise: Noise,
    heart_rate: f32,
    strap_is_lost: bool,
    speed_factor: f64,
    /// Time owed but not yet simulated.
    pending: Duration,
    now: Instant,
}

fn devices() -> Vec<DeviceInfo> {
    use Capability as C;
    let mut pedals = DeviceInfo::new(
        PEDALS,
        "sim:pedals",
        "Assioma PRO RS",
        &[C::Power, C::Cadence, C::Temperature],
    );
    pedals.label = Some("Pedals".to_owned());
    vec![
        pedals,
        DeviceInfo::new(
            TRAINER,
            "sim:trainer",
            "KICKR CORE 2",
            &[C::Power, C::TrainerControl],
        ),
        DeviceInfo::new(STRAP, "sim:strap", "Polar H10", &[C::HeartRate]),
    ]
}

impl Simulator {
    /// A ride not yet started, running `speed_factor` times faster than real,
    /// optionally over a rolling virtual road.
    ///
    /// # Errors
    /// Never, as long as the built-in workout and road are valid.
    pub fn new(speed_factor: f64, has_course: bool) -> Result<Self, Box<dyn Error + Send + Sync>> {
        let config = RideConfig {
            course: has_course.then(workout::rolling_road).transpose()?,
            weight_kg: Some(60.0),
            ..RideConfig::default()
        };
        let workout = workout::sweet_spot().resolve(FTP, &Limits::default())?;
        let now = Instant(0);
        Ok(Self {
            machine: RideMachine::new(workout, devices(), Roles::default(), config, now)?,
            plant: Plant::new(PlantConfig::kickr_core_2(), 7),
            noise: Noise::new(0x00C0_AC11),
            heart_rate: 84.0,
            strap_is_lost: false,
            speed_factor,
            pending: Duration::ZERO,
            now,
        })
    }

    /// Plays the ride until `at` of ride time.
    pub fn fast_forward(&mut self, at: Duration) {
        loop {
            let snapshot = self.machine.snapshot();
            if snapshot.elapsed >= at || snapshot.state == RideState::Finished {
                break;
            }
            self.step();
        }
    }

    fn input(&mut self, input: Input) {
        for effect in self.machine.handle(input, self.now) {
            match effect {
                Effect::Trainer(Order::SetPower(watts)) => self.plant.command(watts),
                Effect::Trainer(Order::Release) => self.plant.release(),
                // Nothing is kept of a simulated ride.
                Effect::Record(_) | Effect::End(_) => {}
            }
        }
    }

    fn notice(&mut self, source: SourceId, notice: Notice) {
        self.input(Input::Device(DeviceEvent::Notice {
            source,
            at: self.now,
            notice,
        }));
    }

    fn sample(&mut self, source: SourceId, reading: Reading) {
        self.input(Input::Device(DeviceEvent::Sample(Sample {
            source,
            at: self.now,
            reading,
        })));
    }

    /// Simulates one second.
    fn step(&mut self) {
        self.now.0 += STEP.as_millis() as u64;
        let snapshot = self.machine.snapshot();
        self.move_legs(&snapshot);
        let reports = self.plant.advance(self.now);
        if self.now.0 == CONNECTED_AT {
            self.connect();
        }
        if self.now.0 >= CONNECTED_AT {
            for report in reports {
                if let Some(watts) = report.trainer {
                    self.sample(TRAINER, Reading::Power(watts));
                }
                if let Some((watts, cadence)) = report.pedals {
                    self.sample(PEDALS, Reading::Power(watts));
                    self.sample(PEDALS, Reading::Cadence(cadence));
                }
            }
            let warmth = 1.0 - (-snapshot.elapsed.as_secs_f32() / 1500.0).exp();
            let celsius = Celsius(19.0 + 3.0 * warmth);
            self.sample(PEDALS, Reading::Temperature(celsius));
            self.beat(snapshot.elapsed);
        }
        self.input(Input::Tick);
    }

    fn connect(&mut self) {
        for (source, battery) in [(PEDALS, Some(82)), (TRAINER, None), (STRAP, Some(64))] {
            self.notice(source, Notice::Connected);
            if let Some(percent) = battery {
                self.input(Input::Device(DeviceEvent::Battery {
                    source,
                    at: self.now,
                    percent,
                }));
            }
        }
    }

    /// The rider pedals, not quite evenly, and rests during a pause.
    fn move_legs(&mut self, snapshot: &RideSnapshot) {
        let wave = (snapshot.elapsed.as_secs_f32() / 47.0).sin() * 2.5;
        let cadence = 90.0 + wave + self.noise.next_signed() * 3.0;
        let rests = snapshot.state == RideState::Paused(PauseCause::Rider);
        self.plant
            .set_cadence(Rpm(if rests { 0.0 } else { cadence }));
    }

    /// The heart follows the power with a long lag and drifts up over the ride.
    fn beat(&mut self, elapsed: Duration) {
        let drift = elapsed.as_secs_f32() / 60.0 * 0.16;
        let effort = (self.plant.power() / FTP.as_f64()) as f32;
        let steady = 92.0 + 64.0 * effort + drift;
        let tau = if steady > self.heart_rate { 40.0 } else { 55.0 };
        self.heart_rate += (steady - self.heart_rate) / tau + self.noise.next_signed() * 0.6;
        self.heart_rate = self.heart_rate.max(RESTING_HEART_RATE);

        let is_lost = DROPOUT.contains(&elapsed.as_secs());
        if is_lost != self.strap_is_lost {
            self.strap_is_lost = is_lost;
            self.notice(
                STRAP,
                if is_lost {
                    Notice::Lost
                } else {
                    Notice::Reconnected
                },
            );
        }
        if !is_lost {
            self.sample(
                STRAP,
                Reading::HeartRate(Bpm(self.heart_rate.round() as u16)),
            );
        }
    }
}

impl RideFeed for Simulator {
    fn advance(&mut self, elapsed: Duration) {
        self.pending += elapsed.mul_f64(self.speed_factor);
        while self.pending >= STEP {
            self.pending -= STEP;
            self.step();
        }
    }

    fn command(&mut self, command: RideCommand) {
        self.input(Input::Command(command));
    }

    fn snapshot(&self) -> RideSnapshot {
        self.machine.snapshot()
    }
}

#[cfg(test)]
mod tests {
    use coach_session::{Alert, LinkState, Zone};

    use super::*;

    type TestResult = Result<(), Box<dyn Error + Send + Sync>>;

    fn at(minutes: u64, seconds: u64) -> Result<Simulator, Box<dyn Error + Send + Sync>> {
        let mut sim = Simulator::new(1.0, false)?;
        sim.fast_forward(Duration::from_secs(minutes * 60 + seconds));
        Ok(sim)
    }

    #[test]
    fn the_same_ride_twice_is_identical() -> TestResult {
        assert_eq!(at(23, 0)?.snapshot(), at(23, 0)?.snapshot());
        Ok(())
    }

    #[test]
    fn frame_timing_does_not_change_the_ride() -> TestResult {
        let mut coarse = Simulator::new(1.0, false)?;
        coarse.advance(Duration::from_secs(90));
        let mut fine = Simulator::new(1.0, false)?;
        for _ in 0..900 {
            fine.advance(Duration::from_millis(100));
        }
        assert_eq!(coarse.snapshot(), fine.snapshot());
        Ok(())
    }

    #[test]
    fn speed_factor_scales_time() -> TestResult {
        let mut sim = Simulator::new(20.0, false)?;
        sim.advance(Duration::from_secs(1));
        // Started once the devices were connected.
        assert_eq!(sim.snapshot().elapsed, Duration::from_secs(17));
        Ok(())
    }

    #[test]
    fn it_waits_for_the_devices_and_starts_by_itself() -> TestResult {
        let mut sim = at(0, 0)?;
        let snapshot = sim.snapshot();
        assert_eq!(snapshot.state, RideState::Ready);
        assert!(
            snapshot
                .devices
                .iter()
                .all(|d| d.link == LinkState::Connecting)
        );
        sim.advance(Duration::from_secs(4));
        let snapshot = sim.snapshot();
        assert_eq!(snapshot.state, RideState::Riding);
        let batteries: Vec<_> = snapshot.devices.iter().map(|d| d.battery).collect();
        assert_eq!(batteries, [Some(82), None, Some(64)]);
        assert_eq!(&*snapshot.power.source, "Pedals");
        Ok(())
    }

    #[test]
    fn power_follows_the_interval_target_and_heart_rate_rises() -> TestResult {
        let warm_up = at(5, 0)?.snapshot();
        let interval = at(18, 0)?.snapshot();
        assert_eq!(interval.target, Some(Watts(171)));
        let average = interval.step_average.unwrap_or_default().0;
        assert!((167..=175).contains(&average), "{average}");
        assert!(interval.heart_rate > warm_up.heart_rate);
        assert!(
            interval
                .heart_rate
                .is_some_and(|hr| (140..=170).contains(&hr.0))
        );
        assert_eq!(interval.alerts[..], []);
        Ok(())
    }

    #[test]
    fn a_pause_stops_time_and_the_legs() -> TestResult {
        let mut sim = at(12, 0)?;
        sim.command(RideCommand::TogglePause);
        sim.advance(Duration::from_secs(30));
        let paused = sim.snapshot();
        assert_eq!(paused.elapsed, Duration::from_secs(720));
        assert_eq!(paused.target, Some(Watts(171)));
        assert!(paused.power.watts.is_some_and(|w| w.0 < 10), "{paused:?}");
        sim.command(RideCommand::TogglePause);
        sim.advance(Duration::from_secs(1));
        assert_eq!(sim.snapshot().elapsed, Duration::from_secs(721));
        Ok(())
    }

    #[test]
    fn skipping_moves_in_the_workout_but_not_in_time() -> TestResult {
        let mut sim = at(12, 0)?;
        sim.command(RideCommand::SkipStep);
        let snapshot = sim.snapshot();
        assert_eq!(snapshot.position(), Duration::from_secs(20 * 60));
        assert_eq!(snapshot.elapsed, Duration::from_secs(12 * 60));
        assert_eq!(snapshot.step.map(|s| s.index), Some(2));
        Ok(())
    }

    #[test]
    fn the_strap_drops_out_once() -> TestResult {
        let lost = at(27, 5)?.snapshot();
        assert_eq!(lost.heart_rate, None);
        assert_eq!(lost.devices[2].link, LinkState::Lost);
        assert_eq!(lost.alerts[..], [Alert::HeartRateLost]);
        let back = at(27, 30)?.snapshot();
        assert!(back.heart_rate.is_some());
        assert_eq!(back.devices[2].link, LinkState::Connected);
        Ok(())
    }

    #[test]
    fn only_a_course_has_climbing() -> TestResult {
        assert_eq!(at(20, 0)?.snapshot().course, None);
        let mut hilly = Simulator::new(1.0, true)?;
        hilly.fast_forward(Duration::from_secs(20 * 60));
        let course = hilly.snapshot().course;
        assert!(course.is_some_and(|c| c.climbed.0 > 20.0), "{course:?}");
        Ok(())
    }

    #[test]
    fn the_target_zone_ignores_the_measured_power() -> TestResult {
        assert_eq!(at(18, 0)?.snapshot().target_zone(), Some(Zone::Z3));
        assert_eq!(at(22, 0)?.snapshot().target_zone(), Some(Zone::Z1));
        assert_eq!(at(90, 0)?.snapshot().target_zone(), None);
        Ok(())
    }

    #[test]
    fn the_ride_finishes_after_an_hour() -> TestResult {
        let snapshot = at(90, 0)?.snapshot();
        assert_eq!(snapshot.state, RideState::Finished);
        assert_eq!(snapshot.elapsed, Duration::from_secs(3600));
        assert_eq!(snapshot.target, None);
        assert!(!snapshot.is_in_progress());
        Ok(())
    }
}
