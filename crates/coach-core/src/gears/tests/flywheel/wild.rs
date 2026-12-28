//! Rides at random, by a ride that begins with something remembered of the wheel and by the same one without: starts, feet
//! that come out of the pedal, stops of two seconds to a minute, shifts, slopes, soft turns, legs that go off at anything
//! from 60 to 150 rpm, orders that are answered late, brakes out of tune, a speed that is told late or not.

use super::easier::Chance;
use super::remembered::memories;
use super::stops::{FLYWHEELS, Known, LATE};
use super::*;

#[derive(Debug, Clone, Copy)]
enum Act {
    /// From now on so many rpm with so many watts at most.
    Legs(f64, f64),
    Rest,
    /// The ride is paused, and goes on.
    Pause,
    Resume,
    Shift(i8),
    Slope(f32),
}

#[derive(Debug, Clone)]
pub(super) struct Wild {
    pub(super) flywheel: f64,
    development: f64,
    pub(super) late: Option<usize>,
    /// So many times its speed the trainer tells, and so many times the force it is told it makes.
    tells: f64,
    gain: f64,
    /// Ticks until an order is answered.
    answers: u32,
    acts: Vec<(u32, Act)>,
    ticks: u32,
    pub(super) kind: usize,
}

const TICK: f64 = 0.05;
const TICKS: u32 = 20;
/// The kinds of rides, and what is said of them.
pub(super) const KINDS: [&str; 6] = [
    "a start",
    "clipping in again",
    "short stops",
    "long stops",
    "hills",
    "an easier gear",
];

impl Wild {
    pub(super) fn any(seed: u64, flywheel: f64) -> Self {
        let mut chance = Chance(seed.wrapping_mul(0x5851_f42d_4c95_7f2d));
        let kind = (seed % 6) as usize;
        let ticks = |seconds: f64| (seconds * f64::from(TICKS)) as u32;
        let one_of =
            |chance: &mut Chance, all: &[f64]| all[chance.between(0.0, all.len() as f64) as usize];
        let usual = (chance.between(72.0, 98.0), chance.between(200.0, 400.0));
        let any = |chance: &mut Chance| {
            if chance.one_in(2.0) {
                Act::Legs(chance.between(60.0, 150.0), chance.between(200.0, 700.0))
            } else {
                Act::Legs(chance.between(65.0, 105.0), chance.between(150.0, 450.0))
            }
        };
        let slope = chance.between(-7.0, 5.0);
        let mut acts = vec![
            (0, Act::Shift(-30)),
            (0, Act::Shift(chance.between(0.0, 16.0) as i8)),
            (0, Act::Slope(if kind == 4 { 0.0 } else { slope } as f32)),
            (
                ticks(1.0),
                if kind == 0 {
                    any(&mut chance)
                } else {
                    Act::Legs(usual.0, usual.1)
                },
            ),
        ];
        let mut at = 1.0;
        let mut seconds = 40.0;
        let stop = |acts: &mut Vec<_>, chance: &mut Chance, at: f64, long: f64, then: Act| {
            acts.push((ticks(at), Act::Rest));
            if chance.one_in(2.0) {
                acts.push((ticks(at), Act::Pause));
                acts.push((ticks(at + long), Act::Resume));
            }
            acts.push((ticks(at + long + chance.between(0.0, 1.0)), then));
        };
        match kind {
            1 => {
                for _ in 0..chance.between(1.0, 4.0) as u32 {
                    at += chance.between(1.0, 6.0);
                    let long = chance.between(1.0, 4.0);
                    let then = any(&mut chance);
                    stop(&mut acts, &mut chance, at, long, then);
                    at += long + 1.0;
                }
                seconds = at + 20.0;
            }
            2 | 3 => {
                for _ in 0..3 {
                    at += chance.between(8.0, 60.0);
                    let (short, long) = (chance.between(2.0, 10.0), chance.between(10.0, 60.0));
                    let long = if kind == 2 { short } else { long };
                    let then = any(&mut chance);
                    stop(&mut acts, &mut chance, at, long, then);
                    at += long + 1.0;
                }
                seconds = at + 20.0;
            }
            4 => {
                while at < 160.0 {
                    at += chance.between(5.0, 25.0);
                    let act = if chance.one_in(3.0) {
                        Act::Shift(one_of(&mut chance, &[-3.0, -1.0, 1.0, 2.0, 4.0]) as i8)
                    } else if chance.one_in(4.0) {
                        let (long, legs) = (chance.between(1.0, 8.0), Act::Legs(usual.0, usual.1));
                        stop(&mut acts, &mut chance, at, long, legs);
                        at += long + 1.0;
                        continue;
                    } else {
                        Act::Slope(chance.between(-9.0, 9.0) as f32)
                    };
                    acts.push((ticks(at), act));
                }
                seconds = 180.0;
            }
            5 => {
                for _ in 0..3 {
                    at += chance.between(10.0, 40.0);
                    let by = one_of(&mut chance, &[-1.0, -2.0, -3.0, -5.0, -8.0]) as i8;
                    acts.push((ticks(at), Act::Shift(by)));
                    acts.push((ticks(at), Act::Slope(chance.between(-7.0, 7.0) as f32)));
                    if chance.one_in(3.0) {
                        let long = chance.between(2.0, 5.0);
                        let then = any(&mut chance);
                        stop(&mut acts, &mut chance, at, long, then);
                        at += long + 1.0;
                    }
                    acts.push((ticks(at + 8.0), Act::Shift(chance.between(1.0, 8.0) as i8)));
                    at += 8.0;
                }
                seconds = at + 15.0;
            }
            _ => {}
        }
        acts.sort_by_key(|(at, _)| *at);
        Self {
            flywheel,
            development: one_of(&mut chance, &[7.5, 7.5, 5.1, 9.545, 10.7]),
            late: LATE[(seed / 6 % 4) as usize],
            tells: 1.0,
            gain: one_of(&mut chance, &[1.0, 1.0, 0.85, 1.15]),
            answers: chance.between(0.0, 14.0) as u32,
            acts,
            ticks: ticks(seconds),
            kind,
        }
    }

