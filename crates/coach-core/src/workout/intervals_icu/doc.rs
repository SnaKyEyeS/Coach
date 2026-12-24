//! Reader for `workout_doc`.
//!
//! The field list follows the Java class the intervals.icu developer published
//! (<https://forum.intervals.icu/t/downloading-planned-workouts-from-the-api/93737>);
//! the values follow real responses quoted on the forum, some of which are the
//! test data of this module. The OpenAPI specification only says "object".
//!
//! Unknown fields are ignored. Anything needed to know what to ride is
//! required: a step that cannot be ridden as planned is an error, never a guess.
//!
//! The planned `power` is used, not the resolved `_power`, whenever its unit
//! can be converted here: with `resolve=true` the server widens a fixed value
//! into a range (by 2.5 % by default, for outdoor workouts), and `_power` was
//! once reported with the ends of a descending ramp swapped. `_power` is only
//! used for units that need the athlete's settings (`power_zone`, `%mmp`).

use core::time::Duration;

use serde::Deserialize;

use crate::units::{Rpm, Watts};
use crate::workout::{CadenceTarget, Node, PowerUnit, Repeat, Step, Target, Workout};

/// Bound on the steps once repeats are laid out: more is a corrupt repeat count.
/// [`Limits`](crate::workout::Limits) decides what is reasonable to ride.
const MAX_EXPANDED_STEPS: usize = 10_000;

/// Why a `workout_doc` cannot be turned into a workout. `step` is the position
/// in the document counted from 1, "3.2" being the second step of the block in
/// third place.
#[derive(Debug, thiserror::Error)]
pub enum DocError {
    /// Not JSON, or a field has the wrong type.
    #[error("not a valid workout_doc: {0}")]
    Json(#[from] serde_json::Error),
    /// The step has no duration. A distance alone cannot be ridden by time.
    #[error("step {step} has no duration")]
    MissingDuration {
        /// Position in the document.
        step: String,
    },
    /// The duration is negative or not representable.
    #[error("step {step} has an invalid duration ({seconds} s)")]
    InvalidDuration {
        /// Position in the document.
        step: String,
        /// The value found.
        seconds: f64,
    },
    /// The power target lacks the values its kind needs.
    #[error("step {step} has an incomplete power target")]
    IncompletePower {
        /// Position in the document.
        step: String,
    },
    /// The power unit needs the athlete's settings and the server's resolved
    /// watts are absent.
    #[error(
        "step {step} has its power in \"{units}\" without resolved watts (request the event with resolve=true)"
    )]
    UnresolvedUnits {
        /// Position in the document.
        step: String,
        /// The unit found; empty if there is none.
        units: String,
    },
    /// The step is guided by heart rate or pace only.
    #[error("step {step} has a heart-rate or pace target but no power target")]
    NoPowerTarget {
        /// Position in the document.
        step: String,
    },
    /// A repeat block with a zero count or without steps.
    #[error("step {step} is a repeat block with nothing to repeat")]
    EmptyRepeat {
        /// Position in the document.
        step: String,
    },
    /// The repeats expand to an unreasonable number of steps.
    #[error("the workout expands to more than {max} steps")]
    TooManySteps {
        /// The bound.
        max: usize,
    },
}

/// A parsed `workout_doc`. Implements `Deserialize`, so it can be a field of an
/// event.
#[derive(Debug, Clone, Deserialize)]
pub struct WorkoutDoc {
    #[serde(default)]
    steps: Vec<DocStep>,
    ftp: Option<f64>,
}

#[derive(Debug, Clone, Deserialize)]
struct DocStep {
    text: Option<String>,
    duration: Option<f64>,
    reps: Option<u32>,
    steps: Option<Vec<DocStep>>,
    warmup: Option<bool>,
    cooldown: Option<bool>,
    ramp: Option<bool>,
    freeride: Option<bool>,
    maxeffort: Option<bool>,
    power: Option<Value>,
    #[serde(rename = "_power")]
    resolved_power: Option<Value>,
    hr: Option<Value>,
    pace: Option<Value>,
    cadence: Option<Value>,
}

