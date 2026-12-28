//! A workout while it is made or changed by hand: the tree of a [`Workout`] with a
//! number on every node, so that whoever draws it can name the one he means, and the
//! changes that a hand makes to it.
//!
//! A draft may hold what the format does not allow (a step of no length, a target above
//! the cap): that is how somebody types. [`WorkoutDraft::problems`] says what is wrong
//! and where, by the format's own check; only [`WorkoutDraft::workout`] of a draft without
//! problems is to be kept.
//!
//! What the hand cannot make is a repeat inside a repeat: one that is there already, from
//! a file, is kept and its steps can be changed.

use core::time::Duration;

use super::model::{CadenceTarget, Node, PowerUnit, Repeat, Step, Target, Workout};
use super::resolve::Limits;
use crate::problem::Validate as _;
use crate::units::{Rpm, Watts};

/// The number of a node. Not reused while the draft lives.
pub type NodeId = u32;

/// Below this length a dragged edge snaps to [`FINE_SNAP`], from it on to [`COARSE_SNAP`].
const COARSE_FROM: f64 = 600.0;
/// Seconds that a short step's dragged edge snaps to.
const FINE_SNAP: f64 = 30.0;
/// Seconds that a long step's dragged edge snaps to.
const COARSE_SNAP: f64 = 60.0;
/// Watts that a dragged target in watts snaps to.
const WATT_SNAP: f64 = 5.0;
/// Most blocks that are laid out to be drawn: more than a workout may have steps.
const MOST_LAID_OUT: usize = 2100;

/// Times a step is turned into a repeat.
const GROUPED_TIMES: u32 = 2;

/// A node of the tree.
#[derive(Debug, Clone, PartialEq)]
pub struct DraftNode {
    /// Its number.
    pub id: NodeId,
    /// What it is.
    pub item: Item,
}

/// A step or a repeat.
#[derive(Debug, Clone, PartialEq)]
pub enum Item {
    /// One step.
    Step(Step),
    /// A repeated block.
    Repeat {
        /// How many times.
        times: u32,
        /// What is repeated.
        steps: Vec<DraftNode>,
    },
}

/// The steps that can be put in with one press. All but the intervals are presets of the
/// one kind of step: the values are data here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Preset {
    /// A ramp up.
    WarmUp,
    /// One value.
    Steady,
    /// From one value to another.
    Ramp,
    /// A repeat of work and rest.
    Intervals,
    /// A ramp down.
    CoolDown,
    /// No target.
    FreeRide,
}

impl Preset {
    /// All of them, in the order they are offered.
    pub const ALL: [Self; 6] = [
        Self::WarmUp,
        Self::Steady,
        Self::Ramp,
        Self::Intervals,
        Self::CoolDown,
        Self::FreeRide,
    ];

    /// What it is called on its button.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::WarmUp => "Warm-up",
            Self::Steady => "Steady",
            Self::Ramp => "Ramp",
            Self::Intervals => "Intervals",
            Self::CoolDown => "Cool-down",
            Self::FreeRide => "Free ride",
        }
    }

    /// What it puts in.
    #[must_use]
    pub fn node(self) -> Node {
        let step =
            |minutes: u64, target: Target| Step::new(Duration::from_secs(minutes * 60), target);
        match self {
            Self::WarmUp => step(10, Target::percent_ramp(50.0, 70.0))
                .with_cue("Warm-up")
                .into(),
            Self::Steady => step(10, Target::percent(65.0)).into(),
            Self::Ramp => step(5, Target::percent_ramp(60.0, 90.0)).into(),
            Self::Intervals => Repeat {
                times: 4,
                steps: vec![
                    step(4, Target::percent(105.0)).with_cue("Work").into(),
                    step(3, Target::percent(55.0)).with_cue("Easy").into(),
                ],
            }
            .into(),
            Self::CoolDown => step(10, Target::percent_ramp(60.0, 45.0))
                .with_cue("Cool-down")
                .into(),
            Self::FreeRide => step(10, Target::FreeRide).into(),
        }
    }
}

/// The cadence that "add a cadence" starts from.
#[must_use]
pub fn usual_cadence() -> CadenceTarget {
    CadenceTarget::between(85.0, 95.0)
}

