//! Writer for the workout builder's text syntax, the only way to create a
//! structured workout through the API (in the event's `description`).
//!
//! The syntax follows <https://forum.intervals.icu/t/workout-builder/1163> and
//! <https://forum.intervals.icu/t/workout-builder-syntax-quick-guide/123701>:
//! one step per line, `- [cue] duration target [cadence]`; a repeat is `3x` on
//! its own line with a blank line before and after the block.
//!
//! The server takes the first thing that looks like a duration or a target as
//! such, wherever it stands, so a cue such as "Interval 2 of 3" would corrupt
//! the step ("275 Watts" was seen to vanish, "270 to 280 Watts" to be cut to
//! "270 to"). Such cues are refused instead of being altered silently.

use core::fmt::Write as _;
use core::time::Duration;

use crate::workout::{CadenceTarget, PowerUnit, Step, Target, Workout};

/// Words that have a meaning to the server's parser anywhere in a line.
const KEYWORDS: [&str; 6] = [
    "ramp",
    "freeride",
    "maxeffort",
    "hidepower",
    "/hidepower",
    "lap",
];

/// Why a workout cannot be written. Steps are numbered from 1, repeats
/// expanded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    /// The cue contains something the server would read as a duration, a target
    /// or a keyword.
    #[error(
        "step {step}: the cue \"{cue}\" contains a digit, a symbol or a keyword that intervals.icu would misread"
    )]
    AmbiguousCue {
        /// Which step.
        step: usize,
        /// The cue.
        cue: String,
    },
    /// A power or cadence is negative, not a number, or a range upside down.
    #[error("step {step} has an invalid power target or cadence")]
    InvalidTarget {
        /// Which step.
        step: usize,
    },
    /// The syntax has no fractions of a second.
    #[error("step {step} does not last a whole, non-zero number of seconds")]
    FractionalDuration {
        /// Which step.
        step: usize,
    },
}

/// Writes the steps of `workout`, folding repeats back. Its name is not part of
/// the text.
///
/// Percentages are rounded to 0.1, watts and cadence to whole numbers.
///
/// # Errors
/// [`TextError`] if a step cannot be expressed.
pub fn to_text(workout: &Workout) -> Result<String, TextError> {
    let steps = &workout.steps;
    let mut text = String::new();
    let mut index = 0;
    let mut after_repeat = false;
    while index < steps.len() {
        let block = repeat_at(&steps[index..]);
        if (block.is_some() || after_repeat) && !text.is_empty() {
            text.push('\n');
        }
        let (iterations, length) = block.unwrap_or((1, 1));
        if block.is_some() {
            // Writing to a string cannot fail.
            let _ = writeln!(text, "{iterations}x");
        }
        for (offset, step) in steps[index..index + length].iter().enumerate() {
            text.push_str(&line(index + offset + 1, step)?);
            text.push('\n');
        }
        index += iterations * length;
        after_repeat = block.is_some();
    }
    Ok(text)
}

/// If `steps` starts with a complete repeat block whose repetitions are
/// identical, its repeat count and length. Anything else (an edited repetition,
/// a block cut short) is written out step by step, which rides the same.
fn repeat_at(steps: &[Step]) -> Option<(usize, usize)> {
    let position = steps.first()?.repeat?;
    let (iterations, length) = (position.iterations as usize, position.steps as usize);
    if length == 0 || iterations < 2 {
        return None;
    }
    let steps = steps.get(..iterations.checked_mul(length)?)?;
    let block = &steps[..length];
    let is_whole = steps.iter().enumerate().all(|(index, step)| {
        let expected = &block[index % length];
        let in_place = step.repeat.is_some_and(|r| {
            r.iterations == position.iterations
                && r.steps == position.steps
                && r.iteration as usize == index / length + 1
                && r.step as usize == index % length + 1
        });
        in_place
            && step.duration == expected.duration
            && step.target == expected.target
            && step.cue == expected.cue
            && step.cadence == expected.cadence
    });
    is_whole.then_some((iterations, length))
}

