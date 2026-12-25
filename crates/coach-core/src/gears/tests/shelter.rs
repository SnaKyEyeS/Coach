//! The gears among other riders: a shelter that changes all the time.

use super::super::sim::shelter_in_a_bunch;
use super::*;

/// How often a wheel is lost is what the races' own simulation showed.
#[test]
fn the_bunch_loses_wheels_as_often_as_in_a_race() {
    for seed in 0..5 {
        let shelter = shelter_in_a_bunch(3600, seed);
        let falls = |by: f64| {
            let (mut count, mut at) = (0, 0.0);
            while at < 3600.0 {
                if shelter.at(at) - shelter.at(at + 1.0) > by {
                    count += 1;
                    at += 5.0;
                }
                at += 0.1;
            }
            count
        };
        let (fifth, third) = (falls(0.2), falls(0.3));
        assert!((40..=54).contains(&fifth), "{fifth}");
        assert!((20..=30).contains(&third), "{third}");
    }
}

/// The wind comes back while the legs slow down: it waits for them. When they are steady it is
/// there, and legs that turn very slowly are relieved as ever.
#[test]
fn the_wind_of_a_lost_wheel_waits_for_legs_that_slow_down() {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let mut at = 0;
    let mut tell = |rpm: f32, shelter: f64| {
        at += 1000;
        gears.cadence(Rpm(rpm), Instant(at));
        let load = RoadLoad::new(GradePercent(0.0), shelter);
        let on = Riding {
            load,
            is_light: false,
            is_pending: false,
        };
        gears.road(on, Instant(at))
    };
    for _ in 0..20 {
        tell(90.0, 0.35);
    }
    let held = tell(90.0, 0.35);
    for rpm in [85.0, 80.0, 75.0, 70.0] {
        let road = tell(rpm, 0.0);
        assert!(power_at(&road, rpm) <= power_at(&held, rpm) + 1.0, "{rpm}");
    }
    for _ in 0..6 {
        tell(70.0, 0.0);
    }
    let whole = tell(70.0, 0.0);
    assert!(power_at(&whole, 70.0) > power_at(&held, 70.0) * 1.3);
    for _ in 0..6 {
        tell(35.0, 0.0);
    }
    let eased = tell(35.0, 0.0);
    assert!(power_at(&eased, 35.0) < power_at(&whole, 35.0) * 0.55);
}

/// One in which the wind is worth 200 W at the speed of these tests.
fn in_a_hard_gear() -> VirtualGears {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    gears.restore(
        Gear {
            front: 50,
            rear: 13,
        },
        ShiftMode::Synchro,
    );
    gears
}

fn legs_and_wheel(rpm: Option<f32>, wheel: f32) -> impl Fn(&mut VirtualGears, u64) {
    move |gears, at| {
        if let Some(rpm) = rpm {
            gears.cadence(Rpm(rpm), Instant(at));
        }
        gears.trainer_speed(MetresPerSecond(wheel), Instant(at), true);
    }
}

fn road_after(
    gears: &mut VirtualGears,
    at: u64,
    shelter: f64,
    is_light: bool,
) -> SimulationParameters {
    let load = RoadLoad::new(GradePercent(0.0), shelter);
    let on = Riding {
        load,
        is_light,
        is_pending: false,
    };
    let road = gears.road(on, Instant(at));
    gears.road_taken();
    road
}

/// A coast in which nothing changes is told as it always was, whatever the trainer says of its
/// wheel: only what came up meanwhile is held back.
#[test]
fn a_coast_without_a_change_holds_nothing_back() {
    let ride = |tells_speed: bool, shelter: f64| {
        let mut gears = in_a_hard_gear();
        let mut roads = Vec::new();
        for second in 1..60_u64 {
            let rests = (30..36).contains(&second);
            let rpm = if rests { 0.0 } else { 85.0 };
            gears.cadence(Rpm(rpm), Instant(second * 1000));
            if tells_speed {
                gears.trainer_speed(MetresPerSecond(10.625), Instant(second * 1000), true);
            }
            roads.push(road_after(&mut gears, second * 1000, shelter, rests));
        }
        roads
    };
    for shelter in [0.0, 0.35] {
        assert_eq!(ride(true, shelter), ride(false, shelter));
    }
}