/// The kind of a target, without its values.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TargetKind {
    /// One value.
    Steady,
    /// Between two.
    Range,
    /// From one to another.
    Ramp,
    /// None.
    FreeRide,
}

impl TargetKind {
    /// Which it is of.
    #[must_use]
    pub fn of(target: Target) -> Self {
        match target {
            Target::Steady { .. } => Self::Steady,
            Target::Range { .. } => Self::Range,
            Target::Ramp { .. } => Self::Ramp,
            Target::FreeRide => Self::FreeRide,
        }
    }

    /// `target` turned into this kind, keeping what it asks for as far as the kind can.
    /// A range or a ramp made of one value opens around it. From a free ride it starts
    /// from the steady preset.
    #[must_use]
    pub fn convert(self, target: Target) -> Target {
        if Self::of(target) == self {
            return target;
        }
        let (first, second, unit) = match target {
            Target::Steady { value, unit } => (value, value, unit),
            Target::Range { low, high, unit } => (low, high, unit),
            Target::Ramp { from, to, unit } => (from, to, unit),
            Target::FreeRide => (65.0, 65.0, PowerUnit::PercentFtp),
        };
        match self {
            Self::Steady => Target::Steady {
                value: f64::midpoint(first, second).round(),
                unit,
            },
            Self::Range => {
                let (low, high) = apart(first.min(second), first.max(second), RANGE_SPREAD, unit);
                Target::Range { low, high, unit }
            }
            Self::Ramp => {
                let (from, to) = apart(first, second, RAMP_SPREAD, unit);
                Target::Ramp { from, to, unit }
            }
            Self::FreeRide => Target::FreeRide,
        }
    }
}

/// How far each end of a range opened from one value is from it: in per cent of FTP and
/// in watts.
const RANGE_SPREAD: (f64, f64) = (3.0, 5.0);
/// The same of a ramp.
const RAMP_SPREAD: (f64, f64) = (10.0, 20.0);

/// The two ends, or, if they are one value, two around it: within what a step may ask
/// for, unless the value itself is beyond.
fn apart(first: f64, second: f64, spread: (f64, f64), unit: PowerUnit) -> (f64, f64) {
    if first != second {
        return (first, second);
    }
    let limits = Limits::default();
    let (by, most) = match unit {
        PowerUnit::PercentFtp => (spread.0, limits.max_percent_ftp),
        PowerUnit::Watts => (
            spread.1,
            limits.max_percent_ftp / 100.0 * limits.max_ftp.as_f64(),
        ),
    };
    (
        (first - by).max(first.min(1.0)),
        (first + by).min(most.max(first)),
    )
}

/// The unit of a target; none of a free ride.
#[must_use]
pub fn unit_of(target: Target) -> Option<PowerUnit> {
    match target {
        Target::Steady { unit, .. } | Target::Range { unit, .. } | Target::Ramp { unit, .. } => {
            Some(unit)
        }
        Target::FreeRide => None,
    }
}

/// The values of a target, first and second, in the order of its fields.
#[must_use]
pub fn values_of(target: Target) -> Vec<f64> {
    match target {
        Target::Steady { value, .. } => vec![value],
        Target::Range { low, high, .. } => vec![low, high],
        Target::Ramp { from, to, .. } => vec![from, to],
        Target::FreeRide => Vec::new(),
    }
}

/// `target` with its value number `index` (0 or 1) set; unchanged if it has none such.
#[must_use]
pub fn with_value(target: Target, index: usize, value: f64) -> Target {
    let mut target = target;
    let slot = match (&mut target, index) {
        (Target::Steady { value, .. }, 0) => Some(value),
        (Target::Range { low, .. }, 0) => Some(low),
        (Target::Range { high, .. }, 1) => Some(high),
        (Target::Ramp { from, .. }, 0) => Some(from),
        (Target::Ramp { to, .. }, 1) => Some(to),
        _ => None,
    };
    if let Some(slot) = slot {
        *slot = value;
    }
    target
}

/// The same effort in the other unit, to the whole per cent or watt at this FTP.
#[must_use]
pub fn in_unit(value: f64, from: PowerUnit, to: PowerUnit, ftp: Watts) -> f64 {
    match (from, to) {
        (PowerUnit::PercentFtp, PowerUnit::Watts) => (value / 100.0 * ftp.as_f64()).round(),
        (PowerUnit::Watts, PowerUnit::PercentFtp) => (value / ftp.as_f64() * 100.0).round(),
        _ => value,
    }
}

