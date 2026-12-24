//! Workouts as JSON: the form in which they are stored, exchanged as files and
//! written by a coach.
//!
//! ```json
//! {
//!   "format": "coach-workout",
//!   "version": 1,
//!   "name": "Sweet spot 3 × 10",
//!   "description": "Hard but steady.",
//!   "tags": ["sweet spot"],
//!   "steps": [
//!     {"duration_s": 600, "target": {"type": "ramp", "from": 45, "to": 70, "unit": "percent_ftp"}, "cue": "Warm-up"},
//!     {"repeat": 3, "steps": [
//!       {"duration_s": 600, "target": {"type": "range", "low": 87, "high": 92, "unit": "percent_ftp"}, "cue": "Sweet spot"},
//!       {"duration_s": 300, "target": {"type": "steady", "value": 50, "unit": "percent_ftp"}, "cue": "Easy"}
//!     ]},
//!     {"duration_s": 60, "target": {"type": "steady", "value": 250, "unit": "watts"}, "cadence_rpm": {"low": 60, "high": 70}},
//!     {"duration_s": 300, "target": {"type": "free_ride"}}
//!   ]
//! }
//! ```
//!
//! | Field | Meaning |
//! |---|---|
//! | `format`, `version` | Mark a file. Optional on reading; left out where a workout is part of something else, whose version then counts |
//! | `name` | Required |
//! | `description`, `tags` | Optional |
//! | `steps` | Steps and repeats in riding order. An element with `repeat` is a repeat: so many times its own `steps`, which may hold repeats again |
//! | `duration_s` | Seconds; fractions down to the millisecond are kept |
//! | `target` | Required, one of the four types above. `unit` is `percent_ftp` (100 is FTP) or `watts`. A step without a power target says so with `free_ride` |
//! | `cue` | Optional: what the rider reads |
//! | `cadence_rpm` | Optional; `low` and `high` are the same for a single cadence |
//!
//! A field that is not in this table is an error: it is a misspelling, or comes
//! from a newer version. A reader of version 1 refuses higher versions, so any
//! field added later needs a new version.
//!
//! Reading reports everything that is wrong at once, each with its place (see
//! [`crate::problem`]).

use core::time::Duration;

use serde::de::{Deserialize, Deserializer, Error as _};
use serde::ser::{Serialize, Serializer};
use serde_json::{Map, Value};

use super::model::{CadenceTarget, Node, PowerUnit, Repeat, Step, Target, Workout};
use super::resolve::{Limits, StepError, check_cadence, check_duration, resolve_target};
use crate::problem::{Problems, Report, Validate, other_version};
use crate::units::{Rpm, Watts};

/// Value of a workout file's `format` field.
pub const FORMAT: &str = "coach-workout";
/// Newest version of the format this code reads, and the one it writes.
pub const VERSION: u32 = 1;

/// Longest name, cue or other single line of text, in characters.
const LONGEST_LINE: usize = 200;
/// Longest description, in characters.
const LONGEST_TEXT: usize = 10_000;
/// Longest tag, in characters.
const LONGEST_TAG: usize = 50;
/// Most tags.
const MOST_TAGS: usize = 20;

impl Workout {
    /// Reads and checks a workout written in the format of [this
    /// module](self).
    ///
    /// # Errors
    /// Everything that is wrong with it.
    pub fn from_json(json: &str) -> Result<Self, Problems> {
        let value: Value =
            serde_json::from_str(json).map_err(|error| Problems::one("", error.to_string()))?;
        let mut report = Report::default();
        let workout = read_workout(&value, &mut report);
        report.finish()?;
        let workout = workout.ok_or_else(|| Problems::one("", "is not a workout"))?;
        workout.validate()?;
        Ok(workout)
    }

    /// Writes the workout as a file of its own.
    #[must_use]
    pub fn to_json(&self) -> String {
        #[derive(serde::Serialize)]
        struct File<'a> {
            format: &'static str,
            version: u32,
            #[serde(flatten)]
            workout: &'a Workout,
        }
        let file = File {
            format: FORMAT,
            version: VERSION,
            workout: self,
        };
        // Strings, numbers and lists of them: there is nothing to fail.
        serde_json::to_string_pretty(&file).unwrap_or_default()
    }
}

// Writing.

