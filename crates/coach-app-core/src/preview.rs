//! What a workout amounts to before it is ridden: its strip, its steps in words,
//! its length and the load to expect.

use std::sync::Arc;
use std::time::Duration;

use coach_core::metrics::{PowerZones, power_summary};
use coach_core::units::Watts;
use coach_core::workout::{
    CadenceTarget, Limits, Node, PowerUnit, ResolvedTarget, ResolvedWorkout, Step, Target, Workout,
    WorkoutError,
};
use serde::{Deserialize, Serialize};

use crate::calendar::estimated;
use crate::ftp_test::FtpProtocol;
use crate::sentence;
use crate::view::format::length;
use crate::view::strip::{Block, Stretch, ZoneNumber, blocks, without_zones};
use crate::wire::Span;

/// Stands in for an FTP that is not known, for the shape of a workout in percent.
/// Nothing in watts is shown then.
const NOMINAL_FTP: Watts = Watts(200);

/// Time in one zone.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ZoneTime {
    /// Its number, from 1.
    pub zone: ZoneNumber,
    /// Time spent in it.
    pub time: Span,
    /// Its share of the time in all zones, 0 to 1: the width of its bar.
    pub share: f32,
}

/// The times in zones from the first on, with their shares.
pub(crate) fn zone_times(times: &[Duration]) -> Vec<ZoneTime> {
    let total: Duration = times.iter().sum();
    (1..)
        .zip(times)
        .map(|(zone, &time)| ZoneTime {
            zone,
            time: Span::ridden(time),
            share: if total.is_zero() {
                0.0
            } else {
                time.div_duration_f64(total) as f32
            },
        })
        .collect()
}

/// The rider as far as workouts depend on him.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Judge {
    pub(crate) ftp: Option<Watts>,
    pub(crate) zones: PowerZones,
}

/// A line of the list of steps: "3 × 12 min", "Sweet spot", "167–175 W".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StepLine {
    /// How long, and how often.
    pub length: String,
    /// What to do, in the workout's words; may be empty.
    pub cue: String,
    /// The power asked for.
    pub target: String,
    /// The cadence suggested, if any.
    pub cadence: Option<String>,
}

/// A step of a workout as it is laid out on the strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PreviewStep {
    /// Its name, as the rider counts: "Sweet spot 1 of 3".
    pub name: String,
    /// How long it is.
    pub length: Span,
    /// Its target in words: "171 W", or "90 % FTP" without an FTP.
    pub target_text: String,
    /// Which of the lines it is of, from 0.
    pub line: usize,
}

/// The lines of a workout in the order in which its steps are ridden.
fn laid_out(nodes: &[Node], line: &mut usize) -> Vec<usize> {
    let mut order = Vec::new();
    for node in nodes {
        match node {
            Node::Step(_) => {
                order.push(*line);
                *line += 1;
            }
            Node::Repeat(repeat) => {
                let round = laid_out(&repeat.steps, line);
                (0..repeat.times).for_each(|_| order.extend(&round));
            }
        }
    }
    order
}

fn steps(workout: &Workout, resolved: &ResolvedWorkout, lines: &[StepLine]) -> Vec<PreviewStep> {
    let order = laid_out(&workout.steps, &mut 0);
    let step = |(step, line): (_, usize)| {
        let step = coach_session::Step::from(step);
        PreviewStep {
            name: step.name.to_string(),
            length: Span::length(step.duration),
            target_text: lines
                .get(line)
                .map(|line| line.target.clone())
                .unwrap_or_default(),
            line,
        }
    };
    resolved.steps().iter().zip(order).map(step).collect()
}

/// A workout as it is shown.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WorkoutPreview {
    /// How long it takes.
    pub duration: Span,
    /// The load to expect: that of its targets, without its free-ride steps. None
    /// if it depends on an FTP that is not known.
    pub load: Option<f64>,
    /// Time its targets spend in each power zone.
    pub power_zones: Vec<ZoneTime>,
    /// The strip.
    pub blocks: Arc<[Block]>,
    /// The steps in words.
    pub lines: Arc<[StepLine]>,
    /// Its length and its load in a line: "1 h 10 · estimated load 72".
    pub facts_text: String,
    /// What it is about in a sentence: "3 × 12 min at 167–175 W with 5 min easy
    /// between". Empty if it has no steps.
    pub sentence: String,
    /// Its steps, repeats laid out: one for each block of the strip, in its order.
    pub steps: Arc<[PreviewStep]>,
    /// Why it cannot be ridden by this rider, if so.
    pub problem: Option<String>,
    /// The same.
    pub problem_text: Option<String>,
}

