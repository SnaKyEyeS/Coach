mod flywheel;
mod hardest;
mod learning;
mod missing;
mod shelter;

use proptest::prelude::*;

use super::sim::{RoadPlant, RoadPlantConfig};
use super::*;
use crate::rise::AT_ONCE;

/// The gears on the simulated trainer, one reading and one decision a second.
struct Bench {
    gears: VirtualGears,
    plant: RoadPlant,
    grade: f32,
    now: u64,
    shifts: Vec<(u64, ShiftReason, Gear)>,
    asked: SimulationParameters,
}

fn trainer() -> TrainerFigures {
    TrainerFigures::default()
}

fn alone(grade: f32) -> RoadLoad {
    RoadLoad::alone(GradePercent(grade))
}

/// A light rider, with 10 kg of bicycle.
fn riding() -> RidingParameters {
    RidingParameters::default().with_rider(60.0)
}

impl Bench {
    fn new(config: GearsConfig, plant: RoadPlantConfig, grade: f32) -> Self {
        Self::on(trainer(), config, plant, grade)
    }

    /// With what is known of the trainer.
    fn on(
        trainer: TrainerFigures,
        config: GearsConfig,
        plant: RoadPlantConfig,
        grade: f32,
    ) -> Self {
        let mut gears = VirtualGears::new(config, trainer, riding(), Instant(0));
        gears.begin(alone(grade), MetresPerSecond(0.0), Instant(0));
        gears.take_shifts();
        Self {
            gears,
            plant: RoadPlant::new(plant, Rpm(60.0)),
            grade,
            now: 0,
            shifts: Vec::new(),
            asked: SimulationParameters::default(),
        }
    }

    fn synchro(plant: RoadPlantConfig, grade: f32) -> Self {
        Self::new(GearsConfig::default(), plant, grade)
    }

    fn second(&mut self) {
        self.plant.advance(1.0);
        self.now += 1000;
        let now = Instant(self.now);
        self.gears.cadence(self.plant.cadence(), now);
        self.gears.trainer_speed(self.plant.speed(), now);
        self.gears.effort(self.plant.power(), now);
        self.gears.power(self.plant.power(), now);
        self.decide();
    }

    fn decide(&mut self) {
        let now = Instant(self.now);
        let riding = Riding {
            load: alone(self.grade),
            is_light: self.plant.power().0 == 0,
            is_pending: false,
        };
        self.asked = self.gears.road(riding, now);
        self.gears.road_taken();
        self.plant.simulate(self.asked);
        for reason in self.gears.take_shifts() {
            self.shifts.push((self.now, reason, self.gear()));
        }
    }

    fn run(&mut self, seconds: u64) {
        for _ in 0..seconds {
            self.second();
        }
    }

    fn cadence(&self) -> f32 {
        self.plant.cadence().0
    }

    fn gear(&self) -> Gear {
        self.gears.status().gear
    }

    fn put_in(&mut self, front: u8, rear: u8) {
        let mode = self.gears.mode();
        self.gears.restore(Gear { front, rear }, mode);
    }
}

fn names(gears: &Gears) -> Vec<String> {
    gears.all().iter().map(ToString::to_string).collect()
}

// ---- The sequence ------------------------------------------------------------------

#[test]
fn the_owners_gears_in_one_sequence() {
    let gears = Gears::new(&Gearing::compact_road());
    assert_eq!(
        names(&gears).join(", "),
        "34 × 34, 34 × 30, 34 × 27, 34 × 24, 34 × 21, 34 × 19, 34 × 17, 34 × 15, 34 × 14, \
         50 × 19, 50 × 17, 50 × 15, 50 × 14, 50 × 13, 50 × 12, 50 × 11"
    );
}

#[test]
fn one_chainring_and_odd_gearings() {
    let gears = |chainrings: &[u8], sprockets: &[u8]| {
        names(&Gears::new(&Gearing {
            chainrings: chainrings.to_vec(),
            sprockets: sprockets.to_vec(),
        }))
    };
    assert_eq!(
        gears(&[42], &[11, 13, 15]),
        ["42 × 15", "42 × 13", "42 × 11"]
    );
    assert_eq!(gears(&[50], &[14]), ["50 × 14"]);
    assert_eq!(gears(&[34, 50], &[14]), ["34 × 14", "50 × 14"]);
    assert_eq!(gears(&[], &[]).len(), 1);
}

