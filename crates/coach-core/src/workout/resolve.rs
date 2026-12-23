//! From percent of FTP to watts, with the checks that make a workout safe to
//! ride.

use core::time::Duration;

use super::model::{PowerUnit, Step, Target, Workout, total};
use crate::units::Watts;

/// What a workout may ask for. A mistake in a plan (a percentage typed as
/// watts, minutes as hours) must be caught before the trainer applies it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Limits {
    /// Highest target, in percent of FTP. Default 200: anaerobic efforts at
    /// 150 % pass, "250" meant as watts does not.
    pub max_percent_ftp: f64,
    /// Shortest step. Default 1 s.
    pub min_step: Duration,
    /// Longest step. Default 6 h.
    pub max_step: Duration,
    /// Longest workout. Default 12 h.
    pub max_total: Duration,
    /// Most steps after expanding repeats. Default 2000.
    pub max_steps: usize,
    /// Lowest FTP taken as real. Default 50 W.
    pub min_ftp: Watts,
    /// Highest FTP taken as real. Default 600 W.
    pub max_ftp: Watts,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_percent_ftp: 200.0,
            min_step: Duration::from_secs(1),
            max_step: Duration::from_secs(6 * 3600),
            max_total: Duration::from_secs(12 * 3600),
            max_steps: 2000,
            min_ftp: Watts(50),
            max_ftp: Watts(600),
        }
    }
}

/// Why a workout cannot be ridden. Steps are numbered from 1, repeats expanded.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WorkoutError {
    /// It has no steps.
    #[error("the workout has no steps")]
    Empty,
    /// It has more steps than allowed.
    #[error("the workout has {count} steps, more than the {max} allowed")]
    TooManySteps {
        /// Steps after expansion.
        count: usize,
        /// The limit.
        max: usize,
    },
    /// The FTP is outside the plausible range.
    #[error("an FTP of {} W is outside {} to {} W", ftp.0, min.0, max.0)]
    ImplausibleFtp {
        /// The FTP given.
        ftp: Watts,
        /// Lowest accepted.
        min: Watts,
        /// Highest accepted.
        max: Watts,
    },
    /// A step is too short (or empty) or too long.
    #[error("step {step} lasts {duration:?}, outside {min:?} to {max:?}")]
    StepDuration {
        /// Which step.
        step: usize,
        /// Its duration.
        duration: Duration,
        /// Shortest accepted.
        min: Duration,
        /// Longest accepted.
        max: Duration,
    },
    /// The whole workout is too long.
    #[error("the workout lasts longer than {max:?}")]
    TooLong {
        /// The limit.
        max: Duration,
    },
    /// A power is negative or not a number.
    #[error("step {step} has an invalid power target ({value})")]
    InvalidPower {
        /// Which step.
        step: usize,
        /// The value.
        value: f64,
    },
    /// A range has its lower bound above its upper bound.
    #[error("step {step} has a range from {low} down to {high}")]
    InvertedRange {
        /// Which step.
        step: usize,
        /// Lower bound as given.
        low: f64,
        /// Upper bound as given.
        high: f64,
    },
    /// A target is above the cap.
    #[error("step {step} asks for {percent:.0} % of FTP, above the cap of {max:.0} %")]
    AboveCap {
        /// Which step.
        step: usize,
        /// The highest value of the step, in percent of FTP.
        percent: f64,
        /// The cap.
        max: f64,
    },
    /// A cadence is not positive, not a number, or an inverted range.
    #[error("step {step} has an invalid cadence")]
    InvalidCadence {
        /// Which step.
        step: usize,
    },
}

/// A [`Target`] in watts, whole: what is shown, sent to the trainer and
/// recorded is the same number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ResolvedTarget {
    /// One value for the whole step.
    Steady(Watts),
    /// Anywhere between two values.
    Range {
        /// Lower bound.
        low: Watts,
        /// Upper bound.
        high: Watts,
    },
    /// A linear change over the step.
    Ramp {
        /// Value at the start.
        from: Watts,
        /// Value at the end.
        to: Watts,
    },
    /// ERG is off.
    FreeRide,
}

impl ResolvedTarget {
    /// The power to aim at when `progress` (0 to 1) of the step is done; `None`
    /// for a free ride. Not rounded, so that a scale factor can still be
    /// applied without rounding twice.
    #[must_use]
    pub fn watts_at(self, progress: f64) -> Option<f64> {
        match self {
            Self::Steady(watts) => Some(watts.as_f64()),
            Self::Range { low, high } => Some(f64::midpoint(low.as_f64(), high.as_f64())),
            Self::Ramp { from, to } => {
                let (from, to) = (from.as_f64(), to.as_f64());
                Some(from + (to - from) * progress.clamp(0.0, 1.0))
            }
            Self::FreeRide => None,
        }
    }
}

/// A workout in watts that has passed every check. Only
/// [`Workout::resolve`] makes one.
#[derive(Debug, Clone, PartialEq)]
pub struct ResolvedWorkout {
    name: String,
    ftp: Watts,
    max_power: Watts,
    steps: Vec<Step<ResolvedTarget>>,
}

