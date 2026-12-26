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
        gears.trainer_speed(MetresPerSecond(wheel), Instant(at));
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
            let takes = Watts::rounded(power_at(&gears.asked, 85.0).max(100.0));
            gears.effort(if rests { Watts(0) } else { takes }, Instant(second * 1000));
            if tells_speed {
                gears.trainer_speed(MetresPerSecond(10.625), Instant(second * 1000));
            }
            roads.push(road_after(&mut gears, second * 1000, shelter, rests));
        }
        // Once a trainer that tells nothing has been ridden for some seconds: that his gear is no harder
        // than it is taken for shows only from the load on, when that is whole.
        roads.split_off(20)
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
        // Where nobody tells anything it may be much faster yet.
        let least = if tells { 100.0 } else { 40.0 };
        assert!(risen > least, "{risen} W, {rpm:?} {tells}");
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

/// A trainer with another real gear, one of the smaller chainring or of another sprocket: it is
/// learned within the first minute, whatever the flywheel. And one that tells 0.6 of its
/// speed and brakes for all of it is not taken for one with an easy gear: the power says otherwise.
/// The wind goes with the cube of it.
#[test]
fn the_real_gear_is_learned_once_the_power_has_borne_it_out() {
    for flywheel in [5.0, 20.0, 62.0] {
        for (development, tells, expected) in [(5.2, 1.0, 5.2), (9.0, 1.0, 9.0), (7.5, 0.6, 7.5)] {
            let mut gears =
                VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
            let config = RoadPlantConfig {
                flywheel,
                development,
                power: 200.0,
                ..RoadPlantConfig::default()
            };
            let mut plant = RoadPlant::new(config, Rpm(60.0));
            for second in 1..120_u64 {
                let at = Instant(second * 1000);
                plant.advance(1.0);
                gears.effort(plant.power(), at);
                gears.power(plant.power(), at);
                gears.cadence(plant.cadence(), at);
                gears.trainer_speed(MetresPerSecond(plant.speed().0 * tells), at);
                plant.simulate(road_after(&mut gears, second * 1000, 0.0, false));
                let learned = gears.development();
                // On the way there it is somewhere between.
                let between = 7.5_f64.min(expected) * 0.97..=7.5_f64.max(expected) * 1.03;
                assert!(
                    (second < 60 && between.contains(&learned))
                        || (learned / expected - 1.0).abs() < 0.03,
                    "{learned} m, not {expected}, {flywheel} kg, tells {tells}, second {second}"
                );
            }
        }
    }
}

/// A trainer with 25 N of friction that tells its speed only after a minute of descent: by then
/// its wheel is slower than one with the usual least force could be, and is not believed. If its
/// own least force is known it is. The real gear is learned where a road brakes, and not from that.
#[test]
fn a_trainer_with_much_friction_is_believed_if_that_is_known() {
    let believed = |least_force: f64| {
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
                gears.trainer_speed(plant.speed(), at);
            }
            let on = Riding {
                load: alone(-5.0),
                is_light: false,
                is_pending: false,
            };
            plant.simulate(gears.road(on, at));
            gears.road_taken();
            assert!((gears.development() - 7.5).abs() < 1e-9);
        }
        gears.wheel.stands_the_test(plant.speed().0.into())
    };
    assert!(!believed(8.0) && believed(25.0));
}

/// Where the wheel stands there would be no harm in wind. But a trainer may tell it late, and the first
/// load is one for legs of which nothing is known: it has none. As soon as he turns, slowly, it is there.
#[test]
fn he_sets_off_without_wind_and_has_it_soon() {
    for told in [0.0, 9.0] {
        let mut gears = in_a_hard_gear();
        legs_and_wheel(Some(0.0), 3.0)(&mut gears, 0);
        gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(1000));
        legs_and_wheel(Some(0.0), told)(&mut gears, 1000);
        let road = road_after(&mut gears, 1000, 0.0, true);
        assert!(road.wind_resistance < 0.01, "{road:?}");
    }
    let mut gears = in_a_hard_gear();
    gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(0));
    let mut road = SimulationParameters::default();
    for second in 1..5 {
        // He gains 16 rpm a second.
        let wheel = 2.0 * second as f32;
        gears.effort(Watts(200), Instant(second * 1000));
        legs_and_wheel(Some(wheel * 8.0), wheel)(&mut gears, second * 1000);
        road = road_after(&mut gears, second * 1000, 0.0, false);
    }
    assert!(road.wind_resistance > 0.4, "{road:?}");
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
        gears.trainer_speed(MetresPerSecond(9.0), at);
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
        gears.trainer_speed(MetresPerSecond(10.0), at);
        road_after(&mut gears, second * 1000, 0.0, false);
    }
    assert_eq!(gears.development().to_bits(), before.to_bits());
}