/// Real bicycles. The chainring changes once for each larger one, with a step like the
/// others, and never where the chain would run crossed.
#[test]
fn the_sequence_of_real_bicycles() {
    for (gearing, expected) in [
        (
            gravel(),
            "40 × 44, 40 × 38, 40 × 32, 40 × 28, 40 × 24, 40 × 21, 40 × 19, 40 × 17, 40 × 15, \
             40 × 13, 40 × 11, 40 × 10",
        ),
        (
            wide_steps(),
            "34 × 34, 34 × 30, 34 × 27, 34 × 25, 34 × 23, 34 × 21, 34 × 19, 34 × 17, \
             50 × 23, 50 × 21, 50 × 19, 50 × 17, 50 × 15, 50 × 13, 50 × 11",
        ),
        (
            semi_compact(),
            "36 × 30, 36 × 27, 36 × 24, 36 × 21, 36 × 19, 36 × 17, 36 × 15, 36 × 14, 36 × 13, \
             52 × 17, 52 × 15, 52 × 14, 52 × 13, 52 × 12, 52 × 11",
        ),
        (
            standard(),
            "39 × 28, 39 × 25, 39 × 23, 39 × 21, 39 × 19, 39 × 17, \
             53 × 21, 53 × 19, 53 × 17, 53 × 15, 53 × 14, 53 × 13, 53 × 12, 53 × 11",
        ),
        (
            triple(),
            "30 × 28, 30 × 25, 30 × 23, 30 × 21, 30 × 19, \
             39 × 23, 39 × 21, 39 × 19, 39 × 17, 39 × 15, 39 × 14, 39 × 13, \
             50 × 15, 50 × 14, 50 × 13, 50 × 12, 50 × 11",
        ),
    ] {
        let gears = Gears::new(&gearing);
        assert_eq!(names(&gears).join(", "), expected);
        let steps = gears.all().windows(2).map(|pair| {
            let step = pair[1].ratio() / pair[0].ratio();
            (step, pair[0].front != pair[1].front)
        });
        for (step, changes_ring) in steps.filter(|(_, changes_ring)| *changes_ring) {
            assert!((1.05..1.15).contains(&step), "{step} {changes_ring}");
        }
    }
}

fn gravel() -> Gearing {
    Gearing {
        chainrings: vec![40],
        sprockets: vec![10, 11, 13, 15, 17, 19, 21, 24, 28, 32, 38, 44],
    }
}

/// The 11-speed cassette of the same range as the default one.
fn wide_steps() -> Gearing {
    Gearing {
        sprockets: vec![11, 13, 15, 17, 19, 21, 23, 25, 27, 30, 34],
        ..Gearing::compact_road()
    }
}

fn semi_compact() -> Gearing {
    Gearing {
        chainrings: vec![36, 52],
        sprockets: vec![11, 12, 13, 14, 15, 17, 19, 21, 24, 27, 30],
    }
}

fn standard() -> Gearing {
    Gearing {
        chainrings: vec![39, 53],
        sprockets: vec![11, 12, 13, 14, 15, 17, 19, 21, 23, 25, 28],
    }
}

fn triple() -> Gearing {
    Gearing {
        chainrings: vec![30, 39, 50],
        ..standard()
    }
}

fn bicycles() -> [Gearing; 6] {
    [
        Gearing::compact_road(),
        wide_steps(),
        gravel(),
        semi_compact(),
        standard(),
        triple(),
    ]
}

proptest! {
    #[test]
    fn every_gear_is_harder_than_the_one_before(
        rings in proptest::collection::btree_set(20_u8..60, 1..4),
        sprockets in proptest::collection::btree_set(9_u8..52, 1..14),
    ) {
        let gears = Gears::new(&Gearing {
            chainrings: rings.iter().copied().collect(),
            sprockets: sprockets.iter().copied().collect(),
        });
        let ratios: Vec<f64> = gears.all().iter().map(|gear| gear.ratio()).collect();
        prop_assert!(ratios.windows(2).all(|pair| pair[1] > pair[0]), "{ratios:?}");
        let (first, last) = (gears.all()[0], gears.all()[gears.all().len() - 1]);
        prop_assert_eq!((Some(&first.front), Some(&first.rear)), (rings.first(), sprockets.last()));
        prop_assert_eq!((Some(&last.front), Some(&last.rear)), (rings.last(), sprockets.first()));
    }
}

