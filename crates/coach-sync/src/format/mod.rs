//! Workout files of other programs, to and from [`Workout`].
//!
//! | Format | Read | Write | Module |
//! |---|---|---|---|
//! | Zwift `.zwo` | yes | yes | [`zwo`] |
//! | `.erg` (watts), `.mrc` (% FTP) | yes | yes | [`erg`] |
//! | FIT workout | yes | yes | [`fit_workout`] |
//! | intervals.icu `workout_doc` | yes | the server does not take it | [`intervals_icu`] |
//! | intervals.icu workout text | no | yes | [`intervals_icu`] |
//!
//! A reader reports every mistake it finds with its place in the file. What a
//! file says and a [`Workout`] cannot hold is not dropped in silence: it is
//! listed in [`Import::left_out`].

pub mod erg;
pub mod fit_workout;
pub mod zwo;

use std::time::Duration;

use coach_core::problem::{Problem, Problems, Report, Validate as _};
use coach_core::units::Watts;
use coach_core::workout::{Limits, Node, PowerUnit, Step, Target, Workout};

/// intervals.icu's two formats. They live in the core, where `coach-cli` uses
/// them, and are to be reached through this name.
pub use coach_core::workout::intervals_icu;

/// A workout read from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Import {
    /// The workout, checked.
    pub workout: Workout,
    /// The FTP the file was made for, if it says.
    pub ftp: Option<Watts>,
    /// What the file says and the workout does not, with its place.
    pub left_out: Vec<Problem>,
}

/// The kinds of workout files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum WorkoutFormat {
    /// Our own JSON ([`coach_core::workout::json`]).
    Coach,
    /// Zwift.
    Zwo,
    /// `.erg` or `.mrc`.
    Erg,
    /// A FIT workout.
    Fit,
}

impl WorkoutFormat {
    /// Tells the format by the content; the extension of a file is often wrong.
    #[must_use]
    pub fn of(bytes: &[u8]) -> Option<Self> {
        if bytes.get(8..12) == Some(b".FIT") {
            return Some(Self::Fit);
        }
        let start = String::from_utf8_lossy(&bytes[..bytes.len().min(4096)]).to_lowercase();
        let start = start.trim_start_matches('\u{feff}').trim_start();
        if start.starts_with('{') {
            Some(Self::Coach)
        } else if start.contains("<workout_file") {
            Some(Self::Zwo)
        } else if start.contains("[course") {
            Some(Self::Erg)
        } else {
            None
        }
    }
}

/// Reads a workout file of any known format. `name` is what to call the workout
/// if the file does not say, usually the name of the file.
///
/// # Errors
/// Everything that is wrong with it.
pub fn read(bytes: &[u8], name: &str) -> Result<Import, Problems> {
    let format = WorkoutFormat::of(bytes).ok_or_else(|| {
        Problems::one(
            "",
            "is not a workout file this app knows (JSON, ZWO, ERG, MRC, FIT)",
        )
    })?;
    match format {
        WorkoutFormat::Fit => fit_workout::read(bytes, name),
        WorkoutFormat::Coach => Ok(Import {
            workout: Workout::from_json(text(bytes)?)?,
            ftp: None,
            left_out: Vec::new(),
        }),
        WorkoutFormat::Zwo => zwo::read(text(bytes)?, name),
        WorkoutFormat::Erg => erg::read(text(bytes)?, name),
    }
}

fn text(bytes: &[u8]) -> Result<&str, Problems> {
    let text = std::str::from_utf8(bytes).map_err(|error| {
        Problems::one(format!("byte {}", error.valid_up_to()), "is not UTF-8 text")
    })?;
    Ok(text.trim_start_matches('\u{feff}'))
}

/// Why a workout cannot be written in a format.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum WriteError {
    /// It is not a workout that can be ridden.
    #[error("the workout is not valid: {0}")]
    Invalid(#[from] Problems),
    /// A step has a target in the unit the format does not have, and there is no
    /// FTP to convert it with.
    #[error("step {step} cannot be converted between watts and % of FTP without an FTP")]
    NeedsFtp {
        /// Which, from 1, repeats laid out.
        step: usize,
    },
    /// The format has no way to say it.
    #[error("step {step} {what}, which the format cannot express")]
    NotExpressible {
        /// Which, from 1, repeats laid out.
        step: usize,
        /// What it is, as the rest of a sentence about the step.
        what: &'static str,
    },
    /// The FIT encoder refused it: a bug.
    #[error("the file could not be encoded: {0}")]
    Encoder(String),
}

