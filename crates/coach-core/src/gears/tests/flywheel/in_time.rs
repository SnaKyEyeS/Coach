//! What a ride shows of the flywheel, and what is made of it, on a stage of an independent review (2026-12-29).
//!
//! A trainer, a rider and sensors of its own, apart from those of `sim.rs`, `stops.rs`, `wild.rs` and `reviewed.rs`: every
//! sensor tells at its own moment and as often as it does, orders come at a moment of their own, readings are late,
//! smoothed, dropped or wrong, a pedal can stand for both legs. And beside the code of now the learning of before (until
//! readings counted at their own times), so that a ride can be ridden with either in one build.

use super::easier::Chance;
use super::*;

mod figures;
mod held;
mod second;
mod third;

/// In seconds.
const STEP: f64 = 0.01;

// ---- The learning of before ------------------------------------------------------------

/// What a flywheel showed until 2026-12-29, written once more: what he gives counts from the order on that follows its
/// reading, only the last speed but one is looked at and only if it is a second old, and a speed that is not believed does not
/// count. While that was the program the two came to the same in 3,000 of 3,000 rides, orders and all.
#[derive(Debug, Clone, Default)]
struct Before {
    told: Vec<(f64, u64)>,
    given: Vec<(f64, u64)>,
    gives: f64,
    most: Option<f64>,
}

impl Before {
    fn turn(&mut self, speed: f64, at: Instant) {
        if self
            .told
            .last()
            .is_some_and(|last| at.0.saturating_sub(last.1) > 2500)
        {
            self.told.clear();
        }
        self.told.push((speed, at.0));
        self.told
            .retain(|(_, then)| at.0.saturating_sub(*then) <= 12_000);
    }

    fn push(&mut self, power: Option<Watts>, now: Instant) {
        let gains = self
            .told
            .last_chunk::<2>()
            .is_some_and(|[a, b]| b.0 - a.0 > 0.2);
        let power = power.filter(|power| power.0 > 0 || !gains);
        let is_gap = self
            .given
            .last()
            .is_some_and(|last| now.0.saturating_sub(last.1) > 2500);
        if power.is_none() || is_gap {
            self.given.clear();
        }
        let Some(power) = power else { return };
        let gave = core::mem::replace(&mut self.gives, power.as_f64().max(0.0));
        let sum = self.given.last().map_or(0.0, |&(sum, at)| {
            sum + self.gives.max(gave) * now.0.saturating_sub(at) as f64 / 1000.0
        });
        self.given.push((sum, now.0));
        self.given
            .retain(|(_, then)| now.0.saturating_sub(*then) <= 12_000);
        self.learn(now);
    }

    fn learn(&mut self, now: Instant) {
        let [earlier @ .., (to, until), (after, _)] = self.told.as_slice() else {
            return;
        };
        if now.0.saturating_sub(*until) < 1000 {
            return;
        }
        let to = to.min(*after);
        let known = self.given.first().map_or(now.0, |first| first.1);
        for two in earlier.windows(2) {
            let (from, since) = (two[0].0.max(two[1].0), two[1].1);
            let gained = (to * to - from * from) / 2.0 - 0.1 * (to + from);
            if until.saturating_sub(since) > 8000
                || known.saturating_sub(since) > 1000
                || gained < 8.0
            {
                continue;
            }
            let most = self.gave(since as i64, *until as i64) / gained;
            if most >= 2.5 && self.most.is_none_or(|known| most < known) {
                self.most = Some(most);
            }
        }
    }

    fn gave(&self, since: i64, until: i64) -> f64 {
        let shifts = (-2000..=1000).step_by(250);
        shifts
            .map(|shift| self.by(until + shift) - self.by(since + shift))
            .fold(0.0, f64::max)
    }

