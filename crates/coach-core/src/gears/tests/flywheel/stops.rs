//! A stop, and on again, by the code of before a weight was learned and by that of now, side by side. The code of
//! before is this one with a [`Flywheel`] that is put back to what it knows at first before every order: the weight
//! has no other part in anything.
//!
//! Three rounds have assumed something of legs that begin again, and each was refuted by legs that did otherwise. So
//! here they do anything, from 60 to 150 rpm in any gear, and what is asked is not how large an order is but that
//! it is **no worse than it was**.

use super::*;

/// One stop of one person on one trainer.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stop {
    pub(super) flywheel: f64,
    pub(super) slope: f32,
    /// Gears above the easiest.
    pub(super) gear: i8,
    pub(super) development: f64,
    /// Seconds by which the speed is told late; none if it is not told.
    pub(super) late: Option<usize>,
    /// Seconds for which the wheel stands at first, with the trainer telling so.
    pub(super) stands: u32,
    /// Seconds that he rides before it, and that it lasts. Whether he pauses the ride as well.
    pub(super) rides: u32,
    pub(super) long: u32,
    pub(super) pauses: bool,
    /// The cadence that he goes off with, up to so many watts, so many twentieths of a second after a reading.
    pub(super) rpm: f64,
    pub(super) strongest: f64,
    pub(super) moment: u32,
}

/// What is known of the wheel in it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Known {
    /// Nothing at any moment, as before a weight was learned.
    Nothing,
    /// What this ride shows, and nothing before that.
    ByThisRide,
    /// That, and so many kg at most by earlier rides, right or wrong.
    Remembered(f64),
}

/// Between two steps of the simulation, in seconds.
const TICK: f64 = 0.05;
const TICKS: u32 = 20;

/// Rides it, and shows the gears before every order. What an order brings at most until the next one from the moment on
/// in which he goes on, in watts at the wheel's true speed. (The first start is not looked at: nothing can be known of
/// the wheel by then, and on the lightest it would hide everything else.)
pub(super) fn most(
    stop: Stop,
    known: Known,
    see: impl FnMut(&VirtualGears, Riding, Instant),
) -> f64 {
    ridden(stop, known, see, |_| {}).most
}

/// How it is at a moment.
#[derive(Debug, Clone, Copy)]
pub(super) struct Moment {
    pub(super) at: f64,
    /// Seconds since he goes on.
    pub(super) since: f64,
    pub(super) speed: f64,
    pub(super) rpm: f64,
    pub(super) power: f64,
    /// Watts of the road that the trainer has, of the one before, and of the whole road.
    pub(super) takes: f64,
    pub(super) took: f64,
    pub(super) whole: f64,
}

/// What came of a stop.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Came {
    /// The most that an order brings until the next one, in watts.
    pub(super) most: f64,
    /// Seconds until he has nine tenths of what the road takes, or of what he can give.
    pub(super) whole: f64,
    /// The longest time that he pushes against less than a third of that.
    pub(super) gone: f64,
}

