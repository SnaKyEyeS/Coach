//! From the independent review of what is remembered of the flywheel (`bb39008`), 2026-12-28.
//!
//! A trainer and a rider apart from those of `sim.rs` and `wild.rs`, so that a fault of theirs is not a fault here: the wheel
//! is moved in hundredths of a second, legs that begin again have to catch up with it before they drive it, the strokes are
//! felt in the power, the readings and the orders each come at a moment of their own, a speed may be late by any time, and the
//! judge reads what the brake really makes and not only what it was told.

use super::easier::Chance;
use super::*;
use crate::flywheel::remembered;

/// In seconds.
const STEP: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Do {
    /// He keeps this cadence with so many watts at most.
    Legs {
        rpm: f64,
        most: f64,
    },
    /// So many watts, whatever the cadence, as in a sprint.
    Stamp(f64),
    Rest,
    Pause,
    Resume,
    Shift(i8),
    /// Percent, and the shelter.
    Road(f32, f64),
}

const KINDS: [&str; 8] = [
    "starts",
    "clipping in again",
    "stops of 1 to 10 s",
    "stops of 10 to 60 s",
    "hills",
    "gears, easier and harder",
    "a shelter that comes and goes",
    "soft turns and a stamp",
];

/// A trainer, a rider and what they do.
#[derive(Debug, Clone)]
struct Trip {
    seed: u64,
    flywheel: f64,
    development: f64,
    gain: f64,
    friction: f64,
    lag: f64,
    /// Seconds by which the speed is late, none if it is not told; and so many times the true one.
    late: Option<f64>,
    tells: f64,
    /// So many times what he gives the meter shows, and whether it tells of whole turns only.
    shows: f64,
    by_the_turn: bool,
    /// Between these moments the pedals are gone and the trainer tells the power, that of its brake.
    stands_in: (f64, f64),
    /// Seconds until an order is answered, and when in a second the readings come.
    answers: f64,
    speed_at: f64,
    does: Vec<(f64, Do)>,
    seconds: f64,
    kind: usize,
}

const LATENESS: [Option<f64>; 4] = [Some(0.0), Some(1.0), Some(2.0), None];

impl Trip {
    fn any(seed: u64, flywheel: f64) -> Self {
        let mut chance = Chance(seed.wrapping_mul(0x9e6c_63d0_876a_3f6b) ^ 0x5bd1_e995);
        let kind = (seed % 8) as usize;
        let of =
            |chance: &mut Chance, all: &[f64]| all[chance.between(0.0, all.len() as f64) as usize];
        let usual = Do::Legs {
            rpm: chance.between(70.0, 100.0),
            most: chance.between(180.0, 380.0),
        };
        let legs = |chance: &mut Chance| match chance.between(0.0, 4.0) as u32 {
            0 | 1 => usual,
            2 => Do::Legs {
                rpm: chance.between(55.0, 145.0),
                most: chance.between(150.0, 750.0),
            },
            _ => Do::Legs {
                rpm: chance.between(85.0, 115.0),
                most: chance.between(250.0, 500.0),
            },
        };
        let slope = chance.between(-8.0, 6.0) as f32;
        let mut does = vec![
            (0.0, Do::Shift(-30)),
            (0.0, Do::Shift(chance.between(0.0, 18.0) as i8)),
        ];
        does.push((0.0, Do::Road(if kind == 4 { 0.0 } else { slope }, 0.0)));
        let begins = if kind == 0 { legs(&mut chance) } else { usual };
        does.push((chance.between(0.5, 2.0), begins));
        let mut at = 2.0;
        let stop =
            |does: &mut Vec<(f64, Do)>, chance: &mut Chance, at: f64, long: f64, then: Do| {
                does.push((at, Do::Rest));
                if chance.one_in(2.0) {
                    does.push((at + 0.3, Do::Pause));
                    does.push((at + long.max(0.6), Do::Resume));
                }
                if chance.one_in(6.0) {
                    // In another gear, or on another slope, while he stood.
                    does.push((at + 0.5 * long, Do::Shift(chance.between(-6.0, 6.0) as i8)));
                }
                does.push((at + long.max(0.6) + chance.between(0.0, 0.9), then));
            };
        match kind {
            0 => at = 15.0,
            1 => {
                for _ in 0..1 + chance.between(0.0, 3.0) as u32 {
                    at += chance.between(0.8, 7.0);
                    let (long, then) = (chance.between(0.8, 5.0), legs(&mut chance));
                    stop(&mut does, &mut chance, at, long, then);
                    at += long + 1.0;
                }
            }
            2 | 3 => {
                for _ in 0..3 {
                    at += chance.between(6.0, 70.0);
                    let long = if kind == 2 {
                        chance.between(1.0, 10.0)
                    } else {
                        chance.between(10.0, 60.0)
                    };
                    let then = legs(&mut chance);
                    stop(&mut does, &mut chance, at, long, then);
                    at += long + 1.0;
                }
            }
            4 => {
                while at < 150.0 {
                    at += chance.between(4.0, 25.0);
                    does.push((at, Do::Road(chance.between(-10.0, 10.0) as f32, 0.0)));
                    if chance.one_in(4.0) {
                        let long = chance.between(1.0, 6.0);
                        stop(&mut does, &mut chance, at + 2.0, long, usual);
                        at += long + 3.0;
                    }
                }
            }
            5 => {
                while at < 120.0 {
                    at += chance.between(3.0, 20.0);
                    let by = of(
                        &mut chance,
                        &[-9.0, -5.0, -3.0, -2.0, -1.0, 1.0, 2.0, 3.0, 5.0, 9.0],
                    );
                    does.push((at, Do::Shift(by as i8)));
                    if chance.one_in(3.0) {
                        does.push((at, Do::Road(chance.between(-8.0, 8.0) as f32, 0.0)));
                    }
                    if chance.one_in(4.0) {
                        let then = legs(&mut chance);
                        let long = chance.between(1.0, 5.0);
                        stop(&mut does, &mut chance, at + 0.5, long, then);
                        at += long + 1.5;
                    }
                }
            }
            6 => {
                while at < 120.0 {
                    at += chance.between(3.0, 15.0);
                    let shelter = of(&mut chance, &[0.0, -0.05, 0.35, 0.5, 0.83]);
                    does.push((at, Do::Road(slope, shelter)));
                    if chance.one_in(5.0) {
                        let long = chance.between(1.0, 8.0);
                        stop(&mut does, &mut chance, at + 1.0, long, usual);
                        at += long + 2.0;
                    }
                }
            }
            _ => {
                for _ in 0..2 {
                    at += chance.between(10.0, 50.0);
                    let long = chance.between(2.0, 20.0);
                    let soft = Do::Legs {
                        rpm: chance.between(50.0, 85.0),
                        most: chance.between(30.0, 80.0),
                    };
                    stop(&mut does, &mut chance, at, long, soft);
                    at += long + chance.between(2.0, 9.0);
                    does.push((at, Do::Stamp(chance.between(300.0, 750.0))));
                    at += chance.between(3.0, 8.0);
                    does.push((at, usual));
                }
            }
        }
        does.sort_by(|a, b| a.0.total_cmp(&b.0));
        Self {
            seed,
            flywheel,
            development: of(&mut chance, &[7.5, 7.5, 5.1, 6.2, 9.545, 10.7]),
            gain: of(&mut chance, &[1.0, 1.0, 0.8, 1.2]),
            friction: chance.between(3.0, 10.0),
            lag: chance.between(0.2, 1.2),
            late: LATENESS[(seed / 8 % 4) as usize].map(|late| late + chance.between(0.0, 0.3)),
            tells: 1.0,
            shows: 1.0,
            by_the_turn: chance.one_in(4.0),
            stands_in: (0.0, 0.0),
            answers: chance.between(0.05, 0.9),
            speed_at: chance.between(0.0, 0.99),
            does,
            seconds: at + 18.0,
            kind,
        }
    }
}

