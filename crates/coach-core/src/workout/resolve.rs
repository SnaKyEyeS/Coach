//! From percent of FTP to watts, with the checks that make a workout safe to
//! ride.

use core::time::Duration;

use super::model::{CadenceTarget, PowerUnit, Step, Target, Workout, lay_out, total};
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

/// Why a workout cannot be ridden.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WorkoutError {
    /// It has no steps.
    #[error("the workout has no steps")]
    Empty,
    /// It has more steps than allowed.
    #[error("the workout has {count} steps, more than the {max} allowed")]
    TooManySteps {
        /// Steps once the repeats are laid out.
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
    /// The whole workout is too long.
    #[error("the workout lasts longer than {} h", max.as_secs_f64() / 3600.0)]
    TooLong {
        /// The limit.
        max: Duration,
    },
    /// A step cannot be ridden.
    #[error("step {step} {error}")]
    Step {
        /// Which step, from 1, repeats laid out.
        step: usize,
        /// What is wrong with it.
        error: StepError,
    },
}

/// A length of time in its largest whole unit: "0 s", "6 h", "90 s".
fn in_units(time: Duration) -> String {
    let seconds = time.as_secs_f64();
    if seconds >= 3600.0 && seconds % 3600.0 == 0.0 {
        format!("{} h", seconds / 3600.0)
    } else {
        format!("{seconds} s")
    }
}

/// Why a step cannot be ridden, as the rest of a sentence about it.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum StepError {
    /// It is too short (or empty) or too long.
    #[error("lasts {}, outside {} to {}", in_units(*duration), in_units(*min), in_units(*max))]
    Duration {
        /// Its duration.
        duration: Duration,
        /// Shortest accepted.
        min: Duration,
        /// Longest accepted.
        max: Duration,
    },
    /// A power is negative or not a number.
    #[error("has an invalid power target ({value})")]
    InvalidPower {
        /// The value.
        value: f64,
    },
    /// A range has its lower bound above its upper bound.
    #[error("has a range from {low} down to {high}")]
    InvertedRange {
        /// Lower bound as given.
        low: f64,
        /// Upper bound as given.
        high: f64,
    },
    /// A target is above the cap.
    #[error("asks for {percent:.0} % of FTP, above the cap of {max:.0} %")]
    AboveCap {
        /// The highest value of the step, in percent of FTP.
        percent: f64,
        /// The cap.
        max: f64,
    },
    /// A cadence is not positive, not a number, or an inverted range.
    #[error("has an invalid cadence")]
    InvalidCadence,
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
    /// Lays the repeats out and computes the watts for `ftp`, refusing a workout
    /// that breaks `limits`.
    ///
    /// # Errors
    /// The first [`WorkoutError`] found, in step order. [`Validate`] finds them
    /// all, but knows no FTP.
    ///
    /// [`Validate`]: crate::problem::Validate
    pub fn resolve(&self, ftp: Watts, limits: &Limits) -> Result<ResolvedWorkout, WorkoutError> {
        self.check_size(limits)?;
        if ftp < limits.min_ftp || ftp > limits.max_ftp || ftp.0 <= 0 {
            return Err(WorkoutError::ImplausibleFtp {
                ftp,
                min: limits.min_ftp,
                max: limits.max_ftp,
            });
        }
        let steps = (1..)
            .zip(lay_out(&self.steps))
            .map(|(number, step)| {
                resolve_step(step, ftp, limits).map_err(|error| WorkoutError::Step {
                    step: number,
                    error,
                })
            })
            .collect::<Result<Vec<_>, _>>()?;
        self.check_length(limits)?;
        Ok(ResolvedWorkout {
            name: self.name.clone(),
            ftp,
            max_power: Watts::rounded(limits.max_percent_ftp / 100.0 * ftp.as_f64()),
            steps,
        })
    }

    /// Whether there is something to ride, and not too many steps of it.
    pub(super) fn check_size(&self, limits: &Limits) -> Result<(), WorkoutError> {
        match self.step_count() {
            0 => Err(WorkoutError::Empty),
            count if count > limits.max_steps => Err(WorkoutError::TooManySteps {
                count,
                max: limits.max_steps,
            }),
            _ => Ok(()),
        }
    }

    /// Whether the whole is not too long.
    pub(super) fn check_length(&self, limits: &Limits) -> Result<(), WorkoutError> {
        if self.duration() > limits.max_total {
            return Err(WorkoutError::TooLong {
                max: limits.max_total,
            });
        }
        Ok(())
    }
}

