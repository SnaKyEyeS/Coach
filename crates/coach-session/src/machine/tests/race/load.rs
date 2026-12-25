//! What the trainer is told in a race, on a simulated one with a person's legs on it.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::road_load::PlayedShelter;

use super::super::shelter::{A_SECOND, Bunch, ONE_ORDER};
use super::*;

/// What he does with his legs for a second.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Legs {
    /// Rides his race.
    Race,
    /// Gives so many watts.
    Give(f64),
    Rest,
}

/// One second, as it is at its end.
#[derive(Debug, Clone, Copy)]
struct Second {
    at: u64,
    race: Glance,
    /// Of the simulated bicycle, in km/h.
    speed: f64,
    /// Watts of the legs, their cadence, and what the brake makes.
    power: f64,
    cadence: f32,
    brake: f64,
    /// What the road that was told last takes at the speed of the wheel.
    told: f64,
    road: Option<SimulationParameters>,
    /// The orders of this second: how many, and by how much they raised the load at most.
    orders: usize,
    rise: f64,
}

#[derive(Debug, Clone, Copy)]
struct Glance {
    stance: Stance,
    shelter: f64,
    gap_m: Option<f64>,
    is_home: bool,
}

/// A person in a race on a simulated trainer. He shifts to keep his cadence.
struct Raced {
    bunch: Bunch,
    person: Person,
    with_gears: bool,
    seconds: Vec<Second>,
    /// What his legs gave, second by second; none while they rested.
    gave: Vec<Option<f64>>,
}

fn plant() -> RoadPlantConfig {
    RoadPlantConfig {
        power: 150.0,
        ..RoadPlantConfig::default()
    }
}

fn on_the_trainer(with_gears: bool) -> RideConfig {
    RideConfig {
        gears: with_gears.then(GearsConfig::default),
        ..config()
    }
}

impl Raced {
    fn start(mode: &RideMode, with_gears: bool, seed: u64) -> Outcome<Self> {
        Ok(Self {
            bunch: Bunch::on(mode.clone(), on_the_trainer(with_gears), plant(), 0)?,
            person: Person::new(seed),
            with_gears,
            seconds: Vec::new(),
            gave: Vec::new(),
        })
    }

    fn status(&self) -> Outcome<Arc<RaceStatus>> {
        Ok(self.bunch.bench.machine.snapshot().race.ok_or("no race")?)
    }

    fn second(&mut self, legs: Legs) -> TestResult {
        let status = self.status()?;
        let watts = match legs {
            Legs::Race => Some(self.person.watts(&status)),
            Legs::Give(watts) => Some(watts),
            Legs::Rest => None,
        };
        self.shift();
        self.give(watts);
        self.look()
    }

    fn give(&mut self, watts: Option<f64>) {
        self.gave.push(watts);
        self.bunch.is_coasting = watts.is_none();
        if let Some(watts) = watts {
            self.bunch.plant.config.power = watts;
        }
        let until = self.bunch.bench.now + 1000;
        self.bunch.until(until as f64 / 1000.0);
    }

    fn shift(&mut self) {
        if self.bunch.is_coasting || !self.gave.len().is_multiple_of(3) {
            return;
        }
        let by = match self.bunch.plant.cadence().0 {
            rpm if rpm > 98.0 => 1,
            rpm if rpm < 72.0 => -1,
            _ => return,
        };
        if self.with_gears {
            self.bunch.bench.command(RideCommand::Shift(by));
        } else {
            self.bunch.shift_the_bicycle(if by > 0 { 1.1 } else { 0.9 });
        }
    }

    fn look(&mut self) -> TestResult {
        let status = self.status()?;
        let bunch = &self.bunch;
        let given = bunch.given.iter().rev();
        let given = given.take_while(|(at, ..)| *at + 1000 > bunch.bench.now);
        let rises: Vec<f64> = given.map(|(_, rise, _)| *rise).collect();
        let speed = bunch.bench.machine.snapshot().speed.unwrap_or_default();
        self.seconds.push(Second {
            at: bunch.bench.now / 1000,
            race: Glance {
                stance: status.stance,
                shelter: status.shelter,
                gap_m: status.wheel.map(|wheel| wheel.gap_m),
                is_home: status.stage != RaceStage::Racing,
            },
            speed: f64::from(speed.0) * 3.6,
            power: bunch.plant.power().as_f64(),
            cadence: bunch.plant.cadence().0,
            brake: bunch.plant.load(),
            told: bunch.told(),
            road: bunch.last,
            orders: rises.len(),
            rise: rises.into_iter().fold(0.0, f64::max),
        });
        Ok(())
    }