#[derive(Debug, Clone, Deserialize)]
struct Value {
    value: Option<f64>,
    start: Option<f64>,
    end: Option<f64>,
    units: Option<String>,
}

impl WorkoutDoc {
    /// Parses the JSON object found in an event's `workout_doc` field.
    ///
    /// # Errors
    /// [`DocError::Json`].
    pub fn from_json(json: &str) -> Result<Self, DocError> {
        Ok(serde_json::from_str(json)?)
    }

    /// The FTP intervals.icu used, present when the event was requested with
    /// `resolve=true`.
    #[must_use]
    pub fn ftp(&self) -> Option<Watts> {
        self.ftp.map(Watts::rounded)
    }

    /// Converts to our model. The name is a field of the event, not of the
    /// document.
    ///
    /// # Errors
    /// Any [`DocError`] but [`DocError::Json`].
    pub fn to_workout(&self, name: impl Into<String>) -> Result<Workout, DocError> {
        let workout = Workout {
            steps: nodes(&self.steps, "")?,
            ..Workout::new(name)
        };
        if workout.step_count() > MAX_EXPANDED_STEPS {
            return Err(DocError::TooManySteps {
                max: MAX_EXPANDED_STEPS,
            });
        }
        Ok(workout)
    }
}

fn nodes(steps: &[DocStep], parent: &str) -> Result<Vec<Node>, DocError> {
    let mut nodes = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let path = format!("{parent}{}", index + 1);
        let children = step.steps.as_deref().unwrap_or_default();
        if children.is_empty() {
            if step.reps.is_some() {
                return Err(DocError::EmptyRepeat { step: path });
            }
            nodes.push(convert(step, path)?.into());
            continue;
        }
        let times = step.reps.unwrap_or(1);
        if times == 0 {
            return Err(DocError::EmptyRepeat { step: path });
        }
        let mut block = self::nodes(children, &format!("{path}."))?;
        // As intervals.icu shows it: the block's title names its first step
        // unless that step has a text of its own.
        if let Some(first) = first_step(&mut block)
            && first.cue.is_none()
        {
            first.cue = step.text.as_deref().and_then(block_title);
        }
        if times == 1 {
            nodes.append(&mut block);
        } else {
            nodes.push(
                Repeat {
                    times,
                    steps: block,
                }
                .into(),
            );
        }
    }
    Ok(nodes)
}

fn first_step(nodes: &mut [Node]) -> Option<&mut Step> {
    match nodes.first_mut()? {
        Node::Step(step) => Some(step),
        Node::Repeat(repeat) => first_step(&mut repeat.steps),
    }
}

/// "Main set 6x" gives "Main set"; "6x" gives nothing.
fn block_title(text: &str) -> Option<String> {
    let text = text.trim();
    let is_count = |word: &str| {
        word.strip_suffix(['x', 'X'])
            .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
    };
    let title = match text.rsplit_once(char::is_whitespace) {
        Some((title, last)) if is_count(last) => title.trim_end(),
        None if is_count(text) => "",
        _ => text,
    };
    Some(title.to_owned()).filter(|title| !title.is_empty())
}

fn convert(step: &DocStep, path: String) -> Result<Step, DocError> {
    let Some(seconds) = step.duration else {
        return Err(DocError::MissingDuration { step: path });
    };
    let Ok(duration) = Duration::try_from_secs_f64(seconds) else {
        return Err(DocError::InvalidDuration {
            step: path,
            seconds,
        });
    };
    Ok(Step {
        cue: cue(step),
        cadence: step.cadence.as_ref().and_then(cadence),
        ..Step::new(duration, target(step, path)?)
    })
}

fn cue(step: &DocStep) -> Option<String> {
    let text = step.text.as_deref().map(str::trim).unwrap_or_default();
    if !text.is_empty() {
        Some(text.to_owned())
    } else if step.warmup == Some(true) {
        Some("Warm-up".to_owned())
    } else if step.cooldown == Some(true) {
        Some("Cool-down".to_owned())
    } else {
        None
    }
}

