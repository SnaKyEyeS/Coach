//! What of the draft is drawn: the shape, the rows of the list, the fields of the chosen
//! one, and what is wrong with it.

use std::time::Duration;

use coach_core::units::Watts;
use coach_core::workout::draft::{
    self, DraftNode, DraftProblem, Item, NodeId, Place, Preset, TargetKind, WorkoutDraft,
};
use coach_core::workout::{CadenceTarget, Limits, PowerUnit, Step, Target};
use serde::{Deserialize, Serialize};

use super::{DraftChange, Edge, Session, StepChange};
use crate::command::Command;
use crate::offer::{Action, Offer};
use crate::plain;
use crate::preview::{Judge, WorkoutPreview};
use crate::view::format::length;
use crate::view::strip::{Block, ZoneNumber, power_zone};
use crate::wire::Span;

/// Stands in for an FTP that is not known, for the shape of a workout.
pub(super) const NOMINAL_FTP: Watts = Watts(200);
/// What a change of unit needs.
pub(super) const NO_FTP: &str = "Set your FTP to switch between % and W.";
/// The time axis runs this much past the end.
const PAST_END: f64 = 1.15;
/// The least the axis shows of a workout with something in it, and of an empty one.
const LEAST_AXIS_S: f64 = 1200.0;
/// The axis of an empty workout.
const EMPTY_AXIS_S: f64 = 4800.0;
/// Minutes between two marks of the axis: the first with which there are not too many.
const TICK_MINUTES: [f64; 9] = [1.0, 2.0, 5.0, 10.0, 15.0, 20.0, 30.0, 60.0, 120.0];
/// Most stretches between marks.
const MOST_TICKS: f64 = 8.0;
/// The plot is so much taller than its tallest block, or FTP.
const HEADROOM: f64 = 1.04;
/// Most repeats that are offered by the buttons; more can be typed.
const MOST_TIMES: f64 = 99.0;

/// The draft that is open.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WorkoutEditorState {
    /// It; none if none is.
    pub editor: Option<EditorView>,
}

/// The editor's page.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct EditorView {
    /// The name, as typed.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Words to find it by.
    pub tags: Vec<String>,
    /// How long it takes.
    pub duration: Span,
    /// Its length and its load in a line: "1 h 05 · estimated load 64".
    pub facts_text: String,
    /// What it is about in a sentence; empty if nothing is to be told.
    pub sentence_text: String,
    /// What is wrong with the name, the description or the tags.
    pub head_problem_text: Option<String>,
    /// The name is what is wrong.
    pub is_name_wrong: bool,
    /// What is wrong with the steps as a whole: none, too many, too long.
    pub list_problem_text: Option<String>,
    /// Said in the list's place while it is empty.
    pub empty_text: Option<String>,
    /// All that keeps it from being saved is what has not been entered yet: nothing is
    /// wrong, and `save.refused_text` says what it needs.
    pub is_incomplete: bool,
    /// What it was opened on was changed or deleted meanwhile; `save` then keeps a copy.
    pub overtaken_text: Option<String>,
    /// The shape, with its axis.
    pub shape: Shape,
    /// The steps and repeats, in the order of the list.
    pub rows: Vec<Row>,
    /// The fields of the chosen one.
    pub chosen: Option<Chosen>,
    /// What can be put in.
    pub adds: Vec<Offer>,
    /// The edge that is held.
    pub drag: Option<DragView>,
    /// It differs from what was opened.
    pub is_changed: bool,
    /// Keeping it.
    pub save: Offer,
    /// Leaving without keeping it, which asks if something would be lost.
    pub cancel: Offer,
    /// What saving asks before anything is written, while it is not answered.
    pub question: Option<SaveQuestion>,
}

/// Saving a workout that sessions to come ride: what becomes of them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SaveQuestion {
    /// How many sessions ride it, and of what: "Used by 6 sessions of Spring".
    pub title_text: String,
    /// The two answers, told.
    pub text: String,
    /// Keep the sessions as they are and save this as a new workout.
    pub copy: Offer,
    /// Change it in the sessions still to come too.
    pub change: Offer,
    /// Back to the editor, nothing saved.
    pub dismiss: Offer,
}