/// While the legs turn more slowly than the wheel runs on, or nobody tells, the wind comes at
/// the pace of any load, at the speed of the wheel. A trainer that does not tell that either is
/// taken to run as at a usual cadence.
#[test]
fn wind_comes_at_the_speed_of_the_wheel_and_not_of_the_legs() {
    let wheel = 10.625;
    for (rpm, tells) in [(Some(60.0), true), (None, true), (None, false)] {
        let mut gears = in_a_hard_gear();
        for second in 1..20 {
            legs_and_wheel(Some(85.0), wheel)(&mut gears, second * 1000);
            road_after(&mut gears, second * 1000, 0.65, false);
        }
        // Until the last cadence is out of date, or the legs turn steadily again.
        let steady = if rpm.is_some() { 23 } else { 26 };
        for second in 20..steady {
            if tells {
                legs_and_wheel(rpm, wheel)(&mut gears, second * 1000);
            }
            road_after(&mut gears, second * 1000, 0.65, false);
        }
        let mut before = road_after(&mut gears, steady * 1000, 0.65, false);
        let mut risen = 0.0;
        for second in steady + 1..steady + 5 {
            if tells {
                legs_and_wheel(rpm, wheel)(&mut gears, second * 1000);
            }
            let road = road_after(&mut gears, second * 1000, 0.0, false);
            let rise = power_at(&road, 85.0) - power_at(&before, 85.0);
            assert!(rise < 66.0, "{rise} W, {rpm:?} {tells}");
            risen += rise;
            before = road;
        }
        assert!(risen > 100.0, "{risen} W, {rpm:?} {tells}");
    }
}

/// Wind that the trainer did not take is not built upon, where only its wheel tells the speed.
#[test]
fn wind_that_was_not_taken_is_owed_again() {
    let mut gears = in_a_hard_gear();
    for second in 1..20 {
        legs_and_wheel(Some(85.0), 10.625)(&mut gears, second * 1000);
        road_after(&mut gears, second * 1000, 0.65, false);
    }
    let mut last = SimulationParameters::default();
    for second in 20..30 {
        legs_and_wheel(None, 10.625)(&mut gears, second * 1000);
        last = road_after(&mut gears, second * 1000, 0.65, false);
    }
    for second in 30..40 {
        legs_and_wheel(None, 10.625)(&mut gears, second * 1000);
        let load = RoadLoad::new(GradePercent(0.0), 0.0);
        let on = Riding {
            load,
            is_light: false,
            is_pending: false,
        };
        let road = gears.road(on, Instant(second * 1000));
        gears.road_lost();
        assert!(power_at(&road, 85.0) < power_at(&last, 85.0) + 66.0);
    }
}

/// What was earned before a pause does not count after it.
#[test]
fn a_ride_that_goes_on_has_earned_nothing_yet() {
    let mut gears = in_a_hard_gear();
    for second in 1..30 {
        legs_and_wheel(Some(85.0), 10.625)(&mut gears, second * 1000);
        road_after(&mut gears, second * 1000, 0.65, false);
    }
    let held = road_after(&mut gears, 30_000, 0.65, false);
    let load = RoadLoad::new(GradePercent(0.0), 0.0);
    gears.begin(load, MetresPerSecond(8.0), Instant(30_000));
    let road = road_after(&mut gears, 30_000, 0.0, false);
    assert!(power_at(&road, 85.0) < power_at(&held, 85.0) + 5.0);
}

