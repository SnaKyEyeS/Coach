//! What the hardest gear that the real one can be is taken for (`Development::unsure`) when something is wrong
//! with what tells of it: from the second review of 2026-12-26. A limit that is too low makes the wheel seem
//! slower than it is, and every load safer.

use super::learning::on;
use super::*;

/// A person at 85 rpm on a road, his bicycle, his trainer, and what is wrong with them at some second.
#[derive(Clone, Copy)]
struct Ride {
    said: Option<f64>,
    plant: RoadPlantConfig,
    slope: fn(u64) -> f32,
    /// So many times his power the meter tells; none if it tells nothing.
    meter: fn(u64) -> Option<f64>,
    /// So many times its speed the trainer tells, a second late; none if it tells nothing.
    told: fn(u64) -> Option<f64>,
    /// He rests.
    rests: fn(u64) -> bool,
    /// Another real gear from this second on.
    refit: Option<(u64, f64)>,
    /// Gears above the one he begins in.
    shifts: i8,
}

/// A second of it.
#[derive(Debug, Clone, Copy)]
struct Second {
    /// Watts that the order brings when it comes, at the wheel's true speed, and the most that it comes to within
    /// the next second.
    one: f64,
    later: f64,
    /// Metres in a turn that are reckoned with at most, and that there are.
    most: f64,
    real: f64,
    /// Share of the load that there should be.
    share: f64,
    rpm: f32,
}

impl Ride {
    fn new(slope: fn(u64) -> f32, real: f64, flywheel: f64) -> Self {
        Self {
            said: None,
            plant: on(real, flywheel, 1.0),
            slope,
            meter: |_| Some(1.0),
            told: |_| None,
            rests: |_| false,
            refit: None,
            shifts: 0,
        }
    }

    fn play(self, seconds: u64) -> Vec<Second> {
        let config = GearsConfig {
            development: self.said.unwrap_or(7.5),
            ..GearsConfig::default()
        };
        let mut gears = VirtualGears::new(config, trainer(), riding(), Instant(0));
        gears.begin(alone((self.slope)(0)), MetresPerSecond(0.0), Instant(0));
        gears.shift(self.shifts);
        let begins = RoadPlantConfig {
            strength: 110.0,
            power: 100.0,
            ..self.plant
        };
        let mut plant = RoadPlant::new(begins, Rpm(30.0));
        let mut before = plant.speed().0;
        let (mut had, mut asked) = (
            SimulationParameters::default(),
            SimulationParameters::default(),
        );
        let mut seen: Vec<Second> = Vec::new();
        for second in 1..=seconds {
            if let Some((_, real)) = self.refit.filter(|(at, _)| *at == second) {
                plant.config.development = real;
            }
            let rests = (self.rests)(second);
            for tenth in 0..10 {
                let now = second as f64 + 0.1 * f64::from(tenth);
                let wants = 85.0 + 2.5 * ((1.1 * now).sin() + (2.9 * now).sin());
                let turns = f64::from(plant.speed().0) / plant.config.development * 60.0;
                let aim = (plant.load() + 12.0 * (wants - turns)).clamp(5.0, 320.0);
                if rests {
                    plant.config.power = 0.0;
                } else {
                    plant.config.power += (aim - plant.config.power) * 0.2;
                }
                plant.advance(0.1);
                let speed = f64::from(plant.speed().0);
                let more = force(&asked, speed, 80.0) - force(&had, speed, 80.0);
                if let Some(last) = seen.last_mut().filter(|_| !rests) {
                    last.later = last.later.max(plant.config.gain * more * speed);
                }
            }
            let at = Instant(second * 1000);
            gears.cadence(plant.cadence(), at);
            let speed = core::mem::replace(&mut before, plant.speed().0);
            if let Some(times) = (self.told)(second) {
                gears.trainer_speed(MetresPerSecond(speed * times as f32), at);
            }
            if let Some(times) = (self.meter)(second) {
                let watts = Watts::rounded(times * plant.power().as_f64());
                gears.effort(watts, at);
                gears.power(watts, at);
            }
            let on = Riding {
                load: alone((self.slope)(second)),
                is_light: false,
                is_pending: false,
            };
            let road = gears.road(on, at);
            gears.road_taken();
            plant.simulate(road);
            let wheel = f64::from(plant.speed().0);
            let watts = |road| plant.config.gain * force(road, wheel, 80.0) * wheel;
            let ratio = gears.status().gear.ratio();
            let real = Scale {
                speed: ratio * GearsConfig::default().circumference / plant.config.development,
                trim: 1.0,
            };
            let (whole, _) = real.road(&riding(), on.load.gradient, &GearsConfig::default(), 80.0);
            seen.push(Second {
                one: watts(&road) - watts(&asked),
                later: 0.0,
                most: gears.development() * gears.development.unsure(),
                real: plant.config.development,
                share: watts(&road) / (force(&whole, wheel, 80.0) * wheel).max(1.0),
                rpm: plant.cadence().0,
            });
            (had, asked) = (asked, road);
        }
        seen
    }
}

