//! Workouts as FIT files, as head units take them.
//!
//! A FIT step has a duration, a target and an intensity. Power is a number up to
//! 1000 for % of FTP, and above for watts plus 1000. A repeat is a step of its
//! own behind the block: "back to step n until done m times". There are no
//! ramps; [`write()`] sends one as the range it covers.
//!
//! Read are steps that last a time, with a power target or none. A step until
//! the lap button, a distance or a heart rate cannot be ridden by the clock and is
//! an error, not a guess; so are power zones, whose bounds are in the device.

use std::time::Duration;

use coach_core::problem::{Problem, Problems, Report};
use coach_core::workout::{CadenceTarget, Node, PowerUnit, Repeat, Step, Target, Workout};
use rustyfit::profile::{mesgdef, typedef};
use rustyfit::proto::Message;

use super::{Import, WriteError, check_step, finish, laid_out};
use crate::fit::{decode, encode};

/// Added to watts, to tell them from a percentage.
const WATTS_OFFSET: u32 = 1000;
const NONE: u32 = u32::MAX;

/// Reads a FIT workout. `name` is used if the file has none.
///
/// # Errors
/// Everything that is wrong with it; steps are counted from 1.
pub fn read(bytes: &[u8], name: &str) -> Result<Import, Problems> {
    let messages = decode(bytes, typedef::File::WORKOUT, "a workout")
        .map_err(|error| Problems::one("", error.to_string()))?;
    let of = |kind| messages.iter().filter(move |m: &&Message| m.num == kind);
    let head = of(typedef::MesgNum::WORKOUT)
        .next()
        .map(mesgdef::Workout::from);
    let mut report = Report::default();
    let mut left_out = Vec::new();
    // Every element knows which step of the file it began at, for the repeats.
    let mut nodes: Vec<(usize, Node)> = Vec::new();
    for (index, message) in of(typedef::MesgNum::WORKOUT_STEP).enumerate() {
        let step = mesgdef::WorkoutStep::from(message);
        report.field(&format!("step {}", index + 1), |report| {
            if step.duration_type == typedef::WktStepDuration::REPEAT_UNTIL_STEPS_CMPLT {
                fold(&step, index, &mut nodes, report);
            } else if let Some(step) = convert(&step, index, &mut left_out, report) {
                nodes.push((index, step.into()));
            }
        });
    }
    let text = |of: fn(&mesgdef::Workout) -> &str| {
        let text = head.as_ref().map(of).unwrap_or_default().trim();
        (!text.is_empty()).then(|| text.to_owned())
    };
    let workout = Workout {
        name: text(|head| &head.wkt_name).unwrap_or_else(|| name.to_owned()),
        description: text(|head| &head.wkt_description).unwrap_or_default(),
        tags: Vec::new(),
        steps: nodes.into_iter().map(|(_, node)| node).collect(),
    };
    finish(report, workout, None, left_out)
}

/// Puts the steps from the one named on into a repeat.
fn fold(
    step: &mesgdef::WorkoutStep,
    index: usize,
    nodes: &mut Vec<(usize, Node)>,
    report: &mut Report,
) {
    let (first, times) = (step.duration_value as usize, step.target_value);
    let from = nodes.iter().position(|(start, _)| *start == first);
    match from {
        Some(from) if (1..=1000).contains(&times) => {
            let steps = nodes.drain(from..).map(|(_, node)| node).collect();
            nodes.push((first, Repeat { times, steps }.into()));
        }
        _ => report.problem(format!(
            "repeats from step {} on, {times} times: that is not a block before step {}",
            first.saturating_add(1),
            index + 1
        )),
    }
}

