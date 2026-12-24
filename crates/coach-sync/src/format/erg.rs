//! `.erg` and `.mrc` files: a line of power over time, in watts or in % of FTP.
//!
//! ```text
//! [COURSE HEADER]
//! DESCRIPTION = Sweet spot
//! FTP = 200
//! MINUTES WATTS
//! [END COURSE HEADER]
//! [COURSE DATA]
//! 0.00    100
//! 10.00   140
//! 10.00   180
//! 20.00   180
//! [END COURSE DATA]
//! [COURSE TEXT]
//! 600     Sweet spot    10
//! [END COURSE TEXT]
//! ```
//!
//! There is no published specification. The header line `MINUTES WATTS` or
//! `MINUTES PERCENT` decides the unit, whatever the file is called. Between two
//! points the power is steady or a ramp; two points at one time are a jump. Times
//! are rounded to whole seconds: many files give two decimals of a minute. A
//! text (seconds, message, seconds shown) becomes the cue of the step it falls
//! in, the first one of each.
//!
//! The format has no repeats, ranges, cadence or free riding. Repeats are found
//! again where the same steps follow each other. Ranges are written as their
//! middle, which is what ERG mode aims at; a free ride cannot be written.

use std::fmt::Write as _;
use std::time::Duration;

use coach_core::problem::{Problem, Problems, Report};
use coach_core::units::Watts;
use coach_core::workout::{Limits, Node, PowerUnit, Repeat, Step, Target, Workout};

use super::{Import, WriteError, check_step, convert, finish, laid_out, tidy};

/// Longest block looked for when repeats are found again.
const LONGEST_BLOCK: usize = 6;

struct Point {
    line: usize,
    second: u64,
    value: f64,
}

#[derive(Default)]
struct File {
    name: Option<String>,
    ftp: Option<Watts>,
    unit: Option<PowerUnit>,
    points: Vec<Point>,
    texts: Vec<(usize, f64, String)>,
}

/// Reads an `.erg` or `.mrc` file. `name` is used if the file does not describe
/// itself.
///
/// # Errors
/// Everything that is wrong with it, each with its line.
pub fn read(text: &str, name: &str) -> Result<Import, Problems> {
    let mut report = Report::default();
    let file = File::read(text, &mut report);
    let Some(unit) = file.unit else {
        report.field("[COURSE HEADER]", |report| {
            report.problem("must say MINUTES WATTS or MINUTES PERCENT");
        });
        return finish(report, Workout::new(name), None, Vec::new());
    };
    let mut steps = steps(&file.points, unit, &mut report);
    let left_out = cues(&mut steps, &file.texts);
    let workout = Workout {
        steps: fold(steps.into_iter().map(|(_, step)| step).collect()),
        ..Workout::new(file.name.unwrap_or_else(|| name.to_owned()))
    };
    finish(report, workout, file.ftp, left_out)
}

impl File {
    fn read(text: &str, report: &mut Report) -> Self {
        let mut file = Self::default();
        let mut section = String::new();
        for (line, content) in (1..).zip(text.lines()) {
            let content = content.trim();
            if content.is_empty() {
                continue;
            }
            if let Some(name) = content.strip_prefix('[') {
                section = name.trim_end_matches(']').trim().to_uppercase();
                continue;
            }
            report.field(&format!("line {line}"), |report| match section.as_str() {
                "COURSE HEADER" => file.header(content, report),
                "COURSE DATA" => file.point(line, content, report),
                "COURSE TEXT" => file.text(line, content, report),
                _ => {}
            });
        }
        file
    }