fn line(number: usize, step: &Step) -> Result<String, TextError> {
    let mut line = String::from("-");
    if let Some(cue) = &step.cue {
        if is_ambiguous(cue) {
            return Err(TextError::AmbiguousCue {
                step: number,
                cue: cue.clone(),
            });
        }
        let _ = write!(line, " {}", cue.trim());
    }
    let duration = duration(step.duration).ok_or(TextError::FractionalDuration { step: number })?;
    if !step.is_well_formed() {
        return Err(TextError::InvalidTarget { step: number });
    }
    let _ = write!(line, " {duration} {}", target(step.target));
    if let Some(CadenceTarget { low, high }) = step.cadence {
        let _ = write!(
            line,
            " {}rpm",
            span(low.0.round().to_string(), high.0.round().to_string())
        );
    }
    Ok(line)
}

fn is_ambiguous(cue: &str) -> bool {
    cue.chars()
        .any(|c| c.is_ascii_digit() || c.is_control() || "%^<>=".contains(c))
        || cue
            .split_whitespace()
            .any(|word| KEYWORDS.contains(&word.to_lowercase().as_str()))
}

fn duration(duration: Duration) -> Option<String> {
    let seconds = duration.as_secs();
    if seconds == 0 || duration.subsec_nanos() != 0 {
        return None;
    }
    let mut text = String::new();
    for (value, unit) in [
        (seconds / 3600, 'h'),
        (seconds / 60 % 60, 'm'),
        (seconds % 60, 's'),
    ] {
        if value > 0 {
            let _ = write!(text, "{value}{unit}");
        }
    }
    Some(text)
}

fn target(target: Target) -> String {
    let format = |value: f64, unit| match unit {
        PowerUnit::PercentFtp => ((value * 10.0).round() / 10.0).to_string(),
        PowerUnit::Watts => value.round().to_string(),
    };
    let symbol = |unit| match unit {
        PowerUnit::PercentFtp => '%',
        PowerUnit::Watts => 'w',
    };
    match target {
        Target::Steady { value, unit } => format!("{}{}", format(value, unit), symbol(unit)),
        Target::Range { low, high, unit } => format!(
            "{}{}",
            span(format(low, unit), format(high, unit)),
            symbol(unit)
        ),
        Target::Ramp { from, to, unit } => format!(
            "ramp {}-{}{}",
            format(from, unit),
            format(to, unit),
            symbol(unit)
        ),
        Target::FreeRide => "freeride".to_owned(),
    }
}

