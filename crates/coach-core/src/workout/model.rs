//! The workout as it is planned, before an FTP is applied.

use core::time::Duration;

use serde::{Deserialize, Serialize};

use super::json;
use crate::units::Rpm;

/// What the numbers of a [`Target`] mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PowerUnit {
    /// Percent of FTP: 100.0 is FTP. Percent rather than a fraction because
    /// plans are written that way, and whole percents stay exact.
    PercentFtp,
    /// Absolute watts.
    Watts,
}

/// The power asked for during a step. One unit covers both ends of a range or
/// ramp, so a mixed one cannot be expressed.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Target {
    /// One value for the whole step.
    Steady {
        /// The value.
        #[serde(serialize_with = "json::number")]
        value: f64,
        /// Its unit.
        unit: PowerUnit,
    },
    /// Anywhere between two values. ERG aims at the middle.
    Range {
        /// Lower bound.
        #[serde(serialize_with = "json::number")]
        low: f64,
        /// Upper bound.
        #[serde(serialize_with = "json::number")]
        high: f64,
        /// Unit of both.
        unit: PowerUnit,
    },
    /// A linear change over the step, up or down.
    Ramp {
        /// Value at the start.
        #[serde(serialize_with = "json::number")]
        from: f64,
        /// Value at the end.
        #[serde(serialize_with = "json::number")]
        to: f64,
        /// Unit of both.
        unit: PowerUnit,
    },
    /// No power target: ERG is off.
    FreeRide,
}

impl Target {
    /// A fixed percentage of FTP.
    #[must_use]
    pub fn percent(value: f64) -> Self {
        Self::Steady {
            value,
            unit: PowerUnit::PercentFtp,
        }
    }

    /// Between two percentages of FTP.
    #[must_use]
    pub fn percent_range(low: f64, high: f64) -> Self {
        Self::Range {
            low,
            high,
            unit: PowerUnit::PercentFtp,
        }
    }

    /// From one percentage of FTP to another.
    #[must_use]
    pub fn percent_ramp(from: f64, to: f64) -> Self {
        Self::Ramp {
            from,
            to,
            unit: PowerUnit::PercentFtp,
        }
    }

    /// Fixed watts.
    #[must_use]
    pub fn watts(value: f64) -> Self {
        Self::Steady {
            value,
            unit: PowerUnit::Watts,
        }
    }
}

/// The cadence suggested for a step. Never enforced: it is a cue.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CadenceTarget {
    /// Lowest cadence asked for.
    pub low: Rpm,
    /// Highest cadence asked for; equal to `low` for a single value.
    pub high: Rpm,
}

impl CadenceTarget {
    /// A single cadence.
    #[must_use]
    pub fn exactly(rpm: f32) -> Self {
        Self::between(rpm, rpm)
    }

    /// A range of cadences.
    #[must_use]
    pub fn between(low: f32, high: f32) -> Self {
        Self {
            low: Rpm(low),
            high: Rpm(high),
        }
    }
}

impl CadenceTarget {
    /// Whether it is a range of positive cadences, lowest first.
    pub(super) fn is_well_formed(self) -> bool {
        // Written so that NaN fails.
        self.low.0 > 0.0 && self.high.0 >= self.low.0 && self.high.0.is_finite()
    }
}

/// Where an expanded step came from in its repeat block. All counts start at 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct RepeatPosition {
    /// Which repetition this is.
    pub iteration: u32,
    /// How many repetitions there are.
    pub iterations: u32,
    /// Which step of the block this is.
    pub step: u32,
    /// How many steps the block has.
    pub steps: u32,
}

/// One step. `T` is [`Target`] in a plan and
/// [`ResolvedTarget`](super::ResolvedTarget) once an FTP has been applied.
#[derive(Debug, Clone, PartialEq)]
pub struct Step<T = Target> {
    /// How long it lasts.
    pub duration: Duration,
    /// What to ride.
    pub target: T,
    /// Name or instruction to show, if any.
    pub cue: Option<String>,
    /// Suggested cadence, if any.
    pub cadence: Option<CadenceTarget>,
    /// Position in a repeat block. Set by [`Workout::resolve`] when it lays the
    /// repeats out; in a plan, where the [`Repeat`] around the step says it, it
    /// is `None`.
    pub repeat: Option<RepeatPosition>,
    /// The same in the outermost block, where one repeat holds another: what the rider
    /// counts as a set.
    pub set: Option<RepeatPosition>,
}