/// Cadence is only a cue: one that is not understood is left out rather than
/// making the workout unusable.
fn cadence(value: &Value) -> Option<CadenceTarget> {
    if value.units.as_deref().is_some_and(|units| units != "rpm") {
        return None;
    }
    let (low, high) = match (value.start, value.end, value.value) {
        (Some(start), Some(end), _) => (start.min(end), start.max(end)),
        (_, _, Some(value)) => (value, value),
        _ => return None,
    };
    (low > 0.0).then_some(CadenceTarget {
        low: Rpm(low as f32),
        high: Rpm(high as f32),
    })
}

fn target(step: &DocStep, path: String) -> Result<Target, DocError> {
    // Both keywords turn ERG off; a power beside them only serves the planned
    // load.
    if step.freeride == Some(true) || step.maxeffort == Some(true) {
        return Ok(Target::FreeRide);
    }
    let Some(power) = &step.power else {
        if step.hr.is_some() || step.pace.is_some() {
            return Err(DocError::NoPowerTarget { step: path });
        }
        return Ok(Target::FreeRide);
    };
    let units = power.units.as_deref().unwrap_or_default();
    let (value, unit) = match (units, &step.resolved_power) {
        ("%ftp", _) => (power, PowerUnit::PercentFtp),
        ("w", _) => (power, PowerUnit::Watts),
        (_, Some(resolved)) => (resolved, PowerUnit::Watts),
        (_, None) => {
            return Err(DocError::UnresolvedUnits {
                step: path,
                units: units.to_owned(),
            });
        }
    };
    let ramp = step.ramp == Some(true);
    match (value.start, value.end, value.value) {
        (Some(from), Some(to), _) if ramp => Ok(Target::Ramp { from, to, unit }),
        (Some(start), Some(end), _) if start == end => Ok(Target::Steady { value: start, unit }),
        (Some(start), Some(end), _) => Ok(Target::Range {
            low: start.min(end),
            high: start.max(end),
            unit,
        }),
        (None, None, Some(value)) if !ramp => Ok(Target::Steady { value, unit }),
        _ => Err(DocError::IncompletePower { step: path }),
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::workout::model::lay_out;
    use crate::workout::{Limits, ResolvedTarget};

    /// From a real response with every unit; its zone, MMP and heart-rate
    /// steps are left out (<https://forum.intervals.icu/t/workout-builder/1163/1123>).
    const ALL_UNITS: &str = include_str!("testdata/all_units.json");
    /// A resolved warm-up as documented by the developer, abridged. The `ftp`
    /// is computed from its `_power`, the original does not show it
    /// (<https://forum.intervals.icu/t/downloading-planned-workouts-from-the-api/93737>).
    const RESOLVED_RAMP: &str = include_str!("testdata/resolved_ramp.json");
    /// Repeats, with the summary fields that surround the steps, abridged
    /// (<https://forum.intervals.icu/t/api-access-to-intervals-icu/609>).
    const REPEATS: &str = include_str!("testdata/repeats.json");

    fn parse(json: &str) -> Result<Workout, DocError> {
        WorkoutDoc::from_json(json)?.to_workout("w")
    }

    fn parse_step(step: &str) -> Result<Workout, DocError> {
        parse(&format!(r#"{{"steps":[{step}]}}"#))
    }

    fn steps(workout: &Workout) -> Vec<Step> {
        lay_out(&workout.steps)
    }

    fn target_of(step: &str) -> Result<Target, String> {
        parse_step(step)
            .map(|w| steps(&w)[0].target)
            .map_err(|e| e.to_string())
    }

    #[test]
    fn reads_every_unit_of_a_real_response() -> Result<(), DocError> {
        let workout = parse(ALL_UNITS)?;
        assert_eq!(workout.steps.len(), 1 + 7);
        let steps = steps(&workout);
        assert_eq!(steps.len(), 5 * 2 + 7);
        assert_eq!(steps[8].target, Target::watts(500.0));
        assert_eq!(steps[9].repeat.map(|r| (r.iteration, r.step)), Some((5, 2)));
        let rest: Vec<_> = steps[10..]
            .iter()
            .map(|s| (s.cue.as_deref(), s.target, s.cadence))
            .collect();
        let watts_range = |low, high| Target::Range {
            low,
            high,
            unit: PowerUnit::Watts,
        };
        assert_eq!(
            rest,
            [
                (Some("Percentage of FTP"), Target::percent(50.0), None),
                (
                    Some("Percentage of FTP Range"),
                    Target::percent_range(45.0, 55.0),
                    None
                ),
                (None, Target::watts(275.0), None),
                (Some("270 to"), watts_range(270.0, 280.0), None),
                (
                    Some("90RPM 1m"),
                    Target::FreeRide,
                    Some(CadenceTarget::exactly(90.0))
                ),
                (
                    Some("RPM Range"),
                    Target::FreeRide,
                    Some(CadenceTarget::between(85.0, 95.0))
                ),
                (
                    Some("Cooldown Ramp"),
                    Target::Ramp {
                        from: 250.0,
                        to: 150.0,
                        unit: PowerUnit::Watts
                    },
                    None
                ),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_planned_ramp_wins_over_the_resolved_watts() -> Result<(), DocError> {
        let doc = WorkoutDoc::from_json(RESOLVED_RAMP)?;
        assert_eq!(doc.ftp(), Some(Watts(280)));
        let workout = doc.to_workout("Big Gear Grinds")?;
        let step = &steps(&workout)[0];
        assert_eq!(step.target, Target::percent_ramp(35.0, 55.0));
        assert_eq!(step.cadence, Some(CadenceTarget::exactly(85.0)));
        // Our watts agree with the server's `_power` of that response.
        let resolved = workout.resolve(Watts(280), &Limits::default());
        assert_eq!(
            resolved.map(|w| w.steps()[0].target),
            Ok(ResolvedTarget::Ramp {
                from: Watts(98),
                to: Watts(154)
            })
        );
        Ok(())
    }

    #[test]
    fn repeats_add_up_to_the_documented_duration() -> Result<(), DocError> {
        let workout = parse(REPEATS)?;
        assert_eq!(steps(&workout).len(), 2 + 12 + 2);
        assert_eq!(workout.duration(), Duration::from_secs(4740));
        Ok(())
    }

    #[test]
    fn a_block_title_names_the_first_step() -> Result<(), DocError> {
        let block = |title: &str, text: &str| {
            parse_step(&format!(
                r#"{{"reps":2,"text":"{title}","steps":[
                    {{"duration":60,{text}"power":{{"value":100,"units":"%ftp"}}}},
                    {{"duration":60,"power":{{"value":50,"units":"%ftp"}}}}]}}"#
            ))
        };
        let cues = |workout: Workout| -> Vec<Option<String>> {
            steps(&workout).into_iter().map(|s| s.cue).collect()
        };
        let main_set = Some("Main set".to_owned());
        assert_eq!(
            cues(block("Main set 2x", "")?),
            [main_set.clone(), None, main_set, None]
        );
        assert_eq!(cues(block("2X", "")?), [None, None, None, None]);
        assert_eq!(
            cues(block("Main set 2x", r#""text":"Hard","#)?)[0].as_deref(),
            Some("Hard")
        );
        Ok(())
    }

    #[test]
    fn a_block_ridden_once_is_plain() -> Result<(), DocError> {
        let workout = parse_step(
            r#"{"reps":1,"text":"1X","steps":[{"duration":600,"power":{"start":65,"end":80,"units":"%ftp"}}]}"#,
        )?;
        assert_eq!(workout.steps.len(), 1);
        assert_eq!(steps(&workout)[0].repeat, None);
        assert_eq!(steps(&workout)[0].cue, None);
        Ok(())
    }

    #[test]
    fn warm_up_and_cool_down_flags_name_a_nameless_step() -> Result<(), DocError> {
        for (flag, name) in [("warmup", "Warm-up"), ("cooldown", "Cool-down")] {
            let workout = parse_step(&format!(r#"{{"duration":60,"{flag}":true}}"#))?;
            assert_eq!(steps(&workout)[0].cue.as_deref(), Some(name));
        }
        Ok(())
    }

    #[test]
    fn zones_use_the_resolved_watts() {
        assert_eq!(
            target_of(
                r#"{"duration":60,"power":{"value":2,"units":"power_zone"},"_power":{"start":162,"end":217}}"#
            ),
            Ok(Target::Range {
                low: 162.0,
                high: 217.0,
                unit: PowerUnit::Watts
            })
        );
        assert!(matches!(
            parse_step(r#"{"duration":60,"power":{"value":2,"units":"power_zone"}}"#),
            Err(DocError::UnresolvedUnits { .. })
        ));
    }

    #[test]
    fn a_fixed_target_widened_by_the_server_stays_fixed() {
        assert_eq!(
            target_of(
                r#"{"duration":600,"power":{"value":40,"units":"%ftp"},"_power":{"value":96,"start":93,"end":99}}"#
            ),
            Ok(Target::percent(40.0))
        );
    }

    #[test]
    fn erg_off_keywords_win_over_a_nominal_power() {
        for keyword in ["freeride", "maxeffort"] {
            assert_eq!(
                target_of(&format!(
                    r#"{{"duration":10,"{keyword}":true,"power":{{"value":200,"units":"%ftp"}}}}"#
                )),
                Ok(Target::FreeRide)
            );
        }
    }

    #[test]
    fn what_cannot_be_ridden_is_an_error_with_its_place() {
        let cases = [
            (
                r#"{"distance":1000,"power":{"value":80,"units":"%ftp"}}"#,
                "step 1 has no duration",
            ),
            (
                r#"{"duration":-5}"#,
                "step 1 has an invalid duration (-5 s)",
            ),
            (
                r#"{"duration":60,"hr":{"value":70,"units":"%lthr"}}"#,
                "step 1 has a heart-rate or pace target but no power target",
            ),
            (
                r#"{"duration":60,"ramp":true,"power":{"value":80,"units":"%ftp"}}"#,
                "step 1 has an incomplete power target",
            ),
            (
                r#"{"duration":60,"power":{"units":"%ftp"}}"#,
                "step 1 has an incomplete power target",
            ),
            (
                r#"{"reps":3,"steps":[{"duration":60},{"text":"x"}]}"#,
                "step 1.2 has no duration",
            ),
            (
                r#"{"reps":3,"steps":[]}"#,
                "step 1 is a repeat block with nothing to repeat",
            ),
            (
                r#"{"reps":0,"steps":[{"duration":60}]}"#,
                "step 1 is a repeat block with nothing to repeat",
            ),
            (
                r#"{"reps":4000000000,"steps":[{"duration":60}]}"#,
                "the workout expands to more than 10000 steps",
            ),
        ];
        for (json, message) in cases {
            assert_eq!(
                parse_step(json).map_err(|e| e.to_string()),
                Err(message.to_owned()),
                "{json}"
            );
        }
        assert!(matches!(parse("[]"), Err(DocError::Json(_))));
        assert!(matches!(
            parse(r#"{"steps":[{"duration":"x"}]}"#),
            Err(DocError::Json(_))
        ));
    }

    #[test]
    fn nested_repeats_are_kept_although_undocumented() -> Result<(), DocError> {
        let workout = parse_step(
            r#"{"reps":2,"steps":[{"reps":3,"steps":[{"duration":30},{"duration":15}]},{"duration":300}]}"#,
        )?;
        assert_eq!(workout.steps.len(), 1);
        assert_eq!(workout.step_count(), 14);
        Ok(())
    }

    #[test]
    fn nulls_count_as_absent() {
        assert_eq!(
            target_of(
                r#"{"text":null,"duration":60,"reps":null,"steps":null,"ramp":null,"power":{"value":80,"start":null,"end":null,"units":"%ftp"},"hr":null}"#
            ),
            Ok(Target::percent(80.0))
        );
    }

    proptest! {
        #[test]
        fn never_panics(text in ".{0,200}") {
            let _ = parse(&text);
        }

        #[test]
        fn never_panics_on_odd_numbers(
            duration in any::<f64>(), start in any::<f64>(), end in any::<f64>(), ramp in any::<bool>()
        ) {
            let _ = parse_step(&format!(
                r#"{{"duration":{duration:e},"ramp":{ramp},"power":{{"start":{start:e},"end":{end:e},"units":"%ftp"}}}}"#
            )).map(|w| w.resolve(Watts(190), &Limits::default()));
        }
    }
}