#[test]
fn by_hand_front_and_rear_are_shifted_apart() {
    let config = GearsConfig {
        mode: ShiftMode::Manual,
        ..GearsConfig::default()
    };
    let mut gears = VirtualGears::new(config, trainer(), riding(), Instant(0));
    gears.restore(
        Gear {
            front: 34,
            rear: 13,
        },
        ShiftMode::Manual,
    );
    let status = gears.status();
    // Not one of the sequence.
    assert_eq!(status.place, None);
    assert_eq!(
        (status.can_shift_front_up, status.can_shift_front_down),
        (true, false)
    );
    assert!(gears.shift(1) && gears.shift(1) && !gears.shift(1));
    assert_eq!(
        gears.status().gear,
        Gear {
            front: 34,
            rear: 11
        }
    );
    assert!(!gears.status().can_shift_up);
    assert!(gears.shift_front(1) && !gears.shift_front(1));
    assert_eq!(
        gears.status().gear,
        Gear {
            front: 50,
            rear: 11
        }
    );
    // Back in the sequence from a gear beside it: the gear stays, the next is the next.
    gears.restore(
        Gear {
            front: 34,
            rear: 13,
        },
        ShiftMode::Manual,
    );
    gears.set_mode(ShiftMode::Synchro);
    assert_eq!(
        gears.status().gear,
        Gear {
            front: 34,
            rear: 13
        }
    );
    assert!(gears.shift(1));
    assert_eq!(
        gears.status().gear,
        Gear {
            front: 50,
            rear: 19
        }
    );
    assert_eq!(gears.status().place, Some((10, 16)));
    assert!(!gears.status().can_shift_front_down);
}

#[test]
fn by_hand_there_is_a_chainring_to_change_only_if_there_are_several() {
    for gearing in bicycles() {
        let count = gearing.chainrings.len();
        let config = GearsConfig {
            mode: ShiftMode::Manual,
            gearing,
            ..GearsConfig::default()
        };
        let mut gears = VirtualGears::new(config, trainer(), riding(), Instant(0));
        while gears.shift_front(-1) {}
        let mut larger = 0;
        while gears.shift_front(1) {
            larger += 1;
        }
        assert_eq!(larger + 1, count);
        let status = gears.status();
        assert_eq!(status.chainrings, count);
        assert_eq!(status.can_shift_front_down, count > 1);
        assert!(!status.can_shift_front_up);
    }
}

/// A ride that was interrupted goes on with the gears of now.
#[test]
fn a_gear_that_is_gone_is_replaced_by_the_one_most_like_it() {
    let config = GearsConfig {
        gearing: gravel(),
        ..GearsConfig::default()
    };
    let mut gears = VirtualGears::new(config, trainer(), riding(), Instant(0));
    let before = Gear {
        front: 50,
        rear: 17,
    };
    gears.restore(before, ShiftMode::Synchro);
    let gear = gears.status().gear;
    assert_eq!((gear.front, gear.rear), (40, 13));
}

// ---- The scaled road ---------------------------------------------------------------

/// The principle itself: at the same cadence the torque at the cranks is that of a
/// bicycle in this gear on this road.
#[test]
fn the_pedals_feel_the_road_through_the_gear() {
    let (config, riding) = (GearsConfig::default(), riding());
    let loads = [
        (0.0, 0.0),
        (2.0, 0.0),
        (5.0, 0.0),
        (0.0, 0.35),
        (2.0, -0.07),
    ];
    for gear in Gears::new(&config.gearing).all() {
        for (grade, shelter) in loads {
            for rpm in [50.0, 85.0, 100.0] {
                let turns = rpm / 60.0;
                let speed = turns * gear.ratio() * config.circumference;
                let slope = f64::from(grade) / 100.0 + riding.rolling_resistance;
                let road = riding.mass * 9.806_65 * slope
                    + 0.5 * riding.air_density * riding.drag_area * (1.0 - shelter) * speed * speed;
                let bicycle = road * speed / riding.efficiency;

                let scale = Scale {
                    speed: gear.ratio() * config.circumference / ASSUMED_DEVELOPMENT,
                    trim: 1.0,
                };
                let load = RoadLoad::new(GradePercent(grade), shelter);
                let (told, _) = scale.road(&load.sheltered(&riding), load.gradient, &config, 80.0);
                let wheel = turns * ASSUMED_DEVELOPMENT;
                let trainer = force(&told, wheel, 80.0) * wheel;
                assert!(
                    (trainer / bicycle - 1.0).abs() < 1e-4,
                    "{gear} {grade} {shelter} {rpm}"
                );
            }
        }
    }
}