/// The shape of the workout, drawn large.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Shape {
    /// A block for each step as it is ridden.
    pub blocks: Vec<ShapeBlock>,
    /// The repeats.
    pub brackets: Vec<Bracket>,
    /// Marks of the time axis.
    pub ticks: Vec<Tick>,
    /// Where FTP stands, as a share of the plot's height.
    pub ftp_height: f32,
    /// Where a step of no length is.
    pub marks: Vec<Mark>,
}

/// A step of the shape. Positions and heights are shares of the plot: its width is the
/// time axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShapeBlock {
    /// Which step it is.
    pub id: NodeId,
    /// How it is drawn.
    pub block: Block,
    /// It is the chosen step, or in the chosen repeat.
    pub is_chosen: bool,
    /// Its step is ridden for the first time.
    pub is_first: bool,
    /// It rises or falls: the two ends of its top are pulled apart.
    pub is_ramp: bool,
}

/// A repeat over the shape.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Bracket {
    /// Which.
    pub id: NodeId,
    /// Left end, as a share of the axis.
    pub left: f32,
    /// Right end.
    pub right: f32,
    /// How many repeats hold it: 0 for the outermost.
    pub depth: u32,
    /// "3 ×"
    pub text: String,
    /// It is the chosen one.
    pub is_chosen: bool,
}

/// A mark of the time axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tick {
    /// Where, as a share of the axis.
    pub place: f32,
    /// "20", at the ends "0 min".
    pub text: String,
}

/// Something to point at on the axis.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    /// Where, as a share of the axis.
    pub place: f32,
    /// "a step of 0 s"
    pub text: String,
}

/// What a row of the list is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RowKind {
    /// A step.
    Step,
    /// The head of a repeat.
    Repeat,
}

/// A line of the list.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Row {
    /// Which.
    pub id: NodeId,
    /// What it is.
    pub kind: RowKind,
    /// The repeat that holds it.
    pub parent_id: Option<NodeId>,
    /// How many repeats hold it.
    pub depth: u32,
    /// How many repeats end with it.
    pub closes: u32,
    /// What to call it in a sentence: its cue, or "the 10 min step".
    pub name_text: String,
    /// How long a step is, "3 ×" for a repeat.
    pub length_text: String,
    /// The target of a step, "repeat · 45 min in all" for a repeat.
    pub target_text: String,
    /// The cue of a step.
    pub cue: String,
    /// The cadence of a step.
    pub cadence_text: Option<String>,
    /// The zone of a step's power; none for a free ride and a repeat.
    pub zone: Option<ZoneNumber>,
    /// A step without a target.
    pub is_free: bool,
    /// It is the chosen one.
    pub is_chosen: bool,
    /// Its length is wrong.
    pub is_length_wrong: bool,
    /// Its target is wrong.
    pub is_target_wrong: bool,
    /// Something of it is wrong.
    pub is_wrong: bool,
    /// What its menu offers.
    pub offers: Vec<Offer>,
}

/// Whether the chosen is a step or a repeat.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChosenKind {
    /// A step.
    Step,
    /// A repeat.
    Repeat,
}

/// The chosen step or repeat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Chosen {
    /// Which.
    pub id: NodeId,
    /// What it is.
    pub kind: ChosenKind,
    /// "Step 2", "Repeat".
    pub title_text: String,
    /// "in all 3 repeats", "steps 2 and 3, ridden in turn".
    pub about_text: Option<String>,
    /// The fields of a step.
    pub step: Option<StepFields>,
    /// The fields of a repeat.
    pub repeat: Option<RepeatFields>,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// A number that is typed or stepped. The limits are those of the buttons; what is typed
/// beyond them is said to be wrong where it is.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Number {
    /// It.
    pub value: f64,
    /// As it is shown.
    pub value_text: String,
    /// The least of the buttons.
    pub min: f64,
    /// The most of the buttons.
    pub max: f64,
    /// A press of a button changes it by so much.
    pub by: f64,
    /// "min", "s", "%", "W", "rpm"; empty for a count.
    pub unit: String,
}

