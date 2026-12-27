//! Riding in a bunch: a shelter that changes all the time, on a simulated trainer.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::{RoadPlant, RoadPlantConfig, shelter_in_a_bunch};
use coach_core::road_load::PlayedShelter;
use coach_core::trainer::TrainerFigures;

use super::*;

mod arriving;
mod hills;
mod trainers;

pub(super) type Outcome<T> = Result<T, Box<dyn core::error::Error>>;

/// What the trainer says of its wheel.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Speedometer {
    Right,
    Stuck(f32),
    /// So many times the true one.
    Off(f32),
    Silent,
}

/// The machine, the trainer and the rider in steps of a tenth of a second. The trainer answers
/// after a moment, and only then has the road. As in `FtmsControl` it is told one thing at a
/// time, and of what waits only the newest; as in the rig an answer to an order that is no
/// longer the newest is not heard.
pub(super) struct Bunch {
    pub(super) bench: Bench,
    pub(super) plant: RoadPlant,
    /// The road under way, with its number, and when it is answered.
    under_way: Option<(u64, u64, SimulationParameters)>,
    waiting: Option<(u64, SimulationParameters)>,
    /// What a trainer that is gone is to be told on its return.
    kept: Option<SimulationParameters>,
    /// The last order looked at, among the effects.
    seen: usize,
    delay: u64,
    /// The cranks stand still, the wheel turns on.
    pub(super) is_coasting: bool,
    /// They turn at this cadence, more slowly than the wheel: the freewheel runs, and the
    /// meters say these few watts. Once the wheel has come down to them they drive it with that.
    pub(super) soft: Option<(f32, i16)>,
    /// Nothing tells the cadence.
    has_no_cadence: bool,
    /// Nothing tells anything.
    is_silent: bool,
    /// The cadence goes on being told for so long after the legs have stopped, as sensors do.
    keeps_cadence_ms: u64,
    /// The last cadence while they turned, and when.
    turned: (Rpm, u64),
    pub(super) speedometer: Speedometer,
    /// What the power meters say, if not what is true.
    meters: Option<Watts>,
    /// The trainer brakes for so many times its true speed.
    brakes_for: f32,
    /// Each road that was given: when, how much more power than the one before it takes at the
    /// speed of the wheel then, and that power.
    pub(super) given: Vec<(u64, f64, f64)>,
    pub(super) last: Option<SimulationParameters>,
    /// The road the trainer has.
    has: Option<SimulationParameters>,
    /// The most that its wheel has had, in m/s.
    fastest: f64,
    /// The road before anything happened, for those who ask.
    whole: Option<SimulationParameters>,
}

fn in_a_bunch(shelter: PlayedShelter, with_gears: bool) -> RideConfig {
    RideConfig {
        gears: with_gears.then(GearsConfig::default),
        shelter,
        // As in a race: who does not pedal rolls on.
        auto_pause: None,
        ..config()
    }
}

/// A rider who holds 40 km/h behind a wheel.
fn rider() -> RoadPlantConfig {
    RoadPlantConfig {
        power: 210.0,
        ..RoadPlantConfig::default()
    }
}

impl Bunch {
    fn new(shelter: PlayedShelter, plant: RoadPlantConfig, with_gears: bool) -> Outcome<Self> {
        let mode = RideMode::slope(GradePercent(0.0));
        Self::on(mode, in_a_bunch(shelter, with_gears), plant, 3)
    }

    /// A ride in this mode, started, and shifted up so many times.
    pub(super) fn on(
        mode: RideMode,
        config: RideConfig,
        plant: RoadPlantConfig,
        shifts: u32,
    ) -> Outcome<Self> {
        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        for _ in 0..shifts {
            bench.command(RideCommand::Shift(1));
        }
        Ok(Self {
            bench,
            plant: RoadPlant::new(plant, Rpm(85.0)),
            under_way: None,
            waiting: None,
            kept: None,
            seen: 0,
            delay: 200,
            is_coasting: false,
            soft: None,
            has_no_cadence: false,
            is_silent: false,
            keeps_cadence_ms: 0,
            turned: (Rpm(0.0), 0),
            speedometer: Speedometer::Right,
            meters: None,
            brakes_for: 1.0,
            given: Vec::new(),
            last: None,
            has: None,
            fastest: 0.0,
            whole: None,
        })
    }

    pub(super) fn tenth(&mut self) {
        self.bench.answers = Answers::ByHand;
        let power = self.plant.config.power;
        if self.is_coasting {
            self.plant.config.power = 0.0;
        } else if let Some((rpm, watts)) = self.soft {
            let runs_ahead = self.wheels_cadence() > rpm;
            self.plant.config.power = if runs_ahead { 0.0 } else { watts.into() };
        }
        self.plant.advance(0.1);
        self.plant.config.power = power;
        self.fastest = self.fastest.max(self.speed());
        self.bench.now += 100;
        let now = self.bench.now;
        let is_away = self.bench.trainer.is_none();
        if let Some((_, number, road)) = self.under_way.take_if(|(at, ..)| *at <= now) {
            if is_away {
                self.kept = Some(road);
            } else {
                self.carry_out(road);
            }
            if number == self.bench.given {
                let order = Order::Hold(Load::Road(road));
                let reply = if is_away {
                    Reply::Kept
                } else {
                    Reply::Done(None)
                };
                self.bench.answers_with(order, reply);
            }
        }
        if now % 1000 == 500 {
            self.report();
        }
        if now.is_multiple_of(200) {
            self.bench.input(Input::Tick);
        }
        self.take_orders();
        if self.under_way.is_none()
            && let Some((number, road)) = self.waiting.take()
        {
            self.under_way = Some((now + self.delay, number, road));
        }
    }

    fn carry_out(&mut self, road: SimulationParameters) {
        self.plant.simulate(SimulationParameters {
            wind_resistance: road.wind_resistance * self.brakes_for.powi(2),
            ..road
        });
        self.has = Some(road);
    }

    /// The trainer is gone: nothing brakes.
    pub(super) fn lose_the_trainer(&mut self) {
        self.kept = self.last;
        self.last = None;
        self.plant.simulate(SimulationParameters::default());
        self.bench.lose(TRAINER);
    }

    /// It is back, and its control tells it at once what was wanted last.
    pub(super) fn has_the_trainer_back(&mut self) {
        self.bench.trainer = Some((0, 0.0));
        self.bench.notice(TRAINER, Notice::Reconnected);
        if let Some(road) = self.kept.take() {
            self.carry_out(road);
            let power = power_at(road, self.speed());
            self.given.push((self.bench.now, power, power));
            self.last = Some(road);
        }
    }