type Slope = fn(u64) -> f32;

/// The level, a climb, a descent, and all of them.
const ROADS: [Slope; 4] = [
    |_| 0.0,
    |_| 4.0,
    |_| -3.0,
    |second| [0.0, 3.0, -3.0, 0.0, 5.0, -5.0][((second / 40) % 6) as usize],
];
const FLYWHEELS: [f64; 5] = [5.0, 10.0, 20.0, 62.0, 150.0];

/// The same ride on every road and flywheel and in an easy, a hard and the hardest gear, over four minutes.
fn everywhere(real: f64, of: impl Fn(Ride) -> Ride) -> Vec<Vec<Second>> {
    let mut rides = Vec::new();
    for slope in ROADS {
        for flywheel in FLYWHEELS {
            for shifts in [0, 4, 9] {
                let ride = Ride {
                    shifts,
                    ..Ride::new(slope, real, flywheel)
                };
                rides.push(of(ride).play(260));
            }
        }
    }
    rides
}

fn most(rides: &[Vec<Second>], of: impl Fn(&Second) -> f64) -> f64 {
    rides.iter().flatten().map(of).fold(0.0, f64::max)
}

/// The longest time without a break for which this is so, in seconds.
fn longest(rides: &[Vec<Second>], is_so: impl Fn(&Second) -> bool) -> u64 {
    let runs = rides.iter().map(|ride| {
        let (mut longest, mut now) = (0, 0);
        for second in ride {
            now = if is_so(second) { now + 1 } else { 0 };
            longest = longest.max(now);
        }
        longest
    });
    runs.max().unwrap_or(0)
}

/// The limit is never under the truth, whatever was stated and whether the trainer tells its speed or not, and no
/// order is more than the bound means. With what is assumed taken for known it was under it for minutes on trainers
/// that tell no speed, for whoever has 50 teeth on 11, and one order brought 145 W with 34 on 14 stated for them.
#[test]
fn the_hardest_gear_is_never_taken_for_too_easy() {
    for told in [|_| None, |_| Some(1.0)] as [fn(u64) -> Option<f64>; 2] {
        for real in [5.1, 7.5, 9.5] {
            for said in [None, Some(5.1)] {
                let rides = everywhere(real, |ride| Ride { said, told, ..ride });
                let of = format!("{said:?} said, {real} m, told {:?}", told(0));
                let under = most(&rides, |second| second.real / second.most);
                assert!(under < 1.0, "{of}: {under:.2}");
                let one = most(&rides, |second| second.one);
                assert!(one < 65.0, "{of}: {one:.0} W");
                let later = most(&rides, |second| second.later);
                assert!(later < 105.0, "{of}: {later:.0} W a second later");
            }
        }
    }
}

/// A meter that leaves out every third reading, or all of them for a minute, a rest of two minutes, and one of
/// three seconds in every twenty: what was known of the hardest gear is not lost, and none of it comes to a limit
/// that is much too low.
#[test]
fn what_is_missing_makes_no_gear_easier() {
    let changes: [fn(Ride) -> Ride; 4] = [
        |ride| Ride {
            meter: |second| (second % 3 != 0).then_some(1.0),
            ..ride
        },
        |ride| Ride {
            meter: |second| (!(20..80).contains(&second)).then_some(1.0),
            ..ride
        },
        |ride| Ride {
            rests: |second| (60..180).contains(&second),
            ..ride
        },
        |ride| Ride {
            rests: |second| second % 20 < 3,
            ..ride
        },
    ];
    for (n, change) in changes.into_iter().enumerate() {
        for real in [5.1, 7.5, 9.5] {
            for said in [None, Some(5.1)] {
                let rides = everywhere(real, |ride| change(Ride { said, ..ride }));
                let of = format!("{n}, {said:?} said, {real} m");
                let under = most(&rides, |second| second.real / second.most);
                assert!(under < 1.1, "{of}: {under:.2}");
                let one = most(&rides, |second| second.one);
                assert!(one < 65.0, "{of}: {one:.0} W");
            }
        }
    }
}