/// Writes whole numbers without a decimal point, as people do.
pub(super) fn number<S: Serializer>(value: &f64, serializer: S) -> Result<S::Ok, S::Error> {
    /// Above this a float is not a whole number exactly.
    const EXACT: f64 = 9_007_199_254_740_992.0;
    if value.fract() == 0.0 && value.abs() < EXACT {
        serializer.serialize_i64(*value as i64)
    } else {
        serializer.serialize_f64(*value)
    }
}

#[derive(serde::Serialize)]
struct Number(#[serde(serialize_with = "number")] f64);

#[derive(serde::Serialize)]
struct CadenceOut {
    low: Number,
    high: Number,
}

impl Serialize for Workout {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(serde::Serialize)]
        struct Out<'a> {
            name: &'a str,
            #[serde(skip_serializing_if = "str::is_empty")]
            description: &'a str,
            #[serde(skip_serializing_if = "<[String]>::is_empty")]
            tags: &'a [String],
            steps: &'a [Node],
        }
        Out {
            name: &self.name,
            description: &self.description,
            tags: &self.tags,
            steps: &self.steps,
        }
        .serialize(serializer)
    }
}

impl Serialize for Node {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        #[derive(serde::Serialize)]
        struct StepOut<'a> {
            duration_s: Number,
            target: &'a Target,
            #[serde(skip_serializing_if = "Option::is_none")]
            cue: Option<&'a str>,
            #[serde(skip_serializing_if = "Option::is_none")]
            cadence_rpm: Option<CadenceOut>,
        }
        #[derive(serde::Serialize)]
        struct RepeatOut<'a> {
            repeat: u32,
            steps: &'a [Node],
        }
        match self {
            Self::Step(step) => StepOut {
                duration_s: Number(step.duration.as_millis() as f64 / 1000.0),
                target: &step.target,
                cue: step.cue.as_deref(),
                cadence_rpm: step.cadence.map(|cadence| CadenceOut {
                    low: Number(cadence.low.0.into()),
                    high: Number(cadence.high.0.into()),
                }),
            }
            .serialize(serializer),
            Self::Repeat(repeat) => RepeatOut {
                repeat: repeat.times,
                steps: &repeat.steps,
            }
            .serialize(serializer),
        }
    }
}

// Reading.

impl<'de> Deserialize<'de> for Workout {
    /// Accepts anything of the right shape; [`Validate`] judges the values.
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let value = Value::deserialize(deserializer)?;
        let mut report = Report::default();
        let workout = read_workout(&value, &mut report);
        report.finish().map_err(D::Error::custom)?;
        workout.ok_or_else(|| D::Error::custom("is not a workout"))
    }
}

/// An object whose fields are being read.
struct Fields<'a>(&'a Map<String, Value>);

impl<'a> Fields<'a> {
    /// The object in `value`, whose fields must be among `known`.
    fn of(value: &'a Value, known: &[&str], report: &mut Report) -> Option<Self> {
        let Value::Object(map) = value else {
            report.problem(format!("must be an object, not {}", kind(value)));
            return None;
        };
        for name in map.keys().filter(|name| !known.contains(&name.as_str())) {
            report.field(name, |report| {
                report.problem(format!("is not a known field ({})", known.join(", ")));
            });
        }
        Some(Self(map))
    }

    /// A field's value; `null` counts as absent.
    fn get(&self, name: &str) -> Option<&'a Value> {
        self.0.get(name).filter(|value| !value.is_null())
    }

    /// Reads the field `name` with `read`, which is told where it is.
    fn optional<T>(
        &self,
        name: &str,
        report: &mut Report,
        read: impl FnOnce(&'a Value, &mut Report) -> Option<T>,
    ) -> Option<T> {
        let value = self.get(name)?;
        report.field(name, |report| read(value, report))
    }

    /// As [`optional`](Self::optional), for a field that must be there.
    fn required<T>(
        &self,
        name: &str,
        report: &mut Report,
        read: impl FnOnce(&'a Value, &mut Report) -> Option<T>,
    ) -> Option<T> {
        report.ensure(self.get(name).is_some(), name, "is missing");
        self.optional(name, report, read)
    }
}

/// What a value is, for a message.
fn kind(value: &Value) -> &'static str {
    match value {
        Value::Null => "null",
        Value::Bool(_) => "true or false",
        Value::Number(_) => "a number",
        Value::String(_) => "a text",
        Value::Array(_) => "a list",
        Value::Object(_) => "an object",
    }
}