    fn by(&self, millis: i64) -> f64 {
        let rate = |two: &[(f64, u64)]| (two[1].0 - two[0].0) / (two[1].1 - two[0].1).max(1) as f64;
        let Some(&(first, begins)) = self.given.first() else {
            return 0.0;
        };
        if millis <= begins as i64 {
            let most = self.given.windows(2).map(rate).fold(0.0, f64::max);
            return first - most * (begins as i64 - millis) as f64;
        }
        let within = self.given.windows(2).find(|two| two[1].1 as i64 >= millis);
        within.map_or(self.given.last().map_or(first, |last| last.0), |two| {
            two[0].0 + rate(two) * (millis - two[0].1 as i64) as f64
        })
    }
}

/// What a ride learns with: the code of now, or that of before.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Code {
    Now,
    Before,
    /// Nothing is ever known of the wheel by this ride.
    Nothing,
    /// This ride has shown it to weigh so many kg at most from the first second on, however wrong that is.
    Taught(f64),
}

// ---- A ride ----------------------------------------------------------------------------

#[derive(Debug, Clone, Copy, PartialEq)]
enum Do {
    /// He keeps this cadence with so many watts at most.
    Legs {
        rpm: f64,
        most: f64,
    },
    /// So many watts, whatever the cadence, up to 170 rpm.
    Stamp(f64),
    Rest,
    Pause,
    Resume,
    Shift(i8),
    Slope(f32),
}

/// When a sensor tells: every so many seconds, the first time after so many, and each reading up to so much later. One in
/// so many is dropped, if that is not 0.
#[derive(Debug, Clone, Copy)]
struct Tells {
    every: f64,
    first: f64,
    jitter: f64,
    drops: f64,
}
const EACH_SECOND: Tells = Tells {
    every: 1.0,
    first: 0.0,
    jitter: 0.0,
    drops: 0.0,
};

/// What the trainer says of a wheel that stands.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Standing {
    Zero,
    Nothing,
    /// What it said last.
    Last,
}

/// What the pedals measure.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pedals {
    /// The mean since the last reading.
    Mean,
    /// The last whole turn: 0 until the first one has ended.
    Turns,
    /// One leg, counted twice; it gives such a share of the whole. The mean since the last reading.
    OneLeg(f64),
    /// The same by whole turns.
    OneLegTurns(f64),
    /// The mean of the last turn at any moment, and in the first one of what there is of it: never 0 while he pushes.
    LastTurn,
    /// The last whole turn, from one place of the crank to the same again: he begins anywhere in it.
    FromAnywhere,
    /// The mean of the last second, however long ago the reading before was.
    LastSecond,
    /// The same, and the rest before he began counts as a part of the turn.
    WithTheRest,
}

/// Who tells the cadence.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Cadence {
    /// The pedals, with their power.
    Pedals,
    Nobody,
    /// Another sensor, so many seconds after the pedals' readings, of so many seconds before that.
    Another(f64, f64),
    /// The pedals, but of the last whole turn, while the power is what [`Pedals`] says.
    ByTurns,
}

#[derive(Debug, Clone)]
struct Trip {
    flywheel: f64,
    development: f64,
    gain: f64,
    friction: f64,
    lag: f64,
    speed: Tells,
    pedals: Tells,
    /// The pedals tell when a turn has ended and not by the clock, and every two seconds if none does.
    by_the_turn: bool,
    /// They tell every so many seconds while his legs rest; and from a moment on every so many.
    at_rest: Option<f64>,
    changes: Option<(f64, f64)>,
    /// One in so many of their readings is lost, always the same one, if that is not 0.
    loses: u64,
    /// Orders come once a second, so many seconds after it began; and are answered after so many.
    orders: f64,
    answers: f64,
    /// Seconds by which the speed is late, and the power; the time over which the speed is smoothed.
    late: f64,
    power_late: f64,
    smooth: f64,
    /// So many times the true speed is told, so many times the power.
    tells: f64,
    shows: f64,
    standing: Standing,
    meter: Pedals,
    cadence: Cadence,
    /// From so many seconds on until then the pedals are gone, and the trainer tells what its brake takes.
    stands_in: Option<(f64, f64)>,
    /// By such a share his push rises and falls in every stroke.
    strokes: f64,
    /// Between two moments the trainer's motor pushes the wheel with so many newtons.
    motor: Option<(f64, f64, f64)>,
    /// From so many seconds on until then the told speed is so much more, in m/s.
    jumps: Vec<(f64, f64, f64)>,
    /// Between two moments the trainer goes on telling the speed that it had at the first.
    freezes: Vec<(f64, f64)>,
    does: Vec<(f64, Do)>,
    seconds: f64,
    seed: u64,
}