#[test]
fn the_gear_to_start_in_is_harder_behind_a_wheel() {
    let start = |shelter: f64| {
        let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
        let load = RoadLoad::new(GradePercent(0.0), shelter);
        gears.begin(load, MetresPerSecond(0.0), Instant(0));
        gears.status().gear.ratio()
    };
    assert!(start(0.65) > start(0.0) * 1.2);
}

/// What the wind has grown by where the legs are too slow for the wheel is felt, and not taken
/// off again: once all of it is there the road is that of a rider who was never sheltered.
#[test]
fn wind_that_has_come_is_not_taken_off_the_slope() {
    let ride = |sheltered_until: u64| {
        let mut gears = in_a_hard_gear();
        let mut road = SimulationParameters::default();
        for second in 1..32 {
            // Turning steadily, but not as fast as the wheel, for the last seconds.
            let rpm = if second < 24 { 85.0 } else { 70.0 };
            legs_and_wheel(Some(rpm), 10.625)(&mut gears, second * 1000);
            let shelter = if second < sheltered_until { 0.65 } else { 0.0 };
            road = road_after(&mut gears, second * 1000, shelter, false);
        }
        road
    };
    let (alone, lost) = (ride(0), ride(27));
    let short = power_at(&alone, 70.0) - power_at(&lost, 70.0);
    assert!(short.abs() < 4.0, "{short} W missing: {alone:?} {lost:?}");
}

/// After a pause nothing is held any more: the ride goes on lightly, however fast the wheel
/// turns, and all of the load comes again as any load does, also what was owed before.
#[test]
fn after_a_pause_the_load_comes_from_nothing() {
    let wheel = 10.625;
    for shelter in [0.65, 0.0] {
        let mut gears = in_a_hard_gear();
        for second in 1..20 {
            legs_and_wheel(Some(85.0), wheel)(&mut gears, second * 1000);
            road_after(&mut gears, second * 1000, 0.65, false);
        }
        // They rest; the wheel is lost or not.
        for second in 20..24 {
            legs_and_wheel(Some(0.0), wheel)(&mut gears, second * 1000);
            road_after(&mut gears, second * 1000, shelter, true);
        }
        let load = RoadLoad::new(GradePercent(0.0), shelter);
        gears.begin(load, MetresPerSecond(8.0), Instant(24_000));
        let first = road_after(&mut gears, 24_000, shelter, true);
        let light = GearsConfig::default().start_power;
        let mut before = power_at(&first, 85.0);
        assert!(before < light + 5.0, "{before} W, {first:?}");
        for second in 25..40 {
            legs_and_wheel(Some(85.0), wheel)(&mut gears, second * 1000);
            let road = road_after(&mut gears, second * 1000, shelter, false);
            let power = power_at(&road, 85.0);
            assert!(power < before + 62.0, "{power} W after {before}");
            before = power;
        }
        let mut undisturbed = in_a_hard_gear();
        for second in 1..40 {
            legs_and_wheel(Some(85.0), wheel)(&mut undisturbed, second * 1000);
            road_after(&mut undisturbed, second * 1000, shelter, false);
        }
        let whole = power_at(&undisturbed.asked, 85.0);
        assert!(
            (before - whole).abs() < 5.0,
            "{before} W, {whole} without a pause"
        );
    }
}

/// What slow legs are spared is no wind that is owed: a gear that has been ridden for a while,
/// if only slowly, is not lighter after a coast than before.
#[test]
fn what_slow_legs_are_spared_is_not_owed() {
    let mut gears = in_a_hard_gear();
    let mut before = SimulationParameters::default();
    for second in 1..20 {
        if second == 5 {
            assert!(gears.shift(1));
        }
        legs_and_wheel(Some(42.0), 5.25)(&mut gears, second * 1000);
        before = road_after(&mut gears, second * 1000, 0.0, false);
    }
    for second in 20..23 {
        legs_and_wheel(Some(0.0), 5.0)(&mut gears, second * 1000);
        let road = road_after(&mut gears, second * 1000, 0.0, true);
        assert_eq!(
            road.wind_resistance.to_bits(),
            before.wind_resistance.to_bits()
        );
    }
}