    /// Rides his race until he has held a wheel for so many seconds.
    fn on_a_wheel(&mut self, seconds: usize, at_most: u32) -> TestResult {
        for _ in 0..at_most {
            let held = self.seconds.iter().rev();
            let is_held = |second: &&Second| {
                second.race.stance == Stance::Holding && second.race.shelter > 0.25
            };
            if held.take_while(is_held).count() >= seconds {
                return Ok(());
            }
            self.second(Legs::Race)?;
        }
        Err(format!("no wheel after {at_most} s").into())
    }

    /// The most by which one order raised the load, and the most within a second, with their
    /// times. The first load after nothing was held is left out: it is a level road at most.
    fn largest_rises(&self) -> [(f64, u64); 2] {
        let given = &self.bunch.given;
        let (mut one, mut within) = ((0.0, 0), (0.0, 0));
        for (index, (at, ..)) in given.iter().enumerate() {
            let before = given[..=index].iter().rev();
            let mut sum = 0.0;
            for (from, rise, power) in before.take_while(|(from, ..)| from + 1000 > *at) {
                // From nothing.
                if rise == power {
                    break;
                }
                if from == at && *rise > one.0 {
                    one = (*rise, *at);
                }
                sum += rise;
                if sum > within.0 {
                    within = (sum, *at);
                }
            }
        }
        [one, within]
    }

    /// The bounds of any load, as for a wheel that is lost.
    fn assert_bounded(&self, of: &str) {
        let [one, within] = self.largest_rises();
        // In a real gear growth that is less than a step of 0.01 kg/m goes out with the next
        // order.
        let a_step = if self.with_gears { 0.0 } else { 14.0 };
        // The bounds are kept at the speed that the wheel had when it was last told, and in a
        // sprint it has more by now.
        const SPED_UP: f64 = 1.05;
        let (at_once, in_a_second) = (SPED_UP * ONE_ORDER + a_step, SPED_UP * A_SECOND);
        assert!(one.0 < at_once, "{one:?} in one order, {of}");
        assert!(within.0 < in_a_second, "{within:?} within a second, {of}");
    }

    /// With real gears: two percent a second, and nothing for a decision that comes late.
    fn assert_slopes_rise_slowly(&self, of: &str) {
        if self.with_gears {
            return;
        }
        let roads = self.bunch.roads();
        for pair in roads.windows(2) {
            let [(from, before), (at, road)] = [pair[0], pair[1]];
            let seconds = (at - from).clamp(1000, 2000) as f32 / 1000.0;
            let rise = road.grade.0 - before.grade.0.max(road.grade.0.min(0.0));
            assert!(rise <= 2.0 * seconds + 0.11, "{rise} % at {at} ms, {of}");
        }
    }

    fn table(&self, from: u64, to: u64) -> String {
        let mut table = "    s  stance       gap m shelter  km/h | legs W  rpm | told W \
                         brake W | grade  wind | orders, largest step W\n"
            .to_owned();
        for second in &self.seconds {
            if !(from..=to).contains(&second.at) {
                continue;
            }
            let race = second.race;
            let gap = race
                .gap_m
                .map_or_else(|| "-".to_owned(), |gap| format!("{gap:.1}"));
            let road = second.road.unwrap_or_default();
            table += &format!(
                "{:5}  {:<11} {gap:>6} {:7.2} {:5.1} | {:6.0} {:4.0} | {:6.0} {:7.0} | {:5.2} \
                 {:5.3} | {} {:4.0}\n",
                second.at,
                format!("{:?}", race.stance),
                race.shelter,
                second.speed,
                second.power,
                second.cadence,
                second.told,
                second.brake,
                road.grade.0,
                road.wind_resistance,
                second.orders,
                second.rise,
            );
        }
        table
    }
}

/// The race for the first trial on the bike: the flat road, a few weaker riders of whom nobody
/// wants to get away, one lap of 5 km.
fn first_trial(riders: u32, seed: u32) -> Outcome<RideMode> {
    let preset = Preset {
        level: FieldLevel::Easier,
        temper: Temper::Calm,
    };
    race_of(preset, flat(5000.0)?.repeating(), 1, riders, seed)
}