/// The fields of a step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepFields {
    /// The whole minutes of its length.
    pub minutes: Number,
    /// The seconds beside them.
    pub seconds: Number,
    /// What is wrong with the length.
    pub length_problem_text: Option<String>,
    /// The kinds of target, one chosen.
    pub kinds: Vec<Offer>,
    /// The kind chosen.
    pub kind: TargetKind,
    /// The target's values: one, two, or none.
    pub values: Vec<Number>,
    /// The units, one chosen; none for a free ride.
    pub units: Vec<Offer>,
    /// What it amounts to in the other unit, with the FTP.
    pub other_text: Option<String>,
    /// What is wrong with the target.
    pub target_problem_text: Option<String>,
    /// The lower and upper cadence; empty if none is asked for.
    pub cadence: Vec<Number>,
    /// Gives it a cadence, or takes it away.
    pub cadence_offer: Offer,
    /// What is wrong with the cadence.
    pub cadence_problem_text: Option<String>,
    /// What the rider reads while riding it.
    pub cue: String,
    /// What is wrong with the cue.
    pub cue_problem_text: Option<String>,
}

/// The fields of a repeat.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RepeatFields {
    /// How often it is ridden.
    pub times: Number,
    /// What is wrong with it.
    pub problem_text: Option<String>,
}

/// An edge of the shape that is held.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DragView {
    /// Which.
    pub id: NodeId,
    /// Which edge.
    pub edge: Edge,
    /// What it stands for now, to be shown at the pointer.
    pub text: String,
}

fn command(change: DraftChange) -> Command {
    Command::ChangeWorkoutDraft { change }
}

fn step_command(id: NodeId, change: StepChange) -> Command {
    command(DraftChange::Step { id, change })
}

/// The end of the time axis of the draft, in seconds.
pub(super) fn axis_seconds(draft: &WorkoutDraft) -> f64 {
    let total = draft.workout().duration().as_secs_f64();
    let wanted = if total > 0.0 {
        (total * PAST_END).max(LEAST_AXIS_S)
    } else {
        EMPTY_AXIS_S
    };
    let step = tick_seconds(wanted);
    (wanted / step).ceil() * step
}

fn tick_seconds(axis_s: f64) -> f64 {
    let step = TICK_MINUTES
        .iter()
        .find(|&&minutes| axis_s / (minutes * 60.0) <= MOST_TICKS);
    match step {
        Some(minutes) => minutes * 60.0,
        None => (axis_s / MOST_TICKS / 3600.0).ceil() * 3600.0,
    }
}

/// The target in percent of FTP.
pub(super) fn percent_of(target: Target, ftp: Watts) -> Target {
    draft::converted(target, PowerUnit::PercentFtp, ftp)
}

/// Where the ends of a step stand, in percent of FTP; none without a target. A range is
/// drawn at its middle, as the trainer aims there.
fn ends(target: Target, ftp: Watts) -> Option<(f64, f64)> {
    let percent = |value: f64, unit: PowerUnit| match unit {
        PowerUnit::PercentFtp => value,
        PowerUnit::Watts => value / ftp.as_f64() * 100.0,
    };
    let finite = |value: f64| {
        if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        }
    };
    Some(match target {
        Target::Steady { value, unit } => (percent(value, unit), percent(value, unit)),
        Target::Range { low, high, unit } => {
            let middle = percent(f64::midpoint(low, high), unit);
            (middle, middle)
        }
        Target::Ramp { from, to, unit } => (percent(from, unit), percent(to, unit)),
        Target::FreeRide => return None,
    })
    .map(|(from, to)| (finite(from), finite(to)))
}

/// The percent of FTP at the top of the plot.
pub(super) fn top_percent(draft: &WorkoutDraft, ftp: Watts) -> f64 {
    // A step that is not drawn, and what is beyond the cap, do not shrink the
    // rest: what is drawn is cut at the top.
    let cap = Limits::default().max_percent_ftp;
    let tallest = draft
        .places()
        .iter()
        .filter_map(|place| match &place.node.item {
            Item::Step(step) if !step.duration.is_zero() => ends(step.target, ftp),
            _ => None,
        })
        .fold(100.0_f64, |top, (from, to)| top.max(from).max(to));
    tallest.min(cap) * HEADROOM
}