/// `target` in `unit`, at this FTP.
#[must_use]
pub fn converted(target: Target, unit: PowerUnit, ftp: Watts) -> Target {
    let Some(was) = unit_of(target) else {
        return target;
    };
    let value = |value| in_unit(value, was, unit, ftp);
    match target {
        Target::Steady { value: v, .. } => Target::Steady {
            value: value(v),
            unit,
        },
        Target::Range { low, high, .. } => Target::Range {
            low: value(low),
            high: value(high),
            unit,
        },
        Target::Ramp { from, to, .. } => Target::Ramp {
            from: value(from),
            to: value(to),
            unit,
        },
        Target::FreeRide => Target::FreeRide,
    }
}

/// A length that a dragged edge takes: whole half minutes below ten minutes, whole minutes
/// from there, not less than half a minute and not more than a step may last.
#[must_use]
pub fn snapped_length(seconds: f64, most: Duration) -> Duration {
    let seconds = if seconds.is_finite() { seconds } else { 0.0 };
    let by = |to: f64| (seconds / to).round() * to;
    let snapped = if by(FINE_SNAP) < COARSE_FROM {
        by(FINE_SNAP)
    } else {
        by(COARSE_SNAP)
    };
    Duration::from_secs_f64(snapped.clamp(FINE_SNAP, most.as_secs_f64()))
}

/// A target that a dragged edge takes: a whole per cent, or five watts.
#[must_use]
pub fn snapped_value(value: f64, unit: PowerUnit) -> f64 {
    let by = match unit {
        PowerUnit::PercentFtp => 1.0,
        PowerUnit::Watts => WATT_SNAP,
    };
    (value / by).round() * by
}

/// What is wrong and where, for whoever draws the draft.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DraftProblem {
    /// The step or repeat it is at; none for the workout as a whole and its head.
    pub node: Option<NodeId>,
    /// Which part of it: `name`, `description`, `tags`, `steps`, `duration_s`, `target`,
    /// `cadence_rpm`, `cue` or `repeat`.
    pub field: String,
    /// The format's check, as the rest of a sentence about that part.
    pub message: String,
}

/// A step as it is ridden: one for each time round.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Laid<'a> {
    /// The step's number.
    pub id: NodeId,
    /// The step.
    pub step: &'a Step,
    /// The outermost repeat it is in.
    pub repeat: Option<NodeId>,
    /// Which time round of that repeat, from 0; 0 outside one.
    pub turn: u32,
}

/// Where a node is.
#[derive(Debug, Clone, Copy)]
pub struct Place<'a> {
    /// The node.
    pub node: &'a DraftNode,
    /// The repeat that holds it; none at the top.
    pub parent: Option<NodeId>,
    /// Its place among its siblings, from 0.
    pub index: usize,
    /// How many siblings, itself counted.
    pub siblings: usize,
    /// How many repeats hold it.
    pub depth: usize,
    /// How often it is ridden because of the repeats around it.
    pub times: u64,
}

/// The workout being made.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WorkoutDraft {
    /// Its name.
    pub name: String,
    /// What it is for.
    pub description: String,
    /// Words to find it by.
    pub tags: Vec<String>,
    steps: Vec<DraftNode>,
    next: NodeId,
}

impl From<&Workout> for WorkoutDraft {
    fn from(workout: &Workout) -> Self {
        let mut draft = Self {
            name: workout.name.clone(),
            description: workout.description.clone(),
            tags: workout.tags.clone(),
            ..Self::default()
        };
        draft.steps = workout
            .steps
            .iter()
            .map(|node| draft.number(node))
            .collect();
        draft
    }
}

impl WorkoutDraft {
    /// The steps and repeats in riding order.
    #[must_use]
    pub fn steps(&self) -> &[DraftNode] {
        &self.steps
    }

    /// What it is as a workout.
    #[must_use]
    pub fn workout(&self) -> Workout {
        Workout {
            name: self.name.clone(),
            description: self.description.clone(),
            tags: self.tags.clone(),
            steps: plain(&self.steps),
        }
    }