/// The first cadence that a sensor tells after a stop can be anything from a few rpm to nearly that
/// of the legs, for it counts the stop as well, and nobody may have told yet how fast the wheel is.
/// It is not taken to turn as slowly as that, at any of them.
#[test]
fn no_first_cadence_tells_how_fast_a_wheel_is() {
    for (first, power) in [4.0, 20.0, 45.0, 49.0, 50.0, 60.0, 70.0, 80.0]
        .into_iter()
        .flat_map(|first| [(first, Some(220)), (first, None)])
    {
        let mut gears = in_a_hard_gear();
        gears.begin(alone(0.0), MetresPerSecond(8.0), Instant(0));
        let light = road_after(&mut gears, 0, 0.0, true);
        let mut before = power_at(&light, 90.0);
        assert!(before < 55.0, "{before} W at first");
        for second in 1..6 {
            let at = Instant(second * 1000);
            gears.cadence(Rpm(if second == 1 { first } else { 90.0 }), at);
            if let Some(watts) = power {
                gears.effort(Watts(watts), at);
            }
            let road = road_after(&mut gears, second * 1000, 0.0, false);
            // It turns as at 90 rpm.
            let watts = power_at(&road, 90.0);
            assert!(
                watts < before + 75.0,
                "{watts} W after {before}, second {second}, first {first} rpm, {power:?}"
            );
            before = watts;
        }
    }
}

/// A load that still grows when he stops is left as it is, whatever it is made of by then: told in
/// another way it would be the same at this speed, and might be more than what he had as soon as the
/// wheel is slower.
#[test]
fn legs_that_stop_have_what_they_had_at_any_speed_of_the_wheel() {
    let mut gears = in_a_hard_gear();
    let mut second = 0;
    let mut ride = |gears: &mut VirtualGears, watts, wheel: f32, count| {
        let mut road = SimulationParameters::default();
        for _ in 0..count {
            second += 1;
            let at = Instant(second * 1000);
            legs_and_wheel(Some(90.0), wheel)(gears, second * 1000);
            gears.effort(Watts(watts), at);
            let on = Riding {
                load: alone(8.0),
                is_light: false,
                is_pending: false,
            };
            road = gears.road(on, at);
            gears.road_taken();
        }
        road
    };
    let had = ride(&mut gears, 250, 11.25, 4);
    assert!(power_at(&had, 90.0) > 150.0, "{had:?}");
    // The sensor goes on telling his last cadence, the meter says that he rests.
    for wheel in [11.0, 10.0, 9.0] {
        assert_eq!(ride(&mut gears, 0, wheel, 1), had);
    }
}

/// Orders that the trainer does not take while he pedals softly: at the speed of his legs none of
/// them is worth anything, at that of the wheel each is 60 W more than the last. When one is taken
/// again it is no more than 60 W above what the trainer has.
#[test]
fn what_was_not_taken_is_not_had_at_the_speed_of_the_wheel() {
    let mut gears = in_a_hard_gear();
    let road = |gears: &mut VirtualGears, second: u64, rpm, watts| {
        let at = Instant(second * 1000);
        legs_and_wheel(Some(rpm), 12.0)(gears, second * 1000);
        gears.effort(Watts(watts), at);
        let on = Riding {
            load: alone(8.0),
            is_light: false,
            is_pending: false,
        };
        gears.road(on, at)
    };
    let mut had = SimulationParameters::default();
    for second in 1..4 {
        had = road(&mut gears, second, 96.0, 250);
        gears.road_taken();
    }
    for second in 4..12 {
        let told = road(&mut gears, second, 51.0, 43);
        gears.road_lost();
        let more = power_at(&told, 96.0) - power_at(&had, 96.0);
        assert!(more < 65.0, "{more} W more, second {second}");
    }
}

/// What was earned before the trainer had its load again does not count: the first moments bring nothing.
#[test]
fn a_trainer_that_holds_again_has_earned_nothing() {
    let mut gears = in_a_hard_gear();
    for second in 1..20 {
        legs_and_wheel(Some(85.0), 10.6)(&mut gears, second * 1000);
        road_after(&mut gears, second * 1000, 0.65, false);
    }
    let before = road_after(&mut gears, 19_900, 0.65, false);
    gears.holds_again(Instant(19_900));
    let road = road_after(&mut gears, 19_950, 0.0, false);
    let more = power_at(&road, 85.0) - power_at(&before, 85.0);
    assert!(more < 8.0, "{more} W");
}