/// Whether a step may last so long.
pub(super) fn check_duration(duration: Duration, limits: &Limits) -> Result<(), StepError> {
    if duration < limits.min_step || duration > limits.max_step || duration.is_zero() {
        return Err(StepError::Duration {
            duration,
            min: limits.min_step,
            max: limits.max_step,
        });
    }
    Ok(())
}

/// Whether a cadence can be ridden.
pub(super) fn check_cadence(cadence: Option<CadenceTarget>) -> Result<(), StepError> {
    if cadence.is_some_and(|cadence| !cadence.is_well_formed()) {
        return Err(StepError::InvalidCadence);
    }
    Ok(())
}

/// The target in watts.
pub(super) fn resolve_target(
    target: Target,
    ftp: Watts,
    limits: &Limits,
) -> Result<ResolvedTarget, StepError> {
    let watts = |value: f64, unit: PowerUnit| -> Result<Watts, StepError> {
        if !value.is_finite() || value < 0.0 {
            return Err(StepError::InvalidPower { value });
        }
        let (percent, watts) = match unit {
            PowerUnit::PercentFtp => (value, value / 100.0 * ftp.as_f64()),
            PowerUnit::Watts => (value / ftp.as_f64() * 100.0, value),
        };
        if percent > limits.max_percent_ftp {
            return Err(StepError::AboveCap {
                percent,
                max: limits.max_percent_ftp,
            });
        }
        Ok(Watts::rounded(watts))
    };
    Ok(match target {
        Target::Steady { value, unit } => ResolvedTarget::Steady(watts(value, unit)?),
        Target::Range { low, high, unit } => {
            let resolved = ResolvedTarget::Range {
                low: watts(low, unit)?,
                high: watts(high, unit)?,
            };
            if low > high {
                return Err(StepError::InvertedRange { low, high });
            }
            resolved
        }
        Target::Ramp { from, to, unit } => ResolvedTarget::Ramp {
            from: watts(from, unit)?,
            to: watts(to, unit)?,
        },
        Target::FreeRide => ResolvedTarget::FreeRide,
    })
}

fn resolve_step(
    step: Step,
    ftp: Watts,
    limits: &Limits,
) -> Result<Step<ResolvedTarget>, StepError> {
    check_duration(step.duration, limits)?;
    check_cadence(step.cadence)?;
    Ok(Step {
        duration: step.duration,
        target: resolve_target(step.target, ftp, limits)?,
        cue: step.cue,
        cadence: step.cadence,
        repeat: step.repeat,
        set: step.set,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const FTP: Watts = Watts(190);

    fn one(duration_s: u64, target: Target) -> Workout {
        Workout::new("w").step(Step::new(Duration::from_secs(duration_s), target))
    }

    fn resolve(workout: &Workout) -> Result<ResolvedWorkout, WorkoutError> {
        workout.resolve(FTP, &Limits::default())
    }

    /// What is wrong with the first step.
    fn step_error<T>(result: Result<T, WorkoutError>) -> Option<StepError> {
        match result {
            Err(WorkoutError::Step { step: 1, error }) => Some(error),
            _ => None,
        }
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
            step_error(target_of(Target::percent(201.0))),
            Some(StepError::AboveCap { .. })
        ));
        assert!(matches!(
            step_error(target_of(Target::watts(400.0))),
            Some(StepError::AboveCap { .. })
        ));
        assert!(matches!(
            step_error(target_of(Target::percent_ramp(100.0, 250.0))),
            Some(StepError::AboveCap { .. })
        ));
    }

    #[test]
    fn nonsense_is_refused() {
        assert_eq!(resolve(&Workout::new("w")), Err(WorkoutError::Empty));
        for seconds in [0, 7 * 3600] {
            assert!(matches!(
                step_error(resolve(&one(seconds, Target::FreeRide))),
                Some(StepError::Duration { .. })
            ));
        }
        for value in [-1.0, f64::NAN, f64::INFINITY] {
            assert!(matches!(
                step_error(target_of(Target::percent(value))),
                Some(StepError::InvalidPower { .. })
            ));
        }
        assert!(matches!(
            step_error(target_of(Target::percent_range(90.0, 80.0))),
            Some(StepError::InvertedRange { .. })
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
                step_error(resolve(&workout)),
                Some(StepError::InvalidCadence)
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
