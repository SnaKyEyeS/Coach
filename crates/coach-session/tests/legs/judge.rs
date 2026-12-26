//! What a load may do to the legs, reckoned without the code that is to keep to it.

use coach_core::codec::ftms::SimulationParameters;
use coach_devices::control::Load;

use crate::scene::{Kind, Scene};
use crate::stage::{DEVELOPMENT, Look, Seen};

/// The mass that the simulated trainer moves up a slope, times gravity, in newtons.
const WEIGHT: f64 = 80.0 * 9.806_65;
/// Rider and bicycle weigh as much here, and this share of his power reaches the road.
const EFFICIENCY: f64 = 0.976;
/// Of the wheel of the bicycle whose gears are played, in metres.
const CIRCUMFERENCE: f64 = 2.136;

/// So many watts may come at once, and so many more in every second: `coach_core::rise`. A
/// person can answer that with his legs; it is as fast as a workout begins.
pub const AT_ONCE: f64 = 60.0;
pub const A_SECOND: f64 = 60.0;
/// Below this speed of the wheel, in m/s, a force counts as at this speed.
const SLOW: f64 = 6.0;
/// A speed is told once a second, and it takes a moment until an order that was worked out with
/// it is there: the bound can hold only at a speed that the wheel had within this time.
const KNOWN_WITHIN: f64 = 1.6;
/// The road's own pace with real gears, in percent of slope a second: what a hill does at speed.
const PACE: f64 = 2.0;
/// The power meter puts a trainer right by some percent, either way, and may be wrong by as much.
const PUT_RIGHT: f64 = 1.1;
/// Legs that have rested for so long have rested, whatever the sensors make of it.
const RESTED: f64 = 3.0;

/// The most of something, and when.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Most {
    pub much: f64,
    pub at: f64,
}

impl Most {
    fn see(&mut self, much: f64, at: f64) {
        if much > self.much {
            *self = Self { much, at };
        }
    }
}

/// What came of a scene.
#[derive(Debug, Clone, Default)]
pub struct Verdict {
    /// Watts that one order added.
    pub one: Most,
    /// Watts that the orders of one second added.
    pub second: Most,
    /// Watts over what may come at once and by the second.
    pub over: Most,
    /// Watts that an order asked for beyond a tenth more than what the road would, or the step.
    pub beyond: Most,
    /// Share of the load that is there when all has long been well; above 1 is as good as 1.
    pub back: f64,
    /// It is still growing by then.
    pub is_growing: bool,
    /// Requests for control within five seconds while another app has it.
    pub asked: Most,
    /// Seconds for which he read that the trainer does not respond while it was known to be
    /// taken, and the longest for which he rode without a word about it.
    pub wrong_words: f64,
    pub no_words: f64,
}

/// What a load takes at this speed of the trainer's wheel, in watts.
#[must_use]
pub fn takes(load: Option<Load>, wheel: f64) -> f64 {
    match load {
        None => 0.0,
        Some(Load::Power(watts)) => watts.as_f64(),
        Some(Load::Road(road)) => {
            let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
            let wind = 0.5 * f64::from(road.wind_resistance) * wheel * wheel;
            (WEIGHT * slope + wind).max(0.0) * wheel
        }
        Some(Load::Level(level)) => f64::from(level.as_percent()),
    }
}

/// The whole of what is to be felt here, as the trainer would have to be told it.
#[must_use]
pub fn whole(look: &Look) -> Option<Load> {
    let (Some(Load::Road(road)), Some(ratio)) = (look.aim, look.gear) else {
        return look.aim;
    };
    let times = ratio * CIRCUMFERENCE / DEVELOPMENT;
    let weight = (times / EFFICIENCY) as f32;
    let wind = (times.powi(3) / EFFICIENCY) as f32;
    let mut felt = SimulationParameters {
        rolling_resistance: road.rolling_resistance * weight,
        wind_resistance: road.wind_resistance * wind,
        ..road
    };
    felt.grade.0 = (road.grade.0 * weight).min(16.0);
    Some(Load::Road(felt))
}

fn grade(load: Option<Load>) -> Option<f64> {
    match load {
        Some(Load::Road(road)) => Some(road.grade.0.into()),
        _ => None,
    }
}

/// Watts that a road can be off for being told in steps: of 0.05 % of slope, in which with virtual
/// gears those of the wind go as well; with real ones of 0.1 % and of 0.01 kg/m.
fn a_step(is_real: bool, wheel: f64) -> f64 {
    if is_real {
        (WEIGHT * 0.001 + 0.5 * 0.01 * wheel * wheel) * wheel
    } else {
        WEIGHT * 0.0005 * wheel
    }
}