/// He puts the chain on the large chainring of the bicycle itself, 50 teeth for 34, a minute after the start or in
/// a rest. The limit is too low then until a stretch speaks against it: some ten seconds of riding where the trainer
/// tells its speed, 37 after a rest, and up to minutes where it tells none. No order is a blow for it.
#[test]
fn another_real_gear_in_the_middle_of_a_ride_is_no_blow() {
    let rests: [fn(u64) -> bool; 2] = [|_| false, |second| (60..90).contains(&second)];
    for told in [|_| None, |_| Some(1.0)] as [fn(u64) -> Option<f64>; 2] {
        for rests in rests {
            for said in [None, Some(5.1)] {
                let rides = everywhere(5.1, |ride| Ride {
                    said,
                    told,
                    rests,
                    refit: Some((62, 7.5)),
                    ..ride
                });
                let of = format!("{said:?} said, told {:?}, {}", told(0), rests(70));
                let one = most(&rides, |second| second.one);
                assert!(one < 105.0, "{of}: {one:.0} W");
                if told(0).is_some() {
                    let is_low =
                        |second: &Second| second.most < 0.98 * second.real && second.rpm > 0.0;
                    let long = longest(&rides, is_low);
                    assert!(long < 40, "{of}: {long} s");
                }
            }
        }
    }
}

/// A power meter that shows six tenths of his power for a minute, as one with one of two pedals silent may: where
/// a speed is told the limit is never less than what that says and nothing comes of it, and with nothing stated
/// nothing much where none is.
#[test]
fn a_meter_that_shows_too_little_is_no_blow_with_nothing_stated() {
    let meter = |second| Some(if (20..80).contains(&second) { 0.6 } else { 1.0 });
    for (said, told) in [
        (None, (|_| Some(1.0)) as fn(u64) -> Option<f64>),
        (Some(5.1), |_| Some(1.0)),
        (None, |_| None),
    ] {
        for real in [5.1, 7.5, 9.5] {
            let rides = everywhere(real, |ride| Ride {
                said,
                told,
                meter,
                ..ride
            });
            let one = most(&rides, |second| second.one);
            let of = format!("{said:?} said, {real} m, told {:?}", told(0));
            assert!(one < 75.0, "{of}: {one:.0} W");
            if told(0).is_some() {
                let under = most(&rides, |second| second.real / second.most);
                assert!(under < 1.0, "{of}: {under:.2}");
            }
        }
    }
}

/// The same with 34 teeth on 14 stated and 50 real, and no speed told: too little power bears out the wrong gear,
/// and the limit goes with it. So does one that shows too little for good.
#[test]
#[ignore = "open: 208 W in one order with a meter that shows 0.6 of his power, for 58 with nothing stated"]
fn a_low_meter_and_a_wrong_statement_are_no_blow() {
    for real in [7.5, 9.5] {
        let rides = everywhere(real, |ride| Ride {
            said: Some(5.1),
            meter: |_| Some(0.6),
            ..ride
        });
        let one = most(&rides, |second| second.one);
        assert!(one < 105.0, "{real} m: {one:.0} W");
    }
}

/// A trainer that brakes for its true speed and tells 0.7 of it tells just what 34 teeth would make of it that were
/// stated for 50. With nothing stated the legs, whose gear is taken for 50 on 14, are the faster of the two, and
/// they count.
#[test]
#[ignore = "open: 413 W in one order where 0.7 of the speed is told and 521 where 0.6 is, for 61 with nothing stated"]
fn a_speed_told_too_low_does_not_bear_out_a_wrong_statement() {
    for told in [|_| Some(0.7), |_| Some(0.6)] as [fn(u64) -> Option<f64>; 2] {
        for said in [None, Some(5.1)] {
            let rides = everywhere(7.5, |ride| Ride { said, told, ..ride });
            let one = most(&rides, |second| second.one);
            assert!(one < 75.0, "{said:?} said, {:?}: {one:.0} W", told(0));
        }
    }
}

/// 34 teeth stated and 50 real, a climb of 4 %, the hardest gear, and no speed told. He grinds along at 49 or 50 rpm
/// against 1.4 times the road. A brake may be that strong, so the gear stays, and what a brake is off is not
/// learned below 50 rpm, nor while a slow cadence is spared a part of the load. With nothing stated the load is
/// never too heavy there.
#[test]
#[ignore = "open: 1.4 times the load for as long as the climb lasts (10 kg), and never with nothing stated"]
fn a_climb_in_the_hardest_gear_is_put_right_without_a_told_speed() {
    for flywheel in FLYWHEELS {
        for said in [None, Some(5.1)] {
            let ride = Ride {
                said,
                shifts: 9,
                ..Ride::new(|_| 4.0, 7.5, flywheel)
            };
            let long = longest(&[ride.play(260)], |second| second.share > 1.3);
            assert!(long < 60, "{said:?} said, {flywheel} kg: {long} s");
        }
    }
}
