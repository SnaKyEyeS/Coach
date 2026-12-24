//! Zwift's workout files.
//!
//! There is no published specification; this follows files as Zwift and others
//! write them. Powers are fractions of FTP. How each element is read:
//!
//! | Element | Read as |
//! |---|---|
//! | `SteadyState` (also `SolidState`) with `Power` | steady |
//! | `SteadyState` with `PowerLow` and `PowerHigh` | a range |
//! | `Warmup`, `Ramp` | a ramp from `PowerLow` to `PowerHigh` |
//! | `Cooldown` | a ramp from the higher to the lower of the two: programs disagree on which attribute is the start, and a cool-down goes down |
//! | `IntervalsT` | a repeat of an on and an off step |
//! | `FreeRide`, `MaxEffort` | no target |
//!
//! The first message of a step (`textevent`) becomes its cue; later ones are
//! reported as left out.

use std::fmt::Write as _;
use std::time::Duration;

use coach_core::problem::{Problem, Problems, Report};
use coach_core::units::Watts;
use coach_core::workout::{CadenceTarget, Node, PowerUnit, Repeat, Step, Target, Workout};
use roxmltree::Node as Element;

use super::{Import, WriteError, check_step, convert, finish, laid_out, seconds, tidy};
use crate::xml::{child_text, escape, number, parse, place};

/// Reads a `.zwo` file. `name` is used if the file has none.
///
/// # Errors
/// Everything that is wrong with it, each with its line.
pub fn read(text: &str, name: &str) -> Result<Import, Problems> {
    let document = parse(text)?;
    let root = document.root_element();
    if root.tag_name().name() != "workout_file" {
        return Err(Problems::one(
            place(root),
            "is not a Zwift workout: it must be <workout_file>",
        ));
    }
    if let Some(sport) = child_text(root, "sportType")
        && !sport.eq_ignore_ascii_case("bike")
    {
        return Err(Problems::one(
            "<sportType>",
            format!("must be bike, not {sport}"),
        ));
    }
    let Some(steps) = root.children().find(|n| n.has_tag_name("workout")) else {
        return Err(Problems::one(place(root), "has no <workout>"));
    };
    let mut reader = Reader::default();
    let nodes = steps
        .children()
        .filter(Element::is_element)
        .filter_map(|element| reader.element(element))
        .collect();
    let tags = root
        .children()
        .filter(|n| n.has_tag_name("tags"))
        .flat_map(|tags| tags.children())
        .filter_map(|tag| tag.attribute("name"))
        .map(|tag| tag.trim().to_owned())
        .filter(|tag| !tag.is_empty())
        .collect();
    let workout = Workout {
        name: child_text(root, "name").unwrap_or(name).to_owned(),
        description: child_text(root, "description")
            .unwrap_or_default()
            .to_owned(),
        tags,
        steps: nodes,
    };
    finish(reader.report, workout, None, reader.left_out)
}

#[derive(Default)]
struct Reader {
    report: Report,
    left_out: Vec<Problem>,
}

impl Reader {
    fn element(&mut self, element: Element<'_, '_>) -> Option<Node> {
        let mut report = std::mem::take(&mut self.report);
        let node = report.field(&place(element), |report| self.convert(element, report));
        self.report = report;
        node
    }

    fn convert(&mut self, element: Element<'_, '_>, report: &mut Report) -> Option<Node> {
        let kind = element.tag_name().name();
        if kind == "IntervalsT" {
            return self.intervals(element, report);
        }
        let (low, high) = ("PowerLow", "PowerHigh");
        let target = match kind {
            "SteadyState" | "SolidState" => {
                if element.has_attribute(low) && element.has_attribute(high) {
                    let (low, high) = (
                        percent(element, low, report),
                        percent(element, high, report),
                    );
                    let (low, high) = (low?, high?);
                    Some(Target::percent_range(low.min(high), low.max(high)))
                } else {
                    required(element, "Power", report).map(Target::percent)
                }
            }
            "Warmup" | "Ramp" | "Cooldown" => {
                let ends = (
                    required(element, low, report),
                    required(element, high, report),
                );
                let (from, to) = (ends.0?, ends.1?);
                Some(if kind == "Cooldown" {
                    Target::percent_ramp(from.max(to), from.min(to))
                } else {
                    Target::percent_ramp(from, to)
                })
            }
            "FreeRide" | "Freeride" | "MaxEffort" => Some(Target::FreeRide),
            _ => {
                report.problem("is not a kind of step this app knows");
                return None;
            }
        };
        let duration = duration(element, "Duration", report);
        let step = Step {
            cadence: cadence(element, "Cadence", report),
            ..Step::new(duration?, target?)
        }
        .with_cue(self.cue(element));
        check_step(report, &step).then(|| step.into())
    }