    /// `node` with numbers of its own.
    fn number(&mut self, node: &Node) -> DraftNode {
        self.next += 1;
        let id = self.next;
        let item = match node {
            Node::Step(step) => Item::Step(step.clone()),
            Node::Repeat(repeat) => Item::Repeat {
                times: repeat.times,
                steps: repeat.steps.iter().map(|node| self.number(node)).collect(),
            },
        };
        DraftNode { id, item }
    }

    /// Every node, in the order of the list: a repeat before what it holds.
    #[must_use]
    pub fn places(&self) -> Vec<Place<'_>> {
        fn walk<'a>(
            nodes: &'a [DraftNode],
            parent: Option<NodeId>,
            depth: usize,
            times: u64,
            places: &mut Vec<Place<'a>>,
        ) {
            for (index, node) in nodes.iter().enumerate() {
                places.push(Place {
                    node,
                    parent,
                    index,
                    siblings: nodes.len(),
                    depth,
                    times,
                });
                if let Item::Repeat { times: n, steps } = &node.item {
                    let times = times.saturating_mul((*n).into());
                    walk(steps, Some(node.id), depth + 1, times, places);
                }
            }
        }
        let mut places = Vec::new();
        walk(&self.steps, None, 0, 1, &mut places);
        places
    }

    /// Where the node with this number is.
    #[must_use]
    pub fn place(&self, id: NodeId) -> Option<Place<'_>> {
        self.places().into_iter().find(|place| place.node.id == id)
    }

    /// The steps as they are ridden, repeats laid out, up to more than a workout may have.
    #[must_use]
    pub fn laid_out(&self) -> Vec<Laid<'_>> {
        fn walk<'a>(
            nodes: &'a [DraftNode],
            repeat: Option<NodeId>,
            turn: u32,
            laid: &mut Vec<Laid<'a>>,
        ) {
            for node in nodes {
                if laid.len() >= MOST_LAID_OUT {
                    return;
                }
                match &node.item {
                    Item::Step(step) => laid.push(Laid {
                        id: node.id,
                        step,
                        repeat,
                        turn,
                    }),
                    Item::Repeat { times, steps } => {
                        for round in 0..*times {
                            let before = laid.len();
                            let turn = if repeat.is_some() { turn } else { round };
                            walk(steps, repeat.or(Some(node.id)), turn, laid);
                            // Nothing, however often, is nothing.
                            if laid.len() == before || laid.len() >= MOST_LAID_OUT {
                                break;
                            }
                        }
                    }
                }
            }
        }
        let mut laid = Vec::new();
        walk(&self.steps, None, 0, &mut laid);
        laid
    }

    fn siblings_mut(&mut self, parent: Option<NodeId>) -> Option<&mut Vec<DraftNode>> {
        match parent {
            None => Some(&mut self.steps),
            Some(id) => match &mut self.node_mut(id)?.item {
                Item::Repeat { steps, .. } => Some(steps),
                Item::Step(_) => None,
            },
        }
    }

    fn node_mut(&mut self, id: NodeId) -> Option<&mut DraftNode> {
        fn find(nodes: &mut [DraftNode], id: NodeId) -> Option<&mut DraftNode> {
            for node in nodes {
                if node.id == id {
                    return Some(node);
                }
                if let Item::Repeat { steps, .. } = &mut node.item
                    && let Some(found) = find(steps, id)
                {
                    return Some(found);
                }
            }
            None
        }
        find(&mut self.steps, id)
    }

    /// The step with this number, to change.
    pub fn step_mut(&mut self, id: NodeId) -> Option<&mut Step> {
        match &mut self.node_mut(id)?.item {
            Item::Step(step) => Some(step),
            Item::Repeat { .. } => None,
        }
    }

    /// Sets how often a repeat is ridden. False if there is no such repeat.
    pub fn set_times(&mut self, id: NodeId, to: u32) -> bool {
        match self.node_mut(id).map(|node| &mut node.item) {
            Some(Item::Repeat { times, .. }) => {
                *times = to;
                true
            }
            _ => false,
        }
    }

    /// Puts a preset in after the node `after`, or at the end. Intervals are put after the
    /// repeats that hold `after`, since a repeat is not made inside one. The number of what
    /// was put in.
    pub fn add(&mut self, preset: Preset, after: Option<NodeId>) -> NodeId {
        let node = preset.node();
        let mut at = after.and_then(|id| self.place(id)).map(|place| {
            let (parent, index) = (place.parent, place.index);
            (parent, index + 1)
        });
        if matches!(node, Node::Repeat(_)) {
            while let Some((Some(parent), _)) = at {
                at = self
                    .place(parent)
                    .map(|place| (place.parent, place.index + 1));
            }
        }
        let node = self.number(&node);
        let id = node.id;
        let (parent, index) = at.unwrap_or((None, self.steps.len()));
        if let Some(siblings) = self.siblings_mut(parent) {
            siblings.insert(index.min(siblings.len()), node);
        }
        id
    }

    /// Puts a steady step in at the end of the repeat `into`. None if there is no such
    /// repeat.
    pub fn add_into(&mut self, preset: Preset, into: NodeId) -> Option<NodeId> {
        let node = preset.node();
        if matches!(node, Node::Repeat(_)) {
            return None;
        }
        let node = self.number(&node);
        let id = node.id;
        self.siblings_mut(Some(into))?.push(node);
        Some(id)
    }

    /// Takes a node out. A repeat that is left without steps goes with it. The number of
    /// what stands where it stood, or before that, or of nothing; none if there is no such
    /// node.
    pub fn remove(&mut self, id: NodeId) -> Option<Option<NodeId>> {
        let (parent, index) = self.place(id).map(|place| (place.parent, place.index))?;
        let siblings = self.siblings_mut(parent)?;
        siblings.remove(index);
        let next = siblings
            .get(index)
            .or_else(|| siblings.get(index.wrapping_sub(1)))
            .map(|node| node.id);
        match (next, parent) {
            (None, Some(parent)) => self.remove(parent),
            (next, _) => Some(next),
        }
    }

    /// Puts a copy of a node after it. The number of the copy.
    pub fn duplicate(&mut self, id: NodeId) -> Option<NodeId> {
        let place = self.place(id)?;
        let (parent, index) = (place.parent, place.index);
        let copy = plain(std::slice::from_ref(place.node)).pop()?;
        let copy = self.number(&copy);
        let new = copy.id;
        self.siblings_mut(parent)?.insert(index + 1, copy);
        Some(new)
    }

    /// Makes a repeat of a step. False for a repeat, and for a step that is in one.
    pub fn group(&mut self, id: NodeId) -> bool {
        let can = self.place(id).is_some_and(|place| {
            place.parent.is_none() && matches!(place.node.item, Item::Step(_))
        });
        if !can {
            return false;
        }
        self.next += 1;
        let repeat = self.next;
        if let Some(node) = self.node_mut(id) {
            let step = DraftNode {
                id: node.id,
                item: node.item.clone(),
            };
            *node = DraftNode {
                id: repeat,
                item: Item::Repeat {
                    times: GROUPED_TIMES,
                    steps: vec![step],
                },
            };
        }
        true
    }

    /// Puts what a repeat holds in its place, once. The number of the first of it; none if
    /// there is no such repeat.
    pub fn ungroup(&mut self, id: NodeId) -> Option<NodeId> {
        let place = self.place(id)?;
        let (parent, index) = (place.parent, place.index);
        let Item::Repeat { steps, .. } = place.node.item.clone() else {
            return None;
        };
        let first = steps.first()?.id;
        self.siblings_mut(parent)?.splice(index..=index, steps);
        Some(first)
    }

    /// Carries a node to before the node `before`, or else to the end of the repeat `into`
    /// (of the list, if none). A repeat goes no deeper than it was; nothing goes into
    /// itself. A repeat that is left empty is gone. False if it may not go there.
    pub fn carry(&mut self, id: NodeId, before: Option<NodeId>, into: Option<NodeId>) -> bool {
        let Some(from) = self.place(id) else {
            return false;
        };
        let (old_parent, is_repeat) = (from.parent, matches!(from.node.item, Item::Repeat { .. }));
        let inside = |of: NodeId| {
            let mut at = Some(of);
            while let Some(here) = at {
                if here == id {
                    return true;
                }
                at = self.place(here).and_then(|place| place.parent);
            }
            false
        };
        let new_parent = match before {
            Some(before) if before == id => return true,
            Some(before) => match self.place(before) {
                Some(place) => place.parent,
                None => return false,
            },
            None => into,
        };
        if new_parent.is_some_and(inside) || before.is_some_and(inside) {
            return false;
        }
        let holds_steps = new_parent.is_none_or(|parent| {
            self.place(parent)
                .is_some_and(|place| matches!(place.node.item, Item::Repeat { .. }))
        });
        if !holds_steps || (is_repeat && new_parent.is_some() && new_parent != old_parent) {
            return false;
        }
        let index = from.index;
        let Some(node) = self.siblings_mut(old_parent).map(|list| list.remove(index)) else {
            return false;
        };
        let at = before.and_then(|before| self.place(before).map(|place| place.index));
        if let Some(siblings) = self.siblings_mut(new_parent) {
            let at = at.unwrap_or(siblings.len());
            siblings.insert(at.min(siblings.len()), node);
        }
        if let Some(parent) = old_parent
            && new_parent != old_parent
            && self
                .siblings_mut(old_parent)
                .is_some_and(|list| list.is_empty())
        {
            self.remove(parent);
        }
        true
    }

    /// Carries a node one place up or down among its siblings; at the end of a repeat, out
    /// of it. False where there is nowhere to go.
    pub fn nudge(&mut self, id: NodeId, down: bool) -> bool {
        let Some(place) = self.place(id) else {
            return false;
        };
        let (parent, index, siblings) = (place.parent, place.index, place.siblings);
        let sibling = |at: usize| {
            self.places()
                .iter()
                .find(|other| other.parent == parent && other.index == at)
                .map(|other| other.node.id)
        };
        let inside_edge = if down {
            index + 1 == siblings
        } else {
            index == 0
        };
        if !inside_edge {
            return if down {
                // Before the one after the next, or at the end.
                let before = sibling(index + 2);
                self.carry(id, before, parent)
            } else {
                self.carry(id, sibling(index - 1), parent)
            };
        }
        let Some(outer) = parent.and_then(|parent| self.place(parent)) else {
            return false;
        };
        let (grand, at, id_of_outer) = (outer.parent, outer.index, outer.node.id);
        if down {
            let next = self
                .places()
                .iter()
                .find(|other| other.parent == grand && other.index == at + 1)
                .map(|other| other.node.id);
            self.carry(id, next, grand)
        } else {
            self.carry(id, Some(id_of_outer), grand)
        }
    }

    /// Everything that the format's check finds, with the node it is at.
    #[must_use]
    pub fn problems(&self) -> Vec<DraftProblem> {
        let Err(problems) = self.workout().validate() else {
            return Vec::new();
        };
        problems
            .all()
            .iter()
            .map(|problem| {
                let (node, field) = self.locate(&problem.path);
                DraftProblem {
                    node,
                    field,
                    message: problem.message.clone(),
                }
            })
            .collect()
    }

    /// The node and field that a path of the check names, such as `steps[1].steps[0].target`.
    fn locate(&self, path: &str) -> (Option<NodeId>, String) {
        let mut nodes = self.steps.as_slice();
        let mut found = None;
        let mut field = "";
        for part in path.split('.') {
            let index = part
                .strip_prefix("steps[")
                .and_then(|rest| rest.strip_suffix(']'))
                .and_then(|number| number.parse::<usize>().ok());
            match index.and_then(|index| nodes.get(index)) {
                Some(node) => {
                    found = Some(node.id);
                    nodes = match &node.item {
                        Item::Repeat { steps, .. } => steps,
                        Item::Step(_) => &[],
                    };
                }
                None => {
                    field = part.split('[').next().unwrap_or_default();
                    break;
                }
            }
        }
        (found, field.to_owned())
    }
}

fn plain(nodes: &[DraftNode]) -> Vec<Node> {
    nodes
        .iter()
        .map(|node| match &node.item {
            Item::Step(step) => Node::Step(step.clone()),
            Item::Repeat { times, steps } => Node::Repeat(Repeat {
                times: *times,
                steps: plain(steps),
            }),
        })
        .collect()
}

/// A cadence with one of its two numbers set: 0 the low one, 1 the high one.
#[must_use]
pub fn with_cadence(cadence: CadenceTarget, index: usize, rpm: f32) -> CadenceTarget {
    let mut cadence = cadence;
    if index == 0 {
        cadence.low = Rpm(rpm);
    } else {
        cadence.high = Rpm(rpm);
    }
    cadence
}

#[cfg(test)]
mod tests;