impl ResolvedWorkout {
    /// The workout's name.
    #[must_use]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// The FTP the watts were computed with. To be recorded with the ride.
    #[must_use]
    pub fn ftp(&self) -> Watts {
        self.ftp
    }

    /// The highest power the limits allow at this FTP. Every target is within
    /// it; whatever scales or corrects a target later must keep to it.
    #[must_use]
    pub fn max_power(&self) -> Watts {
        self.max_power
    }

    /// The steps in riding order. Never empty.
    #[must_use]
    pub fn steps(&self) -> &[Step<ResolvedTarget>] {
        &self.steps
    }

    /// Total planned duration.
    #[must_use]
    pub fn duration(&self) -> Duration {
        total(&self.steps)
    }
}

impl Workout {
    /// Computes the watts for `ftp`, refusing a workout that breaks `limits`.
    ///
    /// # Errors
    /// The first [`WorkoutError`] found, in step order.
    pub fn resolve(&self, ftp: Watts, limits: &Limits) -> Result<ResolvedWorkout, WorkoutError> {
        if self.steps.is_empty() {
            return Err(WorkoutError::Empty);
        }
        if self.steps.len() > limits.max_steps {
            return Err(WorkoutError::TooManySteps {
                count: self.steps.len(),
                max: limits.max_steps,
            });
        }
        if ftp < limits.min_ftp || ftp > limits.max_ftp || ftp.0 <= 0 {
            return Err(WorkoutError::ImplausibleFtp {
                ftp,
                min: limits.min_ftp,
                max: limits.max_ftp,
            });
        }
        let steps = self
            .steps
            .iter()
            .enumerate()
            .map(|(index, step)| resolve_step(index + 1, step, ftp, limits))
            .collect::<Result<Vec<_>, _>>()?;
        if total(&steps) > limits.max_total {
            return Err(WorkoutError::TooLong {
                max: limits.max_total,
            });
        }
        Ok(ResolvedWorkout {
            name: self.name.clone(),
            ftp,
            max_power: Watts::rounded(limits.max_percent_ftp / 100.0 * ftp.as_f64()),
            steps,
        })
    }
}