/// The same, and what else came of it. It shows the gears before every order, and how it is twenty times a second.
pub(super) fn ridden(
    stop: Stop,
    known: Known,
    mut see: impl FnMut(&VirtualGears, Riding, Instant),
    mut look: impl FnMut(Moment),
) -> Came {
    let mut came = Came {
        whole: 12.0,
        ..Came::default()
    };
    let mut gone = 0.0;
    let mut trainer = trainer();
    if let Known::Remembered(most) = known {
        trainer.shown_flywheel = Some(most);
    }
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer, riding(), Instant(0));
    let config = RoadPlantConfig {
        flywheel: stop.flywheel,
        development: stop.development,
        strength: 110.0,
        fastest: 170.0,
        power: 0.0,
        ..RoadPlantConfig::default()
    };
    let mut plant = RoadPlant::new(config, Rpm(0.0));
    let load = alone(stop.slope);
    gears.begin(load, MetresPerSecond(0.0), Instant(0));
    gears.shift(-30);
    gears.shift(stop.gear);
    let begins = stop.stands * TICKS;
    let from = begins + stop.rides * TICKS;
    let until = from + stop.long * TICKS;
    let goes_on = until + stop.moment;
    let (mut has, mut had) = (SimulationParameters::default(), None);
    let (mut speeds, mut given, mut largest) = (vec![], 0.0, 0.0_f64);
    let mut paused = false;
    for tick in 1..=goes_on + 12 * TICKS {
        let rests = tick < begins || (from..goes_on).contains(&tick);
        let turns = f64::from(plant.speed().0) / stop.development * 60.0;
        let (rpm, strongest) = if tick < goes_on {
            (82.0, 300.0)
        } else {
            (stop.rpm, stop.strongest)
        };
        let aim = if plant.speed().0 < 3.0 {
            200.0
        } else {
            (plant.load() + 12.0 * (rpm - turns)).clamp(5.0, strongest)
        };
        let power = plant.config.power;
        plant.config.power = if rests {
            0.0
        } else {
            power + (aim - power) * if power > 0.0 { 0.1 } else { 1.0 }
        };
        plant.advance(TICK);
        given += plant.power().as_f64() / f64::from(TICKS);
        let speed = f64::from(plant.speed().0);
        let watts = |road: &SimulationParameters| force(road, speed, 80.0) * speed;
        let whole = {
            let of = riding();
            let times = gears.status().gear.ratio() * 2.136 / stop.development;
            let wind = 0.5 * of.drag_area * of.air_density * (times * speed).powi(2);
            let rolls = of.mass * 9.81 * (f64::from(stop.slope) / 100.0 + of.rolling_resistance);
            ((rolls + wind) * times * speed).max(0.0)
        };
        if tick >= goes_on {
            largest = largest.max(had.map_or(0.0, |had| watts(&has) - watts(&had)));
            let since = f64::from(tick - goes_on) * TICK;
            let could = whole.min(strongest);
            if since > 0.3 && speed > 3.0 && could > 40.0 && watts(&has) >= 0.9 * could {
                came.whole = came.whole.min(since);
            }
            let could = whole.min(plant.power().as_f64());
            let is_little = could > 40.0 && watts(&has) < 0.33 * could;
            gone = if is_little { gone + TICK } else { 0.0 };
            came.gone = came.gone.max(gone);
        }
        look(Moment {
            at: f64::from(tick) * TICK,
            since: (f64::from(tick) - f64::from(goes_on)) * TICK,
            speed,
            rpm: turns,
            power: plant.power().as_f64(),
            takes: watts(&has),
            took: had.map_or(0.0, |had| watts(&had)),
            whole,
        });
        let now = Instant(u64::from(tick) * 50);
        if tick % TICKS == 0 {
            speeds.push(plant.speed());
            if let Some(late) = stop.late {
                let told = speeds.len().saturating_sub(1 + late);
                gears.trainer_speed(speeds[told], now);
            }
            gears.cadence(plant.cadence(), now);
            gears.effort(Watts::rounded(given), now);
            gears.power(Watts::rounded(given), now);
            given = 0.0;
        }
        // An order is worked out a moment after the readings.
        if tick % TICKS != 2 {
            continue;
        }
        if tick < begins {
            gears.let_go();
            gears.roll_on(now);
            continue;
        }
        if known == Known::Nothing {
            gears.flywheel = Flywheel::new(&trainer);
        }
        let was_paused =
            core::mem::replace(&mut paused, stop.pauses && (from..until).contains(&tick));
        if paused {
            gears.let_go();
            gears.roll_on(now);
            (had, has) = (None, SimulationParameters::default());
            plant.simulate(has);
            continue;
        }
        if was_paused {
            gears.begin(load, MetresPerSecond(0.0), now);
        }
        let on = Riding {
            load,
            is_light: was_paused || plant.cadence().0 <= 0.0,
            is_pending: false,
        };
        see(&gears, on, now);
        let road = gears.road(on, now);
        gears.road_taken();
        had = Some(core::mem::replace(&mut has, road));
        plant.simulate(road);
    }
    Came {
        most: largest,
        ..came
    }
}

/// Every gear on every slope from -7 to 5 %, and what else can differ as it comes, always the same.
pub(super) fn stops(
    flywheel: f64,
    late: Option<usize>,
    long: u32,
    is_known: bool,
) -> impl Iterator<Item = Stop> {
    let each = (0..16_i8).flat_map(|gear| (-7..=5_i8).map(move |slope| (gear, slope)));
    (0_u32..).zip(each).map(move |(n, (gear, slope))| {
        // Steps that have nothing in common, so that every cadence meets every gear and every slope.
        let of = |step: u32, count: u32| f64::from(n * step % count) / f64::from(count - 1);
        Stop {
            flywheel,
            slope: slope.into(),
            gear,
            development: [7.5, 5.1, 9.545, 10.7][(n * 3 % 4) as usize],
            late,
            stands: 0,
            rides: if is_known { 50 } else { 5 + n % 5 },
            long,
            pauses: n % 3 > 0,
            rpm: 60.0 + 90.0 * of(37, 101),
            strongest: 250.0 + 450.0 * of(53, 103),
            moment: n * 7 % TICKS,
        }
    })
}

pub(super) const FLYWHEELS: [f64; 10] = [3.0, 4.0, 5.0, 6.0, 7.0, 10.0, 14.0, 20.0, 35.0, 62.0];
pub(super) const LATE: [Option<usize>; 4] = [Some(0), Some(1), Some(2), None];