    fn intervals(&mut self, element: Element<'_, '_>, report: &mut Report) -> Option<Node> {
        let times = number(element, "Repeat", report);
        let times = match times {
            Some(times) if times >= 1.0 && times.fract() == 0.0 && times <= 1000.0 => times as u32,
            _ => {
                report.field("Repeat", |r| {
                    r.problem("must be a whole number from 1 to 1000")
                });
                return None;
            }
        };
        let mut half = |which: &str, cadence_name: &str| -> Option<Option<Step>> {
            let length = format!("{which}Duration");
            // A block without rest is written with a rest of no length.
            if number(element, &length, report) == Some(0.0) {
                return Some(None);
            }
            let duration = duration(element, &length, report);
            let power = [format!("Power{which}Low"), format!("Power{which}High")];
            let target = if power
                .iter()
                .all(|name| element.has_attribute(name.as_str()))
            {
                let low = percent(element, &power[0], report);
                let high = percent(element, &power[1], report);
                let (low, high) = (low?, high?);
                Some(Target::percent_range(low.min(high), low.max(high)))
            } else {
                required(element, &format!("{which}Power"), report).map(Target::percent)
            };
            let step = Step {
                cadence: cadence(element, cadence_name, report),
                ..Step::new(duration?, target?)
            };
            check_step(report, &step).then_some(Some(step))
        };
        let (on, off) = (half("On", "Cadence"), half("Off", "CadenceResting"));
        let mut steps: Vec<Step> = [on?, off?].into_iter().flatten().collect();
        let cue = self.cue(element);
        if let Some(first) = steps.first_mut() {
            *first = first.clone().with_cue(cue);
        } else {
            report.problem("lasts no time at all");
            return None;
        }
        let steps = steps.into_iter().map(Node::Step).collect();
        Some(Repeat { times, steps }.into())
    }

    /// The first message of a step; the others are noted as left out.
    fn cue(&mut self, element: Element<'_, '_>) -> String {
        let mut messages = element
            .children()
            .filter(|n| n.tag_name().name().eq_ignore_ascii_case("textevent"))
            .filter_map(|n| Some((n, n.attribute("message")?.trim())))
            .filter(|(_, message)| !message.is_empty());
        let first = messages.next().map(|(_, message)| message.to_owned());
        self.left_out
            .extend(messages.map(|(node, message)| Problem {
                path: place(node),
                message: format!("a step has one message only: \"{message}\" is left out"),
            }));
        first.unwrap_or_default()
    }
}

fn required(element: Element<'_, '_>, name: &str, report: &mut Report) -> Option<f64> {
    report.ensure(element.has_attribute(name), name, "is missing");
    percent(element, name, report)
}

/// A fraction of FTP, in percent.
fn percent(element: Element<'_, '_>, name: &str, report: &mut Report) -> Option<f64> {
    number(element, name, report).map(|fraction| tidy(fraction * 100.0))
}

fn duration(element: Element<'_, '_>, name: &str, report: &mut Report) -> Option<Duration> {
    if !element.has_attribute(name) {
        report.ensure(false, name, "is missing");
        return None;
    }
    let value = number(element, name, report)?;
    let duration = seconds(value);
    report.ensure(
        duration.is_some(),
        name,
        format!("must be a number of seconds up to 12 hours, not {value}"),
    );
    duration
}

/// `Cadence`, or `CadenceLow` and `CadenceHigh`. Zero means none.
fn cadence(element: Element<'_, '_>, name: &str, report: &mut Report) -> Option<CadenceTarget> {
    let low = number(element, &format!("{name}Low"), report);
    let high = number(element, &format!("{name}High"), report);
    let (low, high) = match (low, high) {
        (Some(low), Some(high)) => (low.min(high), low.max(high)),
        _ => number(element, name, report).map(|rpm| (rpm, rpm))?,
    };
    (high != 0.0).then(|| CadenceTarget::between(low as f32, high as f32))
}

/// Writes a `.zwo` file. Targets in watts need an `ftp`.
///
/// A block of two plain steps becomes `IntervalsT`; every other repeat is
/// written out. A range is written with its bounds, and its middle as `Power`
/// for programs that only read that.
///
/// # Errors
/// [`WriteError`].
pub fn write(workout: &Workout, ftp: Option<Watts>) -> Result<String, WriteError> {
    let count = laid_out(workout)?.len();
    let mut writer = Writer {
        text: String::new(),
        ftp,
        step: 0,
        count,
    };
    writer.nodes(&workout.steps)?;
    let mut tags = String::new();
    for tag in &workout.tags {
        let _ = write!(tags, "<tag name=\"{}\"/>", escape(tag));
    }
    Ok(format!(
        "<workout_file>\n  <author>Coach</author>\n  <name>{}</name>\n  \
         <description>{}</description>\n  <sportType>bike</sportType>\n  \
         <tags>{tags}</tags>\n  <workout>\n{}  </workout>\n</workout_file>\n",
        escape(&workout.name),
        escape(&workout.description),
        writer.text,
    ))
}

