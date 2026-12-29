//! The weight of the flywheel, learned while a person rides in virtual gears, and what is made of it.

use super::*;
use crate::flywheel::Flywheel;

mod easier;
mod in_time;
mod remembered;
mod review;
mod reviewed;
mod short_stops;
mod stops;
mod wild;

/// What is wrong with a trainer and its sensors.
#[derive(Debug, Clone, Copy)]
struct Odd {
    /// So many times the force of its road the brake makes, and in another real gear than is thought.
    gain: f64,
    development: f64,
    /// Seconds by which the speed is late.
    late: usize,
    /// By so much of itself the power that is told is off, up and down.
    noise: f64,
}

const NOTHING: Odd = Odd {
    gain: 1.0,
    development: 7.5,
    late: 0,
    noise: 0.0,
};

/// A person over a road that goes up and down, from a standstill, who rests for some seconds every half a
/// minute. What there is to see of the gears before every order, with the road that it is for.
fn ride(mass: f64, odd: Odd, seconds: u64, see: impl FnMut(&VirtualGears, Riding, Instant)) {
    ride_on(trainer(), mass, odd, seconds, see);
}

/// The same with what is known of the trainer.
fn ride_on(
    trainer: TrainerFigures,
    mass: f64,
    odd: Odd,
    seconds: u64,
    mut see: impl FnMut(&VirtualGears, Riding, Instant),
) {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer, riding(), Instant(0));
    let config = RoadPlantConfig {
        flywheel: mass,
        gain: odd.gain,
        development: odd.development,
        strength: 110.0,
        power: 0.0,
        ..RoadPlantConfig::default()
    };
    let mut plant = RoadPlant::new(config, Rpm(0.0));
    gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(0));
    let mut speeds = vec![plant.speed()];
    for second in 1..=seconds {
        let rests = second < 4 || second % 30 < 5;
        let mut given = 0.0;
        for tenth in 0..10 {
            let now = second as f64 + 0.1 * f64::from(tenth);
            let wants = 85.0 + 2.5 * ((1.1 * now).sin() + (2.9 * now).sin());
            let turns = f64::from(plant.speed().0) / odd.development * 60.0;
            let aim = (plant.load() + 12.0 * (wants - turns)).clamp(5.0, 300.0);
            plant.config.power += (aim - plant.config.power) * 0.3;
            if rests {
                plant.config.power = 0.0;
            }
            plant.advance(0.1);
            given += 0.1 * plant.power().as_f64();
        }
        let at = Instant(second * 1000);
        speeds.push(plant.speed());
        gears.cadence(plant.cadence(), at);
        let told = speeds.len() - 1;
        gears.trainer_speed(speeds[told.saturating_sub(odd.late)], at);
        // A meter tells what he gave on average.
        let off = 1.0 + odd.noise * (7.3 * second as f64).sin();
        let watts = Watts::rounded(off * given);
        gears.effort(watts, at);
        gears.power(watts, at);
        let on = Riding {
            load: alone([0.0, 3.0, -3.0, 5.0][(second / 40 % 4) as usize]),
            is_light: plant.cadence().0 <= 0.0,
            is_pending: false,
        };
        see(&gears, on, at);
        plant.simulate(gears.road(on, at));
        gears.road_taken();
    }
}

/// What the flywheel is known to weigh at most, second by second.
fn learned(mass: f64, odd: Odd, seconds: u64) -> Vec<Option<f64>> {
    let mut found = Vec::new();
    ride(mass, odd, seconds, |gears, _, _| {
        found.push(gears.flywheel.at_most());
    });
    found
}

const ODD: [Odd; 8] = [
    NOTHING,
    Odd {
        gain: 0.8,
        ..NOTHING
    },
    Odd {
        gain: 1.2,
        ..NOTHING
    },
    Odd {
        development: 5.1,
        ..NOTHING
    },
    Odd {
        development: 9.545,
        ..NOTHING
    },
    Odd { late: 1, ..NOTHING },
    Odd { late: 2, ..NOTHING },
    Odd {
        noise: 0.1,
        ..NOTHING
    },
];

/// With his first start it is known that the wheel is a light one, and after some rests about how light. No
/// brake that is out of tune, no other gear and no late or noisy sensor makes it lighter than it is by more than
/// is allowed for.
#[test]
fn a_person_teaches_what_the_flywheel_weighs() {
    for mass in [5.0, 10.0, 20.0] {
        for odd in ODD {
            let found = learned(mass, odd, 240);
            let of = format!("{mass} kg, {odd:?}: {found:.1?}");
            let by = |second: usize| found[second - 1].unwrap_or(f64::INFINITY);
            assert!(by(12) < 45.0, "{of}");
            assert!(by(240) < 1.7 * mass, "{of}");
            assert!(by(240) > 0.85 * mass, "{of}");
        }
    }
}

/// The trainer that was measured, and heavier ones: nothing is ever learned of them that changes an order.
#[test]
fn a_usual_flywheel_is_never_taken_for_a_light_one() {
    for mass in [62.0, 100.0, 150.0] {
        for odd in ODD {
            let found = learned(mass, odd, 600);
            let least = found
                .iter()
                .flatten()
                .copied()
                .fold(f64::INFINITY, f64::min);
            assert!(least > 62.0, "{mass} kg, {odd:?}: {least:.1}");
        }
    }
}