fn shape(session: &Session, judge: &Judge) -> Shape {
    let draft = &session.draft;
    let ftp = judge.ftp.unwrap_or(NOMINAL_FTP);
    // An edge that is held keeps the axis, and the height unless it is pulled above it.
    let (axis, top) = match &session.drag {
        Some(drag) => (drag.axis_s, drag.top.max(top_percent(draft, ftp))),
        None => (axis_seconds(draft), top_percent(draft, ftp)),
    };
    let share = |seconds: f64| (seconds / axis).min(1.0) as f32;
    let chosen: Vec<NodeId> = session
        .chosen
        .map(|chosen| with_descendants(draft, chosen))
        .unwrap_or_default();
    let mut start = 0.0;
    let mut seen = std::collections::BTreeSet::new();
    let mut blocks = Vec::new();
    let mut marks = Vec::new();
    for laid in draft.laid_out() {
        let duration = laid.step.duration.as_secs_f64();
        let left = start;
        start += duration;
        let is_first = seen.insert(laid.id);
        if duration <= 0.0 {
            if is_first {
                marks.push(Mark {
                    place: share(left),
                    text: "a step of 0 s".to_owned(),
                });
            }
            continue;
        }
        if left >= axis {
            break;
        }
        let ends = ends(laid.step.target, ftp);
        let (from, to) = ends.unwrap_or((50.0, 50.0));
        let height = |percent: f64| (percent / top).min(1.0) as f32;
        let zone = ends.and_then(|(from, to)| {
            let watts = f64::midpoint(from, to) / 100.0 * ftp.as_f64();
            power_zone(&judge.zones, watts, ftp)
        });
        blocks.push(ShapeBlock {
            id: laid.id,
            block: Block {
                left: share(left),
                right: share(start),
                left_height: height(from),
                right_height: height(to),
                zone,
                is_free: ends.is_none(),
                has_height: ends.is_some(),
            },
            is_chosen: chosen.contains(&laid.id),
            is_first,
            is_ramp: TargetKind::of(laid.step.target) == TargetKind::Ramp,
        });
    }
    let mut brackets = Vec::new();
    bracket(
        draft.steps(),
        0.0,
        0,
        &mut |id, from, long, depth, times| {
            if from < axis && long > 0.0 {
                brackets.push(Bracket {
                    id,
                    left: share(from),
                    right: share(from + long),
                    depth,
                    text: format!("{times} ×"),
                    is_chosen: session.chosen == Some(id),
                });
            }
        },
    );
    let step = tick_seconds(axis);
    let count = (axis / step).round() as u32;
    let ticks = (0..=count)
        .map(|index| {
            let seconds = f64::from(index) * step;
            let minutes = seconds / 60.0;
            Tick {
                place: share(seconds),
                text: if index == 0 || index == count {
                    format!("{minutes} min")
                } else {
                    format!("{minutes}")
                },
            }
        })
        .collect();
    Shape {
        blocks,
        brackets,
        ticks,
        ftp_height: (100.0 / top) as f32,
        marks,
    }
}

/// Tells of each repeat, in its first time round, where it starts and how long all of it
/// takes.
fn bracket(
    nodes: &[DraftNode],
    mut start: f64,
    depth: u32,
    tell: &mut impl FnMut(NodeId, f64, f64, u32, u32),
) {
    for node in nodes {
        match &node.item {
            Item::Step(step) => start += step.duration.as_secs_f64(),
            Item::Repeat { times, steps } => {
                let long = seconds_of(steps) * f64::from(*times);
                tell(node.id, start, long, depth, *times);
                bracket(steps, start, depth + 1, tell);
                start += long;
            }
        }
    }
}

fn seconds_of(nodes: &[DraftNode]) -> f64 {
    nodes
        .iter()
        .map(|node| match &node.item {
            Item::Step(step) => step.duration.as_secs_f64(),
            Item::Repeat { times, steps } => seconds_of(steps) * f64::from(*times),
        })
        .sum()
}

fn with_descendants(draft: &WorkoutDraft, id: NodeId) -> Vec<NodeId> {
    let places = draft.places();
    let mut found = vec![id];
    for place in &places {
        if place.parent.is_some_and(|parent| found.contains(&parent)) {
            found.push(place.node.id);
        }
    }
    found
}