/// "80-90", or "80" when both ends print the same.
fn span(low: String, high: String) -> String {
    if low == high {
        low
    } else {
        format!("{low}-{high}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    fn line_of(step: Step) -> Result<String, TextError> {
        to_text(&Workout::new("w").step(step))
    }

    #[test]
    fn writes_the_example_of_the_workout_builder() {
        let steady =
            |minutes: u64, percent| Step::new(seconds(minutes * 60), Target::percent(percent));
        let spin = CadenceTarget::between(90.0, 100.0);
        let workout = Workout::new("Torque")
            .step(steady(20, 60.0).with_cadence(spin))
            .repeat(
                6,
                &[
                    steady(4, 100.0).with_cadence(CadenceTarget::between(40.0, 50.0)),
                    steady(5, 40.0).with_cue("Recovery"),
                ],
            )
            .step(steady(20, 60.0).with_cadence(spin));
        assert_eq!(
            to_text(&workout).as_deref(),
            Ok("- 20m 60% 90-100rpm\n\n\
                6x\n- 4m 100% 40-50rpm\n- Recovery 5m 40%\n\n\
                - 20m 60% 90-100rpm\n")
        );
    }

    #[test]
    fn adjacent_repeats_are_separated_by_one_blank_line() {
        let hard = [Step::new(seconds(30), Target::percent(120.0))];
        let easy = [Step::new(seconds(60), Target::percent(50.0))];
        let workout = Workout::new("w").repeat(2, &hard).repeat(3, &easy);
        assert_eq!(
            to_text(&workout).as_deref(),
            Ok("2x\n- 30s 120%\n\n3x\n- 1m 50%\n")
        );
    }

    #[test]
    fn writes_every_kind_of_target() {
        let cases = [
            (Target::percent(83.52), "83.5%"),
            (Target::percent_range(87.0, 92.0), "87-92%"),
            (Target::percent_range(90.0, 90.01), "90%"),
            (Target::percent_ramp(75.0, 55.0), "ramp 75-55%"),
            (Target::watts(220.0), "220w"),
            (
                Target::Range {
                    low: 200.0,
                    high: 240.0,
                    unit: PowerUnit::Watts,
                },
                "200-240w",
            ),
            (Target::FreeRide, "freeride"),
        ];
        for (target, text) in cases {
            assert_eq!(
                line_of(Step::new(seconds(60), target)),
                Ok(format!("- 1m {text}\n"))
            );
        }
    }

    #[test]
    fn writes_durations_as_documented() {
        for (duration, text) in [(30, "30s"), (330, "5m30s"), (3600, "1h"), (3750, "1h2m30s")] {
            assert_eq!(
                line_of(Step::new(seconds(duration), Target::FreeRide)),
                Ok(format!("- {text} freeride\n"))
            );
        }
        for duration in [Duration::ZERO, Duration::from_millis(1500)] {
            assert_eq!(
                line_of(Step::new(duration, Target::FreeRide)),
                Err(TextError::FractionalDuration { step: 1 })
            );
        }
    }

    #[test]
    fn a_cue_the_server_would_misread_is_refused() {
        for cue in [
            "Interval 2 of 3",
            "70% effort",
            "Ramp up",
            "Press lap",
            "two\nlines",
        ] {
            let step = Step::new(seconds(60), Target::percent(50.0)).with_cue(cue);
            assert!(line_of(step).is_err(), "{cue}");
        }
        let step = Step::new(seconds(60), Target::percent(50.0)).with_cue("Seated, over/under");
        assert_eq!(
            line_of(step).as_deref(),
            Ok("- Seated, over/under 1m 50%\n")
        );
    }

    #[test]
    fn numbers_that_make_no_sense_are_refused() {
        let range = |low, high| Target::percent_range(low, high);
        for target in [
            Target::percent(f64::NAN),
            Target::percent(-5.0),
            range(90.0, 80.0),
            Target::percent_ramp(50.0, f64::INFINITY),
            Target::watts(-1.0),
        ] {
            assert_eq!(
                line_of(Step::new(seconds(60), target)),
                Err(TextError::InvalidTarget { step: 1 })
            );
        }
        for cadence in [
            CadenceTarget::exactly(f32::NAN),
            CadenceTarget::between(90.0, 80.0),
        ] {
            let step = Step::new(seconds(60), Target::percent(50.0)).with_cadence(cadence);
            assert_eq!(line_of(step), Err(TextError::InvalidTarget { step: 1 }));
        }
    }

    #[test]
    fn a_changed_repetition_is_written_out() {
        let mut workout =
            Workout::new("w").repeat(2, &[Step::new(seconds(60), Target::percent(100.0))]);
        workout.steps[1].target = Target::percent(105.0);
        assert_eq!(to_text(&workout).as_deref(), Ok("- 1m 100%\n- 1m 105%\n"));
        workout.steps.pop();
        assert_eq!(to_text(&workout).as_deref(), Ok("- 1m 100%\n"));
    }

    #[test]
    fn an_inner_repeat_is_kept_when_the_outer_one_cannot_be() {
        let easy = Step::new(seconds(60), Target::percent(50.0));
        let hard = Step::new(seconds(30), Target::percent(120.0));
        let mut set = Workout::new("").repeat(2, &[hard]).steps;
        set.push(easy);
        assert_eq!(
            to_text(&Workout::new("w").repeat(2, &set)).as_deref(),
            Ok("2x\n- 30s 120%\n\n- 1m 50%\n\n2x\n- 30s 120%\n\n- 1m 50%\n")
        );
    }
}
