use proptest::prelude::*;

use super::sim::{RoadPlant, RoadPlantConfig};
use super::*;

/// The gears on the simulated trainer, one reading and one decision a second.
struct Bench {
    gears: VirtualGears,
    plant: RoadPlant,
    grade: f32,
    ahead: Option<f32>,
    now: u64,
    shifts: Vec<(u64, ShiftReason, Gear)>,
    asked: SimulationParameters,
}

/// The owner: 60 kg, and 10 kg of bicycle.
fn riding() -> RidingParameters {
    RidingParameters::default().with_rider(60.0)
}

fn automatic() -> GearsConfig {
    GearsConfig {
        mode: ShiftMode::Automatic,
        ..GearsConfig::default()
    }
}

impl Bench {
    fn new(config: GearsConfig, plant: RoadPlantConfig, grade: f32) -> Self {
        let mut gears = VirtualGears::new(config, riding(), Instant(0));
        gears.begin(GradePercent(grade), MetresPerSecond(0.0), Instant(0));
        gears.take_shifts();
        Self {
            gears,
            plant: RoadPlant::new(plant, Rpm(60.0)),
            grade,
            ahead: None,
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
        self.gears.power(self.plant.power(), false, now);
        self.decide();
    }

    fn decide(&mut self) {
        let now = Instant(self.now);
        let riding = Riding {
            grade: GradePercent(self.grade),
            ahead: self.ahead.map(GradePercent),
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

    fn index(&self) -> usize {
        self.gears.status().place.map_or(0, |(index, _)| index)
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
        "34 × 34, 34 × 30, 34 × 27, 34 × 25, 34 × 23, 34 × 21, 34 × 19, 34 × 17, \
         50 × 23, 50 × 21, 50 × 19, 50 × 17, 50 × 15, 50 × 13, 50 × 11"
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
    let mut gears = VirtualGears::new(config, riding(), Instant(0));
    let now = Instant(0);
    gears.restore(
        Gear {
            front: 34,
            rear: 15,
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
    assert!(gears.shift(1, now) && gears.shift(1, now) && !gears.shift(1, now));
    assert_eq!(
        gears.status().gear,
        Gear {
            front: 34,
            rear: 11
        }
    );
    assert!(!gears.status().can_shift_up);
    assert!(gears.shift_front(1, now) && !gears.shift_front(1, now));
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
    assert!(gears.shift(1, now));
    assert_eq!(
        gears.status().gear,
        Gear {
            front: 50,
            rear: 19
        }
    );
    assert_eq!(gears.status().place, Some((11, 15)));
    assert!(!gears.status().can_shift_front_down);
}

// ---- The scaled road ---------------------------------------------------------------

/// The principle itself: at the same cadence the torque at the cranks is that of a
/// bicycle in this gear on this road.
#[test]
fn the_pedals_feel_the_road_through_the_gear() {
    let (config, riding) = (GearsConfig::default(), riding());
    for gear in Gears::new(&config.gearing).all() {
        for grade in [0.0_f32, 2.0, 5.0] {
            for rpm in [50.0, 85.0, 100.0] {
                let turns = rpm / 60.0;
                let speed = turns * gear.ratio() * config.circumference;
                let slope = f64::from(grade) / 100.0 + riding.rolling_resistance;
                let road = riding.mass * 9.806_65 * slope
                    + 0.5 * riding.air_density * riding.drag_area * speed * speed;
                let bicycle = road * speed / riding.efficiency;

                let scale = Scale {
                    speed: gear.ratio() * config.circumference / config.development,
                    trim: 1.0,
                };
                let (told, _) = scale.road(&riding, GradePercent(grade), &config);
                let wheel = turns * config.development;
                let trainer = force(&told, wheel, config.trainer_mass) * wheel;
                assert!(
                    (trainer / bicycle - 1.0).abs() < 1e-4,
                    "{gear} {grade} {rpm}"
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
    let (road, is_beyond) = scale.road(&riding(), GradePercent(18.0), &config);
    assert_eq!((road.grade, is_beyond), (GradePercent(16.0), true));
    let (road, is_beyond) = scale.road(&riding(), GradePercent(-40.0), &config);
    assert_eq!((road.grade, is_beyond), (GradePercent(-20.0), false));
    let (road, _) = scale.road(&riding(), GradePercent(f32::NAN), &config);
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
    assert!(bench.gears.shift(1, Instant(bench.now)));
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
        bench.gears.shift(1, Instant(bench.now));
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
    bench.gears.shift(-3, Instant(bench.now));
    bench.decide();
    let after = power_at(&bench.asked, 80.0);
    assert!(after < before * 0.8, "{before} {after}");
}

#[test]
fn a_slow_rider_is_relieved_and_not_loaded_while_he_slows() {
    let mut gears = VirtualGears::new(GearsConfig::default(), riding(), Instant(0));
    let mut at = 0;
    let mut tell = |rpm: f32, grade: f32| {
        at += 1000;
        gears.cadence(Rpm(rpm), Instant(at));
        let on = Riding {
            grade: GradePercent(grade),
            ahead: None,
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
    bench.gears.shift(5, Instant(bench.now));
    let riding = Riding {
        grade: GradePercent(5.0),
        ahead: None,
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
    bench.put_in(34, 25);
    bench.run(60);
    let cadence = bench.cadence();
    while bench.gears.shift(1, Instant(bench.now)) {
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
        assert!(bench.gears.shift(-1, Instant(bench.now)));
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
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 4.0);
    bench.put_in(34, 27);
    bench.run(120);
    bench.gears.shift(2, Instant(bench.now));
    for _ in 0..60 {
        bench.second();
        assert!(
            (bench.gears.trim() - 1.0).abs() < 0.05,
            "{}",
            bench.gears.trim()
        );
    }
}

#[test]
fn nothing_is_added_before_the_trainer_has_answered() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 5.0);
    bench.put_in(34, 27);
    bench.run(60);
    let cadence = bench.cadence();
    let mut tell = |by: i8, is_pending: bool| {
        bench.gears.shift(by, Instant(bench.now));
        bench.now += 1000;
        bench.gears.cadence(Rpm(cadence), Instant(bench.now));
        let riding = Riding {
            grade: GradePercent(5.0),
            ahead: None,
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

proptest! {
    /// Whatever the rider, the road and the readings do, the load rises within its
    /// bounds.
    #[test]
    fn the_load_never_jumps(
        mode in prop_oneof![
            Just(ShiftMode::Manual), Just(ShiftMode::Synchro), Just(ShiftMode::Automatic)
        ],
        steps in proptest::collection::vec(
            (0.0_f32..130.0, -15.0_f32..20.0, -3_i8..=3, any::<bool>(), 0_i16..600, 3.0_f32..14.0),
            1..80,
        ),
    ) {
        let config = GearsConfig { mode, ..GearsConfig::default() };
        let mut gears = VirtualGears::new(config, riding(), Instant(0));
        gears.begin(GradePercent(0.0), MetresPerSecond(0.0), Instant(0));
        let mut last = SimulationParameters::default();
        for (second, (rpm, grade, by, is_light, watts, speed)) in steps.into_iter().enumerate() {
            let now = Instant((second as u64 + 1) * 1000);
            gears.cadence(Rpm(rpm), now);
            gears.trainer_speed(MetresPerSecond(speed), now);
            gears.power(Watts(watts), false, now);
            gears.shift(by, now);
            if mode == ShiftMode::Manual {
                gears.shift_front(by, now);
            }
            let on = Riding { grade: GradePercent(grade), ahead: None, is_light, is_pending: false };
            let road = gears.road(on, now);
            let speed = f64::from(rpm) / 60.0 * gears.development();
            let rise = force(&road, speed, 80.0) - force(&last, speed, 80.0);
            prop_assert!(road.grade.0.is_finite());
            let most = MOST / speed.max(SLOW);
            prop_assert!(rise <= most, "{rise} N at {speed} m/s");
            last = road;
        }
    }
}

// ---- Automatic shifting ------------------------------------------------------------

fn is_near_85(cadence: f32) -> bool {
    (74.0..=97.0).contains(&cadence)
}

#[test]
fn a_climb_is_shifted_down_and_its_end_up() {
    let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), 0.0);
    bench.run(90);
    let flat = bench.index();
    assert!(is_near_85(bench.cadence()), "{}", bench.cadence());
    bench.grade = 7.0;
    let mut least = f32::INFINITY;
    for _ in 0..90 {
        bench.second();
        least = least.min(bench.cadence());
    }
    assert!(bench.index() < flat, "{:?}", bench.shifts);
    assert!(least > 55.0, "{least} {:?}", bench.shifts);
    assert!(is_near_85(bench.cadence()), "{}", bench.cadence());
    bench.grade = 0.0;
    bench.run(120);
    assert!(bench.index().abs_diff(flat) <= 1, "{:?}", bench.shifts);
}

/// A power that swings by a fifth is followed, but not back and forth: no two shifts within
/// half a minute on a constant road, after two minutes to settle.
#[test]
fn restless_legs_do_not_make_it_hunt() {
    for (power, grade) in [(130.0, 0.0), (160.0, 1.0), (180.0, 3.0), (200.0, 5.0)] {
        let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), grade);
        for second in 0..720 {
            let at = f64::from(second);
            let wave = ((at / 7.0).sin() + (at / 23.0).sin() + (at * 2.4).sin()) / 3.0;
            bench.plant.config.power = power * (1.0 + 0.2 * wave);
            bench.second();
            if second == 120 {
                bench.shifts.clear();
            }
        }
        let is_apart = |pair: &[(u64, ShiftReason, Gear)]| pair[1].0 - pair[0].0 >= 30_000;
        assert!(
            bench.shifts.windows(2).all(is_apart),
            "{power} {grade}: {:?}",
            bench.shifts
        );
    }
}

/// What a shift has still to bring is counted in: else it would go on shifting while the
/// legs come after, and then have to go back.
#[test]
fn it_does_not_shift_too_far_and_back() {
    for grade in [2.0, 3.0, 4.0, 5.0] {
        let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), 0.0);
        bench.run(120);
        bench.shifts.clear();
        bench.grade = grade;
        bench.run(120);
        let ratios: Vec<f64> = bench.shifts.iter().map(|(.., gear)| gear.ratio()).collect();
        let back = ratios.windows(2).filter(|pair| pair[1] > pair[0]).count();
        assert!(back <= 1, "{grade} %: {:?}", bench.shifts);
    }
}

#[test]
fn only_automatic_shifts_by_itself() {
    let mut bench = Bench::synchro(RoadPlantConfig::default(), 0.0);
    bench.run(60);
    bench.grade = 6.0;
    bench.run(60);
    assert_eq!(bench.shifts, []);
}

#[test]
fn a_gear_the_rider_chose_is_kept_for_a_while() {
    let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), 2.0);
    bench.run(90);
    let settled = bench.index();
    bench.gears.shift(-3, Instant(bench.now));
    for _ in 0..9 {
        bench.second();
        assert_eq!(bench.index(), settled - 3);
    }
    assert_eq!(bench.gears.mode(), ShiftMode::Automatic);
    bench.run(60);
    assert!(bench.index() > settled - 3);
}

#[test]
fn a_climb_that_is_seen_coming_holds_the_gear_and_shifts_earlier() {
    let downshift = |ahead: Option<f32>| {
        let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), 0.0);
        bench.run(90);
        bench.ahead = ahead;
        bench.run(3);
        bench.grade = 5.0;
        let from = bench.now;
        bench.shifts.clear();
        bench.run(30);
        bench.shifts.first().map(|(at, ..)| at - from)
    };
    let (seen, unseen) = (downshift(Some(5.0)), downshift(None));
    assert!(seen.is_some() && seen <= unseen, "{seen:?} {unseen:?}");
}

#[test]
fn a_surge_is_not_shifted_into() {
    let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), 3.0);
    bench.run(120);
    bench.shifts.clear();
    bench.plant.config.power = 300.0;
    bench.run(5);
    assert_eq!(bench.shifts, []);
    // It lasts: now it is the effort.
    bench.run(60);
    assert!(!bench.shifts.is_empty());
}

#[test]
fn an_eager_one_keeps_the_cadence_closer() {
    let average_off = |eagerness| {
        let config = GearsConfig {
            eagerness,
            ..automatic()
        };
        let mut bench = Bench::new(config, RoadPlantConfig::default(), 0.0);
        let mut off = 0.0;
        for tenths in 0..60_u8 {
            bench.grade = f32::from(tenths) / 10.0;
            bench.run(30);
            off += (bench.cadence() - 85.0).abs() / 60.0;
        }
        off
    };
    let (calm, eager) = (average_off(Eagerness::Calm), average_off(Eagerness::Eager));
    assert!(eager < calm, "{eager} {calm}");
}

#[test]
fn it_does_not_shift_while_coasting() {
    let mut gears = VirtualGears::new(automatic(), riding(), Instant(0));
    let before = gears.status().gear;
    for second in 1..60 {
        let now = Instant(second * 1000);
        gears.cadence(Rpm(0.0), now);
        gears.power(Watts(0), false, now);
        let on = Riding {
            grade: GradePercent(8.0),
            ahead: None,
            is_light: true,
            is_pending: false,
        };
        gears.road(on, now);
    }
    assert_eq!(gears.status().gear, before);
}

#[test]
fn a_standing_start_does_not_go_through_the_gears() {
    let mut bench = Bench::new(automatic(), RoadPlantConfig::default(), 2.0);
    bench.plant = RoadPlant::new(RoadPlantConfig::default(), Rpm(15.0));
    bench.run(60);
    // Only up, one after the other, as he gets faster than expected.
    let is_up = |pair: &[(u64, ShiftReason, Gear)]| pair[1].2.ratio() > pair[0].2.ratio();
    assert!(bench.shifts.windows(2).all(is_up), "{:?}", bench.shifts);
    assert!(bench.shifts.iter().all(|(at, ..)| *at >= 5000));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]
    /// On a constant road it comes to rest in a gear and stays there, and the cadence is
    /// one that it aims for unless there is no gear left.
    #[test]
    fn it_never_hunts(
        power in 110.0_f64..320.0,
        grade in -1.0_f32..11.0,
        gain in 0.8_f64..1.25,
        start in 0_usize..15,
        preferred in 70.0_f32..100.0,
        eagerness in prop_oneof![
            Just(Eagerness::Calm), Just(Eagerness::Normal), Just(Eagerness::Eager)
        ],
    ) {
        let plant = RoadPlantConfig { power, gain, ..RoadPlantConfig::default() };
        let config = GearsConfig { cadence: Rpm(preferred), eagerness, ..automatic() };
        let mut bench = Bench::new(config, plant, grade);
        let gear = bench.gears.gears.all()[start];
        bench.gears.restore(gear, ShiftMode::Automatic);
        bench.run(240);
        let shifted = bench.shifts.len();
        bench.run(600);
        prop_assert!(bench.shifts.len() <= shifted + 1, "{:?}", bench.shifts);
        let status = bench.gears.status();
        let is_at_an_end = !status.can_shift_down
            || !status.can_shift_up
            || status.is_beyond_trainer;
        let off = (bench.cadence() / preferred).ln().abs();
        prop_assert!(off < 0.19 || is_at_an_end, "{} rpm in {}", bench.cadence(), status.gear);
    }
}