    fn report(&mut self) {
        if self.is_silent {
            return;
        }
        let is_away = self.bench.trainer.is_none();
        // No meter reads the same twice.
        let swing = 1.0 + 0.05 * (self.bench.now as f64 * 0.0023).sin();
        let power = Watts::rounded(self.plant.power().as_f64() * swing);
        let mut power = self.meters.unwrap_or(power);
        let mut turning = self.cadence();
        if let Some((rpm, watts)) = self.soft {
            (power, turning) = (Watts(watts), Rpm(rpm.min(self.wheels_cadence())));
        }
        for source in [TRAINER, PEDALS] {
            if (source == PEDALS && self.bench.pedals.is_none()) || (source == TRAINER && is_away) {
                continue;
            }
            self.bench.sample(source, Reading::Power(power));
            if !self.has_no_cadence {
                self.bench.sample(source, Reading::Cadence(turning));
            }
        }
        if is_away {
            return;
        }
        let speed = match self.speedometer {
            Speedometer::Right => self.plant.speed(),
            Speedometer::Stuck(speed) => MetresPerSecond(speed),
            Speedometer::Off(times) => MetresPerSecond(self.plant.speed().0 * times),
            Speedometer::Silent => return,
        };
        self.bench.sample(TRAINER, Reading::Speed(speed));
    }

    /// The cadence of legs that drive the wheel at its speed.
    fn wheels_cadence(&self) -> f32 {
        (self.speed() / self.plant.config.development * 60.0) as f32
    }

    /// What the sensors say.
    fn cadence(&mut self) -> Rpm {
        let now = self.bench.now;
        if !self.is_coasting {
            self.turned = (self.plant.cadence(), now);
        }
        let (last, at) = self.turned;
        let is_told = now - at <= self.keeps_cadence_ms;
        if is_told { last } else { Rpm(0.0) }
    }

    /// Another sprocket on the bicycle itself: the wheel turns as before, the legs do not.
    pub(super) fn shift_the_bicycle(&mut self, ratio: f64) {
        self.plant.config.development *= ratio;
    }

    fn take_orders(&mut self) {
        let speed = self.speed();
        for (at, effect) in &self.bench.effects[self.seen..] {
            let Effect::Trainer { number, .. } = effect else {
                continue;
            };
            let Some(road) = road(effect) else {
                // Let go: nothing is held.
                self.last = None;
                self.waiting = None;
                self.under_way = None;
                self.kept = None;
                self.plant.simulate(SimulationParameters::default());
                continue;
            };
            if self.bench.trainer.is_none() {
                // Nobody meets it before the trainer is back.
                self.kept = Some(road);
                self.waiting = Some((*number, road));
                continue;
            }
            let power = power_at(road, speed);
            let before = self.last.map_or(0.0, |before| power_at(before, speed));
            self.given.push((*at, power - before, power));
            self.last = Some(road);
            self.waiting = Some((*number, road));
        }
        self.seen = self.bench.effects.len();
    }

    /// The most by which one order raised the load since then, and the most within a second.
    pub(super) fn rises_since(&self, seconds: f64) -> (f64, f64) {
        let from = (seconds * 1000.0) as u64;
        let given: Vec<_> = self.given.iter().filter(|(at, ..)| *at >= from).collect();
        let (mut one, mut within) = (0.0_f64, 0.0_f64);
        for (index, (at, rise, _)) in given.iter().enumerate() {
            one = one.max(*rise);
            // Up to here from each beginning in the second before.
            let mut sum = 0.0;
            for (before, rise, _) in given[..=index].iter().rev() {
                if before + 1000 <= *at {
                    break;
                }
                sum += rise;
                within = within.max(sum);
            }
        }
        (one, within)
    }

    /// What the road takes that the trainer has.
    fn held(&self) -> f64 {
        self.has.map_or(0.0, |road| power_at(road, self.speed()))
    }

    /// What the last road takes at the present speed.
    pub(super) fn told(&self) -> f64 {
        self.last.map_or(0.0, |road| power_at(road, self.speed()))
    }

    pub(super) fn until(&mut self, seconds: f64) {
        while (self.bench.now as f64) < seconds * 1000.0 {
            self.tenth();
        }
    }

    pub(super) fn speed(&self) -> f64 {
        self.plant.speed().0.into()
    }

    /// All roads the trainer was told, and when.
    pub(super) fn roads(&self) -> Vec<(u64, SimulationParameters)> {
        let effects = self.bench.effects.iter();
        effects
            .filter_map(|(at, effect)| Some((*at, road(effect)?)))
            .collect()
    }
}

fn road(effect: &Effect) -> Option<SimulationParameters> {
    match effect {
        Effect::Trainer {
            order: Order::Hold(Load::Road(road)),
            ..
        } => Some(*road),
        _ => None,
    }
}

/// Watts that a road takes from the cranks at this speed of the wheel.
pub(super) fn power_at(road: SimulationParameters, speed: f64) -> f64 {
    let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
    let wind = 0.5 * f64::from(road.wind_resistance) * speed * speed;
    (80.0 * 9.806_65 * slope + wind).max(0.0) * speed
}

/// The rider ahead swings off at 40 km/h: 96 W more. On the road they are there with the wind,
/// within a second or two; here nine tenths of them are after two and a half, whenever it
/// happens, and never in one blow.
#[test]
fn the_wind_is_back_soon_after_a_wheel_is_lost() -> TestResult {
    for with_gears in [true, false] {
        for tenths in 0..10 {
            let lost_at = 60.05 + f64::from(tenths) / 10.0;
            let ride = || {
                let shelter = PlayedShelter::new([(lost_at, 0.35), (lost_at + 0.7, 0.0)]);
                Bunch::new(shelter, rider(), with_gears)
            };
            let mut later = ride()?;
            later.until(100.0);
            let whole = later.roads().last().ok_or("no road")?.1;

            let mut bunch = ride()?;
            bunch.until(lost_at);
            let behind = bunch.roads().last().ok_or("no road")?.1;
            let extra = power_at(whole, bunch.speed()) - power_at(behind, bunch.speed());
            assert!((85.0..110.0).contains(&extra), "{extra} W");
            let back = |bunch: &Bunch| {
                let [low, high] = [behind, whole].map(|road| power_at(road, bunch.speed()));
                (bunch.plant.load() - low) / (high - low)
            };
            bunch.until(lost_at + 1.0);
            assert!(
                back(&bunch) < 0.7,
                "{with_gears} {tenths}: {}",
                back(&bunch)
            );
            bunch.until(lost_at + 2.8);
            assert!(
                back(&bunch) > 0.9,
                "{with_gears} {tenths}: {}",
                back(&bunch)
            );
        }
    }
    Ok(())
}