fn text(value: &Value, report: &mut Report) -> Option<String> {
    let text = value.as_str();
    if text.is_none() {
        report.problem(format!("must be a text, not {}", kind(value)));
    }
    text.map(str::to_owned)
}

fn float(value: &Value, report: &mut Report) -> Option<f64> {
    let number = value.as_f64();
    if number.is_none() {
        report.problem(format!("must be a number, not {}", kind(value)));
    }
    number
}

fn count(value: &Value, report: &mut Report) -> Option<u32> {
    let number = value.as_u64().and_then(|n| u32::try_from(n).ok());
    if number.is_none() {
        report.problem(format!("must be a whole number, not {value}"));
    }
    number
}

fn list<T>(
    value: &Value,
    report: &mut Report,
    mut read: impl FnMut(&Value, &mut Report) -> Option<T>,
) -> Option<Vec<T>> {
    let Value::Array(values) = value else {
        report.problem(format!("must be a list, not {}", kind(value)));
        return None;
    };
    // Every element is read, so that every problem is found.
    let read: Vec<Option<T>> = values
        .iter()
        .enumerate()
        .map(|(index, value)| report.item(index, |report| read(value, report)))
        .collect();
    read.into_iter().collect()
}

fn read_workout(value: &Value, report: &mut Report) -> Option<Workout> {
    const KNOWN: [&str; 6] = ["format", "version", "name", "description", "tags", "steps"];
    let fields = Fields::of(value, &KNOWN, report)?;
    if let Some(format) = fields.optional("format", report, text) {
        report.ensure(
            format == FORMAT,
            "format",
            format!("must be \"{FORMAT}\", not \"{format}\""),
        );
    }
    if let Some(version) = fields.optional("version", report, count) {
        report.ensure(
            version == VERSION,
            "version",
            other_version(VERSION, version),
        );
    }
    let name = fields.required("name", report, text);
    let description = fields.optional("description", report, text);
    let tags = fields.optional("tags", report, |value, report| list(value, report, text));
    let steps = fields.required("steps", report, |value, report| {
        list(value, report, read_node)
    });
    Some(Workout {
        name: name?,
        description: description.unwrap_or_default(),
        tags: tags.unwrap_or_default(),
        steps: steps?,
    })
}

fn read_node(value: &Value, report: &mut Report) -> Option<Node> {
    if value.get("repeat").is_some() {
        let fields = Fields::of(value, &["repeat", "steps"], report)?;
        let times = fields.required("repeat", report, count);
        let steps = fields.required("steps", report, |value, report| {
            list(value, report, read_node)
        });
        return Some(
            Repeat {
                times: times?,
                steps: steps?,
            }
            .into(),
        );
    }
    let fields = Fields::of(
        value,
        &["duration_s", "target", "cue", "cadence_rpm"],
        report,
    )?;
    let duration = fields.required("duration_s", report, duration);
    let target = fields.required("target", report, read_target);
    let cue = fields.optional("cue", report, text);
    let cadence = fields.optional("cadence_rpm", report, read_cadence);
    Some(
        Step {
            cadence,
            ..Step::new(duration?, target?)
        }
        .with_cue(cue.unwrap_or_default())
        .into(),
    )
}

/// Seconds, to the nearest millisecond.
fn duration(value: &Value, report: &mut Report) -> Option<Duration> {
    /// Beyond this the milliseconds are not exact any more.
    const LONGEST_MS: f64 = 1e15;
    let seconds = float(value, report)?;
    let millis = (seconds * 1000.0).round();
    if !(0.0..=LONGEST_MS).contains(&millis) {
        report.problem(format!("must be a number of seconds, not {seconds}"));
        return None;
    }
    Some(Duration::from_millis(millis as u64))
}

fn read_cadence(value: &Value, report: &mut Report) -> Option<CadenceTarget> {
    let fields = Fields::of(value, &["low", "high"], report)?;
    let low = fields.required("low", report, float);
    let high = fields.required("high", report, float);
    Some(CadenceTarget {
        low: Rpm(low? as f32),
        high: Rpm(high? as f32),
    })
}