/// **After no stop is an order worse than before the weight was learned.** In each of 240 cells (ten flywheels; a stop of
/// 6, 8 or 60 seconds; a speed that is true, one or two seconds late or not told; the bicycle's own gear learned or
/// not) 208 stops, in every gear on every slope: the worst until the next order is no more than 10 W above the worst
/// of the code of before.
#[test]
fn after_no_stop_is_an_order_worse_than_it_was() {
    let cells = |flywheel: f64| {
        let mut found = Vec::new();
        for (late, long, is_known) in LATE.into_iter().flat_map(|late| {
            [6, 8, 60]
                .into_iter()
                .flat_map(move |long| [true, false].map(|known| (late, long, known)))
        }) {
            let worst = |known| {
                let all = stops(flywheel, late, long, is_known);
                all.map(|stop| most(stop, known, |_, _, _| {}))
                    .fold(0.0, f64::max)
            };
            let gear = if is_known { "known" } else { "not known" };
            let of = format!("{flywheel} kg, {late:?} s late, {long} s, gear {gear}");
            found.push((of, worst(Known::Nothing), worst(Known::ByThisRide)));
        }
        found
    };
    let all: Vec<_> = std::thread::scope(|scope| {
        let each = FLYWHEELS.map(|flywheel| scope.spawn(move || cells(flywheel)));
        each.into_iter()
            .flat_map(|cell| cell.join().unwrap_or_default())
            .collect()
    });
    assert_eq!(all.len(), 240);
    let line = |(of, before, now): &(String, f64, f64)| {
        format!("{of}: {before:.0} W before, {now:.0} now")
    };
    let table: Vec<_> = all.iter().map(line).collect();
    println!("{}", table.join("\n"));
    let worse: Vec<_> = all
        .iter()
        .filter(|(_, before, now)| *now > before + 10.0)
        .map(line)
        .collect();
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}

/// **And at no moment of such a stop does an order ask for more than the code of before would have, in the very same
/// state**, at the speed of the wheel or at any higher one, however fast his legs turn: what is known of the weight only
/// ever makes an order smaller there. That is the reason for the test above, and holds whatever he does.
#[test]
fn no_order_of_a_stop_asks_for_more_than_it_did() {
    let looked_at = |flywheel: f64| {
        let (mut orders, mut smaller) = (0, 0);
        for (late, long, is_known) in LATE.into_iter().flat_map(|late| {
            [(6, false), (8, true), (60, true), (60, false)]
                .map(|(long, known)| (late, long, known))
        }) {
            for stop in stops(flywheel, late, long, is_known).step_by(5) {
                let from = u64::from((stop.rides + stop.long).saturating_sub(4)) * 1000;
                most(stop, Known::ByThisRide, |gears, on, at| {
                    if at.0 < from {
                        return;
                    }
                    let order = |flywheel: Flywheel| {
                        let mut gears = gears.clone();
                        gears.flywheel = flywheel;
                        (gears.road(on, at), gears.wheel.speed(at))
                    };
                    let (before, speed) = order(Flywheel::new(&trainer()));
                    let (now, _) = order(gears.flywheel.clone());
                    let legs = gears.legs.cadence(at).map(|rpm| gears.wheel_speed(rpm));
                    let runs = speed.unwrap_or(0.0).max(legs.unwrap_or(0.0));
                    for more in [0.0, 0.5, 1.0, 2.0, 4.0, 8.0, 16.0] {
                        let at_speed = |road| force(road, runs + more, 80.0);
                        let (before, now) = (at_speed(&before), at_speed(&now));
                        let of = format!("{stop:?}, {at:?}, {runs:.1} and {more} m/s");
                        // The same road can come out a step of its wind apart, too: a hundredth.
                        let apart = 2.0 * a_step(80.0) + 0.005 * (runs + more).powi(2);
                        assert!(now <= before + apart, "{of}: {before} and {now} N");
                        smaller += u32::from(now < before - 1.0);
                    }
                    orders += 1;
                });
            }
        }
        (orders, smaller)
    };
    let found = std::thread::scope(|scope| {
        let each = FLYWHEELS.map(|flywheel| scope.spawn(move || looked_at(flywheel)));
        each.map(|one| one.join().unwrap_or_default())
    });
    // None of them has panicked, and it says something of every wheel that is lighter than the usual one.
    for (flywheel, (orders, smaller)) in FLYWHEELS.into_iter().zip(found) {
        let of = format!("{flywheel} kg: {orders} orders, smaller at {smaller} speeds");
        println!("{of}");
        assert!(
            orders > 8000 && (smaller > 100) == (flywheel < 62.0),
            "{of}"
        );
    }
}