fn convert(
    step: &mesgdef::WorkoutStep,
    index: usize,
    left_out: &mut Vec<Problem>,
    report: &mut Report,
) -> Option<Step> {
    let mut is_right = true;
    if step.duration_type != typedef::WktStepDuration::TIME || step.duration_value == NONE {
        report.problem(format!(
            "must last a time, not until \"{}\"",
            step.duration_type
        ));
        is_right = false;
    }
    let mut cadence = None;
    let (low, high) = (step.custom_target_value_low, step.custom_target_value_high);
    let target = match step.target_type {
        typedef::WktStepTarget::OPEN | typedef::WktStepTarget(u8::MAX) => Some(Target::FreeRide),
        typedef::WktStepTarget::CADENCE => {
            if low != NONE && high != NONE && low > 0 {
                cadence = Some(CadenceTarget::between(low as f32, high as f32));
            }
            Some(Target::FreeRide)
        }
        typedef::WktStepTarget::POWER => power(step, report),
        other => {
            report.problem(format!("has a target of \"{other}\", not power"));
            None
        }
    };
    let name = [&step.wkt_step_name, &step.notes].map(|text| text.trim());
    let cue = name.into_iter().find(|text| !text.is_empty());
    if name[0] != name[1] && name.iter().all(|text| !text.is_empty()) {
        left_out.push(Problem {
            path: format!("step {}", index + 1),
            message: format!("a step has one message only: \"{}\" is left out", name[1]),
        });
    }
    let step = Step {
        cadence,
        ..Step::new(Duration::from_millis(step.duration_value.into()), target?)
    }
    .with_cue(cue.unwrap_or_default());
    (is_right && check_step(report, &step)).then_some(step)
}

fn power(step: &mesgdef::WorkoutStep, report: &mut Report) -> Option<Target> {
    let (low, high) = (step.custom_target_value_low, step.custom_target_value_high);
    if !matches!(step.target_value, 0 | NONE) {
        report.problem(format!(
            "has power zone {} as its target: the file does not say what that is",
            step.target_value
        ));
        return None;
    }
    if low == NONE || high == NONE {
        report.problem("has a power target without its bounds");
        return None;
    }
    let is_watts = |value: u32| value > WATTS_OFFSET;
    if is_watts(low) != is_watts(high) {
        report.problem("has a power target of % of FTP at one end and watts at the other");
        return None;
    }
    let (unit, offset) = if is_watts(low) {
        (PowerUnit::Watts, WATTS_OFFSET)
    } else {
        (PowerUnit::PercentFtp, 0)
    };
    let [low, high] = [low.min(high), low.max(high)].map(|value| f64::from(value - offset));
    Some(if low == high {
        Target::Steady { value: low, unit }
    } else {
        Target::Range { low, high, unit }
    })
}

/// Writes a FIT workout. Percentages and watts are rounded to whole ones, a ramp
/// becomes the range it covers, and a cadence is only kept where there is no
/// power target: a step has one target.
///
/// # Errors
/// [`WriteError`].
pub fn write(workout: &Workout) -> Result<Vec<u8>, WriteError> {
    laid_out(workout)?;
    let mut steps = Vec::new();
    push(&workout.steps, &mut steps);

    let mut file = mesgdef::FileId::new();
    file.r#type = typedef::File::WORKOUT;
    file.manufacturer = typedef::Manufacturer::DEVELOPMENT;
    file.product = coach_record::fit::ids::PRODUCT;
    file.serial_number = coach_record::fit::ids::SERIAL;
    // The same workout gives the same bytes: no time of writing.
    file.time_created = typedef::DateTime::MIN;

    let mut head = mesgdef::Workout::new();
    head.sport = typedef::Sport::CYCLING;
    head.wkt_name = shorten(&workout.name).into();
    head.num_valid_steps = u16::try_from(steps.len()).unwrap_or(u16::MAX);

    let mut messages: Vec<Message> = vec![file.into(), head.into()];
    messages.extend(steps.into_iter().map(Message::from));
    encode(messages).map_err(WriteError::Encoder)
}

fn push(nodes: &[Node], steps: &mut Vec<mesgdef::WorkoutStep>) {
    for node in nodes {
        let first = steps.len();
        let mut message = match node {
            Node::Step(step) => plain(step),
            Node::Repeat(repeat) => {
                push(&repeat.steps, steps);
                let mut message = mesgdef::WorkoutStep::new();
                message.duration_type = typedef::WktStepDuration::REPEAT_UNTIL_STEPS_CMPLT;
                message.duration_value = first as u32;
                message.target_value = repeat.times;
                message
            }
        };
        message.message_index =
            typedef::MessageIndex(u16::try_from(steps.len()).unwrap_or(u16::MAX));
        steps.push(message);
    }
}