#[test]
fn what_a_trainer_cannot_do_is_cut_and_said() {
    let config = GearsConfig::default();
    let scale = Scale {
        speed: 1.3,
        trim: 1.0,
    };
    let (road, is_beyond) = scale.road(&riding(), GradePercent(18.0), &config, 80.0);
    assert_eq!((road.grade, is_beyond), (GradePercent(16.0), true));
    let (road, is_beyond) = scale.road(&riding(), GradePercent(-40.0), &config, 80.0);
    assert_eq!((road.grade, is_beyond), (GradePercent(-20.0), false));
    let (road, _) = scale.road(&riding(), GradePercent(f32::NAN), &config, 80.0);
    assert_eq!(road.grade, GradePercent(0.0));
}

// ---- Riding ------------------------------------------------------------------------

/// The cadence a bicycle in this gear would have on the road.
fn on_the_road(power: f64, grade: f32, gear: Gear) -> f64 {
    let mut bike = VirtualBike::new(riding());
    let minutes = core::time::Duration::from_secs(600);
    bike.advance(Watts::rounded(power), GradePercent(grade), minutes);
    f64::from(bike.speed().0) / gear.ratio() / 2.136 * 60.0
}

#[test]
fn the_cadence_settles_where_it_would_on_the_road() {
    for (front, rear, grade) in [(50, 17, 0.0), (50, 19, 0.0), (34, 21, 4.0), (34, 34, 9.0)] {
        let mut bench = Bench::synchro(RoadPlantConfig::default(), grade);
        bench.put_in(front, rear);
        bench.run(180);
        let expected = on_the_road(180.0, grade, Gear { front, rear });
        let found = f64::from(bench.cadence());
        assert!(
            (found / expected - 1.0).abs() < 0.03,
            "{front} × {rear}: {found} {expected}"
        );
    }
}

#[test]
fn a_shift_changes_the_settled_cadence_by_the_ratio() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 0.0);
    bench.put_in(50, 19);
    bench.run(180);
    let before = bench.cadence();
    assert!(bench.gears.shift(1));
    bench.run(120);
    let ratio = bench.cadence() / before;
    assert!((ratio - 17.0 / 19.0).abs() < 0.02, "{ratio}");
}

#[test]
fn the_trim_finds_a_trainer_that_differs() {
    for (gain, mass) in [(0.75, 80.0), (1.3, 80.0), (1.0, 95.0), (1.0, 65.0)] {
        let plant = RoadPlantConfig {
            gain,
            mass,
            ..RoadPlantConfig::default()
        };
        let mut bench = Bench::synchro(plant, 4.0);
        bench.put_in(34, 21);
        bench.run(300);
        let gear = Gear {
            front: 34,
            rear: 21,
        };
        let expected = on_the_road(180.0, 4.0, gear);
        let found = f64::from(bench.cadence());
        assert!(
            (found / expected - 1.0).abs() < 0.06,
            "gain {gain}, mass {mass}: {found} {expected}, trim {}",
            bench.gears.trim()
        );
    }
}

#[test]
fn the_trim_is_bounded_and_slow() {
    let plant = RoadPlantConfig {
        gain: 2.5,
        power: 300.0,
        ..RoadPlantConfig::default()
    };
    let mut bench = Bench::synchro(plant, 5.0);
    bench.put_in(34, 27);
    let mut before = bench.gears.trim();
    for _ in 0..300 {
        bench.second();
        let trim = bench.gears.trim();
        assert!((0.599..=1.601).contains(&trim), "{trim}");
        assert!((trim / before - 1.0).abs() < 0.011, "{before} {trim}");
        before = trim;
    }
    assert!(before < 0.61, "{before}");
}