impl<T> Step<T> {
    /// A step without cue or cadence.
    #[must_use]
    pub fn new(duration: Duration, target: T) -> Self {
        Self {
            duration,
            target,
            cue: None,
            cadence: None,
            repeat: None,
            set: None,
        }
    }

    /// Sets the cue. An empty one counts as none.
    #[must_use]
    pub fn with_cue(mut self, cue: impl Into<String>) -> Self {
        self.cue = Some(cue.into()).filter(|cue| !cue.is_empty());
        self
    }

    /// Sets the suggested cadence.
    #[must_use]
    pub fn with_cadence(mut self, cadence: CadenceTarget) -> Self {
        self.cadence = Some(cadence);
        self
    }
}

impl Step {
    /// Whether every number of the target and cadence makes sense by itself,
    /// whatever the FTP.
    pub(super) fn is_well_formed(&self) -> bool {
        let is_power = |value: f64| value.is_finite() && value >= 0.0;
        let target = match self.target {
            Target::Steady { value, .. } => is_power(value),
            Target::Range { low, high, .. } => is_power(low) && is_power(high) && low <= high,
            Target::Ramp { from, to, .. } => is_power(from) && is_power(to),
            Target::FreeRide => true,
        };
        target && self.cadence.is_none_or(CadenceTarget::is_well_formed)
    }
}

/// Steps ridden several times over.
#[derive(Debug, Clone, PartialEq)]
pub struct Repeat {
    /// How many times.
    pub times: u32,
    /// What is repeated, which may hold repeats itself.
    pub steps: Vec<Node>,
}

/// A part of a workout.
#[derive(Debug, Clone, PartialEq)]
pub enum Node {
    /// One step.
    Step(Step),
    /// A repeated block.
    Repeat(Repeat),
}

impl From<Step> for Node {
    fn from(step: Step) -> Self {
        Self::Step(step)
    }
}

impl From<Repeat> for Node {
    fn from(repeat: Repeat) -> Self {
        Self::Repeat(repeat)
    }
}

/// A planned workout: a tree of steps and repeats, as it is written, edited and
/// stored. [`Workout::resolve`] lays it out for riding.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Workout {
    /// Its name.
    pub name: String,
    /// What it is for and how to ride it; may be empty.
    pub description: String,
    /// Words to find it by.
    pub tags: Vec<String>,
    /// The steps and repeats in riding order.
    pub steps: Vec<Node>,
}

impl Workout {
    /// A workout without steps.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            ..Self::default()
        }
    }

    /// Appends a step.
    #[must_use]
    pub fn step(mut self, step: Step) -> Self {
        self.steps.push(step.into());
        self
    }

    /// Appends a block of plain steps ridden `times` times.
    #[must_use]
    pub fn repeat(self, times: u32, block: &[Step]) -> Self {
        self.nest(times, block.iter().cloned().map(Node::Step).collect())
    }

    /// Appends a block ridden `times` times that may hold repeats itself.
    #[must_use]
    pub fn nest(mut self, times: u32, steps: Vec<Node>) -> Self {
        self.steps.push(Repeat { times, steps }.into());
        self
    }

    /// Total planned duration.
    #[must_use]
    pub fn duration(&self) -> Duration {
        planned(&self.steps)
    }

    /// How many steps there are to ride once the repeats are laid out.
    #[must_use]
    pub fn step_count(&self) -> usize {
        count(&self.steps)
    }
}

fn planned(nodes: &[Node]) -> Duration {
    nodes.iter().fold(Duration::ZERO, |sum, node| {
        sum.saturating_add(match node {
            Node::Step(step) => step.duration,
            Node::Repeat(repeat) => planned(&repeat.steps).saturating_mul(repeat.times),
        })
    })
}

fn count(nodes: &[Node]) -> usize {
    nodes.iter().fold(0, |sum: usize, node| {
        sum.saturating_add(match node {
            Node::Step(_) => 1,
            Node::Repeat(repeat) => count(&repeat.steps).saturating_mul(repeat.times as usize),
        })
    })
}