impl Trip {
    /// Everything as it should be.
    fn new(flywheel: f64) -> Self {
        Self {
            flywheel,
            development: 7.5,
            gain: 1.0,
            friction: 6.0,
            lag: 0.7,
            speed: EACH_SECOND,
            pedals: EACH_SECOND,
            by_the_turn: false,
            at_rest: None,
            changes: None,
            loses: 0,
            orders: 0.1,
            answers: 0.05,
            late: 0.0,
            power_late: 0.0,
            smooth: 0.0,
            tells: 1.0,
            shows: 1.0,
            standing: Standing::Zero,
            meter: Pedals::Mean,
            cadence: Cadence::Pedals,
            stands_in: None,
            strokes: 0.0,
            motor: None,
            jumps: vec![],
            freezes: vec![],
            does: vec![],
            seconds: 0.0,
            seed: 1,
        }
    }
}

/// What came of it.
#[derive(Debug, Clone, Default)]
struct Came {
    /// The most that one order brings until the next, in watts at the true speed of the wheel, and when; the same
    /// for each time that he went off.
    order: f64,
    order_at: f64,
    /// By how much what he has at the wheel's speed is more than by the road of a second before.
    meets: f64,
    meets_at: f64,
    /// By how much what the brake really takes is more than a second before, whatever brought it.
    feels: f64,
    feels_at: f64,
    /// For each time that he went off: when, the largest order, seconds until nine tenths of the load are there (infinite if
    /// he stopped before or they never were), and the longest time against less than a third.
    goes: Vec<Go>,
    work: f64,
    shown: Option<f64>,
    orders: Vec<(u64, SimulationParameters)>,
    /// By how much an order asks for more than it would in the same state with what the learning of before knows, in watts at
    /// a speed from that of the wheel to 25 m/s; and how many times as heavy the wheel is thought to be.
    more: f64,
    heavier: f64,
    /// The same by how much more than with nothing known, and than with the wheel's true weight known.
    over_nothing: f64,
    over_truth: f64,
    /// Ten times a second: the watts that the brake takes of him.
    takes: Vec<f64>,
}

#[derive(Debug, Clone, Copy)]
struct Go {
    at: f64,
    order: f64,
    whole: f64,
    gone: f64,
    free: f64,
}

type Looks = Vec<String>;