impl WorkoutPreview {
    /// How a workout is ridden whose rider has no FTP, by one that stands in for it: the
    /// watts are true, as the trainer is told them; the load and the zones would be those
    /// of an invented rider, and are not said.
    pub(crate) fn stand_in(
        workout: &Workout,
        stand_in: Watts,
        zones: PowerZones,
        intensity: u16,
    ) -> Self {
        let judge = Judge {
            ftp: Some(stand_in),
            zones,
        };
        let preview = Self::of(workout, &judge, intensity);
        Self {
            facts_text: preview.duration.text.clone(),
            load: None,
            power_zones: Vec::new(),
            blocks: without_zones(preview.blocks.to_vec()).into(),
            ..preview
        }
    }

    /// How `judge` would ride this workout at an intensity in percent.
    pub(crate) fn of(workout: &Workout, judge: &Judge, intensity: u16) -> Self {
        let ftp = judge.ftp.unwrap_or(NOMINAL_FTP);
        let lines = lines(&workout.steps, judge.ftp, intensity).into();
        let base = Self {
            facts_text: Span::length(workout.duration()).text,
            duration: Span::length(workout.duration()),
            lines,
            sentence: sentence::of(&workout.steps, judge.ftp, intensity),
            ..Self::default()
        };
        let resolved = match workout.resolve(ftp, &Limits::default()) {
            Ok(resolved) => resolved,
            Err(error) => {
                return Self {
                    problem: Some(error.to_string()),
                    problem_text: Some(error.to_string()),
                    ..base
                };
            }
        };
        let share = f64::from(intensity) / 100.0;
        let summary = power_summary(targets(&resolved, share), ftp, judge.zones);
        let is_known = judge.ftp.is_some() || !uses_watts(&workout.steps);
        let load = summary.load.filter(|_| is_known);
        let aim = FtpProtocol::of(workout).and_then(FtpProtocol::aim);
        let aim = aim.map(|share| share * ftp.as_f64());
        Self {
            facts_text: load.map_or_else(
                || base.facts_text.clone(),
                |load| format!("{} · {}", base.facts_text, estimated(load)),
            ),
            load,
            power_zones: zone_times(&summary.time_in_zones),
            blocks: blocks(&stretches(&resolved, share, aim), ftp, &judge.zones).into(),
            steps: steps(workout, &resolved, &base.lines).into(),
            ..base
        }
    }
}

/// The workout at the rider's FTP.
pub(crate) fn resolve(workout: &Workout, ftp: Watts) -> Result<ResolvedWorkout, WorkoutError> {
    workout.resolve(ftp, &Limits::default())
}

/// Whether it asks for power anywhere, which takes a trainer that can be
/// controlled.
pub(crate) fn asks_for_power(workout: &ResolvedWorkout) -> bool {
    workout
        .steps()
        .iter()
        .any(|step| step.target != ResolvedTarget::FreeRide)
}

/// What each second asks for, taken in its middle.
pub(crate) fn targets(workout: &ResolvedWorkout, share: f64) -> impl Iterator<Item = Option<f64>> {
    workout.steps().iter().flat_map(move |step| {
        let seconds = step.duration.as_secs();
        let target = step.target;
        (0..seconds).map(move |second| {
            let progress = (second as f64 + 0.5) / seconds as f64;
            target.watts_at(progress).map(|watts| watts * share)
        })
    })
}

fn stretches(workout: &ResolvedWorkout, share: f64, aim_w: Option<f64>) -> Vec<Stretch> {
    workout
        .steps()
        .iter()
        .map(|step| {
            let ends = step.target.watts_at(0.0).zip(step.target.watts_at(1.0));
            Stretch {
                duration: step.duration,
                watts: ends.map(|(from, to)| (from * share, to * share)),
                is_free: ends.is_none(),
                aim_w: aim_w.filter(|_| ends.is_none()),
            }
        })
        .collect()
}