/// He holds a wheel, lets it go on purpose, comes back, and loses one while his legs rest.
/// Returns when he let go, when he stopped pedalling, and when he pedalled again.
fn lose_two_wheels(raced: &mut Raced) -> Outcome<[u64; 3]> {
    raced.on_a_wheel(20, 200)?;
    let on_purpose = raced.bunch.bench.now / 1000;
    for _ in 0..12 {
        raced.second(Legs::Give(90.0))?;
    }
    // After them.
    for _ in 0..90 {
        let is_near = raced.status()?.wheel.is_some_and(|wheel| wheel.gap_m < 6.0);
        raced.second(if is_near {
            Legs::Race
        } else {
            Legs::Give(290.0)
        })?;
        if raced.status()?.stance == Stance::Holding {
            break;
        }
    }
    raced.on_a_wheel(12, 200)?;
    let coasting = raced.bunch.bench.now / 1000;
    for _ in 0..5 {
        raced.second(Legs::Rest)?;
    }
    for _ in 0..40 {
        if raced.status()?.shelter < 0.1 {
            break;
        }
        raced.second(Legs::Rest)?;
    }
    let pedalling = raced.bunch.bench.now / 1000;
    for _ in 0..15 {
        raced.second(Legs::Give(200.0))?;
    }
    Ok([on_purpose, coasting, pedalling])
}

#[test]
fn the_first_trial_on_the_bike() -> TestResult {
    for with_gears in [true, false] {
        for riders in 3..=5 {
            let mut raced = Raced::start(&first_trial(riders, 1)?, with_gears, 7)?;
            let [_, coasting, pedalling] = lose_two_wheels(&mut raced)
                .map_err(|error| format!("{riders} riders, gears {with_gears}: {error}"))?;
            let rested = |s: &&Second| (coasting + 3..=pedalling).contains(&s.at);
            let resting: Vec<Second> = raced.seconds.iter().filter(rested).copied().collect();
            let last = resting.last().ok_or("too short")?.race;
            assert!(last.shelter < 0.1, "it was not lost: {last:?}");
            while raced.status()?.stage == RaceStage::Racing && raced.seconds.len() < 900 {
                raced.second(Legs::Race)?;
            }
            for _ in 0..20 {
                raced.second(Legs::Race)?;
            }
            assert!(raced.seconds.last().is_some_and(|s| s.race.is_home));
            raced.assert_bounded(&format!("{riders}, gears {with_gears}"));
            // Legs at rest are given nothing more to turn than what they had.
            for second in resting {
                assert!(second.rise < 1.0, "{second:?}");
            }
        }
    }
    Ok(())
}

/// Whole races, up and down and flat, with everything that people do.
#[test]
fn the_load_keeps_to_its_bounds_in_whole_races() -> TestResult {
    for with_gears in [true, false] {
        for (seed, is_flat, mode) in [
            (1, false, race(hills()?.repeating(), 3, 8, 5)?),
            (2, true, race(flat(6000.0)?, 1, 20, 6)?),
            (3, false, race(hills()?, 1, 1, 7)?),
        ] {
            let of = format!("race {seed}, gears {with_gears}");
            let mut raced = Raced::start(&mode, with_gears, seed)?;
            for second in 0..700 {
                match second {
                    100 => raced.bunch.bench.command(RideCommand::Pause),
                    106 => raced.bunch.bench.command(RideCommand::Resume),
                    200 => raced.bunch.bench.lose(TRAINER),
                    225 => {
                        raced.bunch.bench.trainer = Some((0, 0.0));
                        raced.bunch.bench.notice(TRAINER, Notice::Reconnected);
                    }
                    _ => {}
                }
                raced.second(match second {
                    60..=66 | 150..=152 | 300..=312 => Legs::Rest,
                    // Nobody pedals on without a load.
                    100..=106 | 211..=226 => Legs::Rest,
                    120..=127 => Legs::Give(600.0),
                    _ => Legs::Race,
                })?;
                let snapshot = raced.bunch.bench.machine.snapshot();
                let held = snapshot.resistance.and_then(|resistance| resistance.held);
                match (second, snapshot.state) {
                    (100..106 | 211..225, state) => {
                        assert!(matches!(state, RideState::Paused(_)), "{of}, {second} s");
                        assert_eq!(held, None, "{of}, {second} s");
                    }
                    (_, state) => {
                        let is_back = (106..200).contains(&second) || second > 228;
                        assert!(!is_back || state == RideState::Riding, "{of}, {second} s");
                    }
                }
            }
            // A slope rises by its own rule in a real gear, two percent a second, whatever
            // that is in watts.
            if with_gears || is_flat {
                raced.assert_bounded(&of);
            }
            raced.assert_slopes_rise_slowly(&of);
            // Nothing but the course's gradient, and at most the wind of a rider alone, or a
            // little more level with another. With gears it is the road of the gear.
            if !with_gears {
                let riding = config().riding;
                let alone = riding.drag_area * riding.air_density;
                for (at, road) in raced.bunch.roads() {
                    assert!((-4.01..=4.01).contains(&road.grade.0), "{of}, {at} ms");
                    let share = f64::from(road.wind_resistance) / alone;
                    assert!((0.0..=1.08).contains(&share), "{of}, {at} ms: {share}");
                }
            }
        }
    }
    Ok(())
}