/// The mass that a trainer assumes is made up for if it is known: the pedals feel the same, also
/// while a load grows, and its wheel is reckoned to be as fast.
#[test]
fn the_pedals_do_not_feel_the_mass_that_a_trainer_assumes() {
    let on = |mass: f64| {
        let figures = TrainerFigures { mass, ..trainer() };
        let plant = RoadPlantConfig {
            mass,
            ..RoadPlantConfig::default()
        };
        let mut bench = Bench::on(figures, GearsConfig::default(), plant, 4.0);
        bench.put_in(34, 27);
        let mut felt = Vec::new();
        for second in 0..80 {
            if second == 60 {
                bench.gears.shift(4);
            }
            bench.second();
            let speed = f64::from(bench.plant.speed().0);
            let wheel = bench
                .gears
                .wheel
                .reckoned()
                .map_or(0.0, |wheel| wheel.least);
            felt.push((force(&bench.asked, speed, mass), wheel));
        }
        felt
    };
    let usual = on(80.0);
    assert!(usual.last().is_some_and(|(_, wheel)| *wheel > 3.0));
    for mass in [70.0, 95.0] {
        for (second, (one, other)) in on(mass).iter().zip(&usual).enumerate() {
            let of = format!("{mass} kg, second {second}: {one:?} {other:?}");
            // A slope is told in steps of 0.1 %.
            assert!((one.0 - other.0).abs() < 0.9, "force, {of}");
            assert!((one.1 - other.1).abs() < 0.15, "wheel, {of}");
        }
    }
}

#[test]
fn the_real_gear_is_measured() {
    for development in [5.2, 7.5, 9.0] {
        let plant = RoadPlantConfig {
            development,
            ..RoadPlantConfig::default()
        };
        let mut bench = Bench::synchro(plant, 0.0);
        bench.run(60);
        let found = bench.gears.development();
        assert!((found / development - 1.0).abs() < 0.02, "{found}");
    }
}

/// Whatever the bicycle, a ride sets off at a usual cadence, on the flat and on a hill that its
/// gears are made for, and the cadence settles where it would on the road.
#[test]
fn every_bicycle_sets_off_in_a_gear_that_can_be_pedalled() {
    for gearing in bicycles() {
        for grade in [0.0, 5.0] {
            let config = GearsConfig {
                gearing: gearing.clone(),
                ..GearsConfig::default()
            };
            let mut bench = Bench::new(config, RoadPlantConfig::default(), grade);
            let gear = bench.gear();
            let usual = on_the_road(1.8 * riding().mass, grade, gear);
            // Slower only where there is no easier gear.
            let is_easiest = bench
                .gears
                .status()
                .place
                .is_some_and(|(place, _)| place == 1);
            let is_usual = (75.0..=96.0).contains(&usual) || (is_easiest && usual < 75.0);
            assert!(is_usual, "{gear} {grade} {usual}");
            bench.run(180);
            let expected = on_the_road(180.0, grade, gear);
            let found = f64::from(bench.cadence());
            assert!(
                (found / expected - 1.0).abs() < 0.04,
                "{gear} at {grade} %: {found} {expected}"
            );
        }
    }
}

/// The gear is up to him: neither a climb nor a stop changes it.
#[test]
fn only_the_rider_shifts() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 0.0);
    bench.run(60);
    let gear = bench.gear();
    bench.grade = 6.0;
    bench.run(60);
    let (load, standing) = (alone(6.0), MetresPerSecond(0.0));
    bench.gears.begin(load, standing, Instant(bench.now));
    assert_eq!((bench.gear(), bench.shifts), (gear, vec![]));
}

// ---- Safety ------------------------------------------------------------------------

/// The most by which the load may rise in a second at a steady cadence: what is allowed
/// at once.
const MOST: f64 = 62.0;

/// The power that what was asked for takes at this cadence.
fn power_at(road: &SimulationParameters, rpm: f32) -> f64 {
    let speed = f64::from(rpm) / 60.0 * 7.5;
    force(road, speed, 80.0) * speed
}