fn uses_watts(nodes: &[Node]) -> bool {
    nodes.iter().any(|node| match node {
        Node::Repeat(repeat) => uses_watts(&repeat.steps),
        Node::Step(step) => matches!(
            step.target,
            Target::Steady {
                unit: PowerUnit::Watts,
                ..
            } | Target::Range {
                unit: PowerUnit::Watts,
                ..
            } | Target::Ramp {
                unit: PowerUnit::Watts,
                ..
            }
        ),
    })
}

fn lines(nodes: &[Node], ftp: Option<Watts>, intensity: u16) -> Vec<StepLine> {
    let mut lines = Vec::new();
    add_lines(nodes, 1, ftp, intensity, &mut lines);
    lines
}

/// `times` is how often all of this is ridden.
fn add_lines(
    nodes: &[Node],
    times: u32,
    ftp: Option<Watts>,
    intensity: u16,
    lines: &mut Vec<StepLine>,
) {
    for node in nodes {
        match node {
            Node::Repeat(repeat) => {
                let times = times.saturating_mul(repeat.times);
                add_lines(&repeat.steps, times, ftp, intensity, lines);
            }
            Node::Step(step) => lines.push(line(step, times, ftp, intensity)),
        }
    }
}

fn line(step: &Step, times: u32, ftp: Option<Watts>, intensity: u16) -> StepLine {
    let once = length(step.duration);
    StepLine {
        length: if times > 1 {
            format!("{times} × {once}")
        } else {
            once
        },
        cue: step.cue.clone().unwrap_or_default(),
        target: target(step.target, ftp, intensity),
        cadence: step.cadence.map(cadence),
    }
}

/// A target in watts, or in percent if the FTP is not known.
pub(crate) fn target(target: Target, ftp: Option<Watts>, intensity: u16) -> String {
    let share = f64::from(intensity) / 100.0;
    let value = |value: f64, unit: PowerUnit| match (unit, ftp) {
        (PowerUnit::Watts, _) => value * share,
        (PowerUnit::PercentFtp, Some(ftp)) => value / 100.0 * ftp.as_f64() * share,
        (PowerUnit::PercentFtp, None) => value * share,
    };
    let text = |low: f64, mark: &str, high: f64, unit: PowerUnit| {
        let (low, high) = (value(low, unit).round(), value(high, unit).round());
        let unit = match (unit, ftp) {
            (PowerUnit::PercentFtp, None) => "% FTP",
            _ => "W",
        };
        if low == high {
            format!("{low} {unit}")
        } else {
            format!("{low}{mark}{high} {unit}")
        }
    };
    match target {
        Target::Steady { value, unit } => text(value, "", value, unit),
        Target::Range { low, high, unit } => text(low, "–", high, unit),
        Target::Ramp { from, to, unit } => text(from, " → ", to, unit),
        Target::FreeRide => "your choice".to_owned(),
    }
}

fn cadence(cadence: CadenceTarget) -> String {
    if cadence.low == cadence.high {
        format!("{} rpm", cadence.low.0)
    } else {
        format!("{}–{} rpm", cadence.low.0, cadence.high.0)
    }
}

#[cfg(test)]
mod tests {
    use coach_core::workout::Repeat;

    use super::*;

    fn judge(ftp: Option<i16>) -> Judge {
        Judge {
            ftp: ftp.map(Watts),
            zones: PowerZones::default(),
        }
    }

    fn step(minutes: u64, target: Target, cue: &str) -> Step {
        Step::new(Duration::from_secs(minutes * 60), target).with_cue(cue)
    }

    fn sweet_spot() -> Workout {
        Workout::new("Sweet spot")
            .step(step(12, Target::percent_ramp(50.0, 71.0), "Warm-up"))
            .repeat(
                3,
                &[
                    step(12, Target::percent_range(88.0, 92.0), "Sweet spot"),
                    step(5, Target::percent(50.0), "Easy"),
                ],
            )
    }