/// The help that holds him on a wheel is never told: the trainer gets the very same orders as
/// from an empty road with the same shelters played to it, while the race brakes him and
/// pushes him, and his speed is another one.
#[test]
fn the_trainer_never_hears_of_the_help() -> TestResult {
    for with_gears in [true, false] {
        let mut raced = Raced::start(&race(flat(4000.0)?, 1, 6, 3)?, with_gears, 21)?;
        let mut shelters = Vec::new();
        for second in 0..300 {
            let legs = if second % 80 > 74 {
                Legs::Rest
            } else {
                Legs::Race
            };
            raced.shift();
            let status = raced.status()?;
            let watts = (legs == Legs::Race).then(|| raced.person.watts(&status));
            raced.gave.push(watts);
            raced.bunch.is_coasting = watts.is_none();
            raced.bunch.plant.config.power = watts.unwrap_or(150.0);
            for _ in 0..10 {
                raced.bunch.tenth();
                let snapshot = raced.bunch.bench.machine.snapshot();
                let shelter = snapshot.race.ok_or("no race")?.shelter;
                shelters.push((snapshot.elapsed.as_secs_f64(), shelter));
            }
        }
        let human = raced.bunch.bench.records().into_iter().rev();
        let human = human.into_iter().find_map(|body| match body {
            Body::RacePlace(place) => Some(place),
            _ => None,
        });
        let help = human.ok_or("no place")?;
        assert!(help.braked_j > 300.0 && help.pushed_j > 50.0, "{help:?}");

        shelters.dedup_by_key(|(at, _)| at.to_bits());
        let empty = RideConfig {
            shelter: PlayedShelter::new(shelters),
            auto_pause: None,
            ..on_the_trainer(with_gears)
        };
        let mode = RideMode::route(Arc::new(flat(4000.0)?));
        let mut alone = Raced {
            bunch: Bunch::on(mode, empty, plant(), 0)?,
            person: Person::new(0),
            with_gears,
            seconds: Vec::new(),
            gave: Vec::new(),
        };
        for watts in &raced.gave {
            alone.shift();
            alone.give(*watts);
        }
        let (ours, theirs) = (alone.bunch.roads(), raced.bunch.roads());
        assert_eq!(ours.len(), theirs.len());
        assert_eq!(ours, theirs);
        assert_ne!(
            alone.bunch.bench.machine.snapshot().distance,
            raced.bunch.bench.machine.snapshot().distance
        );
    }
    Ok(())
}

/// For whoever wants to see it: second by second what the trainer is told around both wheels.
#[test]
#[ignore = "prints tables, checks nothing"]
fn show_the_first_trial() -> TestResult {
    for with_gears in [true, false] {
        let mut raced = Raced::start(&first_trial(4, 1)?, with_gears, 7)?;
        let [on_purpose, coasting, pedalling] = lose_two_wheels(&mut raced)?;
        println!("\nWith virtual gears: {with_gears}. Let go on purpose at {on_purpose} s:");
        println!("{}", raced.table(on_purpose - 3, on_purpose + 30));
        println!("Legs at rest from {coasting} to {pedalling} s:");
        println!("{}", raced.table(coasting - 3, pedalling + 15));
        println!("Largest rises, and when: {:.0?}", raced.largest_rises());
    }
    Ok(())
}
