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

use crate::workout::{CadenceTarget, Limits, Node, PowerUnit, Repeat, Step, Target, Workout};

/// Words that have a meaning to the server's parser anywhere in a line.
const KEYWORDS: [&str; 6] = [
    "ramp",
    "freeride",
    "maxeffort",
    "hidepower",
    "/hidepower",
    "lap",
];

/// Why a workout cannot be written. Steps are numbered from 1, repeats laid
/// out.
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
    /// Nobody can ride so many steps.
    #[error("the workout has {count} steps, more than the {max} allowed")]
    TooManySteps {
        /// Steps once the repeats are laid out.
        count: usize,
        /// The limit.
        max: usize,
    },
}

/// Writes the steps of `workout`. Its name is not part of the text. The syntax
/// has no repeats within repeats: the outer one is written out, which rides the
/// same.
///
/// Percentages are rounded to 0.1, watts and cadence to whole numbers.
///
/// # Errors
/// [`TextError`] if a step cannot be expressed.
pub fn to_text(workout: &Workout) -> Result<String, TextError> {
    let (count, max) = (workout.step_count(), Limits::default().max_steps);
    if count > max {
        return Err(TextError::TooManySteps { count, max });
    }
    let mut writer = Writer::default();
    writer.nodes(&workout.steps)?;
    Ok(writer.text)
}

#[derive(Default)]
struct Writer {
    text: String,
    /// Steps written so far, repeats laid out.
    steps: usize,
    /// The last thing written was a repeat, which must be set apart.
    after_repeat: bool,
}

impl Writer {
    fn nodes(&mut self, nodes: &[Node]) -> Result<(), TextError> {
        for node in nodes {
            match node {
                Node::Step(step) => {
                    self.separate(false);
                    self.step(step)?;
                }
                Node::Repeat(repeat) => self.repeat(repeat)?,
            }
        }
        Ok(())
    }

    fn repeat(&mut self, repeat: &Repeat) -> Result<(), TextError> {
        let plain: Option<Vec<&Step>> = repeat
            .steps
            .iter()
            .map(|node| match node {
                Node::Step(step) => Some(step),
                Node::Repeat(_) => None,
            })
            .collect();
        let Some(block) = plain.filter(|block| repeat.times > 1 && !block.is_empty()) else {
            if !repeat.steps.is_empty() {
                for _ in 0..repeat.times {
                    self.nodes(&repeat.steps)?;
                }
            }
            return Ok(());
        };
        self.separate(true);
        // Writing to a string cannot fail.
        let _ = writeln!(self.text, "{}x", repeat.times);
        for step in &block {
            self.step(step)?;
        }
        self.steps += block.len() * (repeat.times as usize - 1);
        self.after_repeat = true;
        Ok(())
    }

    /// Leaves the blank line that a repeat needs before and after it.
    fn separate(&mut self, is_repeat: bool) {
        if (is_repeat || self.after_repeat) && !self.text.is_empty() {
            self.text.push('\n');
        }
        self.after_repeat = false;
    }

    fn step(&mut self, step: &Step) -> Result<(), TextError> {
        self.steps += 1;
        self.text.push_str(&line(self.steps, step)?);
        self.text.push('\n');
        Ok(())
    }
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
    fn an_inner_repeat_is_kept_and_the_outer_one_written_out() {
        let easy = Step::new(seconds(60), Target::percent(50.0));
        let hard = Step::new(seconds(30), Target::percent(120.0));
        let inner = Repeat {
            times: 2,
            steps: vec![hard.into()],
        };
        let nested = |times, last: Step| {
            to_text(&Workout::new("w").nest(times, vec![inner.clone().into(), last.into()]))
        };
        assert_eq!(
            nested(2, easy.clone()).as_deref(),
            Ok("2x\n- 30s 120%\n\n- 1m 50%\n\n2x\n- 30s 120%\n\n- 1m 50%\n")
        );
        // Steps are counted as ridden.
        assert_eq!(
            nested(2, easy.clone().with_cue("50%")).map_err(|error| error.to_string()),
            Err(TextError::AmbiguousCue {
                step: 3,
                cue: "50%".to_owned()
            }
            .to_string())
        );
        assert!(matches!(
            nested(u32::MAX, easy),
            Err(TextError::TooManySteps { .. })
        ));
    }

    #[test]
    fn a_block_ridden_once_or_never_is_no_repeat() {
        let step = Step::new(seconds(60), Target::percent(50.0));
        let times = |times| to_text(&Workout::new("w").repeat(times, core::slice::from_ref(&step)));
        assert_eq!(times(1).as_deref(), Ok("- 1m 50%\n"));
        assert_eq!(times(0).as_deref(), Ok(""));
    }
}