/// Checks one step where it stands in a file, so that the error names that
/// place and not the place in the finished workout.
fn check_step(report: &mut Report, step: &Step) -> bool {
    let alone = Workout::new("step").step(step.clone());
    match alone.validate() {
        Ok(()) => true,
        Err(problems) => {
            for problem in problems.all() {
                let within = problem
                    .path
                    .strip_prefix("steps[0]")
                    .unwrap_or(&problem.path);
                let within = within.trim_start_matches('.');
                report.problem(if within.is_empty() {
                    problem.message.clone()
                } else {
                    format!("{within} {}", problem.message)
                });
            }
            false
        }
    }
}

/// Ends the reading of a file: its own mistakes, or else those of the workout as
/// a whole.
fn finish(
    report: Report,
    workout: Workout,
    ftp: Option<Watts>,
    left_out: Vec<Problem>,
) -> Result<Import, Problems> {
    report.finish()?;
    workout.validate()?;
    Ok(Import {
        workout,
        ftp,
        left_out,
    })
}

/// Removes what binary fractions add to a decimal one: 0.55 × 100 is
/// 55.00000000000001.
fn tidy(value: f64) -> f64 {
    (value * 1e6).round() / 1e6
}

/// A target in another unit; `None` if that takes an FTP and there is none.
fn convert(target: Target, to: PowerUnit, ftp: Option<Watts>) -> Option<Target> {
    let factor = |from: PowerUnit| {
        if from == to {
            return Some(1.0);
        }
        let ftp = ftp.filter(|watts| watts.0 > 0)?.as_f64();
        Some(match to {
            PowerUnit::Watts => ftp / 100.0,
            PowerUnit::PercentFtp => 100.0 / ftp,
        })
    };
    Some(match target {
        Target::Steady { value, unit } => Target::Steady {
            value: tidy(value * factor(unit)?),
            unit: to,
        },
        Target::Range { low, high, unit } => {
            let factor = factor(unit)?;
            Target::Range {
                low: tidy(low * factor),
                high: tidy(high * factor),
                unit: to,
            }
        }
        Target::Ramp {
            from,
            to: end,
            unit,
        } => {
            let factor = factor(unit)?;
            Target::Ramp {
                from: tidy(from * factor),
                to: tidy(end * factor),
                unit: to,
            }
        }
        Target::FreeRide => Target::FreeRide,
    })
}

/// The steps as they are ridden, repeats laid out, of a workout that has been
/// checked.
fn laid_out(workout: &Workout) -> Result<Vec<Step>, WriteError> {
    fn walk(nodes: &[Node], steps: &mut Vec<Step>) {
        for node in nodes {
            match node {
                Node::Step(step) => steps.push(step.clone()),
                Node::Repeat(repeat) => {
                    for _ in 0..repeat.times {
                        walk(&repeat.steps, steps);
                    }
                }
            }
        }
    }
    // The check bounds how many steps there can be.
    workout.validate()?;
    let mut steps = Vec::new();
    walk(&workout.steps, &mut steps);
    Ok(steps)
}

/// Whole seconds from a number in a file, `None` if it is none.
fn seconds(value: f64) -> Option<Duration> {
    let longest = Limits::default().max_total.as_secs_f64();
    (value.is_finite() && value > 0.0 && value <= longest)
        .then(|| Duration::from_secs_f64((value * 1000.0).round() / 1000.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_content_tells_the_format() {
        for (content, format) in [
            (&b"{\"name\": 1}"[..], Some(WorkoutFormat::Coach)),
            (
                b"<?xml version='1.0'?>\n<workout_file>",
                Some(WorkoutFormat::Zwo),
            ),
            (b"\xef\xbb\xbf[COURSE HEADER]", Some(WorkoutFormat::Erg)),
            (
                b"\x0e\x20\x00\x00\x00\x00\x00\x00.FIT\x00\x00",
                Some(WorkoutFormat::Fit),
            ),
            (b"", None),
            (b"hello", None),
        ] {
            assert_eq!(WorkoutFormat::of(content), format);
        }
        assert!(read(b"", "x").is_err());
    }

    #[test]
    fn a_workout_without_a_format_marker_is_ours() {
        let json = r#"{"name":"W","steps":[{"duration_s":60,"target":{"type":"free_ride"}}]}"#;
        assert!(read(json.as_bytes(), "x").is_ok_and(|import| import.workout.name == "W"));
        assert!(read(b"{\"name\": \"W\", \"steps\": [", "x").is_err());
    }
}