    fn header(&mut self, content: &str, report: &mut Report) {
        let Some((key, value)) = content.split_once('=') else {
            let words = content.to_uppercase();
            let mut words = words.split_whitespace();
            if words.next() == Some("MINUTES") {
                match words.next() {
                    Some("WATTS") => self.unit = Some(PowerUnit::Watts),
                    Some("PERCENT" | "PERCENTAGE" | "FTP" | "%") => {
                        self.unit = Some(PowerUnit::PercentFtp);
                    }
                    other => report.problem(format!(
                        "has the unit {}: must be WATTS or PERCENT",
                        other.unwrap_or("missing")
                    )),
                }
            }
            return;
        };
        let value = value.trim();
        match key.trim().to_uppercase().as_str() {
            "DESCRIPTION" if !value.is_empty() => self.name = Some(value.to_owned()),
            "FTP" => {
                let limits = Limits::default();
                let ftp = value.parse::<f64>().ok().map(Watts::rounded);
                self.ftp = ftp.filter(|ftp| (limits.min_ftp..=limits.max_ftp).contains(ftp));
                if self.ftp.is_none() {
                    report.problem(format!("FTP must be 50 to 600 W, not \"{value}\""));
                }
            }
            _ => {}
        }
    }

    fn point(&mut self, line: usize, content: &str, report: &mut Report) {
        let mut words = content.split_whitespace();
        let (minutes, value) = (words.next().unwrap_or_default(), words.next());
        // Lap marks: "LAP" alone or behind the point.
        if minutes.eq_ignore_ascii_case("lap") {
            return;
        }
        let longest = Limits::default().max_total.as_secs_f64();
        let second = minutes
            .parse::<f64>()
            .ok()
            .map(|minutes| (minutes * 60.0).round());
        let Some(second) = second.filter(|second| (0.0..=longest).contains(second)) else {
            report.problem(format!(
                "must begin with minutes from 0 to 720, not \"{minutes}\""
            ));
            return;
        };
        let value = value.unwrap_or_default();
        let Some(value) = value.parse::<f64>().ok().filter(|v| v.is_finite()) else {
            report.problem(format!("must have a power after the time, not \"{value}\""));
            return;
        };
        let second = second as u64;
        if self.points.last().is_some_and(|last| last.second > second) {
            report.problem("goes back in time");
            return;
        }
        self.points.push(Point {
            line,
            second,
            value,
        });
    }

    fn text(&mut self, line: usize, content: &str, report: &mut Report) {
        let (second, rest) = content
            .split_once(char::is_whitespace)
            .unwrap_or((content, ""));
        let Some(second) = second.parse::<f64>().ok().filter(|v| v.is_finite()) else {
            report.problem(format!(
                "must begin with a time in seconds, not \"{second}\""
            ));
            return;
        };
        // The last word is how long to show it, if it is a number behind a tab.
        let rest = rest.trim();
        let message = match rest.rsplit_once('\t') {
            Some((message, shown)) if shown.trim().parse::<f64>().is_ok() => message.trim(),
            _ => rest,
        };
        if !message.is_empty() {
            self.texts.push((line, second, message.to_owned()));
        }
    }
}

/// The steps between the points, each with the second it starts.
fn steps(points: &[Point], unit: PowerUnit, report: &mut Report) -> Vec<(u64, Step)> {
    let mut steps = Vec::new();
    if let Some(first) = points.first().filter(|first| first.second > 0) {
        report.field(&format!("line {}", first.line), |report| {
            report.problem("must be at 0 minutes: it is the first point");
        });
    }
    for pair in points.windows(2) {
        let (from, to) = (&pair[0], &pair[1]);
        if from.second == to.second {
            continue;
        }
        let target = if from.value == to.value {
            Target::Steady {
                value: from.value,
                unit,
            }
        } else {
            Target::Ramp {
                from: from.value,
                to: to.value,
                unit,
            }
        };
        let step = Step::new(Duration::from_secs(to.second - from.second), target);
        report.field(&format!("line {}", to.line), |report| {
            if check_step(report, &step) {
                steps.push((from.second, step.clone()));
            }
        });
    }
    steps
}