#[test]
fn several_shifts_at_once_do_not_arrive_in_one_blow() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 5.0);
    bench.put_in(34, 30);
    bench.run(60);
    let cadence = bench.cadence();
    let before = power_at(&bench.asked, cadence);
    for _ in 0..8 {
        bench.gears.shift(1);
        bench.decide();
    }
    let at_once = power_at(&bench.asked, cadence) - before;
    assert!((30.0..=MOST).contains(&at_once), "{at_once}");
}

#[test]
fn a_shift_down_is_felt_at_once() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 5.0);
    bench.put_in(34, 21);
    bench.run(60);
    let before = power_at(&bench.asked, 80.0);
    bench.gears.shift(-3);
    bench.decide();
    let after = power_at(&bench.asked, 80.0);
    assert!(after < before * 0.8, "{before} {after}");
}

#[test]
fn a_slow_rider_is_relieved_and_not_loaded_while_he_slows() {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut at = 0;
    let mut tell = |rpm: f32, grade: f32| {
        at += 1000;
        gears.cadence(Rpm(rpm), Instant(at));
        let on = Riding {
            load: alone(grade),
            is_light: false,
            is_pending: false,
        };
        gears.road(on, Instant(at))
    };
    for _ in 0..30 {
        tell(80.0, 3.0);
    }
    let held = tell(80.0, 3.0);
    // The hill gets steeper just as he slows down.
    for rpm in [74.0, 68.0, 62.0, 56.0] {
        let road = tell(rpm, 9.0);
        assert!(power_at(&road, rpm) <= power_at(&held, rpm) + 1.0, "{rpm}");
    }
    let road = tell(25.0, 9.0);
    assert!(power_at(&road, 25.0) <= power_at(&held, 25.0));
    let road = tell(5.0, 9.0);
    assert!(force(&road, 0.6, 80.0) < 5.0, "{road:?}");
}

#[test]
fn a_road_that_was_not_taken_does_not_count() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 5.0);
    bench.put_in(34, 27);
    bench.run(60);
    let cadence = bench.cadence();
    let held = power_at(&bench.asked, cadence);
    bench.gears.shift(5);
    let riding = Riding {
        load: alone(5.0),
        is_light: false,
        is_pending: false,
    };
    for second in 1..=5 {
        let now = Instant(bench.now + second * 1000);
        bench.gears.cadence(Rpm(cadence), now);
        let road = bench.gears.road(riding, now);
        assert!(power_at(&road, cadence) <= held + MOST, "{second}");
        bench.gears.road_lost();
    }
}

/// As on the first ride: up through all gears on a climb, and down again while the load
/// was still growing. It grew on, three shifts down long.
#[test]
fn a_shift_down_never_adds_load() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 6.0);
    bench.put_in(34, 24);
    bench.run(60);
    let cadence = bench.cadence();
    while bench.gears.shift(1) {
        bench.decide();
    }
    for _ in 0..4 {
        bench.now += 1000;
        bench.gears.cadence(Rpm(cadence), Instant(bench.now));
        bench.decide();
    }
    let mut before = power_at(&bench.asked, cadence);
    for _ in 0..6 {
        bench.now += 300;
        let ratio = bench.gear().ratio();
        assert!(bench.gears.shift(-1));
        bench.decide();
        let after = power_at(&bench.asked, cadence);
        let most = before * bench.gear().ratio() / ratio;
        assert!(after <= most + 1.0, "{}: {before} {after}", bench.gear());
        before = after;
    }
}

/// Legs that get slower and slower are helped by the flywheel. The trainer is not lighter
/// for that.
#[test]
fn slowing_legs_do_not_teach_the_trim() {
    // On the usual trainer, and on one with a heavier flywheel that is known.
    for flywheel in [62.0, 120.0] {
        let figures = TrainerFigures {
            flywheel,
            ..trainer()
        };
        let plant = RoadPlantConfig {
            flywheel,
            ..RoadPlantConfig::default()
        };
        let mut bench = Bench::on(figures, GearsConfig::default(), plant, 4.0);
        bench.put_in(34, 27);
        bench.run(120);
        bench.gears.shift(2);
        let mut readings = 0;
        for _ in 0..60 {
            bench.second();
            let trim = bench.gears.trim();
            assert!((trim - 1.0).abs() < 0.05, "{trim}, {flywheel} kg");
            if let Some(reading) = bench.gears.take_trim_reading() {
                let off = reading.measured / reading.expected;
                assert!((off - 1.0).abs() < 0.06, "{off}, {flywheel} kg");
                readings += 1;
            }
        }
        assert!(readings > 3, "{readings}");
    }
}