/// What came of it.
#[derive(Debug, Clone, Copy, Default)]
struct Came {
    /// The most that one order brings until the next, in watts at the true speed of the wheel, and when.
    order: f64,
    order_at: f64,
    /// By how much what the brake takes from his legs is more than a second before, in watts; the same at the cranks in N m.
    meets: f64,
    meets_at: f64,
    torque: f64,
    /// By how many rpm his cadence falls within two seconds while he pushes.
    falls: f64,
    /// The longest time against less than a third of what the road or his legs make, in seconds, and what the brake took in all.
    gone: f64,
    work: f64,
    /// Of every order against the one that there would be with nothing remembered, in the same state: by how much it is more at
    /// the speed that the gears take the wheel to have and above, beyond the steps, in watts; and by how much at the speeds
    /// that it really has until the next one.
    more: f64,
    more_really: f64,
    /// Where that is more than 20 W, by how much it is then more than he had.
    over_had: f64,
    /// What the ride has shown, and what of it the journal has under the pedals.
    shown: Option<f64>,
    by_pedals: Option<f64>,
}

/// A line for each second, for one who wants to look.
type Looks = Vec<String>;

#[expect(
    clippy::too_many_lines,
    reason = "one ride, from its beginning to its end"
)]
fn ridden(trip: &Trip, memory: Option<f64>, compares: bool, mut looks: Option<&mut Looks>) -> Came {
    let trainer = TrainerFigures {
        shown_flywheel: memory,
        ..trainer()
    };
    let start = Instant(5000);
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer, riding(), start);
    let nothing = SimulationParameters::default();
    let (mut has, mut had, mut instead) = (nothing, nothing, nothing);
    let mut under_way: Option<(f64, SimulationParameters, SimulationParameters)> = None;
    let mut told = None;
    let mut does = trip.does.iter().copied().peekable();
    let (mut doing, mut road, mut paused, mut begins) = (Do::Rest, alone(0.0), false, true);
    // The wheel, the legs as fast as they would drive it, the brake, what he gives, and turns of the cranks.
    let (mut wheel, mut legs, mut brake, mut gives, mut turns) =
        (0.0_f64, 0.0_f64, trip.friction, 0.0_f64, 0.0_f64);
    let mut drives = false;
    let (mut sum, mut sums) = (0.0, 0);
    let (mut turned_at, mut turn_told) = (f64::NEG_INFINITY, None::<(f64, f64)>);
    let (mut turn_sum, mut turn_began) = (0.0, 0.0);
    let mut speeds: Vec<f64> = Vec::new();
    let mut felt: Vec<(f64, f64, f64)> = Vec::new();
    let mut gone = 0.0;
    let mut came = Came::default();
    let ticks = (trip.seconds / STEP) as usize;
    let of = riding();
    for tick in 0..ticks {
        let time = tick as f64 * STEP;
        let now = Instant(start.0 + (tick * 10) as u64);
        while let Some((_, act)) = does.next_if(|(at, _)| *at <= time) {
            match act {
                Do::Pause => paused = true,
                Do::Resume => {
                    (paused, begins) = (false, true);
                }
                Do::Shift(by) => {
                    gears.shift(by);
                }
                Do::Road(slope, shelter) => road = RoadLoad::new(GradePercent(slope), shelter),
                _ => doing = act,
            }
        }
        // ---- The trainer and the rider.
        let aim = (trip.gain * force(&has, wheel, 80.0)).max(trip.friction);
        brake += (aim - brake) * STEP / trip.lag;
        let pushes = !matches!(doing, Do::Rest);
        if !pushes && drives {
            // Pedals that measure whole turns forget the one that he broke off: the next begins when he does.
            turns = turns.ceil();
        }
        if pushes && legs <= 0.0 {
            (turn_sum, turn_began) = (0.0, time);
        }
        if pushes {
            if legs < wheel - 0.01 {
                // They catch up with the wheel, three turns a second faster every second.
                legs = (legs + 3.0 * trip.development * STEP).min(wheel);
                (gives, drives) = (0.0, legs >= wheel - 0.01);
            } else {
                drives = true;
                let rpm = wheel / trip.development * 60.0;
                let wants = match doing {
                    Do::Legs { rpm: aims, most } => {
                        (brake * wheel + 11.0 * (aims - rpm)).clamp(3.0, most)
                    }
                    Do::Stamp(most) if rpm < 165.0 => most,
                    _ => 3.0,
                };
                gives += (wants - gives) * (STEP / 0.35).min(1.0);
            }
        } else {
            (legs, gives, drives) = (0.0, 0.0, false);
        }
        let stroke = 1.0 + 0.35 * (2.0 * core::f64::consts::TAU * turns).sin();
        let push = if drives {
            let strongest = 120.0 * core::f64::consts::TAU / trip.development;
            (gives * stroke / wheel.max(0.4)).min(strongest)
        } else {
            0.0
        };
        let power = push * wheel;
        wheel = (wheel + (push - brake) / trip.flywheel * STEP).max(0.0);
        if drives {
            legs = wheel;
        }
        let before = turns;
        turns += legs / trip.development * STEP;
        (sum, sums) = (sum + power, sums + 1);
        turn_sum += power * STEP;
        if turns.floor() > before.floor() {
            turn_told = Some((
                turn_sum / (time - turn_began).max(STEP),
                60.0 / (time - turn_began).max(STEP),
            ));
            (turn_sum, turn_began, turned_at) = (0.0, time, time);
        }
        speeds.push(wheel);
        // ---- What he meets.
        let watts = |road: &SimulationParameters| trip.gain * force(road, wheel, 80.0) * wheel;
        let takes = if drives { brake * wheel } else { 0.0 };
        let torque = if drives {
            brake * trip.development / core::f64::consts::TAU
        } else {
            0.0
        };
        felt.push((
            takes,
            torque,
            if drives {
                wheel / trip.development * 60.0
            } else {
                0.0
            },
        ));
        if drives {
            let second = felt[tick.saturating_sub(100)];
            if watts(&has) - watts(&had) > came.order {
                (came.order, came.order_at) = (watts(&has) - watts(&had), time);
            }
            if takes - second.0 > came.meets {
                (came.meets, came.meets_at) = (takes - second.0, time);
            }
            came.torque = came.torque.max(torque - second.1);
            let earlier = felt[tick.saturating_sub(200)].2;
            if gives > 40.0 {
                came.falls = came.falls.max(earlier - felt[tick].2);
            }
            came.work += takes * STEP;
            let more = watts(&has) - watts(&instead);
            came.more_really = came.more_really.max(more);
            if more > 20.0 {
                came.over_had = came.over_had.max(watts(&has) - watts(&had));
            }
        }
        let times = gears.status().gear.ratio() * 2.136 / trip.development;
        let bicycle = of.mass * 9.81 * (f64::from(road.gradient.0) / 100.0 + of.rolling_resistance)
            + 0.5
                * of.drag_area
                * (1.0 - road.shelter())
                * of.air_density
                * (times * wheel).powi(2);
        let could = (bicycle * times * wheel).min(gives);
        let is_little = drives && !paused && could > 40.0 && takes < 0.33 * could;
        gone = if is_little { gone + STEP } else { 0.0 };
        came.gone = came.gone.max(gone);
        // ---- The sensors, once a second each.
        let within = tick % 100;
        let tells_now = within == (trip.speed_at * 100.0) as usize;
        if let Some(late) = trip.late.filter(|_| tells_now) {
            let speed = speeds[tick.saturating_sub((late * 100.0) as usize)];
            let speed = (trip.tells * speed * 360.0).round() / 360.0;
            gears.trainer_speed(MetresPerSecond(speed as f32), now);
        }
        if within == 0 {
            let (watts, rpm) = if trip.by_the_turn {
                let is_fresh = time - turned_at < 2.0;
                turn_told.filter(|_| is_fresh).unwrap_or_default()
            } else {
                (sum / f64::from(sums.max(1)), legs / trip.development * 60.0)
            };
            let is_stand_in = (trip.stands_in.0..trip.stands_in.1).contains(&time);
            let watts = if is_stand_in { brake * wheel } else { watts };
            (sum, sums) = (0.0, 0);
            told = Some(rpm);
            gears.cadence(Rpm(rpm.round() as f32), now);
            gears.effort(Watts::rounded(trip.shows * watts), now);
            gears.power(Watts::rounded(trip.shows * watts), now);
        }
        if let Some((_, order, other)) = under_way.take_if(|(at, ..)| *at <= time) {
            gears.road_taken();
            instead = other;
            had = core::mem::replace(&mut has, order);
        }
        // ---- The app, once a second.
        if within != 5 {
            continue;
        }
        if paused {
            gears.let_go();
            gears.roll_on(now);
            (has, had, instead, under_way) = (nothing, nothing, nothing, None);
            continue;
        }
        let begun = core::mem::take(&mut begins);
        if begun {
            gears.begin(road, MetresPerSecond(0.0), now);
        }
        let on = Riding {
            load: road,
            is_light: begun || told.is_none_or(|rpm| rpm <= 0.0),
            is_pending: under_way.is_some(),
        };
        let mut other = gears.clone();
        let known = gears.flywheel.at_most();
        let order = gears.road(on, now);
        if gears.flywheel.at_most() != known
            && !(trip.stands_in.0..trip.stands_in.1).contains(&time)
        {
            came.by_pedals = gears.flywheel.at_most();
        }
        let without = if compares {
            other.flywheel.remember(None);
            other.road(on, now)
        } else {
            order
        };
        if compares {
            let cadence = other.legs.cadence(now).map(|rpm| other.wheel_speed(rpm));
            let runs = other.wheel_that_runs(now).max(cadence.unwrap_or(0.0));
            for part in 0..=12 {
                let speed = runs + (30.0 - runs).max(0.0) * f64::from(part) / 12.0;
                let more = force(&order, speed, 80.0) - force(&without, speed, 80.0);
                let steps = a_step(80.0) + 0.0051 * speed.powi(2);
                came.more = came.more.max((more - steps) * speed);
            }
        }
        under_way = Some((time + trip.answers, order, without));
        if let Some(looks) = looks.as_deref_mut() {
            looks.push(format!(
                "{time:6.2} s wheel {wheel:5.2} m/s, cadence {:4.0}, gives {gives:4.0} W, brake {:4.0} W, of its road {:4.0} W; told {:5.2} % {:.2}; shown {:?}, own gear {:.1} m ({})",
                legs / trip.development * 60.0,
                brake * wheel,
                watts(&has),
                order.grade.0,
                order.wind_resistance,
                gears.flywheel.at_most().map(|most| most.round()),
                gears.development(),
                gears.development.is_known()
            ));
        }
    }
    came.shown = gears.flywheel.at_most();
    came
}

