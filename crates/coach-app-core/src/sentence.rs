//! A workout in a sentence, for a card that has no room for its steps:
//! "3 × 12 min at 167–175 W with 5 min easy between".
//!
//! Only what the workout is about is told: its hardest parts, and long ones without a
//! target. Warm-up, recovery and cool-down are left out.

use std::time::Duration;

use coach_core::units::Watts;
use coach_core::workout::{Node, PowerUnit, Repeat, Step, Target};

use crate::preview::target as target_text;
use crate::view::format::length;

/// A part counts as one of the hardest from this share of the very hardest on.
const HARD: f64 = 0.9;
/// A step of a repeat is a rest up to this share of the work before it.
const EASY: f64 = 0.75;
/// A stretch without a target is worth telling from here on.
const LONG: Duration = Duration::from_secs(300);
/// Steps of equal length that rise one after the other are a staircase from so many on.
const STAIRS: usize = 4;
/// Most parts that are told.
const MOST_PARTS: usize = 3;

/// The rider's side of it.
#[derive(Clone, Copy)]
struct Teller {
    ftp: Option<Watts>,
    intensity: u16,
}

/// A piece of the workout that is told as one.
enum Part<'a> {
    One(&'a Node),
    Stairs(&'a [Node]),
}

/// The workout with these steps; empty if it has none.
pub(crate) fn of(nodes: &[Node], ftp: Option<Watts>, intensity: u16) -> String {
    let teller = Teller { ftp, intensity };
    let nodes = without_ends(nodes);
    let parts = parts(nodes);
    let hardest = nodes
        .iter()
        .filter_map(|node| teller.effort(node))
        .fold(0.0, f64::max);
    let mut told: Vec<String> = parts
        .iter()
        .filter(|part| teller.is_main(part, hardest))
        .map(|part| teller.part(part))
        .collect();
    let more = told.len().saturating_sub(MOST_PARTS);
    told.truncate(MOST_PARTS);
    let mut sentence = told.join(", then ");
    if more > 0 {
        sentence += ", and more";
    }
    sentence
}

/// Without a ramp at the beginning and one at the end: they lead into the workout and
/// out of it, even if the rest is hardly harder.
fn without_ends(nodes: &[Node]) -> &[Node] {
    let is_ramp =
        |node: &Node| step(node).is_some_and(|step| matches!(step.target, Target::Ramp { .. }));
    match nodes {
        [first, rest @ ..] if !rest.is_empty() && is_ramp(first) => match rest {
            [middle @ .., last] if !middle.is_empty() && is_ramp(last) => middle,
            rest => rest,
        },
        [rest @ .., last] if !rest.is_empty() && is_ramp(last) => rest,
        nodes => nodes,
    }
}

fn step(node: &Node) -> Option<&Step> {
    match node {
        Node::Step(step) => Some(step),
        Node::Repeat(_) => None,
    }
}

fn duration(node: &Node) -> Duration {
    match node {
        Node::Step(step) => step.duration,
        Node::Repeat(repeat) => {
            let once: Duration = repeat.steps.iter().map(duration).sum();
            once.saturating_mul(repeat.times)
        }
    }
}

/// Cuts the workout into what is told as one.
fn parts(nodes: &[Node]) -> Vec<Part<'_>> {
    let rises = |pair: &[Node]| {
        let steady = |node| match step(node).map(|step| (step.duration, step.target)) {
            Some((duration, Target::Steady { value, unit })) => Some((duration, value, unit)),
            _ => None,
        };
        let (Some(low), Some(high)) = (steady(&pair[0]), steady(&pair[1])) else {
            return false;
        };
        (low.0, low.2) == (high.0, high.2) && low.1 < high.1
    };
    let mut parts = Vec::new();
    let mut rest = nodes;
    while !rest.is_empty() {
        let stairs = rest.windows(2).take_while(|pair| rises(pair)).count() + 1;
        let (part, after) = if stairs >= STAIRS {
            let (stairs, after) = rest.split_at(stairs);
            (Part::Stairs(stairs), after)
        } else {
            (Part::One(&rest[0]), &rest[1..])
        };
        parts.push(part);
        rest = after;
    }
    parts
}

impl Teller {
    /// How hard the hardest step of it is, in percent of FTP; none without a target.
    fn effort(self, node: &Node) -> Option<f64> {
        match node {
            Node::Repeat(repeat) => {
                let efforts = repeat.steps.iter().filter_map(|node| self.effort(node));
                efforts.reduce(f64::max)
            }
            Node::Step(step) => {
                let (middle, unit) = match step.target {
                    Target::Steady { value, unit } => (value, unit),
                    Target::Range { low, high, unit } => (f64::midpoint(low, high), unit),
                    Target::Ramp { from, to, unit } => (f64::midpoint(from, to), unit),
                    Target::FreeRide => return None,
                };
                Some(match (unit, self.ftp) {
                    (PowerUnit::Watts, Some(ftp)) => middle / ftp.as_f64() * 100.0,
                    // Among themselves, watts compare as well.
                    _ => middle,
                })
            }
        }
    }