    #[test]
    fn steps_are_told_in_words() {
        let preview = WorkoutPreview::of(&sweet_spot(), &judge(Some(190)), 100);
        let lines: Vec<_> = preview
            .lines
            .iter()
            .map(|line| (&*line.length, &*line.cue, &*line.target))
            .collect();
        assert_eq!(
            lines,
            [
                ("12 min", "Warm-up", "95 → 135 W"),
                ("3 × 12 min", "Sweet spot", "167–175 W"),
                ("3 × 5 min", "Easy", "95 W"),
            ]
        );
        assert_eq!(preview.blocks.len(), 7);
        assert_eq!(preview.duration.text, "1 h 03");
        let harder = WorkoutPreview::of(&sweet_spot(), &judge(Some(190)), 110);
        assert_eq!(harder.lines[2].target, "105 W");
        assert!(harder.load > preview.load);
        // Repeats within repeats multiply.
        let inner = Repeat {
            times: 3,
            steps: vec![step(1, Target::FreeRide, "").into()],
        };
        let nested = Workout::new("n").nest(4, vec![inner.into()]);
        let preview = WorkoutPreview::of(&nested, &judge(None), 100);
        assert_eq!(preview.lines[0].length, "12 × 1 min");
        assert_eq!(preview.lines[0].target, "your choice");
    }

    #[test]
    fn a_load_in_percent_needs_no_ftp() {
        let hour = Workout::new("h").step(step(60, Target::percent(100.0), ""));
        let known = WorkoutPreview::of(&hour, &judge(Some(190)), 100);
        assert_eq!(known.load.map(f64::round), Some(100.0));
        let unknown = WorkoutPreview::of(&hour, &judge(None), 100);
        assert_eq!(unknown.load.map(f64::round), Some(100.0));
        assert_eq!(unknown.lines[0].target, "100 % FTP");
        let watts = Workout::new("w").step(step(60, Target::watts(150.0), ""));
        assert_eq!(WorkoutPreview::of(&watts, &judge(None), 100).load, None);
    }

    #[test]
    fn what_cannot_be_ridden_says_why() {
        let absurd = Workout::new("a").step(step(10, Target::watts(900.0), ""));
        let preview = WorkoutPreview::of(&absurd, &judge(Some(190)), 100);
        assert!(
            preview
                .problem
                .is_some_and(|why| why.contains("above the cap"))
        );
        assert_eq!(preview.duration.text, "10 min");
    }

    #[test]
    fn each_block_has_its_step_in_words() {
        use coach_core::workout::{Step, Target, Workout};
        let step = |minutes: u64, percent, cue: &str| {
            Step::new(Duration::from_secs(minutes * 60), Target::percent(percent)).with_cue(cue)
        };
        let set = [step(10, 90.0, "Hard"), step(5, 50.0, "Easy")];
        let workout = Workout::new("Two")
            .step(step(10, 60.0, "Warm-up"))
            .repeat(2, &set);
        let judge = |ftp| Judge {
            ftp,
            zones: PowerZones::default(),
        };
        let preview = WorkoutPreview::of(&workout, &judge(Some(Watts(200))), 100);
        assert_eq!(preview.steps.len(), preview.blocks.len());
        let told = |preview: &WorkoutPreview| -> Vec<(String, String, String, usize)> {
            let steps = preview.steps.iter();
            steps
                .map(|s| {
                    (
                        s.name.clone(),
                        s.length.text.clone(),
                        s.target_text.clone(),
                        s.line,
                    )
                })
                .collect()
        };
        let is = |name: &str, length: &str, target: &str, line| {
            (name.to_owned(), length.to_owned(), target.to_owned(), line)
        };
        assert_eq!(
            told(&preview),
            [
                is("Warm-up", "10 min", "120 W", 0),
                is("Hard 1 of 2", "10 min", "180 W", 1),
                is("Easy", "5 min", "100 W", 2),
                is("Hard 2 of 2", "10 min", "180 W", 1),
                is("Easy", "5 min", "100 W", 2),
            ]
        );
        // Without an FTP in the words of the workout.
        let unknown = WorkoutPreview::of(&workout, &judge(None), 100);
        assert_eq!(
            told(&unknown)[1],
            is("Hard 1 of 2", "10 min", "90 % FTP", 1)
        );
    }
}