fn plain(step: &Step) -> mesgdef::WorkoutStep {
    let mut message = mesgdef::WorkoutStep::new();
    message.duration_type = typedef::WktStepDuration::TIME;
    message.duration_value = u32::try_from(step.duration.as_millis()).unwrap_or(NONE - 1);
    message.intensity = typedef::Intensity::ACTIVE;
    if let Some(cue) = &step.cue {
        message.wkt_step_name = shorten(cue).into();
    }
    let bounds = match step.target {
        Target::Steady { value, unit } => Some((value, value, unit)),
        Target::Range { low, high, unit } => Some((low, high, unit)),
        Target::Ramp { from, to, unit } => Some((from.min(to), from.max(to), unit)),
        Target::FreeRide => None,
    };
    if let Some((low, high, unit)) = bounds {
        let value = |value: f64| match unit {
            PowerUnit::PercentFtp => value.round() as u32,
            // Zero watts would read as 1000 %.
            PowerUnit::Watts => WATTS_OFFSET + (value.round() as u32).max(1),
        };
        message.target_type = typedef::WktStepTarget::POWER;
        message.target_value = 0;
        message.custom_target_value_low = value(low);
        message.custom_target_value_high = value(high);
    } else if let Some(cadence) = step.cadence {
        message.target_type = typedef::WktStepTarget::CADENCE;
        message.target_value = 0;
        message.custom_target_value_low = cadence.low.0.round() as u32;
        message.custom_target_value_high = cadence.high.0.round() as u32;
    } else {
        message.target_type = typedef::WktStepTarget::OPEN;
    }
    message
}

/// A text field holds 255 bytes with the zero at its end.
fn shorten(text: &str) -> String {
    let mut short = String::new();
    for c in text.chars().filter(|c| *c != '\0') {
        if short.len() + c.len_utf8() > 250 {
            break;
        }
        short.push(c);
    }
    short
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(kind: typedef::File, steps: Vec<mesgdef::WorkoutStep>) -> Vec<u8> {
        let mut id = mesgdef::FileId::new();
        id.r#type = kind;
        let mut messages: Vec<Message> = vec![id.into()];
        messages.extend(steps.into_iter().map(Message::from));
        encode(messages).unwrap_or_else(|error| error.into_bytes())
    }

    fn error(steps: Vec<mesgdef::WorkoutStep>) -> String {
        read(&file(typedef::File::WORKOUT, steps), "w")
            .map_or_else(|e| e.to_string(), |_| String::new())
    }

    fn minute() -> mesgdef::WorkoutStep {
        plain(&Step::new(Duration::from_secs(60), Target::percent(50.0)))
    }

    #[test]
    fn what_cannot_be_ridden_by_the_clock_is_an_error_with_its_step() {
        let mut lap_button = minute();
        lap_button.duration_type = typedef::WktStepDuration::OPEN;
        let mut zone = minute();
        zone.target_value = 3;
        let mut heart = minute();
        heart.target_type = typedef::WktStepTarget::HEART_RATE;
        let mut mixed = minute();
        mixed.custom_target_value_high = 1200;
        for (step, words) in [
            (lap_button, "step 2: must last a time, not until \"open\""),
            (zone, "step 2: has power zone 3"),
            (heart, "step 2: has a target of \"heart_rate\""),
            (mixed, "step 2: has a power target of % of FTP at one end"),
        ] {
            let error = error(vec![minute(), step]);
            assert!(error.starts_with(words), "{error}");
        }
    }

    #[test]
    fn a_repeat_of_nothing_known_is_an_error() {
        let mut repeat = mesgdef::WorkoutStep::new();
        repeat.duration_type = typedef::WktStepDuration::REPEAT_UNTIL_STEPS_CMPLT;
        for (first, times) in [(5, 3), (0, 0), (0, NONE), (1, 2)] {
            repeat.duration_value = first;
            repeat.target_value = times;
            let error = error(vec![minute(), repeat.clone()]);
            assert!(error.starts_with("step 2: repeats from step"), "{error}");
        }
    }

    #[test]
    fn another_kind_of_fit_file_is_named() {
        let bytes = file(typedef::File::ACTIVITY, Vec::new());
        let error = read(&bytes, "w").map_err(|e| e.to_string());
        assert_eq!(
            error,
            Err("is a FIT file of type activity, not a workout".to_owned())
        );
    }
}