/// At a start the wheel is slower than the power would hold it in the end. That is no
/// contradiction: the real gear is learned from the first seconds on.
#[test]
fn the_real_gear_is_learned_while_the_wheel_gains_speed() {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    let development = 5.2_f32;
    for second in 1..8_u64 {
        let rpm = 55.0 + second as f32;
        let at = Instant(second * 1000);
        gears.effort(Watts(300), at);
        gears.cadence(Rpm(rpm), at);
        gears.trainer_speed(MetresPerSecond(rpm / 60.0 * development), at, true);
        road_after(&mut gears, second * 1000, 0.0, false);
    }
    let learned = gears.development();
    assert!((learned - f64::from(development)).abs() < 0.05, "{learned}");
}

/// A trainer with 25 N of friction that tells its speed only after a minute of descent: by then
/// its wheel is slower than one with the usual least force could be, and is not believed. If its
/// own least force is known it is, and the real gear is learned.
#[test]
fn a_trainer_with_much_friction_is_believed_if_that_is_known() {
    let learned = |least_force: f64| {
        let figures = TrainerFigures {
            least_force,
            ..trainer()
        };
        let mut gears = VirtualGears::new(GearsConfig::default(), figures, riding(), Instant(0));
        let plant = RoadPlantConfig {
            friction: 25.0,
            development: 5.2,
            ..RoadPlantConfig::default()
        };
        let mut plant = RoadPlant::new(plant, Rpm(60.0));
        for second in 1..240 {
            let at = Instant(second * 1000);
            plant.advance(1.0);
            gears.effort(plant.power(), at);
            gears.power(plant.power(), at);
            gears.cadence(plant.cadence(), at);
            if second >= 60 {
                gears.trainer_speed(plant.speed(), at, true);
            }
            let on = Riding {
                load: alone(-5.0),
                is_light: false,
                is_pending: false,
            };
            plant.simulate(gears.road(on, at));
            gears.road_taken();
            if (gears.development() / 5.2 - 1.0).abs() < 0.02 {
                return Some(second);
            }
        }
        None
    };
    let (usual, known) = (learned(8.0), learned(25.0));
    assert_eq!(usual, None);
    assert!(known.is_some_and(|second| second < 70), "{known:?}");
}

/// Where the wheel stands there is no wind to wait for: he sets off with all of it.
#[test]
fn a_wheel_that_stands_has_its_wind_at_once() {
    let wind = |wheel: f32| {
        let mut gears = in_a_hard_gear();
        gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(1000));
        legs_and_wheel(Some(0.0), wheel)(&mut gears, 1000);
        road_after(&mut gears, 1000, 0.0, true).wind_resistance
    };
    assert!(wind(0.0) > 0.4, "{}", wind(0.0));
    assert!(wind(9.0) < 0.01, "{}", wind(9.0));
}

/// What a load may rise by is earned while the trainer holds one. When it is let go that is gone,
/// too: the load that comes next begins with nothing earned.
#[test]
fn what_was_earned_is_gone_with_the_load() {
    let mut gears = in_a_hard_gear();
    for second in 1..20 {
        legs_and_wheel(Some(85.0), 10.625)(&mut gears, second * 1000);
        road_after(&mut gears, second * 1000, 0.0, false);
    }
    gears.let_go();
    // Decided on again in the same moment, by legs that turn.
    let road = road_after(&mut gears, 19_000, 0.0, false);
    assert!(power_at(&road, 85.0) < 5.0, "{road:?}");
}

