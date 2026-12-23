//! The workout as it is planned, before an FTP is applied.

use core::time::Duration;

use crate::units::Rpm;

/// What the numbers of a [`Target`] mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PowerUnit {
    /// Percent of FTP: 100.0 is FTP. Percent rather than a fraction because
    /// plans are written that way, and whole percents stay exact.
    PercentFtp,
    /// Absolute watts.
    Watts,
}

/// The power asked for during a step. One unit covers both ends of a range or
/// ramp, so a mixed one cannot be expressed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Target {
    /// One value for the whole step.
    Steady {
        /// The value.
        value: f64,
        /// Its unit.
        unit: PowerUnit,
    },
    /// Anywhere between two values. ERG aims at the middle.
    Range {
        /// Lower bound.
        low: f64,
        /// Upper bound.
        high: f64,
        /// Unit of both.
        unit: PowerUnit,
    },
    /// A linear change over the step, up or down.
    Ramp {
        /// Value at the start.
        from: f64,
        /// Value at the end.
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
    /// Position in a repeat block, if the step came from one.
    pub repeat: Option<RepeatPosition>,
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

/// A planned workout.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Workout {
    /// Its name.
    pub name: String,
    /// The steps in riding order, repeats expanded.
    pub steps: Vec<Step>,
}

impl Workout {
    /// A workout without steps.
    #[must_use]
    pub fn new(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            steps: Vec::new(),
        }
    }

    /// Appends a step.
    #[must_use]
    pub fn step(mut self, step: Step) -> Self {
        self.steps.push(step);
        self
    }

    /// Appends `block` `iterations` times.
    #[must_use]
    pub fn repeat(mut self, iterations: u32, block: &[Step]) -> Self {
        push_repeat(&mut self.steps, iterations, block);
        self
    }

    /// Total planned duration.
    #[must_use]
    pub fn duration(&self) -> Duration {
        total(&self.steps)
    }
}

pub(super) fn total<T>(steps: &[Step<T>]) -> Duration {
    steps.iter().fold(Duration::ZERO, |sum, step| {
        sum.saturating_add(step.duration)
    })
}

/// Appends `block` `iterations` times, marking each step's position. A block
/// ridden once is not a repeat. A step that already belongs to an inner block
/// keeps the inner position, which is the one the rider counts.
pub(super) fn push_repeat(steps: &mut Vec<Step>, iterations: u32, block: &[Step]) {
    for iteration in 1..=iterations {
        for (index, step) in block.iter().enumerate() {
            let mut step = step.clone();
            if iterations > 1 {
                step.repeat.get_or_insert(RepeatPosition {
                    iteration,
                    iterations,
                    step: index as u32 + 1,
                    steps: block.len() as u32,
                });
            }
            steps.push(step);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minutes(minutes: u64) -> Duration {
        Duration::from_secs(minutes * 60)
    }

    #[test]
    fn repeats_are_expanded_and_numbered() {
        let workout = Workout::new("w")
            .step(Step::new(minutes(10), Target::percent(60.0)))
            .repeat(
                2,
                &[
                    Step::new(minutes(3), Target::percent(110.0)),
                    Step::new(minutes(2), Target::percent(50.0)),
                ],
            );
        let positions: Vec<_> = workout
            .steps
            .iter()
            .map(|s| {
                s.repeat
                    .map(|r| (r.iteration, r.iterations, r.step, r.steps))
            })
            .collect();
        assert_eq!(
            positions,
            [
                None,
                Some((1, 2, 1, 2)),
                Some((1, 2, 2, 2)),
                Some((2, 2, 1, 2)),
                Some((2, 2, 2, 2)),
            ]
        );
        assert_eq!(workout.duration(), minutes(20));
    }

    #[test]
    fn a_block_ridden_once_is_not_a_repeat() {
        let workout = Workout::new("w").repeat(1, &[Step::new(minutes(1), Target::FreeRide)]);
        assert_eq!(workout.steps[0].repeat, None);
    }

    #[test]
    fn nested_steps_keep_the_inner_position() {
        let inner = Workout::new("").repeat(3, &[Step::new(minutes(1), Target::FreeRide)]);
        let outer = Workout::new("").repeat(2, &inner.steps);
        assert_eq!(outer.steps.len(), 6);
        assert_eq!(
            outer.steps[4].repeat.map(|r| (r.iteration, r.iterations)),
            Some((2, 3))
        );
    }

    #[test]
    fn an_empty_cue_is_no_cue() {
        assert_eq!(
            Step::new(minutes(1), Target::FreeRide).with_cue("").cue,
            None
        );
    }
}