/// **Whatever the flywheel is taken for, right or wrong, no order is larger for it.** At every moment of these
/// rides the order is worked out once more with nothing known of the flywheel, which is how it was before anything
/// was learned, and with weights from a third of a kilogram to more than anybody has. At the speed of the wheel and
/// at any higher one none of them asks for more than the first.
#[test]
fn no_weight_makes_an_order_larger() {
    let mut smaller = 0;
    for mass in [5.0, 20.0, 62.0] {
        for odd in ODD {
            ride(mass, odd, 160, |gears, on, at| {
                let order = |flywheel: Flywheel| {
                    let mut gears = gears.clone();
                    gears.flywheel = flywheel;
                    (gears.road(on, at), gears.wheel.speed(at))
                };
                let (unknown, speed) = order(Flywheel::new(&trainer()));
                let legs = gears.legs.cadence(at).map(|rpm| gears.wheel_speed(rpm));
                let from = speed.unwrap_or(0.0).max(legs.unwrap_or(0.0));
                for most in [0.3, 3.0, 9.0, 30.0, 61.0, 80.0, 400.0] {
                    let (known, _) = order(Flywheel::shown(&trainer(), most));
                    for more in [0.0, 0.5, 1.0, 2.0, 4.0, 8.0] {
                        let at_speed = |road| force(road, from + more, 80.0);
                        let (now, before) = (at_speed(&known), at_speed(&unknown));
                        let of = format!("{mass} kg, {odd:?}, {at:?}, {most} kg, +{more} m/s");
                        assert!(now <= before + 2.0 * a_step(80.0), "{of}: {now} {before} N");
                        smaller += u32::from(now < before - 1.0);
                    }
                }
            });
        }
    }
    assert!(smaller > 100, "{smaller}");
}

/// Even riding with 200 W at 9 m/s on the level, second by second, and then what the trainer tells.
fn told(flywheel: Flywheel, tells: &[f32]) -> VirtualGears {
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    gears.begin(alone(0.0), MetresPerSecond(0.0), Instant(0));
    gears.flywheel = flywheel;
    let on = Riding {
        load: alone(0.0),
        is_light: false,
        is_pending: false,
    };
    let even = core::iter::repeat_n(9.0, 60);
    for (second, speed) in (1..).zip(even.chain(tells.iter().copied())) {
        let at = Instant(second * 1000);
        gears.cadence(Rpm(72.0), at);
        gears.effort(Watts(200), at);
        gears.trainer_speed(MetresPerSecond(speed), at);
        gears.road(on, at);
        gears.road_taken();
    }
    gears
}

/// A trainer that says 0 for two seconds while he rides on is not believed, and what is not believed teaches
/// nothing: from 0 to 9 m/s in a second would be a wheel of 5 kg.
#[test]
fn a_speed_that_is_not_believed_teaches_nothing() {
    let tells = [0.0, 0.0, 9.0, 9.0, 9.0, 9.0];
    let gears = told(Flywheel::new(&trainer()), &tells);
    assert_eq!(gears.flywheel.at_most(), None);
}

/// He has ridden down this hill for a minute in the hardest gear, at this cadence and with so many watts, and has
/// paused the ride for so long that even a wheel of 62 kg stands, which the trainer tells: it is believed. Now it has
/// shown to weigh so much at most, and he turns the cranks once more. What he had, and the order for that.
fn a_first_turn(most: f64, rpm: f32, watts: i16) -> (SimulationParameters, SimulationParameters) {
    let on = |is_light| Riding {
        load: alone(-4.0),
        is_light,
        is_pending: false,
    };
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    gears.begin(alone(-4.0), MetresPerSecond(0.0), Instant(0));
    gears.shift(30);
    let speed = rpm / 60.0 * 7.5;
    let rides = (1..60).map(|second| (second, rpm, watts, speed));
    let runs_out = (60..300).map(|second| (second, 0.0, 0, speed - 0.05 * (second - 59) as f32));
    for (second, rpm, watts, speed) in rides.chain(runs_out) {
        let at = Instant(second * 1000);
        gears.cadence(Rpm(rpm), at);
        gears.effort(Watts(watts), at);
        gears.trainer_speed(MetresPerSecond(speed.max(0.0)), at);
        if watts > 0 {
            gears.road(on(false), at);
            gears.road_taken();
        } else {
            gears.let_go();
            gears.roll_on(at);
        }
    }
    assert!(gears.wheel.stands(Instant(299_500)), "{most} kg");
    gears.begin(alone(-4.0), MetresPerSecond(0.0), Instant(299_100));
    gears.road(on(true), Instant(299_100));
    gears.road_taken();
    gears.flywheel = Flywheel::shown(&trainer(), most);
    let before = gears.asked;
    let at = Instant(300_000);
    gears.cadence(Rpm(14.0), at);
    gears.effort(Watts(110), at);
    gears.trainer_speed(MetresPerSecond(1.7), at);
    (before, gears.road(on(false), at))
}

/// The order brings no more than any other at every speed up to this one.
fn holds_up_to(
    fastest: f64,
    most: f64,
    (before, order): (SimulationParameters, SimulationParameters),
) {
    let speeds = (0..).map(|tenth| 0.1 * f64::from(tenth));
    for speed in speeds.take_while(|speed| *speed <= fastest) {
        let more = force(&order, speed, 80.0) - force(&before, speed, 80.0);
        let watts = more * speed.max(SLOW);
        let of = format!("{most} kg, {speed:.1} m/s: {watts:.0} W");
        assert!(watts < AT_ONCE + 5.0, "{of}");
    }
}

/// His first turn after a stop down a hill: the trainer says 1.7 m/s, and the wind of the hardest gear is next to
/// nothing at this speed. Whatever his wheel has shown to weigh at most, it may be lighter still: the order brings
/// no more than any other up to the speed of his legs before the stop, and a tenth more.
#[test]
fn a_first_turn_after_a_stop_brings_no_more_than_any_order_however_light_the_wheel() {
    for most in [3.0, 6.0, 17.0, 40.0, 61.0] {
        holds_up_to(11.7, most, a_first_turn(most, 85.0, 200));
    }
}