/// Nobody rides and the legs turn on with some 40 W, for a minute and a half: a pause, or an easy
/// step of a workout. Nothing about the trainer is learned from that, neither how much it is off
/// nor its real gear, which a wheel that runs on would tell wrongly.
#[test]
fn nothing_is_learned_while_nobody_rides() {
    let mut gears = in_a_hard_gear();
    let ride = |gears: &mut VirtualGears, seconds: core::ops::Range<u64>| {
        for second in seconds {
            let at = Instant(second * 1000);
            legs_and_wheel(Some(85.0), 10.625)(gears, second * 1000);
            let watts = Watts::rounded(power_at(&gears.asked, 85.0));
            gears.effort(watts, at);
            gears.power(watts, at);
            road_after(gears, second * 1000, 0.0, false);
        }
    };
    ride(&mut gears, 1..60);
    let (trim, development) = (gears.trim(), gears.development());
    gears.let_go();
    for second in 60..150 {
        let at = Instant(second * 1000);
        gears.cadence(Rpm(60.0), at);
        gears.trainer_speed(MetresPerSecond(9.0), at, false);
        gears.effort(Watts(40), at);
        gears.power(Watts(40), at);
        gears.roll_on(at);
    }
    assert_eq!(gears.development().to_bits(), development.to_bits());
    gears.begin(alone(0.0), MetresPerSecond(8.0), Instant(150_000));
    ride(&mut gears, 150..180);
    assert!(
        (gears.trim() / trim - 1.0).abs() < 0.02,
        "{} {trim}",
        gears.trim()
    );
    assert_eq!(gears.development().to_bits(), development.to_bits());
}

/// Nor is the real gear learned from legs that turn more slowly than the wheel on a descent.
#[test]
fn soft_pedalling_does_not_teach_a_real_gear() {
    let mut gears = in_a_hard_gear();
    let before = gears.development();
    for second in 1..60 {
        let at = Instant(second * 1000);
        gears.cadence(Rpm(50.0), at);
        gears.effort(Watts(8), at);
        gears.trainer_speed(MetresPerSecond(10.0), at, true);
        road_after(&mut gears, second * 1000, 0.0, false);
    }
    assert_eq!(gears.development().to_bits(), before.to_bits());
}

/// The first cadence that a sensor tells after a stop can be a few rpm, and nobody may have told
/// yet how fast the wheel is. It is not taken to turn as slowly as that.
#[test]
fn a_few_rpm_do_not_drive_a_wheel_that_nobody_tells() {
    for power in [Some(220), None] {
        let mut gears = in_a_hard_gear();
        gears.begin(alone(0.0), MetresPerSecond(8.0), Instant(0));
        road_after(&mut gears, 0, 0.0, true);
        let mut before = 0.0;
        for second in 1..6 {
            let at = Instant(second * 1000);
            gears.cadence(Rpm(if second == 1 { 4.0 } else { 90.0 }), at);
            if let Some(watts) = power {
                gears.effort(Watts(watts), at);
            }
            let road = road_after(&mut gears, second * 1000, 0.0, false);
            // It turns as at 90 rpm.
            let watts = power_at(&road, 90.0);
            assert!(
                watts < before + 75.0,
                "{watts} W after {before}, second {second}"
            );
            before = watts;
        }
    }
}

/// A meter that says 0 W tells nothing of how fast the wheel is, and here nobody else tells
/// anything. A climb begins as lightly there as at a usual cadence, and grows no faster.
#[test]
fn a_climb_is_bounded_on_a_wheel_of_which_nothing_is_known() {
    let mut gears = in_a_hard_gear();
    gears.begin(alone(5.0), MetresPerSecond(8.0), Instant(0));
    let mut before = 0.0;
    for second in 0..6 {
        let at = Instant(second * 1000);
        gears.effort(Watts(0), at);
        let on = Riding {
            load: alone(5.0),
            is_light: second == 0,
            is_pending: false,
        };
        let road = gears.road(on, at);
        gears.road_taken();
        let watts = power_at(&road, 85.0);
        let most = if second == 0 { 55.0 } else { before + 65.0 };
        assert!(watts < most, "{watts} W after {before}, second {second}");
        before = watts;
    }
    assert!(before > 90.0, "{before} W in the end");
}