    /// The same on a trainer that tells so many times its speed.
    fn telling(self, tells: f64) -> Self {
        Self { tells, ..self }
    }
}

/// What came of a ride.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Came {
    /// The most that an order brings until the next one, in watts at the wheel's true speed.
    pub(super) order: f64,
    /// The most by which the load on his legs is more than it was a second before, whether an order brings it or the wheel
    /// that gains speed on a road that it has already.
    pub(super) meets: f64,
    /// The longest time that he pushed against less than a third of what the road takes, or of what he gives where that
    /// is less, in seconds; and the energy that the load took from him, in joules.
    pub(super) gone: f64,
    pub(super) work: f64,
    /// By how much an order brings more until the next one than the one that there would have been in the same state with
    /// nothing remembered, at the speeds that the wheel really has; and where that is more than 5 W, by how much at most
    /// it is more than he had.
    pub(super) more: f64,
    pub(super) more_than_he_had: f64,
}

pub(super) fn rides(
    ride: &Wild,
    known: Known,
    mut see: impl FnMut(&VirtualGears, Riding, Instant),
) -> Came {
    let mut trainer = trainer();
    if let Known::Remembered(most) = known {
        trainer.shown_flywheel = Some(most);
    }
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer, riding(), Instant(0));
    let config = RoadPlantConfig {
        flywheel: ride.flywheel,
        development: ride.development,
        gain: ride.gain,
        strength: 110.0,
        fastest: 170.0,
        power: 0.0,
        ..RoadPlantConfig::default()
    };
    let mut plant = RoadPlant::new(config, Rpm(0.0));
    let mut slope = 0.0;
    let mut legs = None;
    let mut acts = ride.acts.iter().copied().peekable();
    let nothing = SimulationParameters::default();
    let (mut has, mut had) = (nothing, nothing);
    // An order, and the one that it would be with nothing remembered.
    let mut under_way: Option<(u32, SimulationParameters, SimulationParameters)> = None;
    let mut instead = nothing;
    let mut felt = std::collections::VecDeque::from(vec![0.0; TICKS as usize]);
    let (mut speeds, mut given, mut gone) = (vec![], 0.0, 0.0);
    let (mut paused, mut begins) = (false, true);
    let mut came = Came::default();
    for tick in 0..ride.ticks {
        let now = Instant(1000 + u64::from(tick) * 50);
        while let Some((_, act)) = acts.next_if(|(at, _)| *at <= tick) {
            match act {
                Act::Legs(rpm, watts) => legs = Some((rpm, watts)),
                Act::Rest => legs = None,
                Act::Pause => paused = true,
                Act::Resume => (paused, begins) = (false, true),
                Act::Shift(by) => {
                    gears.shift(by);
                }
                Act::Slope(percent) => slope = percent,
            }
        }
        let turns = f64::from(plant.speed().0) / ride.development * 60.0;
        let power = plant.config.power;
        plant.config.power = legs.map_or(0.0, |(rpm, strongest)| {
            let aim = if plant.speed().0 < 3.0 {
                strongest.min(200.0)
            } else {
                (plant.load() + 12.0 * (rpm - turns)).clamp(5.0, strongest)
            };
            power + (aim - power) * if power > 0.0 { 0.1 } else { 1.0 }
        });
        plant.advance(TICK);
        given += plant.power().as_f64() / f64::from(TICKS);
        let speed = f64::from(plant.speed().0);
        let watts = |road: &SimulationParameters| ride.gain * force(road, speed, 80.0) * speed;
        felt.push_back(watts(&has));
        let before = felt.pop_front().unwrap_or(0.0);
        if legs.is_some() {
            came.order = came.order.max(watts(&has) - watts(&had));
            came.meets = came.meets.max(watts(&has) - before);
            came.work += watts(&has) * TICK;
            let more = watts(&has) - watts(&instead);
            came.more = came.more.max(more);
            if more > 5.0 {
                came.more_than_he_had = came.more_than_he_had.max(watts(&has) - watts(&had));
            }
        }
        let takes = {
            let of = riding();
            let times = gears.status().gear.ratio() * 2.136 / ride.development;
            let wind = 0.5 * of.drag_area * of.air_density * (times * speed).powi(2);
            let rolls = of.mass * 9.81 * (f64::from(slope) / 100.0 + of.rolling_resistance);
            (rolls + wind) * times * speed
        };
        let could = takes.min(plant.power().as_f64());
        let is_little = legs.is_some() && !paused && could > 40.0 && watts(&has) < 0.33 * could;
        gone = if is_little { gone + TICK } else { 0.0 };
        came.gone = came.gone.max(gone);
        if tick % TICKS == 0 {
            speeds.push(plant.speed());
            if let Some(late) = ride.late {
                let told = speeds[speeds.len().saturating_sub(1 + late)].0;
                gears.trainer_speed(MetresPerSecond(told * ride.tells as f32), now);
            }
            gears.cadence(plant.cadence(), now);
            gears.effort(Watts::rounded(given), now);
            gears.power(Watts::rounded(given), now);
            given = 0.0;
        }
        if let Some((_, road, other)) = under_way.take_if(|(at, ..)| *at <= tick) {
            gears.road_taken();
            instead = other;
            had = core::mem::replace(&mut has, road);
            plant.simulate(road);
        }
        if tick % TICKS != 2 {
            continue;
        }
        if known == Known::Nothing {
            gears.flywheel = Flywheel::new(&trainer);
        }
        if paused {
            gears.let_go();
            gears.roll_on(now);
            (has, had, instead, under_way) = (nothing, nothing, nothing, None);
            plant.simulate(nothing);
            continue;
        }
        let load = alone(slope);
        let begun = core::mem::take(&mut begins);
        if begun {
            gears.begin(load, MetresPerSecond(0.0), now);
        }
        let on = Riding {
            load,
            is_light: begun || plant.cadence().0 <= 0.0,
            is_pending: under_way.is_some(),
        };
        see(&gears, on, now);
        let other = matches!(known, Known::Remembered(_)).then(|| {
            let mut gears = gears.clone();
            gears.flywheel.remember(None);
            gears.road(on, now)
        });
        let road = gears.road(on, now);
        if under_way.is_none() {
            under_way = Some((tick + ride.answers, road, other.unwrap_or(road)));
        }
    }
    came
}