pub(super) fn total<T>(steps: &[Step<T>]) -> Duration {
    steps.iter().fold(Duration::ZERO, |sum, step| {
        sum.saturating_add(step.duration)
    })
}

/// Lays the repeats out, marking each step's position. A block ridden once is
/// not a repeat. A step in a repeat within a repeat has its position in the
/// inner one, which is the one the rider counts.
///
/// The result has [`Workout::step_count`] steps: check that first.
pub(super) fn lay_out(nodes: &[Node]) -> Vec<Step> {
    let mut steps = Vec::new();
    for node in nodes {
        match node {
            Node::Step(step) => steps.push(Step {
                repeat: None,
                set: None,
                ..step.clone()
            }),
            Node::Repeat(repeat) => {
                let block = lay_out(&repeat.steps);
                if block.is_empty() {
                    continue;
                }
                for iteration in 1..=repeat.times {
                    steps.extend((1..).zip(&block).map(|(number, step)| {
                        let mut step = step.clone();
                        if repeat.times > 1 {
                            let position = RepeatPosition {
                                iteration,
                                iterations: repeat.times,
                                step: number,
                                steps: block.len() as u32,
                            };
                            // The innermost keeps the first, the outermost has the last.
                            step.repeat.get_or_insert(position);
                            step.set = Some(position);
                        }
                        step
                    }));
                }
            }
        }
    }
    steps
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(minutes: u64) -> Duration {
        Duration::from_secs(minutes * 60)
    }

    fn positions(workout: &Workout) -> Vec<Option<(u32, u32, u32, u32)>> {
        lay_out(&workout.steps)
            .iter()
            .map(|s| {
                s.repeat
                    .map(|r| (r.iteration, r.iterations, r.step, r.steps))
            })
            .collect()
    }

    #[test]
    fn repeats_are_laid_out_and_numbered() {
        let workout = Workout::new("w")
            .step(Step::new(minutes(10), Target::percent(60.0)))
            .repeat(
                2,
                &[
                    Step::new(minutes(3), Target::percent(110.0)),
                    Step::new(minutes(2), Target::percent(50.0)),
                ],
            );
        assert_eq!(
            positions(&workout),
            [
                None,
                Some((1, 2, 1, 2)),
                Some((1, 2, 2, 2)),
                Some((2, 2, 1, 2)),
                Some((2, 2, 2, 2)),
            ]
        );
        assert_eq!(workout.steps.len(), 2);
        assert_eq!(workout.step_count(), 5);
        assert_eq!(workout.duration(), minutes(20));
    }

    #[test]
    fn a_block_ridden_once_is_not_a_repeat() {
        let workout = Workout::new("w").repeat(1, &[Step::new(minutes(1), Target::FreeRide)]);
        assert_eq!(positions(&workout), [None]);
    }

    #[test]
    fn nested_steps_have_the_inner_position() {
        let minute = Step::new(minutes(1), Target::FreeRide);
        let inner = Repeat {
            times: 3,
            steps: vec![minute.clone().into()],
        };
        let workout = Workout::new("w").nest(2, vec![inner.into(), minute.into()]);
        assert_eq!(workout.step_count(), 8);
        assert_eq!(workout.duration(), minutes(8));
        assert_eq!(
            positions(&workout)[4..],
            [
                Some((1, 3, 1, 1)),
                Some((2, 3, 1, 1)),
                Some((3, 3, 1, 1)),
                Some((2, 2, 4, 4))
            ]
        );
    }

    #[test]
    fn absurd_repeats_are_counted_without_being_laid_out() {
        let endless = |mut steps: Vec<Node>| {
            for _ in 0..10 {
                let times = u32::MAX;
                steps = vec![Repeat { times, steps }.into()];
            }
            Workout {
                steps,
                ..Workout::default()
            }
        };
        let workout = endless(vec![Step::new(minutes(1), Target::FreeRide).into()]);
        assert_eq!(workout.step_count(), usize::MAX);
        assert_eq!(workout.duration(), Duration::MAX);
        // Nothing, however often, is nothing: and it does not take for ever.
        assert_eq!(lay_out(&endless(Vec::new()).steps), []);
    }

    #[test]
    fn an_empty_cue_is_no_cue() {
        assert_eq!(
            Step::new(minutes(1), Target::FreeRide).with_cue("").cue,
            None
        );
    }
}