/// A number as short as it is exact to a hundredth.
fn plain(value: f64) -> String {
    let rounded = (value * 100.0).round() / 100.0;
    format!("{}", rounded + 0.0)
}

fn unit_word(unit: PowerUnit) -> &'static str {
    match unit {
        PowerUnit::PercentFtp => "%",
        PowerUnit::Watts => "W",
    }
}

/// A target in the list: "87–92 %", "50 → 70 %", "250 W".
pub(super) fn target_words(target: Target) -> String {
    let Some(unit) = draft::unit_of(target) else {
        return "Free ride".to_owned();
    };
    let values: Vec<String> = draft::values_of(target).into_iter().map(plain).collect();
    let mark = match target {
        Target::Ramp { .. } => " → ",
        _ => "–",
    };
    let same = values.windows(2).all(|pair| pair[0] == pair[1]);
    let values = if same {
        values.first().cloned().unwrap_or_default()
    } else {
        values.join(mark)
    };
    format!("{values} {}", unit_word(unit))
}

fn cadence_words(cadence: CadenceTarget) -> String {
    if cadence.low == cadence.high {
        format!("{} rpm", cadence.low.0)
    } else {
        format!("{}–{} rpm", cadence.low.0, cadence.high.0)
    }
}

/// The check's words as a sentence of their own.
fn sentence(message: &str) -> String {
    let mut letters = message.chars();
    let first: String = letters
        .next()
        .into_iter()
        .flat_map(char::to_uppercase)
        .collect();
    format!("{first}{}.", letters.as_str())
}

/// What is wrong with one part of a node, as sentences.
fn said(problems: &[DraftProblem], node: Option<NodeId>, fields: &[&str]) -> Option<String> {
    let found: Vec<String> = problems
        .iter()
        .filter(|problem| problem.node == node && fields.contains(&problem.field.as_str()))
        .map(|problem| {
            let field = problem.field.as_str();
            plain::text_value(field, &problem.message).unwrap_or_else(|| sentence(&problem.message))
        })
        .collect();
    (!found.is_empty()).then(|| found.join(" "))
}