fn resolve_step(
    number: usize,
    step: &Step,
    ftp: Watts,
    limits: &Limits,
) -> Result<Step<ResolvedTarget>, WorkoutError> {
    if step.duration < limits.min_step || step.duration > limits.max_step || step.duration.is_zero()
    {
        return Err(WorkoutError::StepDuration {
            step: number,
            duration: step.duration,
            min: limits.min_step,
            max: limits.max_step,
        });
    }
    if step
        .cadence
        .is_some_and(|cadence| !cadence.is_well_formed())
    {
        return Err(WorkoutError::InvalidCadence { step: number });
    }
    let watts = |value: f64, unit: PowerUnit| -> Result<Watts, WorkoutError> {
        if !value.is_finite() || value < 0.0 {
            return Err(WorkoutError::InvalidPower {
                step: number,
                value,
            });
        }
        let (percent, watts) = match unit {
            PowerUnit::PercentFtp => (value, value / 100.0 * ftp.as_f64()),
            PowerUnit::Watts => (value / ftp.as_f64() * 100.0, value),
        };
        if percent > limits.max_percent_ftp {
            return Err(WorkoutError::AboveCap {
                step: number,
                percent,
                max: limits.max_percent_ftp,
            });
        }
        Ok(Watts::rounded(watts))
    };
    let target = match step.target {
        Target::Steady { value, unit } => ResolvedTarget::Steady(watts(value, unit)?),
        Target::Range { low, high, unit } => {
            let resolved = ResolvedTarget::Range {
                low: watts(low, unit)?,
                high: watts(high, unit)?,
            };
            if low > high {
                return Err(WorkoutError::InvertedRange {
                    step: number,
                    low,
                    high,
                });
            }
            resolved
        }
        Target::Ramp { from, to, unit } => ResolvedTarget::Ramp {
            from: watts(from, unit)?,
            to: watts(to, unit)?,
        },
        Target::FreeRide => ResolvedTarget::FreeRide,
    };
    Ok(Step {
        duration: step.duration,
        target,
        cue: step.cue.clone(),
        cadence: step.cadence,
        repeat: step.repeat,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::workout::CadenceTarget;

    const FTP: Watts = Watts(190);

    fn one(duration_s: u64, target: Target) -> Workout {
        Workout::new("w").step(Step::new(Duration::from_secs(duration_s), target))
    }

    fn resolve(workout: &Workout) -> Result<ResolvedWorkout, WorkoutError> {
        workout.resolve(FTP, &Limits::default())
    }

    fn target_of(target: Target) -> Result<ResolvedTarget, WorkoutError> {
        resolve(&one(60, target)).map(|w| w.steps()[0].target)
    }

    #[test]
    fn percentages_become_whole_watts() {
        assert_eq!(
            target_of(Target::percent(90.0)),
            Ok(ResolvedTarget::Steady(Watts(171)))
        );
        assert_eq!(
            target_of(Target::percent_range(87.0, 92.0)),
            Ok(ResolvedTarget::Range {
                low: Watts(165),
                high: Watts(175)
            })
        );
        assert_eq!(
            target_of(Target::percent_ramp(70.0, 45.0)),
            Ok(ResolvedTarget::Ramp {
                from: Watts(133),
                to: Watts(86)
            })
        );
        assert_eq!(
            target_of(Target::watts(150.0)),
            Ok(ResolvedTarget::Steady(Watts(150)))
        );
        assert_eq!(target_of(Target::FreeRide), Ok(ResolvedTarget::FreeRide));
    }

    #[test]
    fn remembers_the_ftp_and_the_total() {
        let resolved = resolve(&one(60, Target::percent(50.0)));
        assert_eq!(resolved.as_ref().map(ResolvedWorkout::ftp), Ok(FTP));
        assert_eq!(
            resolved.as_ref().map(ResolvedWorkout::duration),
            Ok(Duration::from_secs(60))
        );
        assert_eq!(
            resolved.as_ref().map(ResolvedWorkout::max_power),
            Ok(Watts(380))
        );
    }

    #[test]
    fn anaerobic_efforts_pass_and_the_cap_holds() {
        assert!(target_of(Target::percent(150.0)).is_ok());
        assert!(target_of(Target::percent(200.0)).is_ok());
        assert!(target_of(Target::watts(380.0)).is_ok());
        assert!(matches!(
            target_of(Target::percent(201.0)),
            Err(WorkoutError::AboveCap { step: 1, .. })
        ));
        assert!(matches!(
            target_of(Target::watts(400.0)),
            Err(WorkoutError::AboveCap { step: 1, .. })
        ));
        assert!(matches!(
            target_of(Target::percent_ramp(100.0, 250.0)),
            Err(WorkoutError::AboveCap { .. })
        ));
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(resolve(&Workout::new("w")), Err(WorkoutError::Empty));
        for seconds in [0, 7 * 3600] {
            assert!(matches!(
                resolve(&one(seconds, Target::FreeRide)),
                Err(WorkoutError::StepDuration { step: 1, .. })
            ));
        }
        for value in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                target_of(Target::percent(value)),
                Err(WorkoutError::InvalidPower { .. })
            ));
        }
        assert!(matches!(
            target_of(Target::percent_range(90.0, 80.0)),
            Err(WorkoutError::InvertedRange { .. })
        ));
        for cadence in [
            CadenceTarget::exactly(0.0),
            CadenceTarget::between(90.0, 80.0),
            CadenceTarget::between(80.0, f32::NAN),
            CadenceTarget::exactly(f32::NAN),
        ] {
            let workout = Workout::new("w")
                .step(Step::new(Duration::from_secs(60), Target::FreeRide).with_cadence(cadence));
            assert_eq!(
                resolve(&workout),
                Err(WorkoutError::InvalidCadence { step: 1 })
            );
        }
    }

    #[test]
    fn totals_and_step_counts_are_capped() {
        let block = [Step::new(Duration::from_secs(5 * 3600), Target::FreeRide)];
        assert!(matches!(
            resolve(&Workout::new("w").repeat(3, &block)),
            Err(WorkoutError::TooLong { .. })
        ));
        let block = [Step::new(Duration::from_secs(1), Target::FreeRide)];
        assert!(matches!(
            resolve(&Workout::new("w").repeat(2001, &block)),
            Err(WorkoutError::TooManySteps { count: 2001, .. })
        ));
    }

    #[test]
    fn an_absurd_ftp_is_refused_even_without_limits() {
        let workout = one(60, Target::percent(50.0));
        let lax = Limits {
            min_ftp: Watts(i16::MIN),
            ..Limits::default()
        };
        assert!(workout.resolve(Watts(0), &lax).is_err());
        for ftp in [Watts(0), Watts(49), Watts(601), Watts(-190)] {
            assert!(matches!(
                workout.resolve(ftp, &Limits::default()),
                Err(WorkoutError::ImplausibleFtp { .. })
            ));
        }
    }

    #[test]
    fn a_range_aims_at_its_middle_and_a_ramp_interpolates() {
        let range = ResolvedTarget::Range {
            low: Watts(165),
            high: Watts(175),
        };
        assert_eq!(range.watts_at(0.3), Some(170.0));
        let ramp = ResolvedTarget::Ramp {
            from: Watts(200),
            to: Watts(100),
        };
        assert_eq!(ramp.watts_at(0.0), Some(200.0));
        assert_eq!(ramp.watts_at(0.25), Some(175.0));
        assert_eq!(ramp.watts_at(7.0), Some(100.0));
        assert_eq!(ResolvedTarget::FreeRide.watts_at(0.5), None);
    }
}