#[expect(
    clippy::too_many_lines,
    reason = "one ride, from its beginning to its end"
)]
fn ridden(
    trip: &Trip,
    code: Code,
    memory: Option<f64>,
    compares: bool,
    mut looks: Option<&mut Looks>,
) -> Came {
    let figures = TrainerFigures {
        shown_flywheel: memory,
        ..trainer()
    };
    let start = Instant(5000);
    let mut gears = VirtualGears::new(GearsConfig::default(), figures, riding(), start);
    let mut before = Before::default();
    let mut chance = Chance(trip.seed ^ 0x7a31);
    let nothing = SimulationParameters::default();
    let (mut has, mut had) = (nothing, nothing);
    let mut under_way: Option<(f64, SimulationParameters)> = None;
    let mut does = trip.does.iter().copied().peekable();
    let (mut doing, mut slope, mut paused, mut begins) = (Do::Rest, 0.0_f32, false, true);
    let (mut wheel, mut legs, mut brake, mut gives, mut turns) =
        (0.0_f64, 0.0_f64, trip.friction, 0.0_f64, 0.0_f64);

    let (mut sum, mut sums, mut smoothed) = (0.0, 0, 0.0);
    let (mut turn_sum, mut turn_began, mut turn_told) = (0.0, 0.0, None::<(f64, f64, f64)>);
    let mut speeds: Vec<f64> = Vec::new();
    let mut powers: Vec<(f64, f64)> = Vec::new();
    let mut given: Vec<f64> = Vec::new();
    // What he has given and turned by each moment since he began to push, for a mean of the last turn.
    let mut since_he_pushes: Vec<(f64, f64)> = Vec::new();
    let mut cadences: Vec<f64> = Vec::new();
    let mut other_cadence: Option<(f64, f64)> = None;
    let mut held: Vec<SimulationParameters> = Vec::new();
    let mut felt: Vec<f64> = Vec::new();
    let (mut gone, mut free) = (0.0, 0.0);
    let mut last_told = 0.0;
    let mut last_pedals = 0.0;
    let mut cadence_told = None;
    let mut next = |tells: &Tells, number: u64| {
        let late = chance.between(0.0, tells.jitter.max(1e-9));
        let drops = tells.drops > 0.0 && chance.one_in(tells.drops);
        (tells.first + number as f64 * tells.every + late, drops)
    };
    let (mut speed_no, mut pedal_no) = (0, 0);
    let mut speed_next = next(&trip.speed, 0);
    let mut pedal_next = next(&trip.pedals, 0);
    let mut came = Came::default();
    let of = riding();
    for tick in 0..(trip.seconds / STEP) as usize {
        let time = tick as f64 * STEP;
        let now = Instant(start.0 + (tick * 10) as u64);
        while let Some((_, act)) = does.next_if(|(at, _)| *at <= time) {
            match act {
                Do::Pause => paused = true,
                Do::Resume => (paused, begins) = (false, true),
                Do::Shift(by) => {
                    gears.shift(by);
                }
                Do::Slope(percent) => slope = percent,
                _ => {
                    if doing == Do::Rest && act != Do::Rest {
                        came.goes.push(Go {
                            at: time,
                            order: 0.0,
                            whole: f64::INFINITY,
                            gone: 0.0,
                            free: 0.0,
                        });
                    }
                    doing = act;
                }
            }
        }
        // ---- The trainer and the rider.
        let aim = (trip.gain * force(&has, wheel, 80.0)).max(trip.friction);
        brake += (aim - brake) * STEP / trip.lag;
        let pushes = doing != Do::Rest;
        let drives;
        if pushes && legs <= 0.0 {
            // The next turn of the pedals that measure whole ones begins with him.
            if !matches!(trip.meter, Pedals::FromAnywhere | Pedals::WithTheRest) {
                turns = turns.ceil();
            }
            if trip.meter != Pedals::WithTheRest {
                (turn_sum, turn_began) = (0.0, time);
            }
            since_he_pushes.clear();
        }
        if pushes {
            if legs < wheel - 0.01 {
                legs = (legs + 3.0 * trip.development * STEP).min(wheel);
                (gives, drives) = (0.0, legs >= wheel - 0.01);
            } else {
                drives = true;
                let rpm = wheel / trip.development * 60.0;
                let wants = match doing {
                    Do::Legs { rpm: aims, most } => {
                        (brake * wheel + 11.0 * (aims - rpm)).clamp(3.0, most)
                    }
                    Do::Stamp(most) if rpm < 170.0 => most,
                    _ => 3.0,
                };
                gives += (wants - gives) * (STEP / 0.3).min(1.0);
            }
        } else {
            (legs, gives, drives) = (0.0, 0.0, false);
        }
        let push = if drives {
            let strongest = 120.0 * core::f64::consts::TAU / trip.development;
            let stroke = (turns * 2.0 * core::f64::consts::TAU).cos();
            (gives / wheel.max(0.4)).min(strongest) * (1.0 - trip.strokes * stroke)
        } else {
            0.0
        };
        let power = push * wheel;
        let motor = trip
            .motor
            .filter(|(from, to, _)| (*from..*to).contains(&time))
            .map_or(0.0, |(.., newtons)| newtons);
        wheel = (wheel + (push + motor - brake) / trip.flywheel * STEP).max(0.0);
        if drives {
            legs = wheel;
        }
        // One leg pushes in the first half of a turn, the other in the second.
        let counted = match trip.meter {
            Pedals::OneLeg(share) | Pedals::OneLegTurns(share) if turns.fract() < 0.5 => {
                4.0 * share * power
            }
            Pedals::OneLeg(_) | Pedals::OneLegTurns(_) => 0.0,
            _ => power,
        };
        let whole_turns = turns.floor();
        turns += legs / trip.development * STEP;
        (sum, sums) = (sum + counted, sums + 1);
        given.push(counted);
        turn_sum += counted * STEP;
        let has_turned = turns.floor() > whole_turns;
        if has_turned {
            let long = (time - turn_began).max(STEP);
            turn_told = Some((turn_sum / long, 60.0 / long, time));
            (turn_sum, turn_began) = (0.0, time);
        }
        let (gave, _) = since_he_pushes.last().copied().unwrap_or_default();
        if pushes {
            since_he_pushes.push((gave + counted * STEP, turns));
        }
        cadences.push(legs / trip.development * 60.0);
        smoothed += (wheel - smoothed) * (STEP / trip.smooth.max(STEP)).min(1.0);
        speeds.push(smoothed);
        // ---- What he meets.
        let watts = |road: &SimulationParameters| trip.gain * force(road, wheel, 80.0) * wheel;
        let takes = if drives { brake * wheel } else { 0.0 };
        held.push(has);
        if tick % 10 == 0 {
            came.takes.push(takes);
        }
        felt.push(brake * wheel);
        let times = gears.status().gear.ratio() * 2.136 / trip.development;
        let bicycle = of.mass * 9.81 * (f64::from(slope) / 100.0 + of.rolling_resistance)
            + 0.5 * of.drag_area * of.air_density * (times * wheel).powi(2);
        let whole = (bicycle * times * wheel).max(0.0);
        if drives {
            let brings = watts(&has) - watts(&had);
            if brings > came.order {
                (came.order, came.order_at) = (brings, time);
            }
            let more = watts(&has) - watts(&held[tick.saturating_sub(100)]);
            if more > came.meets {
                (came.meets, came.meets_at) = (more, time);
            }
            let more = takes - felt[tick.saturating_sub(100)];
            if more > came.feels {
                (came.feels, came.feels_at) = (more, time);
            }
            came.work += takes * STEP;
            let strongest = match doing {
                Do::Legs { most, .. } | Do::Stamp(most) => most,
                _ => 0.0,
            };
            if let Some(go) = came.goes.last_mut() {
                go.order = go.order.max(brings);
                let could = whole.min(strongest);
                if time - go.at > 0.3 && wheel > 3.0 && could > 40.0 && watts(&has) >= 0.9 * could {
                    go.whole = go.whole.min(time - go.at);
                }
                let could = whole.min(gives);
                let is_little = !paused && could > 40.0 && takes < 0.33 * could;
                gone = if is_little { gone + STEP } else { 0.0 };
                go.gone = go.gone.max(gone);
                // Next to nothing at all: what the trainer takes by itself.
                let is_free = !paused && whole > 60.0 && takes < 1.3 * trip.friction * wheel;
                free = if is_free { free + STEP } else { 0.0 };
                go.free = go.free.max(free);
            }
        } else {
            (gone, free) = (0.0, 0.0);
        }
        // ---- The sensors.
        if time >= speed_next.0 {
            let is_dropped = speed_next.1;
            speed_no += 1;
            speed_next = next(&trip.speed, speed_no);
            let mut frozen = trip.freezes.iter();
            let frozen = frozen.find(|(from, to)| (*from..*to).contains(&time));
            let of = frozen.map_or(tick, |(from, _)| (from * 100.0) as usize);
            let speed = speeds[of.min(tick).saturating_sub((trip.late * 100.0) as usize)];
            let off = trip
                .jumps
                .iter()
                .filter(|(from, to, _)| (*from..*to).contains(&time));
            let off: f64 = off.map(|jump| jump.2).sum();
            let speed = ((trip.tells * speed + off).max(0.0) * 360.0).round() / 360.0;
            let stands = speed < 0.05;
            let told = match trip.standing {
                Standing::Nothing if stands => None,
                Standing::Last if stands => Some(last_told),
                _ => Some(speed),
            };
            if let Some(speed) = told.filter(|_| !is_dropped) {
                last_told = speed;
                gears.trainer_speed(MetresPerSecond(speed as f32), now);
                let speed = f64::from(speed as f32);
                if gears.wheel.stands_the_test(speed) {
                    before.turn(speed, now);
                }
            }
        }
        if trip.by_the_turn {
            let is_due = has_turned || time - last_pedals >= 2.0;
            pedal_next.0 = if is_due { time } else { f64::INFINITY };
        }
        if time >= pedal_next.0 {
            last_pedals = time;
            pedal_no += 1;
            let is_dropped = pedal_next.1 || (trip.loses > 0 && pedal_no % trip.loses == 0);
            pedal_next = next(&trip.pedals, pedal_no);
            if trip.at_rest.is_some() || trip.changes.is_some() {
                let changed = trip.changes.filter(|(from, _)| time >= *from);
                let every = trip.at_rest.filter(|_| !pushes);
                let every = every.or(changed.map(|(_, every)| every));
                pedal_next.0 = time + every.unwrap_or(trip.pedals.every);
            }
            let (watts, rpm) = if matches!(trip.meter, Pedals::Turns | Pedals::OneLegTurns(_)) {
                let of_now = turn_told.filter(|(.., at)| time - at < 2.0);
                of_now.map_or((0.0, 0.0), |(watts, rpm, _)| (watts, rpm))
            } else {
                (sum / f64::from(sums.max(1)), legs / trip.development * 60.0)
            };
            let of_last_turn = || {
                let of_now = turn_told.filter(|(.., at)| time - at < 2.0);
                of_now.map_or((0.0, 0.0), |(watts, rpm, _)| (watts, rpm))
            };
            let (watts, rpm) = match trip.meter {
                Pedals::FromAnywhere | Pedals::WithTheRest => of_last_turn(),
                Pedals::LastTurn if pushes => {
                    let all = since_he_pushes.as_slice();
                    let (gave, turned) = all.last().copied().unwrap_or_default();
                    let first = all.partition_point(|(_, turns)| *turns < turned - 1.0);
                    let long = (all.len() - first).max(1) as f64 * STEP;
                    let before = first.checked_sub(1).map_or(0.0, |before| all[before].0);
                    ((gave - before) / long, rpm)
                }
                Pedals::LastTurn => (0.0, 0.0),
                Pedals::LastSecond => {
                    let first = given.len().saturating_sub(100);
                    let of = &given[first..];
                    (of.iter().sum::<f64>() / of.len().max(1) as f64, rpm)
                }
                _ => (watts, rpm),
            };
            let rpm = if trip.cadence == Cadence::ByTurns {
                of_last_turn().1
            } else {
                rpm
            };
            let is_gone = trip
                .stands_in
                .is_some_and(|(from, to)| (from..to).contains(&time));
            let watts = if is_gone { brake * wheel } else { watts };
            (sum, sums) = (0.0, 0);
            powers.push((watts, rpm));
            let late = (trip.power_late / trip.pedals.every).round() as usize;
            let (watts, rpm) = powers[powers.len().saturating_sub(1 + late)];
            if let Cadence::Another(after, late) = trip.cadence {
                let of = tick.saturating_sub((late * 100.0) as usize);
                other_cadence = Some((time + after, cadences[of]));
            }
            if !is_dropped {
                if matches!(trip.cadence, Cadence::Pedals | Cadence::ByTurns) {
                    cadence_told = Some(rpm);
                    gears.cadence(Rpm(rpm.round() as f32), now);
                }
                gears.effort(Watts::rounded(trip.shows * watts), now);
                gears.power(Watts::rounded(trip.shows * watts), now);
            }
        }
        if let Some((_, rpm)) = other_cadence.take_if(|(at, _)| *at <= time) {
            cadence_told = Some(rpm);
            gears.cadence(Rpm(rpm.round() as f32), now);
        }
        if let Some((_, order)) = under_way.take_if(|(at, _)| *at <= time) {
            gears.road_taken();
            had = core::mem::replace(&mut has, order);
        }
        // ---- The app, once a second.
        if tick % 100 != (trip.orders * 100.0).round() as usize {
            continue;
        }
        let power = gears.legs.power(now);
        before.push(power, now);
        if code != Code::Now {
            let mut known = Flywheel::new(&figures);
            if let Some(most) = before.most.filter(|_| code == Code::Before) {
                known = Flywheel::shown(&figures, most);
            }
            if let Code::Taught(most) = code {
                known = Flywheel::shown(&figures, most);
            }
            gears.flywheel = known;
        }
        if paused {
            gears.let_go();
            gears.roll_on(now);
            (has, had, under_way) = (nothing, nothing, None);
            continue;
        }
        let load = alone(slope);
        let begun = core::mem::take(&mut begins);
        if begun {
            gears.begin(load, MetresPerSecond(0.0), now);
        }
        let on = Riding {
            load,
            is_light: begun
                || (trip.cadence != Cadence::Nobody && cadence_told.is_none_or(|rpm| rpm <= 0.0)),
            is_pending: under_way.is_some(),
        };
        let other = (compares && matches!(code, Code::Now | Code::Taught(_))).then(|| {
            let mut other = gears.clone();
            other.flywheel = before.most.map_or_else(
                || Flywheel::new(&figures),
                |most| Flywheel::shown(&figures, most),
            );
            let order = other.road(on, now);
            let legs = other.legs.cadence(now).map(|rpm| other.wheel_speed(rpm));
            (order, other.wheel_that_runs(now).max(legs.unwrap_or(0.0)))
        });
        let others = compares.then(|| {
            [None, Some(trip.flywheel)].map(|known| {
                let mut other = gears.clone();
                other.flywheel = known.map_or_else(
                    || Flywheel::new(&figures),
                    |most| Flywheel::shown(&figures, most),
                );
                other.road(on, now)
            })
        });
        let order = gears.road(on, now);
        if let Some((other, runs)) = other {
            for part in 0..=12 {
                let speed = runs + (25.0 - runs).max(0.0) * f64::from(part) / 12.0;
                let steps = a_step(80.0) + 0.0051 * speed.powi(2);
                if let Some([nothing, truth]) = others {
                    let more = |than: &SimulationParameters| {
                        (force(&order, speed, 80.0) - force(than, speed, 80.0) - steps) * speed
                    };
                    came.over_nothing = came.over_nothing.max(more(&nothing));
                    came.over_truth = came.over_truth.max(more(&truth));
                }
                let more = force(&order, speed, 80.0) - force(&other, speed, 80.0) - steps;
                came.more = came.more.max(more * speed);
            }
            let known = gears.flywheel.at_most().unwrap_or(f64::INFINITY);
            if let Some(most) = before.most {
                came.heavier = came.heavier.max(known.min(62.0) / most.min(62.0));
            }
        }
        came.orders.push((now.0, order));
        under_way = Some((time + trip.answers, order));
        if let Some(looks) = looks.as_deref_mut() {
            looks.push(format!(
                "{time:6.2} wheel {wheel:5.2} told {:?} believed {:?} rpm {:4.0} gives {gives:4.0} told {:?} W | {:6.2} % wind {:4.2} | takes {:4.0} of {whole:4.0} | shown {:?} dev {:.2}",
                gears.wheel.told_now(now).map(|v| (v * 100.0).round() / 100.0),
                gears.wheel.believed(now).is_some(),
                legs / trip.development * 60.0,
                gears.legs.power(now).map(|w| w.0),
                order.grade.0,
                order.wind_resistance,
                watts(&has),
                gears.flywheel.at_most().map(|kg| (kg * 10.0).round() / 10.0),
                gears.development(),
            ));
        }
    }
    came.shown = match code {
        Code::Now => gears.flywheel.at_most(),
        Code::Before => before.most,
        Code::Nothing => None,
        Code::Taught(most) => Some(most),
    };
    came
}