/// **In rides at random no order asks for more for what is remembered than it would in the same state without**, at the
/// speed of the wheel and up to 25 m/s, whatever the trainer tells of its speed. Where the wheel is slower than was
/// thought an order can bring more than the other one, and then no more than any may: 60 W, and what it gains while the
/// order is on its way.
#[test]
fn no_memory_makes_an_order_of_a_ride_at_random_larger() {
    let looked_at = |flywheel: f64| {
        let (mut smaller, mut most) = (0, 0.0_f64);
        for seed in 0..60 {
            for (_, memory) in memories(flywheel) {
                let tells = [1.0, 1.0, 0.6, 1.3, 1.6][(seed % 5) as usize];
                let ride = Wild::any(31 * seed + 7, flywheel).telling(tells);
                let came = rides(&ride, Known::Remembered(memory), |gears, on, at| {
                    let order = |memory: Option<f64>| {
                        let mut gears = gears.clone();
                        gears.flywheel.remember(memory);
                        (gears.road(on, at), gears)
                    };
                    let ((without, after), (with, _)) = (order(None), order(Some(memory)));
                    let legs = after.legs.cadence(at).map(|rpm| after.wheel_speed(rpm));
                    let runs = after.wheel_that_runs(at).max(legs.unwrap_or(0.0));
                    for part in 0..=10 {
                        let speed = runs + (25.0 - runs).max(0.0) * f64::from(part) / 10.0;
                        let (now, before) =
                            (force(&with, speed, 80.0), force(&without, speed, 80.0));
                        let steps = a_step(80.0) + 0.0051 * speed.powi(2);
                        let of = format!("{ride:?}, {memory} kg, {at:?}, {speed:.1} m/s");
                        assert!(now <= before + steps, "{of}: {before} and {now} N");
                        smaller += u32::from(now < before - 1.0);
                    }
                });
                most = most.max(came.more_than_he_had);
            }
        }
        (smaller, most)
    };
    let found = std::thread::scope(|scope| {
        let each = FLYWHEELS.map(|flywheel| scope.spawn(move || looked_at(flywheel)));
        each.map(|one| one.join().unwrap_or((0, f64::NAN)))
    });
    for (flywheel, (smaller, most)) in FLYWHEELS.into_iter().zip(found) {
        assert!(
            smaller > 100 && most < 80.0,
            "{flywheel} kg: {smaller}, {most:.0} W"
        );
    }
}