    fn is_main(self, part: &Part<'_>, hardest: f64) -> bool {
        let is_hard = |node| {
            let effort = self.effort(node);
            effort.is_some_and(|effort| effort >= hardest * HARD)
        };
        match part {
            Part::Stairs(steps) => steps.iter().any(is_hard),
            Part::One(node) => is_hard(node) || is_open(node),
        }
    }

    fn part(self, part: &Part<'_>) -> String {
        match part {
            Part::One(node) => self.node(node),
            Part::Stairs(steps) => {
                let ends = steps.first().zip(steps.last());
                let ends = ends.and_then(|(low, high)| Some((step(low)?, step(high)?)));
                let Some((low, high)) = ends else {
                    return String::new();
                };
                let target = |step: &Step| target_text(step.target, self.ftp, self.intensity);
                let (count, once) = (steps.len(), length(low.duration));
                format!(
                    "{count} × {once} rising from {} to {}",
                    target(low),
                    target(high)
                )
            }
        }
    }

    fn node(self, node: &Node) -> String {
        match node {
            Node::Step(step) => self.step(step),
            Node::Repeat(repeat) => self.repeat(repeat),
        }
    }

    fn step(self, step: &Step) -> String {
        let once = length(step.duration);
        let target = target_text(step.target, self.ftp, self.intensity);
        match step.target {
            Target::FreeRide => format!("{once} at the power you choose"),
            Target::Ramp { .. } => format!("{once} from {}", target.replace(" → ", " to ")),
            Target::Steady { .. } | Target::Range { .. } => format!("{once} at {target}"),
        }
    }

    fn repeat(self, repeat: &Repeat) -> String {
        let times = repeat.times;
        match &repeat.steps[..] {
            [only] => format!("{times} × {}", self.node(only)),
            [work, rest] if self.is_rest(rest, work) => {
                let rest = length(duration(rest));
                format!("{times} × {} with {rest} easy between", self.node(work))
            }
            steps => {
                let steps: Vec<String> = steps.iter().map(|node| self.node(node)).collect();
                format!("{times} × ({})", steps.join(", "))
            }
        }
    }

    fn is_rest(self, rest: &Node, work: &Node) -> bool {
        let (Some(rest), Some(work)) = (step(rest), self.effort(work)) else {
            return false;
        };
        self.effort(&Node::Step(rest.clone()))
            .is_some_and(|rest| rest <= work * EASY)
    }
}

/// Whether it has a long stretch without a target.
fn is_open(node: &Node) -> bool {
    match node {
        Node::Step(step) => step.target == Target::FreeRide && step.duration >= LONG,
        Node::Repeat(repeat) => repeat.steps.iter().any(is_open),
    }
}

#[cfg(test)]
mod tests {
    use coach_core::workout::Workout;

    use super::*;
    use crate::ftp_test::FtpProtocol;

    fn step(seconds: u64, target: Target) -> Step {
        Step::new(Duration::from_secs(seconds), target)
    }

    fn told(workout: &Workout) -> String {
        of(&workout.steps, Some(Watts(190)), 100)
    }

    #[test]
    fn only_what_it_is_about_is_told() {
        let easy = step(300, Target::percent(50.0));
        let warm_up = step(720, Target::percent_ramp(50.0, 71.0));
        let sweet_spot = Workout::new("Sweet spot")
            .step(warm_up.clone())
            .repeat(
                3,
                &[step(720, Target::percent_range(88.0, 92.0)), easy.clone()],
            )
            .step(easy.clone());
        assert_eq!(
            told(&sweet_spot),
            "3 × 12 min at 167–175 W with 5 min easy between"
        );
        assert_eq!(
            of(&sweet_spot.steps, None, 100),
            "3 × 12 min at 88–92 % FTP with 5 min easy between"
        );
        let endurance = Workout::new("e")
            .step(warm_up.clone())
            .step(step(3600, Target::percent(65.0)))
            .step(easy.clone());
        assert_eq!(told(&endurance), "1 h 00 at 124 W");
        let over_under = Workout::new("ou").step(warm_up).repeat(
            4,
            &[
                step(120, Target::percent(95.0)),
                step(60, Target::percent(105.0)),
                easy,
            ],
        );
        assert_eq!(
            told(&over_under),
            "4 × (2 min at 181 W, 1 min at 200 W, 5 min at 95 W)"
        );
        assert_eq!(told(&Workout::new("nothing")), "");
        let open = Workout::new("o").step(step(3600, Target::FreeRide));
        assert_eq!(told(&open), "1 h 00 at the power you choose");
    }

    #[test]
    fn a_staircase_is_one_part() {
        let ramp = told(&FtpProtocol::Ramp.workout());
        assert_eq!(ramp, "25 × 1 min rising from 99 W to 372 W");
    }
}