/// A light wheel gains two metres a second in every second. An order is worked out for the speed that it will
/// have, and not for that of the last reading: its wind would be a hundred watts more.
#[test]
fn an_order_is_for_the_speed_that_the_wheel_will_have() {
    let mut gears = in_a_hard_gear();
    let mut before = SimulationParameters::default();
    for second in 1..7 {
        let wheel = 2.0 + 2.0 * second as f32;
        legs_and_wheel(Some(wheel * 8.0), wheel)(&mut gears, second * 1000);
        let on = Riding {
            load: alone(0.0),
            is_light: second == 1,
            is_pending: false,
        };
        let road = gears.road(on, Instant(second * 1000 + 400));
        gears.road_taken();
        let there = (wheel + 1.7) * 8.0;
        let more = power_at(&road, there) - power_at(&before, there);
        assert!(more < 63.0, "{more} W in second {second}: {road:?}");
        before = road;
    }
}

/// While the load is light no wind is told, however the slope might make up for it: the wheel may
/// be faster than anybody knows.
#[test]
fn a_light_load_has_no_wind() {
    let mut gears = in_a_hard_gear();
    gears.begin(alone(0.0), MetresPerSecond(8.0), Instant(0));
    for second in 1..4 {
        legs_and_wheel(Some(85.0), 10.6)(&mut gears, second * 1000);
        let road = road_after(&mut gears, second * 1000, 0.0, true);
        assert!(road.wind_resistance.abs() < 1e-6, "{road:?}");
        assert!(power_at(&road, 120.0) < 75.0, "{road:?}");
    }
}

/// An order that the trainer does not answer: the wheel gains speed meanwhile, and what was to
/// bring 60 W would bring hundreds. It is made lighter; and nothing new is told for a few watts,
/// which would only put the answer off. One that was lost before does not count as under way as well.
#[test]
fn an_order_that_is_late_brings_no_more_than_it_was_meant_to() {
    for is_one_lost in [false, true] {
        assert_a_late_order_brings_no_more(is_one_lost);
    }
}

fn assert_a_late_order_brings_no_more(is_one_lost: bool) {
    let mut gears = in_a_hard_gear();
    let mut told = Vec::new();
    for second in 1..14 {
        // In the tenth second it falls silent.
        let is_pending = second > 10;
        let faster = if is_pending {
            (second - 10) as f32
        } else {
            0.0
        };
        let wheel = 10.0 + if is_one_lost { 3.5 } else { 0.8 } * faster;
        let at = Instant(second * 1000);
        legs_and_wheel(Some(wheel * 8.0), wheel)(&mut gears, second * 1000);
        gears.effort(Watts(250), at);
        let load = alone(if second < 10 { -4.0 } else { 4.0 });
        let on = Riding {
            load,
            is_light: false,
            is_pending,
        };
        if is_one_lost && second == 10 {
            let lost = gears.road(on, Instant(second * 1000 - 500));
            assert!(power_at(&lost, 80.0) > 20.0, "{lost:?}");
            gears.road_lost();
        }
        let road = gears.road(on, at);
        if !is_pending && second < 10 {
            gears.road_taken();
        }
        told.push((wheel * 8.0, road));
    }
    let had = told[8].1;
    for (rpm, road) in &told[9..] {
        let more = power_at(road, *rpm) - power_at(&had, *rpm);
        // The lost one has taken its watts with it: in half a second 30 are earned again.
        let most = if is_one_lost { 45.0 } else { 80.0 };
        assert!(more < most, "{more} W more at {rpm} rpm, {is_one_lost}");
    }
}

/// A meter that says 0 W tells nothing of how fast the wheel is, and here nobody else tells
/// anything. A climb is not there while he rests, begins as lightly as at a usual cadence when he
/// pushes, and grows no faster.
#[test]
fn a_climb_is_bounded_on_a_wheel_of_which_nothing_is_known() {
    let mut gears = in_a_hard_gear();
    gears.begin(alone(5.0), MetresPerSecond(8.0), Instant(0));
    let mut before = 0.0;
    for second in 0..10 {
        let at = Instant(second * 1000);
        gears.effort(Watts(if second < 4 { 0 } else { 150 }), at);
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
        assert!(second >= 4 || watts < 55.0, "{watts} W while he rests");
        before = watts;
    }
    assert!(before > 90.0, "{before} W in the end");
}