#[test]
fn nothing_is_added_before_the_trainer_has_answered() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 5.0);
    bench.put_in(34, 27);
    bench.run(60);
    let cadence = bench.cadence();
    let mut tell = |by: i8, is_pending: bool| {
        bench.gears.shift(by);
        bench.now += 1000;
        let (now, speed) = (Instant(bench.now), bench.plant.speed());
        bench.gears.cadence(Rpm(cadence), now);
        bench.gears.trainer_speed(speed, now);
        let riding = Riding {
            load: alone(5.0),
            is_light: false,
            is_pending,
        };
        power_at(&bench.gears.road(riding, Instant(bench.now)), cadence)
    };
    let first = tell(1, false);
    for _ in 0..5 {
        assert!(tell(1, true) <= first + 1.0);
    }
    assert!(tell(0, false) > first + 30.0);
}

/// A second of a ride: cadence, slope and shelter, shifts, whether the load is to be light, power, and the
/// speed that the trainer tells.
type Step = (f32, (f32, f64), i8, bool, i16, f32);

/// The first order of a ride that brings more than it may, at the speed of his legs.
fn first_jump(mode: ShiftMode, gearing: Gearing, steps: Vec<Step>) -> Option<String> {
    let config = GearsConfig {
        mode,
        gearing,
        ..GearsConfig::default()
    };
    let mut gears = VirtualGears::new(config, trainer(), riding(), Instant(0));
    gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(0));
    let mut last = SimulationParameters::default();
    for (second, (rpm, (grade, shelter), by, is_light, watts, speed)) in
        steps.into_iter().enumerate()
    {
        let now = Instant((second as u64 + 1) * 1000);
        gears.cadence(Rpm(rpm), now);
        gears.trainer_speed(MetresPerSecond(speed), now);
        gears.power(Watts(watts), now);
        gears.shift(by);
        if mode == ShiftMode::Manual {
            gears.shift_front(by);
        }
        let on = Riding {
            load: RoadLoad::new(GradePercent(grade), shelter),
            is_light,
            is_pending: false,
        };
        let road = gears.road(on, now);
        let speed = f64::from(rpm) / 60.0 * gears.development();
        let rise = force(&road, speed, 80.0) - force(&last, speed, 80.0);
        // And a step of the slope, and of the wind.
        let most = AT_ONCE / speed.max(6.0) + a_step(80.0) + 0.5;
        if rise > most || !road.grade.0.is_finite() {
            return Some(format!(
                "{rise} N at {speed} m/s in second {second}: {last:?}, {road:?}"
            ));
        }
        last = road;
    }
    None
}

/// He goes into a shelter as a descent ends: less wind than he had, and more slope. The most of it comes
/// neither at the slowest speed that the wheel may have nor at the fastest, but between them, where the
/// road that he had began to brake at all.
#[test]
fn less_wind_on_more_of_a_slope_is_no_jump() {
    let steps = vec![
        (0.0, (0.0, 0.0), 2, false, 0, 3.0),
        (0.0, (0.0, 0.0), 3, false, 0, 3.0),
        (30.7, (-2.6, 0.0), 1, false, 0, 3.0),
        (53.2, (0.0, 0.56), 1, false, 0, 3.0),
    ];
    let jump = first_jump(ShiftMode::Manual, Gearing::compact_road(), steps);
    assert_eq!(jump, None);
}

proptest! {
    /// Whatever the rider, the road and the readings do, the load rises within its
    /// bounds.
    #[test]
    fn the_load_never_jumps(
        mode in prop_oneof![Just(ShiftMode::Manual), Just(ShiftMode::Synchro)],
        gearing in proptest::sample::select(bicycles().to_vec()),
        steps in proptest::collection::vec(
            (0.0_f32..130.0, (-15.0_f32..20.0, -0.1_f64..1.1), -3_i8..=3, any::<bool>(), 0_i16..600, 3.0_f32..14.0),
            1..80,
        ),
    ) {
        let jump = first_jump(mode, gearing, steps);
        prop_assert!(jump.is_none(), "{jump:?}");
    }
}