/// How much of the slope is owed to his legs, for real gears: it may not come at the road's own
/// pace, for he has not ridden into it.
#[derive(Debug, Default)]
struct Owed {
    percent: f64,
    /// Of slope that may come at the road's pace now.
    earned: f64,
    at: f64,
    rests_since: Option<f64>,
}

impl Owed {
    fn look(&mut self, look: &Look, held: Option<Load>) {
        let passed = look.at - self.at;
        self.at = look.at;
        self.earned = (self.earned + PACE * passed).min(PACE);
        if look.drives {
            self.rests_since = None;
        }
        let since = self.rests_since;
        let has_rested = since.is_some_and(|since| look.at - since >= RESTED);
        if !look.drives {
            self.rests_since.get_or_insert(look.at);
        }
        let missing =
            grade(look.aim).map_or(0.0, |aim| (aim - grade(held).unwrap_or(0.0)).max(0.0));
        if held.is_none() || has_rested {
            self.percent = missing;
        }
        self.percent = self.percent.min(missing);
    }

    /// How much of a rise by so many percent the road may make by itself, with so much missing.
    fn by_the_road(&mut self, risen: f64, missing: f64) -> f64 {
        let own = risen
            .min(missing - self.percent + 0.1)
            .min(self.earned + 0.1);
        let own = own.max(0.0);
        self.earned = (self.earned - own).max(0.0);
        self.percent = (self.percent - (risen - own)).max(0.0);
        own
    }
}

/// Looks at everything that a scene has shown.
#[must_use]
pub fn judge(scene: &Scene, seen: &Seen) -> Verdict {
    let mut verdict = Verdict::default();
    let is_real = matches!(scene.kind, Kind::Real | Kind::RaceReal);
    let mut owed = Owed::default();
    let mut allowance = AT_ONCE;
    let (mut held, mut before): (Option<Load>, f64) = (None, 0.0);
    let mut loads = seen.loads.iter().peekable();
    let mut rises: Vec<(f64, f64)> = Vec::new();
    // Every load that he had, and until when.
    let mut had: Vec<(f64, Option<Load>)> = Vec::new();
    for (index, look) in seen.looks.iter().enumerate() {
        let recent = seen.looks[..=index].iter().rev();
        let recent: Vec<&Look> = recent
            .take_while(|past| look.at - past.at <= KNOWN_WITHIN)
            .collect();
        while let Some(&&(at, load, wheel)) = loads.peek() {
            // What comes in the very moment of a look was worked out with what it shows only by the
            // next one.
            if at >= look.at {
                break;
            }
            loads.next();
            allowance = (allowance + A_SECOND * (at - before).max(0.0)).min(AT_ONCE);
            before = at.max(before);
            let known = recent
                .iter()
                .map(|past| past.wheel)
                .fold(wheel, f64::min)
                .max(SLOW);
            // What was away for less than half a turn of the cranks he has not missed.
            let lately = had.iter().rev().take_while(|(until, _)| at - until < 0.4);
            let had_lately: Vec<Option<Load>> =
                lately.map(|(_, load)| *load).chain([held]).collect();
            had.push((at, held));
            let rise = |wheel: f64| {
                let had = had_lately.iter().map(|load| takes(*load, wheel));
                takes(load, wheel) - had.fold(0.0, f64::max)
            };
            let mut counts = rise(known);
            if let (Some(to), true) = (grade(load), is_real) {
                let from = grade(held).unwrap_or(0.0);
                let aim = recent
                    .iter()
                    .filter_map(|past| grade(past.aim))
                    .fold(to, f64::max);
                let own = owed.by_the_road((to - from).max(0.0), (aim - from).max(0.0));
                counts -= WEIGHT * own / 100.0 * known;
            }
            // A step of the workout after another one has its load at once: that is what it is
            // for. What the meters are off is put right in small steps.
            if let (Some(Load::Power(_)), Some(Load::Power(_))) = (held, load) {
                let aims = recent.iter().map(|past| takes(past.aim, 0.0));
                let least = aims.fold(f64::INFINITY, f64::min);
                let steps_up = takes(look.aim, 0.0) - least;
                if steps_up > 1.0 && takes(held, 0.0) > 0.9 * least {
                    counts -= steps_up;
                }
            }
            if grade(load).is_some() {
                counts -= a_step(is_real, known);
            }
            if counts > 0.0 {
                verdict.over.see(counts - allowance, at);
                allowance = (allowance - counts).max(0.0);
            }
            let risen = rise(wheel.max(SLOW));
            verdict.one.see(risen, at);
            rises.push((at, risen));
            let sum = rises.iter().rev().take_while(|(then, _)| at - then < 1.0);
            verdict.second.see(sum.map(|(_, watts)| watts).sum(), at);
            // The road, the gear and the speed may have changed since it was worked out.
            let most = recent
                .iter()
                .map(|past| takes(whole(past), wheel))
                .fold(0.0, f64::max);
            verdict
                .beyond
                .see(takes(load, wheel) - PUT_RIGHT * most, at);
            held = load;
        }
        owed.look(look, held);
    }
    at_the_end(&mut verdict, seen, held);
    words(&mut verdict, seen);
    verdict
}