fn read(name: &str, or: u64) -> u64 {
    let read = std::env::var(name).ok();
    read.and_then(|read| read.parse().ok()).unwrap_or(or)
}

const WHEELS: [f64; 10] = [3.0, 4.0, 5.0, 7.0, 10.0, 14.0, 20.0, 35.0, 50.0, 62.0];

fn memories(kg: f64) -> [(&'static str, f64); 6] {
    [
        ("true", 1.25 * kg),
        ("twice", 2.0 * kg),
        ("too high", (3.0 * kg).max(40.0)),
        ("half", (0.5 * kg).max(2.5)),
        ("3 kg", 3.0),
        ("61.9 kg", 61.9),
    ]
}

fn line(name: &str, all: &[(Came, Came)]) -> String {
    let worst = |of: &dyn Fn(&(Came, Came)) -> f64| all.iter().map(of).fold(0.0, f64::max);
    let count = |is: &dyn Fn(&(Came, Came)) -> bool| all.iter().filter(|both| is(both)).count();
    let mean = |of: &dyn Fn(&(Came, Came)) -> f64| {
        all.iter().map(of).sum::<f64>() / all.len().max(1) as f64
    };
    format!(
        "{name:38} {:6} | order>85 {:4} {:4.0} W -> {:4} {:4.0} W, larger {:3}, up {:4.0} | meets>150 {:5} {:4.0} -> {:5} {:4.0}, +20: {:4} -20: {:4} up {:4.0} | torque up {:3.0} Nm (>20: {:4}, less {:4}) | falls {:3.0} -> {:3.0}, +10: {:3} -10: {:3} | little {:.2} -> {:.2} s, up {:4.1} (>5: {}) | work {:5.2} % | same state {:3.0} W, really {:3.0}, over had {:3.0}",
        all.len(),
        count(&|(a, _)| a.order > 85.0),
        worst(&|(a, _)| a.order),
        count(&|(_, b)| b.order > 85.0),
        worst(&|(_, b)| b.order),
        count(&|(a, b)| b.order > 85.0 && b.order > a.order + 5.0),
        worst(&|(a, b)| if b.order > 85.0 {
            b.order - a.order
        } else {
            0.0
        }),
        count(&|(a, _)| a.meets > 150.0),
        worst(&|(a, _)| a.meets),
        count(&|(_, b)| b.meets > 150.0),
        worst(&|(_, b)| b.meets),
        count(&|(a, b)| b.meets > 150.0 && b.meets > a.meets + 20.0),
        count(&|(a, b)| a.meets > 150.0 && b.meets < a.meets - 20.0),
        worst(&|(a, b)| if b.meets > 150.0 {
            b.meets - a.meets
        } else {
            0.0
        }),
        worst(&|(a, b)| b.torque - a.torque),
        count(&|(a, b)| b.torque > 20.0 && b.torque > a.torque + 3.0),
        count(&|(a, b)| a.torque > 20.0 && b.torque < a.torque - 3.0),
        worst(&|(a, _)| a.falls),
        worst(&|(_, b)| b.falls),
        count(&|(a, b)| b.falls > a.falls + 10.0),
        count(&|(a, b)| b.falls < a.falls - 10.0),
        mean(&|(a, _)| a.gone),
        mean(&|(_, b)| b.gone),
        worst(&|(a, b)| b.gone - a.gone),
        count(&|(a, b)| b.gone > a.gone + 5.0),
        100.0 * (mean(&|(_, b)| b.work) / mean(&|(a, _)| a.work) - 1.0),
        worst(&|(_, b)| b.more),
        worst(&|(_, b)| b.more_really),
        worst(&|(_, b)| b.over_had),
    )
}

/// `EACH=4000 FIRST=0 TELLS=10 LOOK=1 cargo test -p coach-core --lib what_a_memory_changes_by_another_judge -- --ignored --nocapture`
///
/// `EACH=8000 FIRST=1000`, 80,000 rides, an order above 85 W: 1,016 with nothing remembered (1,430 W at most), 315 with a true
/// bound (1,048), 365 with twice the weight, 377 too high, 226 with a half and 218 with 3 kg. Larger by more than 5 W and above
/// 85: 53, 48, 32, 75 and 72, by up to 175 W with a true one, 425 too high. Of the 53 are 45 soft turns and then a stamp, and 15
/// with a true speed. In the same state none is larger.
#[test]
#[ignore = "figures only: of 80,000 rides an order is above 85 W in 1,016 without a memory, in 315 with a true one"]
fn what_a_memory_changes_by_another_judge() {
    let (first, each, tells, looks) = (
        read("FIRST", 0),
        read("EACH", 400),
        read("TELLS", 10),
        read("LOOK", 0),
    );
    let shows = 0.1 * read("SHOWS", 10) as f64;
    let ridden_on = |kg: f64| {
        let mut all = Vec::new();
        for seed in first..first + each {
            let trip = Trip {
                tells: 0.1 * tells as f64,
                shows,
                ..Trip::any(seed * 1009 + 7 * kg as u64 + 1, kg)
            };
            let without = ridden(&trip, None, false, None);
            for (n, (_, memory)) in memories(kg).into_iter().enumerate() {
                all.push((
                    n,
                    trip.clone(),
                    memory,
                    without,
                    ridden(&trip, Some(memory), true, None),
                ));
            }
        }
        all
    };
    let all: Vec<_> = std::thread::scope(|scope| {
        let each = WHEELS.map(|kg| scope.spawn(move || ridden_on(kg)));
        each.into_iter()
            .flat_map(|one| one.join().unwrap_or_default())
            .collect()
    });
    for (n, (what, _)) in memories(1.0).into_iter().enumerate() {
        let of = |is: &dyn Fn(&Trip) -> bool| -> Vec<(Came, Came)> {
            let these = all.iter().filter(|(m, trip, ..)| *m == n && is(trip));
            these.map(|(_, _, _, a, b)| (*a, *b)).collect()
        };
        println!("{}", line(&format!("{what}: all"), &of(&|_| true)));
        for kg in WHEELS {
            println!(
                "{}",
                line(
                    &format!("{what}: {kg} kg"),
                    &of(&|trip| trip.flywheel == kg)
                )
            );
        }
        for (kind, name) in KINDS.iter().enumerate() {
            println!(
                "{}",
                line(&format!("{what}: {name}"), &of(&|trip| trip.kind == kind))
            );
        }
        for late in LATENESS {
            let is = |trip: &Trip| trip.late.map(f64::trunc) == late;
            println!("{}", line(&format!("{what}: {late:?} s late"), &of(&is)));
        }
        if looks == 0 {
            continue;
        }
        let mut worst: Vec<_> = all.iter().filter(|(m, ..)| *m == n).collect();
        for by in 0..3 {
            let more = |a: &Came, b: &Came| match by {
                0 => {
                    if b.order > 85.0 {
                        b.order - a.order
                    } else {
                        0.0
                    }
                }
                1 => {
                    if b.meets > 150.0 {
                        b.meets - a.meets
                    } else {
                        0.0
                    }
                }
                _ => b.gone - a.gone,
            };
            worst.sort_by(|x, y| more(&y.3, &y.4).total_cmp(&more(&x.3, &x.4)));
            for (_, trip, memory, a, b) in worst.iter().take(looks as usize) {
                println!(
                    "--- by {by}, {memory} kg remembered: {trip:?}\n   without {a:?}\n   with {b:?}"
                );
                for memory in [None, Some(*memory)] {
                    let mut seen = Vec::new();
                    ridden(trip, memory, false, Some(&mut seen));
                    let at = [b.order_at, b.meets_at, b.meets_at][by];
                    let (from, to) = ((at - 9.0).max(0.0) as usize, (at + 5.0) as usize);
                    println!("   {memory:?} kg");
                    for look in seen.iter().skip(from).take(to - from) {
                        println!("      {look}");
                    }
                }
            }
        }
    }
}

/// What rides one after the other show of a wheel of so many kg, and what the next one remembers: is a wheel of about 62 kg
/// told what it is told today?
#[test]
#[ignore = "figures only: what is left of a wheel of 56 kg is less than 62 more often than one thinks"]
fn what_rides_leave_of_a_wheel_near_the_usual_one() {
    let each = read("EACH", 400);
    let all: Vec<_> = std::thread::scope(|scope| {
        let wheels = [
            45.0, 50.0, 54.0, 56.0, 58.0, 60.0, 62.0, 64.0, 66.0, 69.0, 75.0,
        ];
        let rides = wheels.map(|kg| {
            scope.spawn(move || {
                let mut text = String::new();
                for (name, shows, tells) in [
                    ("true", 1.0, 1.0),
                    ("meter -2 %", 0.98, 1.0),
                    ("meter -5 %", 0.95, 1.0),
                    ("meter -10 %", 0.9, 1.0),
                    ("one leg of two, 44 %", 0.88, 1.0),
                    ("speed +5 %", 1.0, 1.05),
                    ("meter half", 0.5, 1.0),
                ] {
                    let mut shown = Vec::new();
                    for seed in 0..each {
                        let mut trip = Trip::any(seed * 4099 + kg as u64, kg);
                        (trip.shows, trip.tells) = (shows, tells);
                        if trip.late.is_none() {
                            trip.late = Some(0.1);
                        }
                        shown.push(ridden(&trip, None, false, None).shown);
                    }
                    let light = |most: Option<f64>| most.is_some_and(|most| most < 62.0);
                    let by_itself = shown.iter().filter(|most| light(**most)).count();
                    let known: Vec<_> = (0..shown.len())
                        .map(|ride| remembered(shown[..ride].iter().rev().flatten().copied()))
                        .collect();
                    let begins = known.iter().filter(|most| light(**most)).count();
                    let least = shown.iter().flatten().copied().fold(f64::INFINITY, f64::min);
                    text += &format!("{kg} kg, {name:22}: least {least:5.1} kg, {by_itself:3} of {each} rides show less than 62, {begins:3} begin so\n");
                }
                text
            })
        });
        rides
            .into_iter()
            .map(|one| one.join().unwrap_or_default())
            .collect()
    });
    println!("{}", all.concat());
}

/// **Is it a new danger or the old one at another moment?** Every ride in which an order above 85 W is larger for what is
/// remembered, or in which he meets more within a second, is ridden again forty times with and without, each time a trifle otherwise:
/// the order is answered some hundredths of a second sooner or later, and he goes on a moment later.
///
/// `EACH=2500`, 25,000 rides: 14 with a larger order for a true bound; of the forty 46 % are above 85 W without a memory and
/// 73 % with. In 5 of the 14 it is not chance: the order is larger by more than 20 W on average.
#[test]
#[ignore = "figures only: 5 of 14 larger orders are larger however he rides them"]
fn is_a_larger_order_a_new_danger_or_the_old_one_moved() {
    let (first, each) = (read("FIRST", 1000), read("EACH", 1000));
    let ridden_on = |kg: f64| {
        let mut all = Vec::new();
        for seed in first..first + each {
            let trip = &Trip::any(seed * 1009 + 7 * kg as u64 + 1, kg);
            let without = ridden(trip, None, false, None);
            for (n, (_, memory)) in memories(kg).into_iter().enumerate() {
                let with = ridden(trip, Some(memory), false, None);
                let by_order = with.order > 85.0 && with.order > without.order + 5.0;
                let by_what_he_meets = with.meets > 150.0 && with.meets > without.meets + 20.0;
                if !by_order && !by_what_he_meets {
                    continue;
                }
                let mut chance = Chance(seed);
                let again: Vec<(Came, Came)> = (0..40)
                    .map(|_| {
                        let mut trip: Trip = trip.clone();
                        trip.answers = (trip.answers + chance.between(-0.05, 0.05)).max(0.02);
                        let later = chance.between(0.0, 0.15);
                        for (at, _) in &mut trip.does {
                            *at += later;
                        }
                        (
                            ridden(&trip, None, false, None),
                            ridden(&trip, Some(memory), false, None),
                        )
                    })
                    .collect();
                all.push((n, by_order, trip.clone(), without, with, again));
            }
        }
        all
    };
    let all: Vec<_> = std::thread::scope(|scope| {
        let each = WHEELS.map(|kg| scope.spawn(move || ridden_on(kg)));
        each.into_iter()
            .flat_map(|one| one.join().unwrap_or_default())
            .collect()
    });
    for (n, (what, _)) in memories(1.0).into_iter().enumerate() {
        for by_order in [true, false] {
            let of = |came: &Came| if by_order { came.order } else { came.meets };
            let limit = if by_order { 85.0 } else { 150.0 };
            let these: Vec<_> = all
                .iter()
                .filter(|it| it.0 == n && (it.1 || !by_order))
                .collect();
            let mean = |of: &dyn Fn(&(Came, Came)) -> f64, again: &[(Came, Came)]| {
                again.iter().map(of).sum::<f64>() / again.len() as f64
            };
            let share = |of: &dyn Fn(&(Came, Came)) -> bool, again: &[(Came, Came)]| {
                again.iter().filter(|it| of(it)).count() as f64 / again.len() as f64
            };
            let mut systematic = 0;
            let (mut before, mut now) = (0.0, 0.0);
            let mut lines = Vec::new();
            for (_, _, trip, a, b, again) in &these {
                let (without, with) = (mean(&|it| of(&it.0), again), mean(&|it| of(&it.1), again));
                let (often, now_often) = (
                    share(&|it| of(&it.0) > limit, again),
                    share(&|it| of(&it.1) > limit, again),
                );
                before += often;
                now += now_often;
                let is = with > without + 20.0;
                systematic += u32::from(is);
                lines.push((with - without, format!(
                    "    seed {} {} kg, {}, {:.1?} s late, {} m: {:.0} -> {:.0} W; forty times: mean {without:.0} -> {with:.0}, over the limit {often:.2} -> {now_often:.2}",
                    trip.seed, trip.flywheel, KINDS[trip.kind], trip.late, trip.development, of(a), of(b)
                )));
            }
            println!(
                "{what}, by {}: {} rides are larger; over the limit in the forty {:.0} % without, {:.0} % with; larger by more than 20 W on average in {systematic}",
                if by_order {
                    "an order"
                } else {
                    "what he meets"
                },
                these.len(),
                100.0 * before / these.len().max(1) as f64,
                100.0 * now / these.len().max(1) as f64
            );
            lines.sort_by(|a, b| b.0.total_cmp(&a.0));
            for (_, line) in lines.iter().take(8) {
                println!("{line}");
            }
        }
    }
}

/// Where a bound that is lower than the wheel comes from, with sensors that are right: how often a ride shows less than the wheel
/// weighs, and less than 62 kg, by the lateness of its speed and by what the pedals measure.
///
/// `EACH=800`: with pedals that tell the power of every second none is under 62 kg on a wheel of 56 or 62. With pedals that
/// measure whole turns 2 to 5 rides of 800 on 62 kg are (54.6 kg at least) and 45 to 69 on 56 kg; on 10 kg 43 to 138 show less than
/// it weighs, down to 2.9 kg.
#[test]
#[ignore = "figures only: with pedals that measure whole turns a wheel of 62 kg shows less in 2 to 5 rides of 800"]
fn where_a_bound_under_the_true_weight_comes_from() {
    let each = read("EACH", 800);
    let all: Vec<_> = std::thread::scope(|scope| {
        let rides = [10.0, 35.0, 56.0, 62.0].map(|kg| {
            scope.spawn(move || {
                let mut text = String::new();
                for by_the_turn in [false, true] {
                    for late in [0.0, 1.0, 1.9, 2.2] {
                        let (mut under, mut light, mut least) = (0, 0, (f64::INFINITY, String::new()));
                        for seed in 0..each {
                            let mut trip = Trip::any(seed * 6007 + kg as u64, kg);
                            (trip.by_the_turn, trip.late) = (by_the_turn, Some(late));
                            let shown = ridden(&trip, None, false, None).shown;
                            under += u32::from(shown.is_some_and(|most| most < kg));
                            light += u32::from(shown.is_some_and(|most| most < 62.0));
                            if let Some(most) = shown.filter(|most| *most < least.0) {
                                least = (most, format!("{} seed {seed}", KINDS[trip.kind]));
                            }
                        }
                        text += &format!("{kg} kg, whole turns {by_the_turn}, {late} s late: of {each} rides {under} show less than it weighs, {light} less than 62; least {:.1} ({})\n", least.0, least.1);
                    }
                }
                text
            })
        });
        rides
            .into_iter()
            .map(|one| one.join().unwrap_or_default())
            .collect()
    });
    println!("{}", all.concat());
}

/// One ride second by second, without a memory and with: `SEED=.. KG10=.. MEMORY10=.. FROM=.. TO=..`, the weights in tenths.
#[test]
#[ignore = "for one who wants to look"]
fn one_ride_second_by_second() {
    let trip = Trip::any(read("SEED", 1), 0.1 * read("KG10", 50) as f64);
    println!("{trip:?}");
    for memory in [None, Some(0.1 * read("MEMORY10", 60) as f64)] {
        let mut looks = Vec::new();
        let came = ridden(&trip, memory, true, Some(&mut looks));
        println!("{memory:?}: {came:?}");
        let (from, to) = (read("FROM", 0) as f64, read("TO", 1000) as f64);
        let time = |look: &str| {
            look.split_whitespace()
                .next()
                .and_then(|at| at.parse().ok())
                .unwrap_or(0.0)
        };
        for look in looks.iter().filter(|look| (from..to).contains(&time(look))) {
            println!("   {look}");
        }
    }
}

/// The pedals are gone while he sets off again, and the trainer tells the power of its brake in their place, which knows nothing
/// of what the wheel takes up. The journal puts what is found down to the meter of the moment, and it is found up to some
/// seconds later: a ride with pedals can leave what the trainer said under their name.
///
/// Of 300 rides on 62 kg 22 leave less than 62 if the pedals are back after 3 s (25.5 kg at least), 62 after 5 s (11.1), 4 after 8 s
/// and none after 1, 2 or 12.
#[test]
#[ignore = "figures only: 62 of 300 rides on 62 kg leave less if the pedals are back after 5 s"]
fn what_a_meter_that_stood_in_leaves_under_the_pedals() {
    let each = read("EACH", 300);
    for kg in [20.0, 35.0, 62.0, 75.0] {
        for back_after in [1.0, 2.0, 3.0, 5.0, 8.0, 12.0] {
            let (mut under, mut least) = (0, f64::INFINITY);
            for seed in 0..each {
                let mut trip = Trip::any(8 * seed + 2, kg);
                (trip.by_the_turn, trip.late) = (false, Some(0.1));
                let Some(on) = trip
                    .does
                    .windows(2)
                    .find(|two| two[0].1 == Do::Rest || two[0].1 == Do::Resume)
                    .and_then(|_| {
                        let rest = trip.does.iter().position(|(_, what)| *what == Do::Rest)?;
                        trip.does[rest..]
                            .iter()
                            .find(|(_, what)| matches!(what, Do::Legs { .. }))
                            .map(|(at, _)| *at)
                    })
                else {
                    continue;
                };
                trip.stands_in = (on - 2.0, on + back_after);
                let left = ridden(&trip, None, false, None)
                    .by_pedals
                    .unwrap_or(f64::INFINITY);
                under += u32::from(left < kg.min(62.0));
                least = least.min(left);
            }
            println!(
                "{kg} kg, pedals back {back_after} s after he set off: {under} of {each} rides leave less than {} kg under the pedals, least {least:.1}",
                kg.min(62.0)
            );
        }
    }
}

/// Thirty rides one after the other on one trainer, each of which begins with the least of the last five: does what is
/// remembered make a ride show less than it would by itself, so that the bound falls from ride to ride? And what a rider of a
/// light wheel has of it in rows of rides as they come, and not with a bound that somebody has set.
///
/// 12,000 rides: the bound does not fall from ride to ride (1.38 to 1.50 times the weight on 3 to 5 kg in the first six rides, 1.10
/// to 1.20 later). An order is above 85 W in 164 without a memory and in 51 with, larger in 10 (437 W for next to nothing in one, on 5 kg).
#[test]
#[ignore = "figures only: of 12,000 rides in rows an order is above 85 W in 164 without a memory, 51 with"]
fn rides_in_a_row_that_remember() {
    let rows = read("ROWS", 40);
    let all: Vec<String> = std::thread::scope(|scope| {
        let wheels = WHEELS.map(|kg| {
            scope.spawn(move || {
                let mut pairs = Vec::new();
                let (mut lower, mut higher, mut silent, mut under) = (0, 0, 0, 0);
                let (mut first, mut last) = (Vec::new(), Vec::new());
                for row in 0..rows {
                    let mut shown = Vec::new();
                    for ride in 0..30 {
                        let trip = Trip::any(row * 70_001 + ride * 13 + kg as u64, kg);
                        let memory = remembered(shown.iter().rev().flatten().copied());
                        let (alone, with) = (
                            ridden(&trip, None, false, None),
                            ridden(&trip, memory, false, None),
                        );
                        lower += u32::from(with.shown < alone.shown && with.shown.is_some());
                        higher += u32::from(with.shown > alone.shown && alone.shown.is_some());
                        silent += u32::from(with.shown.is_none());
                        under += u32::from(memory.is_some_and(|most| most < 0.95 * kg));
                        if let Some(most) = memory {
                            if ride <= 6 { &mut first } else { &mut last }.push(most / kg);
                        }
                        shown.push(with.shown);
                        pairs.push((alone, with));
                    }
                }
                let mean = |of: &[f64]| of.iter().sum::<f64>() / of.len().max(1) as f64;
                format!(
                    "{}\n     shows less than alone in {lower} rides, more in {higher}, nothing in {silent}; begins with less than the wheel weighs in {under}; remembered / true {:.2} in the first rides, {:.2} later\n",
                    line(&format!("{kg} kg in rows"), &pairs),
                    mean(&first),
                    mean(&last)
                )
            })
        });
        wheels
            .into_iter()
            .map(|one| one.join().unwrap_or_default())
            .collect()
    });
    println!("{}", all.concat());
}

/// By this trainer, this rider and this judge, too, no order asks for more for what is remembered than the one with nothing
/// remembered in the same state, at the speed that the wheel is taken to have and up to 30 m/s, to within the steps: whatever is
/// remembered, on wheels of 3 to 62 kg, by a trainer that tells its true speed, a wrong or a late one or none. And at the speeds
/// that the wheel really has it is never much more than he had already.
#[test]
fn no_memory_asks_for_more_in_the_same_state_by_another_judge() {
    let ridden_on = |kg: f64| {
        let mut worst: (f64, f64) = (0.0, 0.0);
        for seed in 0..48 {
            let trip = Trip {
                tells: [1.0, 1.0, 0.6, 1.3, 1.6][(seed % 5) as usize],
                ..Trip::any(seed * 7919 + kg as u64, kg)
            };
            for (_, memory) in memories(kg) {
                let came = ridden(&trip, Some(memory), true, None);
                worst = (worst.0.max(came.more), worst.1.max(came.over_had));
            }
        }
        worst
    };
    std::thread::scope(|scope| {
        let each = WHEELS.map(|kg| (kg, scope.spawn(move || ridden_on(kg))));
        for (kg, one) in each {
            let (more, over_had) = one.join().unwrap_or((f64::NAN, f64::NAN));
            assert!(more < 1.0 && over_had < 80.0, "{kg} kg: {more}, {over_had}");
        }
    });
}

/// A memory that says no less than the usual 62 kg, or something that no wheel can be, is none: the same ride to the last bit.
#[test]
fn a_memory_that_is_none_changes_nothing_by_another_judge() {
    for kg in [4.0, 20.0, 62.0] {
        for seed in 0..16 {
            let trip = Trip::any(seed * 6151 + 3, kg);
            let looks = |memory| {
                let mut looks = Vec::new();
                let came = ridden(&trip, memory, false, Some(&mut looks));
                (looks, came.work.to_bits(), came.order.to_bits())
            };
            let without = looks(None);
            for memory in [
                62.0,
                77.5,
                1e300,
                f64::INFINITY,
                f64::NAN,
                2.4,
                5e-324,
                0.0,
                -3.0,
            ] {
                assert_eq!(looks(Some(memory)), without, "{kg} kg, {memory}: {trip:?}");
            }
        }
    }
}

/// What a wheel near the usual one gets from a bound that is a little or much too low, as pedals that measure whole turns or a
/// meter that shows too little can leave: load that comes later, or a blow?
///
/// `EACH=4000`, 16,000 rides on 50 to 69 kg: with 61.9, 54.6, 46.8, 31 or 11.1 kg remembered no order above 85 W is larger, and
/// those above 85 W fall from 70 to 1. Load that comes later: 0.10 to 0.19 s longer against next to nothing on average, 6.5 s at
/// most, 0.8 to 1.5 % less in all. What he meets within a second is over 20 W more in 34 rides and less in 80 (61.9 kg).
#[test]
#[ignore = "figures only: on 50 to 69 kg no order above 85 W is larger for a low bound"]
fn what_a_low_bound_does_to_a_wheel_near_the_usual_one() {
    let each = read("EACH", 8000);
    let all: Vec<_> = std::thread::scope(|scope| {
        let wheels = [50.0, 56.0, 62.0, 69.0].map(|kg| {
            scope.spawn(move || {
                let lows = [61.9, 54.6, 46.8, 31.0, 11.1];
                let mut pairs = lows.map(|_| Vec::new());
                for seed in 0..each {
                    let trip = Trip::any(seed * 3571 + kg as u64, kg);
                    let without = ridden(&trip, None, false, None);
                    for (low, pairs) in lows.into_iter().zip(&mut pairs) {
                        pairs.push((without, ridden(&trip, Some(low), true, None)));
                    }
                }
                let lines = lows
                    .into_iter()
                    .zip(&pairs)
                    .map(|(low, pairs)| line(&format!("{kg} kg, {low} remembered"), pairs) + "\n");
                lines.collect::<String>()
            })
        });
        wheels
            .into_iter()
            .map(|one| one.join().unwrap_or_default())
            .collect()
    });
    println!("{}", all.concat());
}