/// The figures of `docs/load-safety.md`, of `EACH=20000 FIRST=5000`; `TELLS=16` for a trainer that tells 1.6 times its speed.
#[test]
#[ignore = "figures only: of 180,000 rides an order is above 85 W in 513 without a memory, 150 with a true one, 216 too high, 23 too low"]
fn what_a_memory_changes_in_rides_at_random() {
    let read = |name: &str, or: u64| {
        let read = std::env::var(name).ok();
        read.and_then(|read| read.parse().ok()).unwrap_or(or)
    };
    let (first, each, tells) = (read("FIRST", 0), read("EACH", 1200), read("TELLS", 10));
    let wheels = [3.0, 4.0, 5.0, 7.0, 10.0, 14.0, 20.0, 35.0, 62.0];
    let kinds = |kg: f64| {
        [
            ("true", 1.25 * kg),
            ("half too high", 1.9 * kg),
            ("high", (3.0 * kg).max(40.0)),
            ("low", (0.5 * kg).max(2.5)),
            ("lowest", 3.0),
        ]
    };
    let print = |name: &str, all: &[(Came, Came)]| {
        let of = |of: fn(&Came) -> f64| {
            let worst = |all: &mut dyn Iterator<Item = f64>| all.fold(0.0, f64::max);
            let without = worst(&mut all.iter().map(|(a, _)| of(a)));
            let with = worst(&mut all.iter().map(|(_, b)| of(b)));
            let up = worst(&mut all.iter().map(|(a, b)| of(b) - of(a)));
            (without, with, up)
        };
        let above =
            |of: fn(&(Came, Came)) -> f64, limit| all.iter().filter(|it| of(it) > limit).count();
        let new = all
            .iter()
            .filter(|(a, b)| b.order > 85.0 && b.order > a.order + 5.0)
            .count();
        let gone_new = all
            .iter()
            .filter(|(a, b)| a.order > 85.0 && b.order < a.order - 5.0)
            .count();
        let met = all
            .iter()
            .filter(|(a, b)| b.meets > 200.0 && b.meets > a.meets + 20.0)
            .count();
        let mean =
            |of: fn(&(Came, Came)) -> f64| all.iter().map(of).sum::<f64>() / all.len() as f64;
        let ((o0, o1, ou), (s0, s1, su), (_, _, gu)) =
            (of(|c| c.order), of(|c| c.meets), of(|c| c.gone));
        println!(
            "{name:46} {:6} | order {o0:4.0} ({:4}) -> {o1:4.0} ({:4}), new {new:3} gone {gone_new:4}, up {ou:4.0} | meets {s0:4.0} ({:4}) -> {s1:4.0} ({:4}), new {met:3}, up {su:4.0} | little {:4.2} -> {:4.2} s, up {gu:4.1} | work {:5.1} % | same state: more {:4.0} W, then over had {:4.0} W",
            all.len(),
            above(|it| it.0.order, 85.0),
            above(|it| it.1.order, 85.0),
            above(|it| it.0.meets, 200.0),
            above(|it| it.1.meets, 200.0),
            mean(|it| it.0.gone),
            mean(|it| it.1.gone),
            100.0 * mean(|it| it.1.work) / mean(|it| it.0.work) - 100.0,
            of(|c| c.more).1,
            of(|c| c.more_than_he_had).1,
        );
    };
    let ridden = |kg: f64| {
        let mut found: Vec<(usize, Wild, Came, Came)> = Vec::new();
        for seed in first..first + each {
            let ride = Wild::any(seed * 101 + kg as u64, kg).telling(0.1 * tells as f64);
            let without = rides(&ride, Known::ByThisRide, |_, _, _| {});
            for (n, (_, memory)) in kinds(kg).into_iter().enumerate() {
                let with = rides(&ride, Known::Remembered(memory), |_, _, _| {});
                found.push((n, ride.clone(), without, with));
            }
        }
        found
    };
    let all: Vec<_> = std::thread::scope(|scope| {
        let each = wheels.map(|kg| scope.spawn(move || ridden(kg)));
        each.into_iter()
            .flat_map(|one| one.join().unwrap_or_default())
            .collect()
    });
    for (n, (what, _)) in kinds(1.0).into_iter().enumerate() {
        let of = |is: &dyn Fn(&Wild) -> bool| -> Vec<(Came, Came)> {
            let these = all.iter().filter(|(m, ride, ..)| *m == n && is(ride));
            these.map(|(_, _, a, b)| (*a, *b)).collect()
        };
        for kg in wheels {
            print(
                &format!("{what}, {kg} kg"),
                &of(&|ride| ride.flywheel == kg),
            );
        }
        for (kind, name) in KINDS.iter().enumerate() {
            print(&format!("{what}, {name}"), &of(&|ride| ride.kind == kind));
        }
        for late in LATE {
            print(
                &format!("{what}, {late:?} s late"),
                &of(&|ride| ride.late == late),
            );
        }
        print(&format!("{what}, all"), &of(&|_| true));
        let mut worst: Vec<_> = all
            .iter()
            .filter(|(m, _, a, b)| *m == n && b.order > 85.0 && b.order > a.order + 5.0)
            .collect();
        worst.sort_by(|a, b| (b.3.order - b.2.order).total_cmp(&(a.3.order - a.2.order)));
        for (_, ride, a, b) in worst.iter().take(6) {
            println!(
                "   {} kg, {:?} late, {}, {} m, {:.0} -> {:.0} W, meets {:.0} -> {:.0}",
                ride.flywheel,
                ride.late,
                KINDS[ride.kind],
                ride.development,
                a.order,
                b.order,
                a.meets,
                b.meets
            );
        }
    }
}
