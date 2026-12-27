//! What the trainer is told in a race, on a simulated one with a person's legs on it.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig};
use coach_core::road_load::PlayedShelter;
use coach_core::trainer::TrainerFigures;

mod neutral;

use super::super::shelter::{A_SECOND, Bunch, ONE_ORDER, Speedometer, power_at};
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

    /// Before he sets off.
    fn stands_on(&mut self, (flywheel, speedometer): Trainer) {
        let config = RoadPlantConfig {
            flywheel,
            ..plant()
        };
        self.bunch.plant = RoadPlant::new(config, Rpm(85.0));
        self.bunch.speedometer = speedometer;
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

    /// Rides his race until he has held a wheel for so many seconds, `at_most` so many in all.
    /// Whether he came to: that depends on the race, for in some nobody rides at a pace he can
    /// hold.
    fn finds_a_wheel(&mut self, seconds: usize, at_most: u32) -> Outcome<bool> {
        for _ in 0..at_most {
            let held = self.seconds.iter().rev();
            let is_held = |second: &&Second| {
                second.race.stance == Stance::Holding && second.race.shelter > 0.25
            };
            if held.take_while(is_held).count() >= seconds {
                return Ok(true);
            }
            self.second(Legs::Race)?;
        }
        Ok(false)
    }

    /// For a script that cannot go on without a wheel, in a race known to give one.
    fn on_a_wheel(&mut self, seconds: usize, at_most: u32) -> TestResult {
        if self.finds_a_wheel(seconds, at_most)? {
            Ok(())
        } else {
            Err(format!("no wheel after {at_most} s").into())
        }
    }

    fn rests_at(&self, at: u64) -> bool {
        let second = (at.max(1) - 1) / 1000;
        self.gave.get(second as usize) == Some(&None)
    }

    /// The most by which one order raised the load, and the most within a second, with their
    /// times. Two are left out, which have rules of their own: the first load after nothing was
    /// held, and what is told while the legs rest.
    fn largest_rises(&self) -> [(f64, u64); 2] {
        let given = &self.bunch.given;
        let (mut one, mut within) = ((0.0, 0), (0.0, 0));
        for (index, (at, ..)) in given.iter().enumerate() {
            let before = given[..=index].iter().rev();
            let mut sum = 0.0;
            for (from, rise, power) in before.take_while(|(from, ..)| from + 1000 > *at) {
                if rise == power || self.rests_at(*from) {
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

    /// The most in one order and within a second in the 15 s after a pause or a loss, the first
    /// load counted.
    fn arriving(&self, at: u64) -> (f64, f64) {
        let span = at * 1000..(at + 15) * 1000;
        let given = &self.bunch.given;
        let loads: Vec<_> = given.iter().filter(|(at, ..)| span.contains(at)).collect();
        let (mut one, mut within) = (0.0_f64, 0.0_f64);
        for (index, (at, ..)) in loads.iter().enumerate() {
            let mut sum = 0.0;
            for (from, rise, _) in loads[..=index].iter().rev() {
                if from + 1000 <= *at {
                    break;
                }
                if from == at {
                    one = one.max(*rise);
                }
                sum += rise;
                within = within.max(sum);
            }
        }
        (one, within)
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

    /// While the legs rest the wind does not rise, but in a virtual gear a slope that comes up
    /// does: to the force that takes the power of a start at 6 m/s. At a faster wheel that is
    /// more than one order may otherwise add. So it is on every road with gears; here it is
    /// only held to that.
    fn assert_light_at_rest(&self, of: &str) {
        if !self.with_gears {
            return;
        }
        let config = GearsConfig::default();
        // The first second passes before anybody has told of it.
        let resting = self.bunch.roads().into_iter();
        for (at, road) in
            resting.filter(|(at, _)| self.rests_at(*at) && self.rests_at(at.saturating_sub(1000)))
        {
            let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
            let force = TrainerFigures::default().mass * 9.806_65 * slope;
            let most = config.start_power / 6.0 + 0.5;
            assert!(force < most, "{force} N at {at} ms, {of}");
        }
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
/// Returns when he let go, when he stopped pedalling, and when he pedalled again; nothing
/// when the race gave him no wheel to hold.
fn lose_two_wheels(raced: &mut Raced) -> Outcome<Option<[u64; 3]>> {
    if !raced.finds_a_wheel(20, 200)? {
        return Ok(None);
    }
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
    if !raced.finds_a_wheel(12, 200)? {
        return Ok(None);
    }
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
    Ok(Some([on_purpose, coasting, pedalling]))
}

/// The first of a few races of the first trial in which he finds his two wheels, ridden, with
/// when he let go, stopped pedalling and pedalled again. Which races those are is the
/// simulator's chance and changes when it does; that most of them are is the simulator's own
/// matter, and what is asserted of the load holds in whichever is taken.
fn a_trial_with_wheels(riders: u32, with_gears: bool) -> Outcome<(Raced, [u64; 3])> {
    for seed in 1..=8 {
        let mut raced = Raced::start(&first_trial(riders, seed)?, with_gears, 7)?;
        if let Some(times) = lose_two_wheels(&mut raced)? {
            return Ok((raced, times));
        }
    }
    Err(format!("{riders} riders, gears {with_gears}: no race of eight with two wheels").into())
}

#[test]
fn the_first_trial_on_the_bike() -> TestResult {
    for with_gears in [true, false] {
        for riders in 3..=5 {
            let (mut raced, [_, coasting, pedalling]) = a_trial_with_wheels(riders, with_gears)?;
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

/// Races of several kinds: whether the road is flat, and the race.
fn several(seed: u32) -> Outcome<[(bool, RideMode); 3]> {
    Ok([
        (false, race(hills()?.repeating(), 3, 8, seed)?),
        (true, race(flat(6000.0)?, 1, 20, seed)?),
        (false, race(hills()?, 1, 1, seed)?),
    ])
}

/// Rides for 700 s with everything that people do and that happens to them: legs that rest, a
/// sprint, a pause by hand, and a trainer that is gone for a while.
fn ride_through(raced: &mut Raced, of: &str) -> TestResult {
    for second in 0..700 {
        match second {
            100 => raced.bunch.bench.command(RideCommand::Pause),
            106 => raced.bunch.bench.command(RideCommand::Resume),
            200 => raced.bunch.lose_the_trainer(),
            225 => raced.bunch.has_the_trainer_back(),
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
        let stage = snapshot.race.ok_or("no race")?.stage;
        match (second, snapshot.state) {
            // Home before the others he keeps none of them waiting, trainer or not.
            (211..225, state) if stage == RaceStage::Finished => {
                assert_eq!(state, RideState::Riding, "{of}, {second} s");
            }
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
    Ok(())
}

#[test]
fn the_load_keeps_to_its_bounds_in_whole_races() -> TestResult {
    for with_gears in [true, false] {
        for seed in 1..=3 {
            for (index, (is_flat, mode)) in several(seed)?.into_iter().enumerate() {
                let of = format!("race {index} of {seed}, gears {with_gears}");
                let mut raced = Raced::start(&mode, with_gears, seed.into())?;
                ride_through(&mut raced, &of)?;
                // A slope rises by its own rule in a real gear, two percent a second, whatever
                // that is in watts.
                if with_gears || is_flat {
                    raced.assert_bounded(&of);
                }
                // On a level road also what comes back after a pause and from a trainer that was
                // gone. The end of a descent is not held to it yet in a virtual gear.
                if is_flat {
                    for at in [106, 225] {
                        let (one, within) = raced.arriving(at);
                        assert!(one < 1.05 * ONE_ORDER, "{one} W at once at {at} s, {of}");
                        assert!(within < 1.05 * A_SECOND, "{within} W at {at} s, {of}");
                    }
                }
                raced.assert_slopes_rise_slowly(&of);
                raced.assert_light_at_rest(&of);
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
    }
    Ok(())
}

/// The same race twice gives the same orders and the same riders, and what the journal says he gave
/// makes the riders again to the last bit: on a road, on a lane and on one of an odd width.
#[test]
fn a_race_is_the_same_again_on_a_road_and_on_a_lane() -> TestResult {
    for (width_m, riders, seed) in [(6.0, 11, 3), (3.0, 11, 3), (3.0, 20, 4), (3.7, 20, 5)] {
        let of = format!("{riders} on {width_m} m");
        let mode = race(flat(6000.0)?.on_a_road_of(Metres(width_m)), 1, riders, seed)?;
        let ride = || -> Outcome<Raced> {
            let mut raced = Raced::start(&mode, seed % 2 == 0, seed.into())?;
            ride_through(&mut raced, &of)?;
            Ok(raced)
        };
        let (one, two) = (ride()?, ride()?);
        assert_eq!(one.bunch.roads(), two.bunch.roads(), "{of}");
        let status = one.status()?;
        assert_eq!(status.riders, two.status()?.riders, "{of}");
        let timer = one.bunch.bench.machine.snapshot().elapsed;
        let again = ridden_again(&mode, &written(&one.bunch.bench), timer)?;
        assert_eq!(again.riders(), status.riders, "{of}");
        assert_eq!(again.events(), &*status.events, "{of}");
    }
    Ok(())
}

/// A race as it was ridden, and the shelter he had at each moment of it.
type Helped = (Raced, Vec<(f64, f64)>);

/// Another trainer than the usual one: its flywheel, and what it says of its speed.
type Trainer = (f64, Speedometer);
const USUAL: Trainer = (62.0, Speedometer::Right);

/// The same legs on this road and this trainer without anybody else, with the same shelters played to
/// them.
fn on_an_empty_road(
    raced: &Raced,
    trainer: Trainer,
    mut shelters: Vec<(f64, f64)>,
    road: Course,
) -> Outcome<Raced> {
    shelters.dedup_by_key(|(at, _)| at.to_bits());
    let empty = RideConfig {
        shelter: PlayedShelter::new(shelters),
        auto_pause: None,
        ..on_the_trainer(raced.with_gears)
    };
    let mut alone = Raced {
        bunch: Bunch::on(RideMode::route(Arc::new(road)), empty, plant(), 0)?,
        person: Person::new(0),
        with_gears: raced.with_gears,
        seconds: Vec::new(),
        gave: Vec::new(),
    };
    alone.stands_on(trainer);
    for watts in &raced.gave {
        alone.shift();
        alone.give(*watts);
    }
    Ok(alone)
}

/// A race ridden for so many seconds with these legs, and the shelter at each moment of it.
fn with_its_shelters(
    mode: &RideMode,
    with_gears: bool,
    trainer: Trainer,
    seconds: u32,
    legs: impl Fn(u32) -> Legs,
) -> Outcome<Helped> {
    let mut raced = Raced::start(mode, with_gears, 21)?;
    raced.stands_on(trainer);
    let mut shelters = Vec::new();
    for second in 0..seconds {
        let legs = legs(second);
        raced.shift();
        let status = raced.status()?;
        let watts = match legs {
            Legs::Race => Some(raced.person.watts(&status)),
            Legs::Give(watts) => Some(watts),
            Legs::Rest => None,
        };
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
    Ok((raced, shelters))
}

/// A race ridden with rests, the shelters he had in it, if the race helped him much.
fn much_helped(seed: u32, with_gears: bool) -> Outcome<Option<Helped>> {
    let mode = race(flat(4000.0)?, 1, 6, seed)?;
    let (raced, shelters) = with_its_shelters(&mode, with_gears, USUAL, 300, |second| {
        if second % 80 > 74 {
            Legs::Rest
        } else {
            Legs::Race
        }
    })?;
    let human = raced.bunch.bench.records().into_iter().rev();
    let human = human.into_iter().find_map(|body| match body {
        Body::RacePlace(place) => Some(place),
        _ => None,
    });
    let help = human.ok_or("no place")?;
    let is_much = help.braked_j > 300.0 && help.pushed_j > 50.0;
    Ok(is_much.then_some((raced, shelters)))
}

/// The help that holds him on a wheel is never told: the trainer gets the very same orders as
/// from an empty road with the same shelters played to it, while the race brakes him and
/// pushes him, and his speed is another one.
#[test]
fn the_trainer_never_hears_of_the_help() -> TestResult {
    for with_gears in [true, false] {
        // The first of eight races in which he was helped much: how much is the race's chance.
        let mut helped = None;
        for seed in 1..=8 {
            let ridden = much_helped(seed, with_gears)?;
            if ridden.is_some() {
                helped = ridden;
                break;
            }
        }
        let (raced, shelters) = helped.ok_or("no race of eight helped him much")?;
        let alone = on_an_empty_road(&raced, USUAL, shelters, flat(4000.0)?)?;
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

/// The bound for what arrives in so many seconds from this moment on, the first load counted.
fn assert_arrives(raced: &Raced, at: f64, of: &str) {
    let (one, within) = raced.bunch.rises_since(at);
    let a_step = if raced.with_gears { 0.0 } else { 14.0 };
    assert!(one < 1.05 * ONE_ORDER + a_step, "{one} W at once, {of}");
    assert!(
        within < 1.05 * A_SECOND + a_step,
        "{within} W within a second, {of}"
    );
}

/// Behind a wheel he turns his legs lightly, more slowly than his own wheel, which is what one
/// does there. The wheel ahead is gone by the time he pushes: he had let go, whatever his cadence.
#[test]
fn a_wheel_that_is_lost_while_he_pedals_softly_comes_under_the_bound() -> TestResult {
    for with_gears in [true, false] {
        for soft in [(40.0, 4), (60.0, 15), (0.0, 0)] {
            for seed in 1..=3 {
                let of = format!("{soft:?}, race {seed}, gears {with_gears}");
                let mut raced = Raced::start(&first_trial(4, seed)?, with_gears, seed.into())?;
                raced
                    .on_a_wheel(12, 300)
                    .map_err(|error| format!("{of}: {error}"))?;
                let at = raced.bunch.bench.now as f64 / 1000.0;
                raced.bunch.soft = Some(soft);
                for _ in 0..60 {
                    if raced.status()?.shelter < 0.05 {
                        break;
                    }
                    raced.second(Legs::Give(150.0))?;
                }
                assert!(raced.status()?.shelter < 0.05, "it was not lost, {of}");
                raced.bunch.soft = None;
                for _ in 0..15 {
                    raced.second(Legs::Give(220.0))?;
                }
                assert_arrives(&raced, at, &of);
            }
        }
    }
    Ok(())
}

/// He pauses by hand, which stops everybody, the trainer is gone meanwhile, and he goes on the
/// moment it is back, before it has told its speed.
#[test]
fn a_race_goes_on_lightly_with_a_trainer_that_is_just_back() -> TestResult {
    for with_gears in [true, false] {
        for waits in [0.0, 0.3, 0.8, 1.2] {
            let of = format!("{waits} s after, gears {with_gears}");
            let mut raced = Raced::start(&first_trial(4, 2)?, with_gears, 5)?;
            raced.on_a_wheel(12, 300)?;
            raced.bunch.bench.command(RideCommand::Pause);
            raced.second(Legs::Rest)?;
            let stood = raced.status()?.riders.clone();
            raced.bunch.lose_the_trainer();
            for _ in 0..8 {
                raced.second(Legs::Rest)?;
            }
            let at = raced.bunch.bench.now as f64 / 1000.0;
            raced.bunch.has_the_trainer_back();
            raced.bunch.until(at + waits);
            assert_eq!(raced.status()?.riders, stood, "they ride without him, {of}");
            raced.bunch.bench.command(RideCommand::Resume);
            for _ in 0..15 {
                raced.second(Legs::Give(200.0))?;
            }
            let (one, within) = raced.bunch.rises_since(at);
            // Nobody knows how fast the wheel is: it is taken for a usual one.
            assert!(one < 95.0 && within < 160.0, "{one} and {within} W, {of}");
        }
    }
    Ok(())
}

/// Another app takes the trainer in the middle of a race. The race goes on, for his legs do; he
/// reads what has happened, has a light load, and gets the road back bit by bit.
#[test]
fn a_race_goes_on_while_another_app_has_the_trainer() -> TestResult {
    for with_gears in [true, false] {
        let of = format!("gears {with_gears}");
        let mut raced = Raced::start(&first_trial(4, 3)?, with_gears, 9)?;
        raced.on_a_wheel(12, 300)?;
        let before = raced.status()?.place;
        let at = raced.bunch.bench.now as f64 / 1000.0;
        raced.bunch.bench.notice(TRAINER, Notice::ControlLost);
        let told = raced.bunch.bench.orders().last().copied();
        let Some(Order::Hold(Load::Road(road))) = told else {
            return Err("nothing told".into());
        };
        let light = power_at(road, raced.bunch.speed());
        assert!(light < 61.0, "{light} W are put back, {of}");
        assert_eq!(raced.bunch.bench.alerts(), [Alert::TrainerTaken], "{of}");
        raced.bunch.last = None;
        for _ in 0..3 {
            raced.second(Legs::Race)?;
        }
        raced.bunch.bench.notice(TRAINER, Notice::ControlRestored);
        for _ in 0..15 {
            raced.second(Legs::Race)?;
        }
        assert_eq!(raced.bunch.bench.state(), RideState::Riding, "{of}");
        assert!(raced.status()?.place.0 > before.0 + 100.0, "{of}");
        assert_arrives(&raced, at, &of);
    }
    Ok(())
}

/// He is home and the others are not: nothing pauses by itself, so he may turn on lightly for as
/// long as he likes, or rest, and the trainer may go. When he rides on his gears are as hard as
/// they were, and what comes back comes under the bound.
#[test]
fn after_his_own_finish_nothing_wrong_is_learned() -> TestResult {
    let mode = race_of(
        Preset {
            level: FieldLevel::Easier,
            temper: Temper::Calm,
        },
        flat(2000.0)?.repeating(),
        1,
        5,
        4,
    )?;
    for with_gears in [true, false] {
        for what in [
            "turns on lightly",
            "rests",
            "loses the trainer",
            "pauses by hand",
        ] {
            let of = format!("{what}, gears {with_gears}");
            let mut raced = Raced::start(&mode, with_gears, 6)?;
            while raced.status()?.stage == RaceStage::Racing && raced.seconds.len() < 600 {
                // He wants to be home first.
                raced.second(Legs::Give(260.0))?;
            }
            for _ in 0..20 {
                raced.second(Legs::Give(200.0))?;
            }
            let force = |raced: &Raced| {
                let road = raced.bunch.last;
                road.map_or(f64::NAN, |road| power_at(road, 9.0) / 9.0)
            };
            let before = force(&raced);
            match what {
                "loses the trainer" => raced.bunch.lose_the_trainer(),
                "pauses by hand" => raced.bunch.bench.command(RideCommand::Pause),
                _ => {}
            }
            raced.bunch.soft = Some(if what == "rests" {
                (0.0, 0)
            } else {
                (55.0, 30)
            });
            for _ in 0..90 {
                raced
                    .bunch
                    .until((raced.bunch.bench.now + 1000) as f64 / 1000.0);
            }
            let at = raced.bunch.bench.now as f64 / 1000.0;
            match what {
                "loses the trainer" => raced.bunch.has_the_trainer_back(),
                "pauses by hand" => raced.bunch.bench.command(RideCommand::Resume),
                _ => {}
            }
            raced.bunch.soft = None;
            raced.bunch.plant.config.power = 200.0;
            raced.bunch.until(at + 40.0);
            assert_arrives(&raced, at, &of);
            let after = force(&raced);
            assert!(
                (after - before).abs() < 1.6,
                "{before} N, {after} after, {of}"
            );
        }
    }
    Ok(())
}

/// For whoever wants to see it: second by second what the trainer is told around both wheels.
#[test]
#[ignore = "prints tables, checks nothing"]
fn show_the_first_trial() -> TestResult {
    for with_gears in [true, false] {
        let (raced, [on_purpose, coasting, pedalling]) = a_trial_with_wheels(4, with_gears)?;
        println!("\nWith virtual gears: {with_gears}. Let go on purpose at {on_purpose} s:");
        println!("{}", raced.table(on_purpose - 3, on_purpose + 30));
        println!("Legs at rest from {coasting} to {pedalling} s:");
        println!("{}", raced.table(coasting - 3, pedalling + 15));
        println!("Largest rises, and when: {:.0?}", raced.largest_rises());
    }
    println!("\nIn whole races: the most in one order and within a second, in W, and when in ms");
    for with_gears in [true, false] {
        for seed in 1..=10 {
            for (index, (_, mode)) in several(seed)?.into_iter().enumerate() {
                let mut raced = Raced::start(&mode, with_gears, seed.into())?;
                ride_through(&mut raced, "shown")?;
                let rises = raced.largest_rises();
                let arriving = [106, 225].map(|at| raced.arriving(at));
                println!("race {index} of {seed}, gears {with_gears}: {rises:.0?}, {arriving:.0?}");
            }
        }
    }
    Ok(())
}