/// The number of each step in the list, from 1.
fn step_numbers(places: &[Place<'_>]) -> std::collections::BTreeMap<NodeId, usize> {
    places
        .iter()
        .filter(|place| matches!(place.node.item, Item::Step(_)))
        .zip(1..)
        .map(|(place, number)| (place.node.id, number))
        .collect()
}

/// Whether a problem is only that something has not been entered yet.
fn is_missing(draft: &WorkoutDraft, problem: &DraftProblem) -> bool {
    problem.node.is_none()
        && (problem.field == "name" && draft.name.trim().is_empty()
            || problem.field == "steps" && draft.steps().is_empty())
}

/// What is wrong with what has been entered.
fn wrong(draft: &WorkoutDraft) -> Vec<DraftProblem> {
    let mut problems = draft.problems();
    problems.retain(|problem| !is_missing(draft, problem));
    problems
}

/// Why the draft cannot be kept, in a line; none if it can.
pub(super) fn refusal(draft: &WorkoutDraft) -> Option<String> {
    if draft.problems().is_empty() {
        return None;
    }
    let problems = wrong(draft);
    let Some(first) = problems.first() else {
        let need = match (draft.name.trim().is_empty(), draft.steps().is_empty()) {
            (true, true) => "a name and a step",
            (true, false) => "a name",
            _ => "a step",
        };
        return Some(format!("Needs {need}"));
    };
    let numbers = step_numbers(&draft.places());
    let place = |node: Option<NodeId>| {
        node.and_then(|node| numbers.get(&node))
            .map(|number| format!("step {number}"))
    };
    let same = problems.iter().all(|problem| problem.node == first.node);
    let count = problems.len();
    Some(match (count, place(first.node)) {
        (1, Some(step)) => format!(
            "{}: {}",
            sentence(&step).trim_end_matches('.'),
            first.message
        ),
        (1, None) => said(&problems, first.node, &[&first.field])?
            .trim_end_matches('.')
            .to_owned(),
        (_, Some(step)) if same => format!("{count} things to put right in {step}"),
        _ => format!("{count} things to put right"),
    })
}

fn row(
    session: &Session,
    judge: &Judge,
    problems: &[DraftProblem],
    place: &Place<'_>,
    next_depth: usize,
) -> Row {
    let id = place.node.id;
    let ftp = judge.ftp.unwrap_or(NOMINAL_FTP);
    let of_node = |field: &str| {
        problems
            .iter()
            .any(|problem| problem.node == Some(id) && problem.field == field)
    };
    let mut offers = vec![
        Offer::new(
            Action::Duplicate,
            "Duplicate",
            command(DraftChange::Duplicate(id)),
        ),
        Offer::new(Action::Remove, "Remove", command(DraftChange::Remove(id))),
    ];
    let row = Row {
        id,
        kind: RowKind::Step,
        parent_id: place.parent,
        depth: place.depth as u32,
        closes: place.depth.saturating_sub(next_depth) as u32,
        name_text: String::new(),
        length_text: String::new(),
        target_text: String::new(),
        cue: String::new(),
        cadence_text: None,
        zone: None,
        is_free: false,
        is_chosen: session.chosen == Some(id),
        is_length_wrong: of_node("duration_s"),
        is_target_wrong: of_node("target"),
        is_wrong: problems.iter().any(|problem| problem.node == Some(id)),
        offers: Vec::new(),
    };
    match &place.node.item {
        Item::Step(step) => {
            if place.parent.is_none() {
                offers.insert(
                    1,
                    Offer::new(Action::Group, "Repeat it", command(DraftChange::Group(id))),
                );
            }
            let how_long = length(step.duration);
            let zone = ends(step.target, ftp).and_then(|(from, to)| {
                let watts = f64::midpoint(from, to) / 100.0 * ftp.as_f64();
                power_zone(&judge.zones, watts, ftp)
            });
            Row {
                name_text: step
                    .cue
                    .clone()
                    .map_or_else(|| format!("the {how_long} step"), |cue| format!("“{cue}”")),
                length_text: how_long,
                target_text: target_words(step.target),
                cue: step.cue.clone().unwrap_or_default(),
                cadence_text: step.cadence.map(cadence_words),
                zone,
                is_free: matches!(step.target, Target::FreeRide),
                offers,
                ..row
            }
        }
        Item::Repeat { times, steps } => {
            offers.insert(
                1,
                Offer::new(
                    Action::Ungroup,
                    "Ungroup",
                    command(DraftChange::Ungroup(id)),
                ),
            );
            let all = seconds_of(steps) * f64::from(*times) * place.times as f64;
            Row {
                kind: RowKind::Repeat,
                name_text: format!("the {times} × repeat"),
                length_text: format!("{times} ×"),
                target_text: format!(
                    "repeat · {} in all",
                    length(Duration::from_secs_f64(all.clamp(0.0, 1e12)))
                ),
                offers,
                ..row
            }
        }
    }
}

fn number(value: f64, min: f64, max: f64, by: f64, unit: &str) -> Number {
    Number {
        value,
        value_text: plain(value),
        min,
        max,
        by,
        unit: unit.to_owned(),
    }
}

fn step_fields(id: NodeId, step: &Step, judge: &Judge, problems: &[DraftProblem]) -> StepFields {
    let limits = Limits::default();
    let minutes = (step.duration.as_secs() / 60) as f64;
    let seconds = step.duration.as_secs_f64() % 60.0;
    let mut seconds = number(seconds, 0.0, 59.0, 5.0, "s");
    seconds.value_text = format!("{:0>2}", seconds.value_text);
    let kind = TargetKind::of(step.target);
    let kinds = [
        (TargetKind::Steady, "Steady"),
        (TargetKind::Range, "Range"),
        (TargetKind::Ramp, "Ramp"),
        (TargetKind::FreeRide, "Free ride"),
    ]
    .into_iter()
    .map(|(choice, label)| {
        let mut offer = Offer::new(
            Action::Choose,
            label,
            step_command(id, StepChange::Kind(choice)),
        );
        offer.is_chosen = choice == kind;
        offer
    })
    .collect();
    let unit = draft::unit_of(step.target);
    let (most, by) = match unit {
        Some(PowerUnit::Watts) => (
            limits.max_percent_ftp / 100.0 * limits.max_ftp.as_f64(),
            5.0,
        ),
        _ => (limits.max_percent_ftp, 1.0),
    };
    let values = draft::values_of(step.target)
        .into_iter()
        .map(|value| number(value, 0.0, most, by, unit.map_or("", unit_word)))
        .collect();
    let units = unit.map_or_else(Vec::new, |unit| {
        [(PowerUnit::PercentFtp, "% FTP"), (PowerUnit::Watts, "W")]
            .into_iter()
            .map(|(choice, label)| {
                let mut offer = Offer::new(
                    Action::Choose,
                    label,
                    step_command(id, StepChange::Unit(choice)),
                )
                .unless((choice != unit && judge.ftp.is_none()).then_some(NO_FTP));
                offer.is_chosen = choice == unit;
                offer
            })
            .collect()
    });
    let is_wrong = problems
        .iter()
        .any(|problem| problem.node == Some(id) && problem.field == "target");
    let other_text = judge
        .ftp
        .zip(unit)
        .filter(|_| !is_wrong)
        .map(|(ftp, unit)| {
            let (to, aside) = match unit {
                PowerUnit::PercentFtp => (PowerUnit::Watts, "at"),
                PowerUnit::Watts => (PowerUnit::PercentFtp, "of"),
            };
            let other = target_words(draft::converted(step.target, to, ftp));
            format!("{other} {aside} FTP {} W", ftp.0)
        });
    let cadence = step.cadence.map_or_else(Vec::new, |cadence| {
        [cadence.low.0, cadence.high.0]
            .into_iter()
            .map(|rpm| number(rpm.into(), 30.0, 200.0, 5.0, "rpm"))
            .collect()
    });
    let cadence_offer = if step.cadence.is_some() {
        Offer::new(
            Action::Remove,
            "Remove cadence",
            step_command(id, StepChange::RemoveCadence),
        )
    } else {
        Offer::new(
            Action::Add,
            "+ Cadence",
            step_command(id, StepChange::AddCadence),
        )
    };
    let said = |fields: &[&str]| said(problems, Some(id), fields);
    StepFields {
        minutes: number(
            minutes,
            0.0,
            (limits.max_step.as_secs() / 60) as f64,
            1.0,
            "min",
        ),
        seconds,
        length_problem_text: said(&["duration_s"]),
        kinds,
        kind,
        values,
        units,
        other_text,
        target_problem_text: said(&["target"]),
        cadence,
        cadence_offer,
        cadence_problem_text: said(&["cadence_rpm"]),
        cue: step.cue.clone().unwrap_or_default(),
        cue_problem_text: said(&["cue"]),
    }
}

/// "steps 2 and 3", "steps 2 to 5", "step 2".
fn steps_held(places: &[Place<'_>], repeat: NodeId) -> Option<String> {
    let numbers = step_numbers(places);
    let mut inside = vec![repeat];
    let mut held: Vec<usize> = Vec::new();
    for place in places {
        if place.parent.is_some_and(|parent| inside.contains(&parent)) {
            inside.push(place.node.id);
            held.extend(numbers.get(&place.node.id));
        }
    }
    let (first, last) = (held.first()?, held.last()?);
    Some(match held.len() {
        1 => format!("step {first}"),
        2 => format!("steps {first} and {last}"),
        _ => format!("steps {first} to {last}"),
    })
}

fn chosen(session: &Session, judge: &Judge, problems: &[DraftProblem]) -> Option<Chosen> {
    let id = session.chosen?;
    let places = session.draft.places();
    let place = places.iter().find(|place| place.node.id == id)?;
    let duplicate = |label| {
        Offer::new(
            Action::Duplicate,
            label,
            command(DraftChange::Duplicate(id)),
        )
    };
    let remove = Offer::new(Action::Remove, "Remove", command(DraftChange::Remove(id)));
    Some(match &place.node.item {
        Item::Step(step) => Chosen {
            id,
            kind: ChosenKind::Step,
            title_text: format!(
                "Step {}",
                step_numbers(&places).get(&id).copied().unwrap_or_default()
            ),
            about_text: (place.times > 1).then(|| format!("in all {} repeats", place.times)),
            step: Some(step_fields(id, step, judge, problems)),
            repeat: None,
            offers: vec![duplicate("Duplicate step"), remove],
        },
        Item::Repeat { times, .. } => Chosen {
            id,
            kind: ChosenKind::Repeat,
            title_text: "Repeat".to_owned(),
            about_text: steps_held(&places, id),
            step: None,
            repeat: Some(RepeatFields {
                times: number((*times).into(), 1.0, MOST_TIMES, 1.0, ""),
                problem_text: said(problems, Some(id), &["repeat", "steps"]),
            }),
            offers: vec![
                Offer::new(
                    Action::Add,
                    "+ Step",
                    command(DraftChange::AddInto {
                        repeat: id,
                        preset: Preset::Steady,
                    }),
                ),
                Offer::new(
                    Action::Ungroup,
                    "Ungroup",
                    command(DraftChange::Ungroup(id)),
                ),
                duplicate("Duplicate"),
                remove,
            ],
        },
    })
}

pub(super) fn view(session: &Session, judge: &Judge) -> EditorView {
    let draft = &session.draft;
    let workout = draft.workout();
    let problems = draft.problems();
    let wrong = wrong(draft);
    let is_empty = draft.steps().is_empty();
    let preview = WorkoutPreview::of(&workout, judge, 100);
    let places = draft.places();
    let rows = places
        .iter()
        .enumerate()
        .map(|(index, place)| {
            let next = places.get(index + 1).map_or(0, |next| next.depth);
            row(session, judge, &problems, place, next)
        })
        .collect();
    let is_changed = session.is_changed();
    let mut cancel = Offer::new(Action::Discard, "Cancel", Command::CloseWorkoutEditor);
    if is_changed {
        cancel = cancel.asking("Discard your changes?");
    }
    let save = match session.overtaken {
        Some(_) => Offer::new(
            Action::Save,
            "Save as a copy",
            Command::SaveWorkoutDraftAsCopy,
        ),
        None => Offer::new(Action::Save, "Save", Command::SaveWorkoutDraft),
    };
    EditorView {
        name: draft.name.clone(),
        description: draft.description.clone(),
        tags: draft.tags.clone(),
        duration: preview.duration,
        facts_text: if is_empty {
            String::new()
        } else {
            preview.facts_text
        },
        // A workout that is not valid yet is not told of.
        sentence_text: if problems.is_empty() {
            preview.sentence
        } else {
            String::new()
        },
        head_problem_text: said(&wrong, None, &["name", "description", "tags"]),
        is_name_wrong: wrong.iter().any(|p| p.node.is_none() && p.field == "name"),
        list_problem_text: said(&wrong, None, &["steps"]),
        empty_text: is_empty.then(|| "No steps yet".to_owned()),
        is_incomplete: !problems.is_empty() && wrong.is_empty(),
        overtaken_text: session.overtaken.map(str::to_owned),
        shape: shape(session, judge),
        rows,
        chosen: chosen(session, judge, &problems),
        adds: Preset::ALL
            .into_iter()
            .map(|preset| {
                Offer::new(
                    Action::Add,
                    preset.label(),
                    command(DraftChange::Add(preset)),
                )
            })
            .collect(),
        drag: session.drag.as_ref().and_then(|drag| {
            Some(DragView {
                id: drag.id,
                edge: drag.edge,
                text: super::drag::words(session, judge)?,
            })
        }),
        is_changed,
        save: save.unless(refusal(draft)),
        cancel,
        question: session.question.as_ref().map(|question| SaveQuestion {
            title_text: question.title_text.clone(),
            text: question.text.clone(),
            copy: Offer::new(
                Action::Duplicate,
                "Save as a copy",
                Command::SaveWorkoutDraftAsCopy,
            ),
            change: Offer::new(
                Action::Save,
                question.change_label,
                Command::SaveWorkoutDraftInSessions,
            ),
            dismiss: Offer::new(
                Action::CallOff,
                "Keep editing",
                command(DraftChange::KeepEditing),
            ),
        }),
    }
}
