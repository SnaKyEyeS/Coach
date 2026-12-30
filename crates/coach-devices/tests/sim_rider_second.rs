//! The simulated rider by a second reader (issue 115): what legs can do on a wheel that stands, that a brake
//! has stopped, or that runs on. Of this simulation only: no person and no trainer has been measured for it.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::time::Duration;

use coach_core::codec::ftms::{ControlPointCommand, SimulationParameters};
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::units::{GradePercent, Watts};
use coach_devices::transport::sim::{SimTransport, TRAINER};
use coach_devices::transport::{CharacteristicId, Connection, Notifications, Transport, WriteKind};

const EFFORT: f64 = 200.0;

async fn millis(millis: u64) {
    tokio::time::sleep(Duration::from_millis(millis)).await;
}

/// A rider of 200 W on a trainer with one gear, and what tells it its load.
struct Bench {
    sim: SimTransport,
    trainer: Box<dyn Connection>,
    _answers: Notifications,
}

impl Bench {
    async fn new(flywheel: f64) -> Self {
        let sim = SimTransport::new(1).with_one_gear();
        sim.set_plant(RoadPlantConfig {
            power: EFFORT,
            flywheel,
            ..RoadPlantConfig::default()
        });
        let mut scan = sim.scan().await.unwrap();
        let trainer = loop {
            let found = scan.recv().await.unwrap();
            if found.name.as_deref() == Some(TRAINER) {
                break sim.connect(&found.id).await.unwrap();
            }
        };
        let bench = Self {
            _answers: trainer.subscribe(Self::control()).await.unwrap(),
            sim,
            trainer,
        };
        bench.tell(ControlPointCommand::RequestControl).await;
        bench
    }

    fn control() -> CharacteristicId {
        CharacteristicId::standard(0x1826, 0x2AD9)
    }

    async fn tell(&self, command: ControlPointCommand) {
        let data = command.encode();
        let kind = WriteKind::WithResponse;
        let told = self.trainer.write(Self::control(), &data, kind).await;
        told.unwrap();
    }

    async fn slope(&self, percent: f32) {
        let road = SimulationParameters {
            grade: GradePercent(percent),
            rolling_resistance: 0.004,
            wind_resistance: 0.3,
            ..SimulationParameters::default()
        };
        self.tell(ControlPointCommand::SetSimulation(road)).await;
    }

    async fn watts(&self, watts: i16) {
        self.tell(ControlPointCommand::SetTargetPower(Watts(watts)))
            .await;
    }

    async fn stand(&self) {
        self.sim.set_cadence(0.0);
        millis(120_000).await;
        assert_eq!(self.sim.wheel_speed().0, 0.0);
    }

    /// The brake stops him. He has not stopped pushing.
    async fn is_stopped_by_a_hill(&self) {
        self.slope(16.0).await;
        millis(60_000).await;
        assert_eq!(self.sim.legs(), (0.0, 0.0));
        assert_eq!(self.sim.wheel_speed().0, 0.0);
    }

    fn is_off(&self) -> bool {
        let (power, cadence) = self.sim.legs();
        power > 50.0 && cadence > 40.0 && self.sim.wheel_speed().0 > 4.0
    }
}

/// `SplitMix64`.
struct Chance(u64);

impl Chance {
    fn below(&mut self, count: u64) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut mixed = self.0;
        mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        (mixed ^ (mixed >> 31)) % count
    }
}

/// Whatever happens on a road and whenever anybody looks: he gives no more than his power, nothing without turning
/// the cranks or while he rests, his legs set a wheel off no faster than their torque can, and at the end, on a
/// level road, he rides if he pushes and stands if he does not.
#[tokio::test(start_paused = true)]
async fn legs_on_a_road_give_what_they_can_and_no_more() {
    let config = RoadPlantConfig::default();
    let mut stalls = 0;
    for seed in 0..60 {
        let mut chance = Chance(seed);
        let flywheel = [4.0, 20.0, 62.0][chance.below(3) as usize];
        let bench = Bench::new(flywheel).await;
        let sim = &bench.sim;
        bench.slope(0.0).await;
        // The first road finds the wheel where the power had it, and puts it where the legs are.
        millis(1000).await;
        let mut effort = EFFORT;
        let mut rests = false;
        let push = config.strength * std::f64::consts::TAU / config.development;
        let mut stalled = false;
        for _ in 0..60 {
            let had = effort;
            match chance.below(6) {
                0 if !rests => {
                    sim.set_cadence(0.0);
                    rests = true;
                }
                0 | 1 if rests => {
                    sim.set_cadence(85.0);
                    rests = false;
                }
                2 => {
                    effort = 60.0 + chance.below(600) as f64;
                    sim.set_effort(effort);
                }
                _ => bench.slope(chance.below(27) as f32 - 10.0).await,
            }
            // Also looked at much more often than the simulation makes a step.
            let every = 1 + chance.below(70);
            let long = [100, 1000, 15_000][chance.below(3) as usize];
            let mut before = f64::from(sim.wheel_speed().0);
            let mut stood_for = 0;
            for look in 1..=(long / every).clamp(1, 100) {
                millis(every).await;
                // What he gives is worked out in steps of 50 ms.
                let most = if look * every < 75 {
                    had.max(effort)
                } else {
                    effort
                };
                let (power, cadence) = sim.legs();
                let wheel = f64::from(sim.wheel_speed().0);
                let of = format!("{seed}: {power} W, {cadence} rpm, {wheel} m/s of {before}");
                assert!(power <= most + 1.0, "{of}, {most} W are all he has");
                stood_for = if cadence > 0.0 { 0 } else { stood_for + every };
                assert!(power == 0.0 || (stood_for < 75 + every && !rests), "{of}");
                assert!(cadence == 0.0 || wheel > 0.0, "{of}");
                let within = (every as f64 / 1000.0 + 0.05) * push / flywheel;
                // Down a hill the brake lets the wheel go: it never drives it.
                assert!(wheel <= before + within + 1e-3, "{of} in {every} ms");
                stalled |= !rests && wheel == 0.0;
                before = wheel;
            }
            millis(long.saturating_sub(100 * every)).await;
        }
        stalls += u32::from(stalled);
        sim.set_effort(EFFORT);
        bench.slope(0.0).await;
        millis(120_000).await;
        assert_eq!(bench.is_off(), !rests, "{seed}: {:?}", sim.legs());
        assert_eq!(sim.wheel_speed().0 == 0.0, rests, "{seed}");
    }
    assert!(
        stalls > 20,
        "a brake stopped him in {stalls} of 60 rides only"
    );
}