fn read_target(value: &Value, report: &mut Report) -> Option<Target> {
    const TYPES: &str = "steady, range, ramp or free_ride";
    let kind = value.get("type").and_then(Value::as_str);
    let known: &[&str] = match kind {
        Some("steady") => &["type", "value", "unit"],
        Some("range") => &["type", "low", "high", "unit"],
        Some("ramp") => &["type", "from", "to", "unit"],
        Some("free_ride") => &["type"],
        _ if value.is_object() => {
            report.field("type", |report| report.problem(format!("must be {TYPES}")));
            return None;
        }
        _ => &[],
    };
    let fields = Fields::of(value, known, report)?;
    if kind == Some("free_ride") {
        return Some(Target::FreeRide);
    }
    let unit = fields.required("unit", report, |value, report| match value.as_str() {
        Some("percent_ftp") => Some(PowerUnit::PercentFtp),
        Some("watts") => Some(PowerUnit::Watts),
        _ => {
            report.problem(format!("must be percent_ftp or watts, not {value}"));
            None
        }
    });
    let numbers: Vec<Option<f64>> = known[1..known.len() - 1]
        .iter()
        .map(|name| fields.required(name, report, float))
        .collect();
    let unit = unit?;
    match (kind?, numbers.as_slice()) {
        ("steady", &[Some(value)]) => Some(Target::Steady { value, unit }),
        ("range", &[Some(low), Some(high)]) => Some(Target::Range { low, high, unit }),
        ("ramp", &[Some(from), Some(to)]) => Some(Target::Ramp { from, to, unit }),
        _ => None,
    }
}

// Checking.

impl Validate for Workout {
    /// Checks everything that does not depend on the FTP, against the default
    /// [`Limits`].
    fn check(&self, report: &mut Report) {
        report.title("name", &self.name, LONGEST_LINE);
        report.text("description", &self.description, LONGEST_TEXT);
        report.ensure(
            self.tags.len() <= MOST_TAGS,
            "tags",
            format!("must be at most {MOST_TAGS}, not {}", self.tags.len()),
        );
        report.field("tags", |report| {
            for (index, tag) in self.tags.iter().enumerate() {
                report.item(index, |report| {
                    if tag.trim().is_empty() || tag.chars().count() > LONGEST_TAG {
                        report.problem(format!("must have 1 to {LONGEST_TAG} characters"));
                    }
                });
            }
        });
        let limits = Limits::default();
        report.field("steps", |report| check_nodes(&self.steps, &limits, report));
        for whole in [self.check_size(&limits), self.check_length(&limits)] {
            if let Err(error) = whole {
                report.field("steps", |report| report.problem(error.to_string()));
            }
        }
    }
}

fn check_nodes(nodes: &[Node], limits: &Limits, report: &mut Report) {
    for (index, node) in nodes.iter().enumerate() {
        report.item(index, |report| match node {
            Node::Step(step) => check_step(step, limits, report),
            Node::Repeat(repeat) => {
                report.ensure(repeat.times > 0, "repeat", "must be at least 1");
                report.ensure(!repeat.steps.is_empty(), "steps", "must not be empty");
                report.field("steps", |report| {
                    check_nodes(&repeat.steps, limits, report);
                });
            }
        });
    }
}

fn check_step(step: &Step, limits: &Limits, report: &mut Report) {
    // Without an FTP, watts are held against what the strongest rider may do.
    let strongest: Watts = limits.max_ftp;
    let target = resolve_target(step.target, strongest, limits).map(drop);
    let target = match (target, unit(step.target)) {
        (Err(StepError::AboveCap { .. }), Some(PowerUnit::Watts)) => {
            let most = strongest.as_f64() * limits.max_percent_ftp / 100.0;
            Err(format!("asks for more than {most} W"))
        }
        (other, _) => other.map_err(|error| error.to_string()),
    };
    let checks = [
        (
            "duration_s",
            check_duration(step.duration, limits).map_err(|e| e.to_string()),
        ),
        ("target", target),
        (
            "cadence_rpm",
            check_cadence(step.cadence).map_err(|e| e.to_string()),
        ),
    ];
    for (field, check) in checks {
        if let Err(message) = check {
            report.field(field, |report| report.problem(message));
        }
    }
    report.text("cue", step.cue.as_deref().unwrap_or_default(), LONGEST_LINE);
}

fn unit(target: Target) -> Option<PowerUnit> {
    match target {
        Target::Steady { unit, .. } | Target::Range { unit, .. } | Target::Ramp { unit, .. } => {
            Some(unit)
        }
        Target::FreeRide => None,
    }
}

#[cfg(test)]
pub(crate) mod tests;