/// Gives each step the first text that falls in it.
fn cues(steps: &mut [(u64, Step)], texts: &[(usize, f64, String)]) -> Vec<Problem> {
    let mut left_out = Vec::new();
    for (line, second, message) in texts {
        let step = steps.iter_mut().find(|(start, step)| {
            let start = *start as f64;
            (start..start + step.duration.as_secs_f64()).contains(second)
        });
        match step {
            Some((_, step)) if step.cue.is_none() => step.cue = Some(message.clone()),
            _ => left_out.push(Problem {
                path: format!("line {line}"),
                message: format!("a step has one message only: \"{message}\" is left out"),
            }),
        }
    }
    left_out
}

/// Finds repeats: the shortest block that follows itself, from the front.
fn fold(steps: Vec<Step>) -> Vec<Node> {
    let mut nodes = Vec::new();
    let mut rest = steps.as_slice();
    while !rest.is_empty() {
        // A block of one step is no interval, only a line drawn twice.
        let found = (2..=LONGEST_BLOCK.min(rest.len() / 2)).find_map(|length| {
            let block = &rest[..length];
            let times = rest
                .chunks_exact(length)
                .take_while(|c| *c == block)
                .count();
            (times > 1).then_some((block, times))
        });
        match found {
            Some((block, times)) => {
                nodes.push(
                    Repeat {
                        times: times as u32,
                        steps: block.iter().cloned().map(Node::Step).collect(),
                    }
                    .into(),
                );
                rest = &rest[block.len() * times..];
            }
            None => {
                nodes.push(rest[0].clone().into());
                rest = &rest[1..];
            }
        }
    }
    nodes
}

/// Writes the workout in watts (`.erg`) or in % of FTP (`.mrc`). An `ftp` is
/// needed if a target is in the other unit.
///
/// # Errors
/// [`WriteError`].
pub fn write(workout: &Workout, unit: PowerUnit, ftp: Option<Watts>) -> Result<String, WriteError> {
    let (mut data, mut texts) = (String::new(), String::new());
    let mut start = 0;
    for (step, content) in (1..).zip(laid_out(workout)?) {
        let refuse = |what| WriteError::NotExpressible { step, what };
        if content.duration.subsec_nanos() != 0 {
            return Err(refuse("does not last whole seconds"));
        }
        let target = convert(content.target, unit, ftp).ok_or(WriteError::NeedsFtp { step })?;
        let (from, to) = match target {
            Target::Steady { value, .. } => (value, value),
            Target::Range { low, high, .. } => {
                let middle = tidy(f64::midpoint(low, high));
                (middle, middle)
            }
            Target::Ramp { from, to, .. } => (from, to),
            Target::FreeRide => return Err(refuse("is a free ride")),
        };
        let end = start + content.duration.as_secs();
        // Four decimals of a minute are 6 ms: seconds survive.
        for (second, value) in [(start, from), (end, to)] {
            let _ = writeln!(data, "{:.4}\t{value}", second as f64 / 60.0);
        }
        if let Some(cue) = &content.cue {
            let cue = cue.replace(['\t', '\n', '\r'], " ");
            let _ = writeln!(texts, "{start}\t{cue}\t10");
        }
        start = end;
    }
    let name = workout.name.replace(['\n', '\r'], " ");
    let ftp = ftp.map_or_else(String::new, |ftp| format!("FTP = {}\n", ftp.0));
    let unit = match unit {
        PowerUnit::Watts => "WATTS",
        PowerUnit::PercentFtp => "PERCENT",
    };
    Ok(format!(
        "[COURSE HEADER]\nVERSION = 2\nUNITS = ENGLISH\nDESCRIPTION = {name}\n{ftp}\
         MINUTES {unit}\n[END COURSE HEADER]\n[COURSE DATA]\n{data}[END COURSE DATA]\n\
         [COURSE TEXT]\n{texts}[END COURSE TEXT]\n"
    ))
}