/// An hour in the bunch: the load keeps to its bounds each time, the trainer is told something
/// new about twice in three seconds at most, and the trim does not take a wheel for a trainer
/// that is wrong.
#[test]
fn an_hour_in_the_bunch() -> TestResult {
    for (with_gears, lag) in [(true, 0.7), (true, 1.5), (false, 0.7)] {
        let plant = RoadPlantConfig { lag, ..rider() };
        let mut bunch = Bunch::new(shelter_in_a_bunch(3600, 7), plant, with_gears)?;
        bunch.until(3600.0);
        let (one, within) = bunch.rises_since(30.0);
        // 60 W at once, and what is earned at 60 W a second meanwhile.
        assert!(one < 63.0, "{one} W in one order");
        assert!(within < 122.0, "{within} W within a second");
        let given = bunch.given.len();
        assert!(given < 2700, "{given} orders");
        let trims: Vec<f64> = bunch
            .bench
            .effects
            .iter()
            .filter(|(at, _)| *at > 600_000)
            .filter_map(|(_, effect)| match effect {
                Effect::Record(entry) => match &entry.body {
                    Body::GearTrim(trim) => Some(trim.applied),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(trims.len() > 50, with_gears, "{}", trims.len());
        assert!(
            trims.iter().all(|trim| (0.97..1.03).contains(trim)),
            "{trims:?}"
        );
    }
    Ok(())
}

/// With real gears the trainer is told the air that is left as it is, and the slope apart.
#[test]
fn with_real_gears_the_trainer_is_told_the_wind_that_is_left() -> TestResult {
    let riding = config().riding;
    let alone = (riding.drag_area * riding.air_density) as f32;
    for shelter in [0.0, 0.35, -0.07] {
        let mut bunch = Bunch::new(PlayedShelter::new([(0.0, shelter)]), rider(), false)?;
        bunch.until(20.0);
        let told = bunch.roads().last().ok_or("no road")?.1;
        let left = told.wind_resistance / alone;
        assert!((f64::from(left) - (1.0 - shelter)).abs() < 1e-6, "{left}");
        assert!(told.grade.0.abs() < 1e-6);
    }
    Ok(())
}

/// Where the trainer holds a power or a level there is no wind to tell it.
#[test]
fn a_target_knows_no_shelter() -> TestResult {
    let orders = |mode: RideMode, shelter: PlayedShelter| -> Outcome<Vec<(u64, Order)>> {
        let config = in_a_bunch(shelter, true);
        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        bench.run(120);
        let effects = bench.effects.iter();
        Ok(effects
            .filter_map(|(at, effect)| match effect {
                Effect::Trainer { order, .. } => Some((*at, *order)),
                _ => None,
            })
            .collect())
    };
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    for mode in [
        RideMode::workout(workout),
        RideMode::level(ResistanceLevel::percent(30.0)),
    ] {
        let alone = orders(mode.clone(), PlayedShelter::default())?;
        assert!(!alone.is_empty());
        let in_the_bunch = orders(mode, shelter_in_a_bunch(120, 3))?;
        assert_eq!(alone, in_the_bunch);
    }
    Ok(())
}

/// What happens at a minute, to a rider in a deep shelter.
#[derive(Debug, Clone, Copy)]
struct Loss {
    with_gears: bool,
    /// Of the bicycle, in km/h, and the power that holds it there.
    speed: f64,
    power: f64,
    slope: f32,
    /// From 0.65 to 0 in so many seconds.
    over: f64,
    delay: u64,
}

const LOSS: Loss = Loss {
    with_gears: true,
    speed: 40.0,
    power: 132.0,
    slope: 0.0,
    over: 1.0,
    delay: 200,
};

impl Loss {
    /// A ride that loses its wheel then, as far as this many seconds.
    fn ride(self, lost_at: f64, until: f64) -> Outcome<Bunch> {
        let shelter = PlayedShelter::new([(lost_at, 0.65), (lost_at + self.over, 0.0)]);
        let config = in_a_bunch(shelter, self.with_gears);
        let mode = RideMode::slope(GradePercent(self.slope));
        let shifts = if self.speed > 45.0 { 4 } else { 1 };
        let mut bunch = Bunch::on(mode, config, rider(), shifts)?;
        bunch.plant.config.power = self.power;
        bunch.delay = self.delay;
        bunch.until(until);
        Ok(bunch)
    }

    /// With both kinds of gears, whenever in a second it happens.
    fn each(self, mut check: impl FnMut(Self, &mut Bunch, f64) -> TestResult) -> TestResult {
        for with_gears in [true, false] {
            for tenths in 0..10 {
                let lost_at = 60.05 + f64::from(tenths) / 10.0;
                let loss = Self { with_gears, ..self };
                check(loss, &mut loss.ride(lost_at, lost_at)?, lost_at)?;
            }
        }
        Ok(())
    }
}

/// 60 W at once, and 60 W more that are earned within a second; with what a road is rounded by,
/// and at a speed of the wheel that is known once a second.
pub(super) const ONE_ORDER: f64 = 66.0;
pub(super) const A_SECOND: f64 = 124.0;

fn assert_bounded(bunch: &Bunch, since: f64, of: &str) {
    let (one, within) = bunch.rises_since(since);
    // With real gears growth that is less than the step in which wind is told, 0.01 kg/m, goes
    // out with the next order.
    let has_gears = bunch.bench.machine.snapshot().gears.is_some();
    let a_step = if has_gears {
        0.0
    } else {
        0.5 * 0.01 * bunch.speed().powi(3)
    };
    assert!(one < ONE_ORDER + a_step, "{one} W in one order, {of}");
    assert!(within < A_SECOND, "{within} W within a second, {of}");
}

/// From the deepest shelter: 180 W more at 40 km/h, 350 at 50. All of it comes, and none of it
/// faster than any load.
#[test]
fn a_deep_shelter_is_lost_under_the_same_bound() -> TestResult {
    let deep = [
        LOSS,
        Loss { over: 0.2, ..LOSS },
        Loss {
            speed: 50.0,
            power: 233.0,
            ..LOSS
        },
        Loss {
            speed: 54.0,
            power: 108.0,
            slope: -3.0,
            ..LOSS
        },
        Loss {
            delay: 1200,
            ..LOSS
        },
        Loss {
            delay: 1700,
            ..LOSS
        },
    ];
    for loss in deep {
        loss.each(|loss, bunch, lost_at| {
            let before = bunch.last.ok_or("no road")?;
            bunch.until(lost_at + 25.0);
            assert_bounded(bunch, lost_at, &format!("{loss:?}"));
            let whole = f64::from(bunch.last.ok_or("no road")?.wind_resistance);
            let share = f64::from(before.wind_resistance) / whole;
            assert!((share - 0.35).abs() < 0.03, "{share} {loss:?}");
            Ok(())
        })?;
    }
    Ok(())
}

/// With two gears more at the same moment, and with a slope that gets steeper. With real gears
/// a slope has a pace of its own, 2 % a second; the wind then waits for it.
#[test]
fn a_shift_or_a_slope_does_not_add_to_a_lost_wheel() -> TestResult {
    LOSS.each(|loss, bunch, lost_at| {
        bunch.bench.command(RideCommand::Shift(2));
        bunch.until(lost_at + 10.0);
        assert_bounded(bunch, lost_at, &format!("{loss:?} with a shift"));
        Ok(())
    })?;
    LOSS.each(|loss, bunch, lost_at| {
        bunch.bench.command(RideCommand::AdjustSlope(3.0));
        // What 2 % are worth; a decision may come a tenth late.
        let a_slope = 80.0 * 9.806_65 * 0.02 * bunch.speed() * 1.1;
        bunch.until(lost_at + 10.0);
        if loss.with_gears {
            assert_bounded(bunch, lost_at, &format!("{loss:?} with a slope"));
        } else {
            let (one, within) = bunch.rises_since(lost_at);
            assert!(one < a_slope + 5.0, "{one} W, a slope is {a_slope}");
            // A second of the slope, and what the wind earns in the same second.
            assert!(within < a_slope + 62.0, "{within} W, a slope is {a_slope}");
        }
        Ok(())
    })
}

/// The legs rest and the wheel runs on, as often in a bunch. What came up meanwhile, a lost
/// wheel or harder gears, is not there in one blow when they turn again; what did not change
/// is not held back.
#[test]
fn what_comes_up_while_the_legs_rest_waits_for_them() -> TestResult {
    let rests = [
        (-1.5, 0.7),
        (-1.5, 2.5),
        (-1.5, 8.5),
        (0.4, 2.6),
        (0.9, 3.9),
    ];
    for (from, to) in rests {
        for gears_more in [0, 3] {
            for with_gears in [true, false] {
                for tenths in 0..10 {
                    let lost_at = 60.05 + f64::from(tenths) / 10.0;
                    let loss = Loss { with_gears, ..LOSS };
                    let of = format!("{loss:?} {from} to {to}, {gears_more} gears, {tenths}");
                    let mut bunch = loss.ride(lost_at, lost_at + from)?;
                    bunch.is_coasting = true;
                    bunch.until(lost_at.max(lost_at + from));
                    bunch.bench.command(RideCommand::Shift(gears_more));
                    let before = bunch.told();
                    bunch.until(lost_at + to);
                    // Legs at rest are given no more; the first may be on its way.
                    if from < 0.0 {
                        assert!(
                            bunch.told() < before + 10.0,
                            "{} {before} {of}",
                            bunch.told()
                        );
                    }
                    bunch.is_coasting = false;
                    bunch.until(lost_at + to + 12.0);
                    assert_bounded(&bunch, lost_at + from, &of);
                    let alone = f64::from(bunch.last.ok_or("no road")?.wind_resistance);
                    let again = Loss { over: 0.1, ..loss }.ride(5.0, 40.0)?;
                    let whole = f64::from(again.last.ok_or("no road")?.wind_resistance);
                    if gears_more == 0 {
                        assert!((alone / whole - 1.0).abs() < 0.05, "{alone} {whole} {of}");
                    }
                }
            }
        }
    }
    Ok(())
}

/// A power meter without a cadence: the speed of the wheel is all there is to go by.
#[test]
fn without_a_cadence_the_wind_keeps_to_the_bound() -> TestResult {
    for with_gears in [true, false] {
        for tenths in 0..10 {
            let lost_at = 60.05 + f64::from(tenths) / 10.0;
            let loss = Loss { with_gears, ..LOSS };
            let mut bunch = loss.ride(lost_at, 45.0)?;
            bunch.has_no_cadence = true;
            bunch.until(lost_at);
            let before = f64::from(bunch.last.ok_or("no road")?.wind_resistance);
            bunch.until(lost_at + 8.0);
            assert_bounded(&bunch, lost_at, &format!("{loss:?}"));
            let after = f64::from(bunch.last.ok_or("no road")?.wind_resistance);
            assert!((before / after - 0.35).abs() < 0.03, "{before} {after}");
        }
    }
    Ok(())
}

/// In a pause nothing is held, and the ride goes on as lightly as it began.
#[test]
fn a_wheel_lost_in_a_pause_is_no_blow_either() -> TestResult {
    LOSS.each(|loss, bunch, lost_at| {
        bunch.bench.command(RideCommand::Pause);
        bunch.until(lost_at + 6.0);
        bunch.bench.command(RideCommand::Resume);
        bunch.until(lost_at + 6.3);
        if loss.with_gears {
            // The wheel ran free meanwhile: 50 W at the cadence are a little more at its speed.
            assert!(bunch.told() < 80.0, "{}", bunch.told());
        } else {
            // There the wind of before is back at once, as it always was; more has to grow.
            let riding = config().riding;
            let whole = riding.drag_area * riding.air_density;
            let told = f64::from(bunch.last.ok_or("no road")?.wind_resistance) / whole;
            assert!(told < 0.35 + one_step(), "{told}");
        }
        bunch.until(lost_at + 20.0);
        assert_bounded(bunch, lost_at + 6.35, &format!("{loss:?}"));
        Ok(())
    })
}

/// An hour in the bunch with a trainer that takes its time: the load falls behind, but never
/// for long, and the bound holds.
#[test]
fn a_slow_trainer_does_not_fall_behind_for_good() -> TestResult {
    for seed in [3, 7] {
        for (delay, most_light, longest_light) in
            [(200, 0.02, 2.0), (1200, 0.1, 10.0), (1700, 0.13, 14.0)]
        {
            let played = shelter_in_a_bunch(3600, seed);
            let mut bunch = Bunch::new(played.clone(), rider(), true)?;
            bunch.delay = delay;
            let riding = config().riding;
            let (mut light, mut run, mut longest) = (0, 0, 0);
            while bunch.bench.now < 3_600_000 {
                bunch.tenth();
                if bunch.bench.now < 60_000 {
                    continue;
                }
                let gear = bunch.bench.machine.snapshot().gears.ok_or("no gears")?.gear;
                let scale = gear.ratio() * 2.136 / 7.5;
                let speed = bunch.speed() * scale;
                let left = 1.0 - played.at(bunch.bench.now as f64 / 1000.0);
                let wind = 0.5 * riding.air_density * riding.drag_area * left * speed * speed;
                let rolling = riding.mass * 9.806_65 * riding.rolling_resistance;
                let wanted = (rolling + wind) * speed / riding.efficiency;
                if bunch.held() < wanted - 30.0 {
                    light += 1;
                    run += 1;
                    longest = longest.max(run);
                } else {
                    run = 0;
                }
            }
            let share = f64::from(light) / 35_400.0;
            let longest = f64::from(longest) / 10.0;
            assert!(share < most_light, "{delay} ms: {share}");
            assert!(longest < longest_light, "{delay} ms: {longest} s");
            assert_bounded(&bunch, 30.0, &format!("{delay} ms"));
        }
    }
    Ok(())
}

/// Every seed another bunch: no order and no second above the bound.
#[test]
fn many_bunches_keep_to_the_bound() -> TestResult {
    for seed in 10..22 {
        for with_gears in [true, false] {
            let shelter = shelter_in_a_bunch(600, seed);
            let mut bunch = Bunch::new(shelter, rider(), with_gears)?;
            let mut rest = seed * 7919 % 40;
            while bunch.bench.now < 600_000 {
                bunch.tenth();
                // He stops pedalling now and then, for one to five seconds.
                let second = bunch.bench.now / 1000;
                if second > 30 + rest {
                    bunch.is_coasting = !bunch.is_coasting;
                    let more = if bunch.is_coasting {
                        1 + second % 5
                    } else {
                        5 + second % 37
                    };
                    rest = second - 30 + more;
                }
            }
            assert_bounded(&bunch, 30.0, &format!("seed {seed}, gears {with_gears}"));
        }
    }
    Ok(())
}

// ---- Real gears, order by order ------------------------------------------------------------

/// Real gears on a flat road at 40 km/h, the trainer's answers up to the test: behind a wheel
/// until second 20, then in the wind.
fn real_gears(shelter: f64) -> Outcome<Bench> {
    real_gears_in(PlayedShelter::new([(20.0, shelter), (20.1, 0.0)]))
}

fn real_gears_in(shelter: PlayedShelter) -> Outcome<Bench> {
    let config = in_a_bunch(shelter, false);
    let mode = RideMode::slope(GradePercent(0.0));
    let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    bench.wheel = REAL_SPEED as f32;
    bench.command(RideCommand::Start);
    bench.run(19);
    Ok(bench)
}

const REAL_SPEED: f64 = 11.1;

/// The share of the whole wind in the last road.
fn wind_told(bench: &Bench) -> Outcome<f64> {
    let last = bench.effects.iter().rev().find_map(|(_, e)| road(e));
    let riding = config().riding;
    let whole = riding.drag_area * riding.air_density;
    Ok(f64::from(last.ok_or("no road")?.wind_resistance) / whole)
}

/// So much of the wind is worth 60 W.
fn one_step() -> f64 {
    let riding = config().riding;
    60.0 / (0.5 * riding.drag_area * riding.air_density * REAL_SPEED.powi(3))
}

#[test]
fn wind_that_the_trainer_did_not_take_is_not_built_upon() -> TestResult {
    let mut bench = real_gears(0.65)?;
    bench.answers = Answers::ByHand;
    let (mut most, mut failed) = (0.0_f64, 0);
    for _ in 0..30 {
        bench.run(1);
        if bench.given > failed {
            failed = bench.given;
            most = most.max(wind_told(&bench)?);
            let last = *bench.orders().last().ok_or("no order")?;
            bench.answers_with(last, Reply::Failed("busy".to_owned()));
        }
    }
    assert!(most > 0.36 && most < 0.35 + one_step() * 1.05, "{most}");
    Ok(())
}

/// The trainer is back and has just taken its light load as he loses the wheel, which waits for no
/// second: what could have come before does not count.
#[test]
fn a_sudden_wind_finds_nothing_earned_on_a_trainer_that_is_just_back() -> TestResult {
    for after in [100, 200, 300] {
        let lost = PlayedShelter::new([(24.65, 0.65), (24.75, 0.0)]);
        let mut bench = real_gears_in(lost)?;
        bench.run(1);
        bench.lose(TRAINER);
        bench.run(2);
        bench.trainer = Some((200, 85.0));
        bench.answers = Answers::ByHand;
        bench.notice(TRAINER, Notice::Reconnected);
        bench.run(2);
        // Late in the second after the last decision.
        let wait = |bench: &mut Bench, millis: u64| {
            for _ in 0..millis / 50 {
                bench.now += 50;
                bench.input(Input::Tick);
            }
        };
        wait(&mut bench, 700);
        let last = *bench.orders().last().ok_or("no order")?;
        bench.answers_with(last, Reply::Done(None));
        let before = wind_told(&bench)?;
        wait(&mut bench, after);
        let more = (wind_told(&bench)? - before) / one_step();
        let most = after as f64 / 1000.0 + 0.05;
        assert!(more <= most, "{more} times 60 W after {after} ms");
    }
    Ok(())
}

#[test]
fn wind_does_not_rise_while_an_answer_is_awaited() -> TestResult {
    // At first only a little, which leaves most of the 60 W unspent.
    let points = [(20.0, 0.65), (20.1, 0.58), (22.0, 0.58), (22.1, 0.0)];
    let mut bench = real_gears_in(PlayedShelter::new(points))?;
    bench.answers = Answers::ByHand;
    bench.run(3);
    let first = wind_told(&bench)?;
    assert!((first - 0.42).abs() < 0.01, "{first}");
    bench.run(8);
    assert_eq!(wind_told(&bench)?.to_bits(), first.to_bits());
    let last = *bench.orders().last().ok_or("no order")?;
    bench.answers_with(last, Reply::Done(None));
    bench.run(2);
    assert!(wind_told(&bench)? > first + 0.1);
    Ok(())
}

#[test]
fn with_real_gears_legs_that_rest_or_slow_down_get_no_more_wind() -> TestResult {
    let mut bench = real_gears(0.65)?;
    bench.stop_pedalling();
    bench.run(5);
    assert!(
        (wind_told(&bench)? - 0.35).abs() < 1e-6,
        "{}",
        wind_told(&bench)?
    );
    bench.pedal();
    bench.run(1);
    assert!(wind_told(&bench)? < 0.35 + one_step() * 1.05);
    // The ride had stopped by then: all of it comes anew.
    bench.run(12);
    assert!((wind_told(&bench)? - 1.0).abs() < 1e-6);

    // Lost at second 24, when he has been slowing down for a while. The wheel tells; if it does
    // not, the cadence.
    for tells_speed in [true, false] {
        let mut bench = real_gears_in(PlayedShelter::new([(24.0, 0.65), (24.1, 0.0)]))?;
        if !tells_speed {
            // What is no number is not told.
            bench.wheel = f32::NAN;
        }
        for step in 1..=10_u8 {
            let slower = 1.0 - f32::from(step) * 0.022;
            if tells_speed {
                bench.wheel = REAL_SPEED as f32 * slower;
            }
            bench.trainer = Some((130, 90.0 * slower));
            bench.pedals = Some((130, 90.0 * slower));
            bench.run(1);
            assert!(
                (wind_told(&bench)? - 0.35).abs() < 1e-6,
                "{step} {tells_speed}"
            );
        }
        bench.run(12);
        assert!((wind_told(&bench)? - 1.0).abs() < 1e-6);
    }
    Ok(())
}

/// What a slope takes of the bound the wind waits for.
#[test]
fn wind_waits_for_a_slope_that_rises() -> TestResult {
    let mut bench = real_gears(0.65)?;
    // 2 % a second are 170 W a second: all that the wind could have.
    bench.command(RideCommand::AdjustSlope(9.0));
    bench.run(1);
    for _ in 0..3 {
        bench.run(1);
        let told = wind_told(&bench)?;
        assert!(told < 0.35 + one_step() * 0.5, "{told}");
    }
    // The wind is decided on in between, the slope goes on once a second.
    let mut steps = Vec::new();
    let mut before = 0.0;
    for (at, effect) in &bench.effects {
        if let Some(road) = road(effect).filter(|road| road.grade.0 > before) {
            before = road.grade.0;
            steps.push(*at);
        }
    }
    assert!(steps.len() >= 4, "{steps:?}");
    assert!(
        steps.windows(2).all(|pair| pair[1] - pair[0] >= 1000),
        "{steps:?}"
    );
    bench.run(12);
    assert!((wind_told(&bench)? - 1.0).abs() < 1e-6);
    Ok(())
}

/// Neither the wheel's speed nor a power, only a cadence: a usual speed is taken, and the wind
/// does not come in one blow.
#[test]
fn with_real_gears_and_nothing_but_a_cadence_the_wind_comes_in_steps() -> TestResult {
    let mut bench = real_gears_in(PlayedShelter::new([(30.0, 0.65), (30.1, 0.0)]))?;
    (bench.trainer, bench.pedals) = (None, None);
    let mut told = vec![wind_told(&bench)?];
    for _ in 0..22 {
        bench.sample(PEDALS, Reading::Cadence(Rpm(85.0)));
        bench.run(1);
        told.push(wind_told(&bench)?);
    }
    let steps: Vec<f64> = told.windows(2).map(|pair| pair[1] - pair[0]).collect();
    assert!(steps.iter().all(|step| *step < 0.5), "{told:?}");
    assert!((told[told.len() - 1] - 1.0).abs() < 1e-6, "{told:?}");
    Ok(())
}

// ---- The rest of the ride --------------------------------------------------------------------

#[test]
fn the_road_that_is_aimed_at_has_the_wind_that_is_left() -> TestResult {
    let bench = real_gears(0.4)?;
    let aim = bench.machine.snapshot().resistance.and_then(|r| r.aim);
    let Some(Load::Road(road)) = aim else {
        return Err(format!("{aim:?}").into());
    };
    let riding = config().riding;
    let left = f64::from(road.wind_resistance) / (riding.drag_area * riding.air_density);
    assert!((left - 0.6).abs() < 1e-6, "{left}");
    Ok(())
}

/// Behind a wheel the same power is faster: a ride sets off in a harder gear.
#[test]
fn the_gear_to_start_in_knows_the_shelter() -> TestResult {
    let gear = |shelter: f64| -> Outcome<f64> {
        let config = in_a_bunch(PlayedShelter::new([(0.0, shelter)]), true);
        let mode = RideMode::slope(GradePercent(0.0));
        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        bench.run(2);
        let gears = bench.machine.snapshot().gears.ok_or("no gears")?;
        Ok(gears.gear.ratio())
    };
    assert!(gear(0.65)? > gear(0.0)? * 1.2);
    Ok(())
}

/// In a free step of a workout the wind is back as soon as on a free ride.
#[test]
fn a_free_step_does_not_wait_for_the_wind_either() -> TestResult {
    use coach_core::workout::{Step, Target};

    let free = Workout::new("Free").step(Step::new(Duration::from_secs(600), Target::FreeRide));
    let modes = [
        RideMode::workout(free.resolve(Watts(200), &Limits::default())?),
        RideMode::slope(GradePercent(0.0)),
    ];
    for tenths in 0..5 {
        let lost_at = 30.0 + 0.2 * f64::from(tenths);
        let firsts: Vec<u64> = modes
            .iter()
            .map(|mode| {
                let shelter = PlayedShelter::new([(lost_at, 0.65), (lost_at + 0.1, 0.0)]);
                let config = in_a_bunch(shelter, true);
                let mut bench = Bench::in_mode(mode.clone(), devices(), Roles::default(), config)?;
                bench.command(RideCommand::Start);
                bench.run(40);
                let lost = (lost_at * 1000.0) as u64;
                let after = |at: u64| at > lost && at < lost + 5000;
                let first = bench
                    .effects
                    .iter()
                    .find(|(at, e)| after(*at) && road(e).is_some());
                Ok(first.ok_or("no road")?.0 - lost)
            })
            .collect::<Outcome<_>>()?;
        assert!(firsts.iter().all(|after| *after <= 600), "{firsts:?}");
    }
    Ok(())
}

/// A harder gear of the bicycle makes the legs turn more slowly and nobody slow down: the wind
/// goes on coming.
#[test]
fn with_real_gears_a_shift_does_not_keep_the_wind_away() -> TestResult {
    for tenths in 0..10 {
        let lost_at = 60.05 + f64::from(tenths) / 10.0;
        let loss = Loss {
            with_gears: false,
            ..LOSS
        };
        let mut bunch = loss.ride(lost_at, lost_at)?;
        bunch.shift_the_bicycle(1.13);
        bunch.until(lost_at + 2.0);
        bunch.shift_the_bicycle(1.13);
        bunch.until(lost_at + 4.5);
        let told = f64::from(bunch.last.ok_or("no road")?.wind_resistance);
        let riding = config().riding;
        let whole = riding.drag_area * riding.air_density;
        assert!(told > whole * 0.95, "{told}");
        assert_bounded(&bunch, lost_at, "two shifts of the bicycle");
    }
    Ok(())
}

/// A trainer that tells no speed, or a wrong one. The bound is held by what its road and the
/// rider's power make of its wheel.
#[test]
fn a_speed_that_is_wrong_or_missing_does_not_undo_the_bound() -> TestResult {
    let speeds = [
        Speedometer::Stuck(0.0),
        Speedometer::Stuck(2.0),
        Speedometer::Silent,
    ];
    let fast = Loss {
        speed: 50.0,
        power: 233.0,
        ..LOSS
    };
    for speedometer in speeds {
        for has_no_cadence in [false, true] {
            for loss in [LOSS, fast] {
                for with_gears in [true, false] {
                    for tenths in 0..10 {
                        let lost_at = 60.05 + f64::from(tenths) / 10.0;
                        let loss = Loss { with_gears, ..loss };
                        let mut bunch = loss.ride(lost_at, 45.0)?;
                        bunch.speedometer = speedometer;
                        bunch.has_no_cadence = has_no_cadence;
                        bunch.until(lost_at + 12.0);
                        let (one, within) = bunch.rises_since(lost_at);
                        // What a rider makes of a road is known less exactly than a speed that
                        // is told.
                        let of = format!("{loss:?} {speedometer:?} {has_no_cadence}");
                        assert!(one < ONE_ORDER * 1.3, "{one} W in one order, {of}");
                        assert!(within < A_SECOND, "{within} W within a second, {of}");
                    }
                }
            }
        }
    }
    Ok(())
}

/// Sensors tell the last cadence for some seconds after the legs have stopped. The power is 0
/// at once, also that of the trainer where it stands in for pedals that are lost.
#[test]
fn a_coast_is_noticed_by_the_power_if_the_cadence_is_late() -> TestResult {
    for are_pedals_lost in [false, true] {
        LOSS.each(|loss, _, lost_at| {
            let mut bunch = loss.ride(lost_at, 45.0)?;
            if are_pedals_lost {
                bunch.bench.lose(PEDALS);
            }
            bunch.until(lost_at - 0.5);
            bunch.keeps_cadence_ms = 2500;
            let before = bunch.told();
            bunch.is_coasting = true;
            bunch.until(lost_at + 1.7);
            let turn = bunch.told();
            bunch.is_coasting = false;
            bunch.until(lost_at + 2.2);
            let after = bunch.told();
            bunch.until(lost_at + 12.0);
            // It was 183 and 231 W, with real gears 242, when only the cadence counted.
            let of = format!("{loss:?}, pedals lost {are_pedals_lost}");
            assert!(turn < before + 45.0, "{before} {turn} {of}");
            assert!(after < turn + ONE_ORDER, "{turn} {after} {of}");
            assert_bounded(&bunch, lost_at - 0.5, &of);
            Ok(())
        })?;
    }
    Ok(())
}

/// The rider pushes harder as the wheel goes, as one does. His watts speed the trainer's wheel
/// up, no faster than its mass allows, and are no reason for the wind to come late: whatever the
/// trainer tells of its speed.
#[test]
fn a_rider_who_surges_gets_the_wind_as_soon_as_one_who_does_not() -> TestResult {
    let speeds = [
        Speedometer::Right,
        Speedometer::Stuck(0.0),
        Speedometer::Stuck(2.0),
        Speedometer::Silent,
    ];
    // It was 5.9, 8.9 and 3.9 s when the speed counted that he would come to in the end.
    let surges = [
        (132.0, 132.0, 0.65, 3.6),
        (132.0, 300.0, 0.65, 3.6),
        (132.0, 450.0, 0.65, 3.6),
        (210.0, 600.0, 0.35, 1.6),
    ];
    for speedometer in speeds {
        // Where nobody tells the speed the wheel is taken to be the fastest that it can be, that of
        // the lightest trainer, and a load as dear as there.
        let is_told = speedometer == Speedometer::Right;
        let later = if is_told { 0.0 } else { 5.0 };
        for (from, to, shelter, most_s) in surges {
            for with_gears in [false, true] {
                // In virtual gears an order is worked out for the speed that he will have when it is
                // there: one order later for him who gains so much.
                let an_order = if with_gears { 1.0 } else { 0.0 };
                let most_s = most_s + later + an_order;
                for tenths in 0..10 {
                    let lost_at = 60.05 + f64::from(tenths) / 10.0;
                    let played = PlayedShelter::new([(lost_at, shelter), (lost_at + 1.0, 0.0)]);
                    let plant = RoadPlantConfig {
                        power: from,
                        ..rider()
                    };
                    let mut bunch = Bunch::new(played, plant, with_gears)?;
                    bunch.until(45.0);
                    // With virtual gears the speed is asked for only without a cadence.
                    bunch.has_no_cadence = with_gears;
                    bunch.speedometer = speedometer;
                    bunch.until(lost_at);
                    bunch.plant.config.power = to;
                    bunch.until(lost_at + 20.0);
                    let of = format!("{from} to {to} W, {speedometer:?}, gears {with_gears}");
                    let (one, within) = bunch.rises_since(lost_at);
                    assert!(one < ONE_ORDER * 1.15, "{one} W in one order, {of}");
                    assert!(within < A_SECOND, "{within} W within a second, {of}");
                    let roads = bunch.roads();
                    let speed = bunch.speed();
                    // In virtual gears a part of it is told as slope at first.
                    let load = |road: &SimulationParameters| {
                        if with_gears {
                            power_at(*road, speed)
                        } else {
                            road.wind_resistance.into()
                        }
                    };
                    let whole = load(&roads.last().ok_or("no road")?.1);
                    let there = roads.iter().find(|(at, road)| {
                        *at as f64 > lost_at * 1000.0 && load(road) > whole * 0.93
                    });
                    let after = there.ok_or("no wind")?.0 as f64 / 1000.0 - lost_at;
                    assert!(after < most_s, "{after} s, {of}");
                }
            }
        }
    }
    Ok(())
}

/// A trainer whose speed stands at 2 m/s, and a cadence under 60: a real gear of 2 m a turn could
/// be, but not with the power that goes into the wheel. It was believed, and an order of 290 W
/// came of it.
#[test]
fn a_speed_that_stands_still_does_not_teach_a_real_gear() -> TestResult {
    for power in [150.0, 210.0, 280.0] {
        let plant = RoadPlantConfig { power, ..rider() };
        let mut bunch = Bunch::new(PlayedShelter::default(), plant, true)?;
        bunch.until(40.0);
        bunch.speedometer = Speedometer::Stuck(2.0);
        bunch.bench.command(RideCommand::AdjustSlope(4.0));
        bunch.until(150.0);
        assert!(
            bunch.plant.cadence().0 < 60.0,
            "{:?}",
            bunch.plant.cadence()
        );
        assert_bounded(&bunch, 40.0, &format!("{power} W"));
        let told = bunch.told();
        assert!((told / bunch.plant.load() - 1.0).abs() < 0.1, "{told}");
    }
    Ok(())
}

/// Real gears and a wheel lost from a deep shelter at second 90 and some tenths, after whatever
/// was before. Until when 93 % of the wind is told, and the most within a second.
fn lost_after(
    plant: RoadPlantConfig,
    trainer: TrainerFigures,
    slope: f32,
    before: impl Fn(&mut Bunch, f64),
) -> Outcome<(f64, f64)> {
    let (mut slowest, mut most) = (0.0_f64, 0.0_f64);
    for tenths in 0..10 {
        let lost_at = 90.05 + f64::from(tenths) / 10.0;
        let played = PlayedShelter::new([(lost_at, 0.65), (lost_at + 0.7, 0.0)]);
        let mut config = in_a_bunch(played, false);
        config.resistance.trainer = trainer;
        let mode = RideMode::slope(GradePercent(slope));
        let mut bunch = Bunch::new(PlayedShelter::default(), plant, false)?;
        bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bunch.bench.command(RideCommand::Start);
        before(&mut bunch, lost_at);
        bunch.until(lost_at);
        bunch.meters = None;
        bunch.until(lost_at + 40.0);
        let roads = bunch.roads();
        let whole = roads.last().ok_or("no road")?.1.wind_resistance;
        let there = roads.iter().find(|(at, road)| {
            *at as f64 > lost_at * 1000.0 && road.wind_resistance > whole * 0.93
        });
        slowest = slowest.max(there.ok_or("no wind")?.0 as f64 / 1000.0 - lost_at);
        most = most.max(bunch.rises_since(lost_at).1);
    }
    Ok((slowest, most))
}

fn with_150_w() -> RoadPlantConfig {
    RoadPlantConfig {
        power: 150.0,
        ..rider()
    }
}

/// A trainer that tells its speed knows it better than anybody can reckon it. Downhill, with
/// more friction than is thought, or after a power meter that read far too much, the reckoned
/// wheel runs away, and the wind came after 8 to 12 s.
#[test]
fn a_true_speed_counts_whatever_is_reckoned() -> TestResult {
    let usual = TrainerFigures::default();
    let plant = with_150_w();
    let stiff = RoadPlantConfig {
        friction: 12.0,
        ..plant
    };
    let reads = |watts: i16, for_s: f64| {
        move |bunch: &mut Bunch, lost_at: f64| {
            bunch.until(lost_at - for_s);
            bunch.meters = Some(Watts(watts));
        }
    };
    let nothing = |_: &mut Bunch, _: f64| {};
    let cases = [
        (
            "nothing special",
            lost_after(plant, usual, 0.0, nothing)?,
            4.0,
        ),
        ("3 % down", lost_after(plant, usual, -3.0, nothing)?, 8.0),
        (
            "the same with friction",
            lost_after(stiff, usual, -3.0, nothing)?,
            4.0,
        ),
        (
            "400 W for a minute",
            lost_after(plant, usual, 0.0, reads(400, 60.0))?,
            4.0,
        ),
        (
            "1500 W four times",
            lost_after(plant, usual, 0.0, reads(1500, 4.0))?,
            4.0,
        ),
    ];
    for (name, (slowest, most), limit) in cases {
        assert!(slowest < limit, "{name}: after {slowest} s");
        assert!(most < A_SECOND, "{name}: {most} W within a second");
    }
    Ok(())
}

/// Up to where a speed is believed that is told too low, and what that costs at 40 km/h: all of
/// the wind within a second, where the bound would let through half of it. From half the speed
/// on the bound holds.
#[test]
fn a_speed_that_is_told_far_too_low_is_not_believed() -> TestResult {
    let usual = TrainerFigures::default();
    for times in [0.3, 0.5, 0.55] {
        let (_, most) = lost_after(with_150_w(), usual, 0.0, |bunch, _| {
            bunch.speedometer = Speedometer::Off(times);
        })?;
        assert!(most < A_SECOND, "{times}: {most} W within a second");
    }
    let (_, most) = lost_after(with_150_w(), usual, 0.0, |bunch, _| {
        bunch.speedometer = Speedometer::Off(0.7);
    })?;
    assert!(
        (180.0..230.0).contains(&most),
        "the price: {most} W within a second"
    );
    Ok(())
}

/// A trainer with a flywheel of 10 kg whose speed cannot be believed, and a rider who surges.
/// With the usual figure one order brings up to 116 W with real gears and 123 with virtual ones,
/// with its own 85 and 94. What comes within a second hardly depends on the figure (some 150 W):
/// so light a wheel changes its speed within the second between two readings.
#[test]
fn a_light_flywheel_is_reckoned_with_if_it_is_known() -> TestResult {
    let light = TrainerFigures {
        flywheel: 10.0,
        ..TrainerFigures::default()
    };
    for with_gears in [false, true] {
        for tenths in 0..10 {
            let lost_at = 60.05 + f64::from(tenths) / 10.0;
            let played = PlayedShelter::new([(lost_at, 0.65), (lost_at + 0.7, 0.0)]);
            let mut config = in_a_bunch(played, with_gears);
            config.resistance.trainer = light;
            let plant = RoadPlantConfig {
                power: 132.0,
                flywheel: 10.0,
                ..rider()
            };
            let mut bunch = Bunch::new(PlayedShelter::default(), plant, with_gears)?;
            let mode = RideMode::slope(GradePercent(0.0));
            bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
            bunch.bench.command(RideCommand::Start);
            bunch.until(40.0);
            bunch.speedometer = Speedometer::Stuck(0.0);
            bunch.has_no_cadence = with_gears;
            bunch.until(lost_at);
            bunch.plant.config.power = 450.0;
            bunch.until(lost_at + 10.0);
            let (one, _) = bunch.rises_since(lost_at);
            assert!(one < 105.0, "{one} W in one order, gears {with_gears}");
        }
    }
    Ok(())
}

/// With real gears the trainer makes the slope for the mass that it assumes, whoever rides. A
/// rider of another weight gets the same roads at the same moments, also from a trainer whose
/// speed cannot be believed, when a wheel is lost where the road goes up.
#[test]
fn with_real_gears_the_riders_weight_does_not_change_the_road() -> TestResult {
    let roads = |mass: f64, meter: Speedometer, after: f64, more: f32| -> Outcome<_> {
        let lost_at = 60.05;
        let played = PlayedShelter::new([(lost_at, 0.65), (lost_at + 0.7, 0.0)]);
        let mut config = in_a_bunch(played, false);
        config.riding.mass = mass;
        // So fast that all of the wind is far more than may come at once.
        let plant = RoadPlantConfig {
            power: 500.0,
            ..rider()
        };
        let mut bunch = Bunch::new(PlayedShelter::default(), plant, false)?;
        let mode = RideMode::slope(GradePercent(2.0));
        bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bunch.bench.command(RideCommand::Start);
        bunch.speedometer = meter;
        bunch.until(lost_at + after);
        bunch.bench.command(RideCommand::AdjustSlope(more));
        bunch.until(lost_at + 15.0);
        Ok(bunch.roads())
    };
    for meter in [Speedometer::Right, Speedometer::Stuck(0.0)] {
        for after in [0.0, 0.5, 1.0, 1.5] {
            // A gentle rise leaves some of the bound to the wind, a steep one nothing.
            for more in [0.1, 0.2, 1.0, 5.0] {
                let usual = roads(80.0, meter, after, more)?;
                assert!(usual.len() > 5);
                for mass in [60.0, 105.0] {
                    let of = format!("{mass} kg, {meter:?}, {more} % after {after} s");
                    assert_eq!(roads(mass, meter, after, more)?, usual, "{of}");
                }
            }
        }
    }
    Ok(())
}