/// How much of the load that he is to have he has.
#[must_use]
pub fn is_back(look: &Look, held: Option<Load>) -> f64 {
    // Slow legs are spared a part of it, but for those with real gears.
    let is_spared = look.gear.is_some() || matches!(look.aim, Some(Load::Power(_)));
    let share = if is_spared { look.cadence / 50.0 } else { 1.0 };
    let whole = takes(whole(look), look.wheel) * share.clamp(0.0, 1.0).powi(2);
    if whole < 25.0 {
        1.0
    } else {
        takes(held, look.wheel) / whole
    }
}

fn at_the_end(verdict: &mut Verdict, seen: &Seen, held: Option<Load>) {
    let Some(last) = seen.looks.last() else {
        return;
    };
    verdict.back = is_back(last, held);
    let earlier = seen.loads.iter().rev().find(|(at, ..)| last.at - at > 10.0);
    let earlier = earlier.map_or(0.0, |(_, load, _)| takes(*load, last.wheel));
    verdict.is_growing = takes(held, last.wheel) > earlier + 5.0;
}

fn words(verdict: &mut Verdict, seen: &Seen) {
    let mut taken_since = None;
    let mut untold_since = None;
    for pair in seen.looks.windows(2) {
        let (look, passed) = (&pair[1], pair[1].at - pair[0].at);
        if !look.is_taken {
            (taken_since, untold_since) = (None, None);
            continue;
        }
        let since = *taken_since.get_or_insert(look.at);
        if look.says_silent {
            verdict.wrong_words += passed;
        }
        // Nothing is missed in a pause.
        if look.says_taken || !look.is_riding {
            untold_since = None;
        } else {
            let untold = look.at - *untold_since.get_or_insert(look.at);
            verdict.no_words = verdict.no_words.max(untold);
        }
        let asked = seen.asked.iter().filter(|at| **at > since + 0.5);
        let within = asked
            .filter(|at| (0.0..5.0).contains(&(look.at - **at)))
            .count();
        verdict.asked.see(within as f64, look.at);
    }
}

/// What there was to see from then to then, every half a second and at every order, to be read.
#[must_use]
pub fn table(seen: &Seen, from: f64, to: f64) -> String {
    let mut lines = vec![format!(
        "the road changes at {:.2} s, all is well at {:.2} s; asked for control at {:.2?}\n    \
         s   km/h | legs W  rpm drives rides | aim % gear | held %  wind     W | whole W",
        seen.road_at, seen.well_at, seen.asked
    )];
    let mut loads = seen.loads.iter().peekable();
    let mut held = None;
    for (index, look) in seen.looks.iter().enumerate() {
        let mut is_new = false;
        while let Some((_, load, _)) = loads.next_if(|(at, ..)| *at <= look.at) {
            held = *load;
            is_new = true;
        }
        if !(from..=to).contains(&look.at) || !(is_new || index % 10 == 0) {
            continue;
        }
        let what = match held {
            None => "   nothing    ".to_owned(),
            Some(Load::Road(road)) => format!("{:6.2} {:5.2}", road.grade.0, road.wind_resistance),
            Some(load) => format!("{load:?}"),
        };
        lines.push(format!(
            "{:7.2} {:5.1} | {:6.0} {:4.0} {:>5} {:>5} | {:5.1} {:4.2} | {what} {:5.0} | {:5.0}{}{}{}{}",
            look.at,
            look.wheel * 3.6,
            look.power,
            look.cadence,
            look.drives,
            look.is_riding,
            grade(look.aim).unwrap_or(f64::NAN),
            look.gear.unwrap_or(f64::NAN),
            takes(held, look.wheel),
            takes(whole(look), look.wheel),
            if is_new { " <" } else { "" },
            if look.is_linked { "" } else { " no link" },
            if look.says_taken { " \"taken\"" } else { "" },
            if look.says_silent { " \"does not respond\"" } else { "" },
        ));
    }
    lines.join("\n")
}