struct Writer {
    text: String,
    ftp: Option<Watts>,
    /// Steps written so far, repeats laid out.
    step: usize,
    count: usize,
}

impl Writer {
    fn nodes(&mut self, nodes: &[Node]) -> Result<(), WriteError> {
        for node in nodes {
            match node {
                Node::Step(step) => self.step(step)?,
                Node::Repeat(repeat) => {
                    if !self.intervals(repeat)? {
                        for _ in 0..repeat.times {
                            self.nodes(&repeat.steps)?;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    /// Writes a block as `IntervalsT` if it is one.
    fn intervals(&mut self, repeat: &Repeat) -> Result<bool, WriteError> {
        let [Node::Step(on), Node::Step(off)] = repeat.steps.as_slice() else {
            return Ok(false);
        };
        let is_plain = |step: &Step| {
            matches!(step.target, Target::Steady { .. })
                && step.cadence.is_none_or(|c| c.low == c.high)
        };
        if !is_plain(on) || !is_plain(off) || off.cue.is_some() {
            return Ok(false);
        }
        self.step += 1;
        let on_power = self.percent(on.target)?;
        self.step += 1;
        let off_power = self.percent(off.target)?;
        self.step += 2 * (repeat.times as usize).saturating_sub(1);
        let (
            Target::Steady {
                value: on_power, ..
            },
            Target::Steady {
                value: off_power, ..
            },
        ) = (on_power, off_power)
        else {
            return Ok(false);
        };
        let mut attributes = format!(
            "Repeat=\"{}\" OnDuration=\"{}\" OffDuration=\"{}\" OnPower=\"{}\" OffPower=\"{}\"",
            repeat.times,
            on.duration.as_secs_f64(),
            off.duration.as_secs_f64(),
            fraction(on_power),
            fraction(off_power),
        );
        for (name, step) in [("Cadence", on), ("CadenceResting", off)] {
            if let Some(cadence) = step.cadence {
                let _ = write!(attributes, " {name}=\"{}\"", cadence.low.0);
            }
        }
        self.element("IntervalsT", &attributes, on.cue.as_deref());
        Ok(true)
    }

    fn step(&mut self, step: &Step) -> Result<(), WriteError> {
        self.step += 1;
        let mut attributes = format!("Duration=\"{}\"", step.duration.as_secs_f64());
        let bounds = |low: f64, high: f64| {
            format!(
                " PowerLow=\"{}\" PowerHigh=\"{}\"",
                fraction(low),
                fraction(high)
            )
        };
        let kind = match self.percent(step.target)? {
            Target::Steady { value, .. } => {
                let _ = write!(attributes, " Power=\"{}\"", fraction(value));
                "SteadyState"
            }
            Target::Range { low, high, .. } => {
                let middle = fraction(f64::midpoint(low, high));
                let _ = write!(attributes, " Power=\"{middle}\"{}", bounds(low, high));
                "SteadyState"
            }
            Target::Ramp { from, to, .. } => {
                attributes.push_str(&bounds(from, to));
                if self.step == 1 && from <= to {
                    "Warmup"
                } else if self.step == self.count && from >= to {
                    "Cooldown"
                } else {
                    "Ramp"
                }
            }
            Target::FreeRide => "FreeRide",
        };
        if let Some(cadence) = step.cadence {
            let _ = if cadence.low == cadence.high {
                write!(attributes, " Cadence=\"{}\"", cadence.low.0)
            } else {
                write!(
                    attributes,
                    " CadenceLow=\"{}\" CadenceHigh=\"{}\"",
                    cadence.low.0, cadence.high.0
                )
            };
        }
        self.element(kind, &attributes, step.cue.as_deref());
        Ok(())
    }

    fn percent(&self, target: Target) -> Result<Target, WriteError> {
        convert(target, PowerUnit::PercentFtp, self.ftp)
            .ok_or(WriteError::NeedsFtp { step: self.step })
    }

    fn element(&mut self, kind: &str, attributes: &str, cue: Option<&str>) {
        // Writing to a string cannot fail.
        let _ = match cue {
            None => writeln!(self.text, "    <{kind} {attributes}/>"),
            Some(cue) => writeln!(
                self.text,
                "    <{kind} {attributes}>\n      \
                 <textevent timeoffset=\"0\" message=\"{}\"/>\n    </{kind}>",
                escape(cue)
            ),
        };
    }
}

fn fraction(percent: f64) -> f64 {
    (percent * 1e6).round() / 1e8
}