/// Whatever takes the place of the hill that stopped him, he is off again by himself.
#[tokio::test(start_paused = true)]
async fn who_was_stopped_by_a_brake_is_off_with_whatever_he_can_turn() {
    for what in 0..4 {
        let bench = Bench::new(62.0).await;
        bench.is_stopped_by_a_hill().await;
        match what {
            0 => bench.slope(2.0).await,
            1 => bench.watts(150).await,
            2 => bench.sim.drop_load(),
            // An easier gear on the bicycle itself.
            _ => bench.sim.shift_the_bicycle(0.3),
        }
        millis(20_000).await;
        let (power, cadence) = bench.sim.legs();
        assert!(power > 100.0 && cadence > 40.0, "{what}: {power} {cadence}");
    }
}

/// Told once more to pedal while a brake holds him, he has the wheel that he had.
#[tokio::test(start_paused = true)]
async fn who_pushes_on_a_held_wheel_and_is_told_to_does_not_make_it_jump() {
    let bench = Bench::new(62.0).await;
    bench.is_stopped_by_a_hill().await;
    bench.sim.set_cadence(90.0);
    bench.slope(0.0).await;
    millis(100).await;
    let wheel = bench.sim.wheel_speed().0;
    assert!(wheel < 1.0, "{wheel} m/s after a tenth of a second");
    millis(20_000).await;
    assert!(bench.is_off());
}

/// Who gives up while a brake holds him rests: nothing sets him off but himself.
#[tokio::test(start_paused = true)]
async fn who_gives_up_on_a_wheel_that_a_brake_holds_rests() {
    let bench = Bench::new(62.0).await;
    bench.is_stopped_by_a_hill().await;
    bench.sim.set_cadence(0.0);
    bench.slope(0.0).await;
    millis(20_000).await;
    assert_eq!(bench.sim.legs(), (0.0, 0.0));
    bench.watts(150).await;
    millis(20_000).await;
    assert_eq!(bench.sim.legs(), (0.0, 0.0));
    bench.slope(0.0).await;
    bench.sim.set_cadence(85.0);
    millis(20_000).await;
    assert!(bench.is_off());
}

/// A brake with a target in watts brings legs that give nothing to those watts, with cranks that stand.
#[tokio::test(start_paused = true)]
#[ignore = "open, seen in no ride: watts with cranks that stand, until the wheel has slowed"]
async fn legs_without_power_give_none_to_a_target_in_watts() {
    let bench = Bench::new(62.0).await;
    bench.slope(0.0).await;
    millis(30_000).await;
    bench.sim.set_effort(0.0);
    millis(1000).await;
    assert_eq!(bench.sim.legs(), (0.0, 0.0));
    bench.watts(150).await;
    for tenth in 1..200 {
        millis(100).await;
        let (power, cadence) = bench.sim.legs();
        assert!(
            power == 0.0 || cadence > 0.0,
            "{power} W at {cadence} rpm after {tenth} tenths"
        );
    }
}

/// Told twice in one moment that he pedals, on a wheel that stands.
#[tokio::test(start_paused = true)]
#[ignore = "open, older than issue 115, seen in no ride: the wheel that stood turns at 10.6 m/s at once"]
async fn who_starts_twice_in_one_moment_sets_the_wheel_off_once() {
    let bench = Bench::new(62.0).await;
    bench.slope(0.0).await;
    bench.stand().await;
    bench.sim.set_cadence(85.0);
    bench.sim.set_cadence(85.0);
    millis(100).await;
    let wheel = bench.sim.wheel_speed().0;
    assert!(wheel < 1.0, "{wheel} m/s after a tenth of a second");
}

/// He hardly pushes, and a hill holds the wheel.
#[tokio::test(start_paused = true)]
#[ignore = "open, older than issue 115: 20 W at 0 rpm"]
async fn soft_legs_that_turn_nothing_give_nothing() {
    let bench = Bench::new(62.0).await;
    bench.is_stopped_by_a_hill().await;
    bench.sim.pedal_softly(60.0, 20.0);
    millis(5000).await;
    let (power, cadence) = bench.sim.legs();
    assert!(power == 0.0 || cadence > 0.0, "{power} W at {cadence} rpm");
}
