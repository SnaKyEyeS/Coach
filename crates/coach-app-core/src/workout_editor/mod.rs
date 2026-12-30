//! A workout made or changed by hand: the working copy that the editor draws.
//!
//! One is open at a time, held here and not in the store: nothing of the library changes
//! until it is saved, and closing it leaves nothing. Every figure, every limit and every
//! refusal in it is worked out here; an interface draws it and sends what the hand did
//! ([`DraftChange`]).
//!
//! A session holds its own copy of its workout. Saving a workout that sessions to come
//! ride asks first: whether they get it too, or whether it is kept as a new workout and
//! they stay as they are (`used.rs` says which those are). What was ridden never
//! changes.

mod drag;
mod used;
mod view;

pub use drag::Edge;
pub use view::{
    Bracket, Chosen, ChosenKind, DragView, EditorView, Mark, Number, RepeatFields, Row, RowKind,
    SaveQuestion, Shape, ShapeBlock, StepFields, Tick, WorkoutEditorState,
};

use std::sync::Arc;
use std::time::Duration;

use coach_core::model::{Id, LibraryWorkout, Plan, Source};
use coach_core::problem::Validate as _;
use coach_core::units::Rpm;
use coach_core::workout::draft::{self, NodeId, Preset, TargetKind, WorkoutDraft};
use coach_core::workout::{CadenceTarget, PowerUnit, Workout};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::error::{AppError, Result};
use crate::reply::{Reply, Watch};
use crate::ride::write_sparing;

/// Longest name a workout may have, in characters, as the format has it.
const LONGEST_NAME: usize = 200;
/// What a copy is called after the original.
const COPY: &str = " (copy)";
/// The longest length that can be typed, far beyond what a step may last: the check says
/// what it may.
const MOST_SECONDS: f64 = 1e9;

/// What to open the editor on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum EditorOpen {
    /// An empty workout.
    New,
    /// A workout of the library, to change it.
    Edit(Id<LibraryWorkout>),
    /// A copy of a workout of the library.
    Duplicate(Id<LibraryWorkout>),
}

/// Something the hand did to the draft.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DraftChange {
    /// The name as typed.
    Name(String),
    /// What it is for.
    Description(String),
    /// Another word to find it by.
    AddTag(String),
    /// Takes the tag at this place out.
    RemoveTag(u32),
    /// Puts a preset after the chosen step.
    Add(Preset),
    /// Puts a preset at the end of this repeat.
    AddInto {
        /// The repeat.
        repeat: NodeId,
        /// What.
        preset: Preset,
    },
    /// Takes a step or a repeat out.
    Remove(NodeId),
    /// Puts a copy after it.
    Duplicate(NodeId),
    /// Makes a repeat of a step.
    Group(NodeId),
    /// Puts the steps of a repeat in its place.
    Ungroup(NodeId),
    /// Carries a step or a repeat before another, or to the end of a repeat or of the list.
    Carry {
        /// What is carried.
        id: NodeId,
        /// Before what; none for the end.
        before: Option<NodeId>,
        /// The repeat at whose end it goes without `before`; none for the list.
        into: Option<NodeId>,
    },
    /// One place up or down.
    Nudge {
        /// What.
        id: NodeId,
        /// Down, not up.
        down: bool,
    },
    /// How often a repeat is ridden.
    Times {
        /// The repeat.
        id: NodeId,
        /// How many times.
        times: u32,
    },
    /// A field of a step.
    Step {
        /// The step.
        id: NodeId,
        /// Which field, and what.
        change: StepChange,
    },
    /// Takes away the question that saving asked, and saves nothing.
    KeepEditing,
    /// Takes this one as the chosen; none for none.
    Choose(Option<NodeId>),
    /// Takes hold of an edge of a block of the shape.
    DragStart {
        /// The block's place in the shape, from 0.
        block: u32,
        /// Which edge.
        edge: Edge,
    },
    /// Where the edge has been pulled to: for [`Edge::Length`] as a share of the time axis,
    /// for the others as a share of the height of the plot.
    Drag(f64),
    /// Lets go of it.
    DragEnd {
        /// Keep what it has been pulled to.
        keep: bool,
    },
}

/// A change to one field of a step.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StepChange {
    /// The whole minutes of its length.
    Minutes(f64),
    /// The seconds beside the minutes.
    Seconds(f64),
    /// The kind of its target.
    Kind(TargetKind),
    /// One of the target's values, the first (0) or second (1).
    Value {
        /// Which.
        index: u32,
        /// What, in the target's unit.
        value: f64,
    },
    /// The unit, the effort staying what it was.
    Unit(PowerUnit),
    /// Gives it a cadence.
    AddCadence,
    /// Takes the cadence away.
    RemoveCadence,
    /// The lower (0) or upper (1) cadence.
    Cadence {
        /// Which.
        index: u32,
        /// Turns a minute.
        rpm: f64,
    },
    /// What the rider reads, and its name.
    Cue(String),
}

/// What the draft was opened on.
#[derive(Debug, Clone)]
enum Origin {
    /// Nothing in the library: saving makes a workout.
    New,
    /// A workout of the library as it was then.
    Old {
        id: Id<LibraryWorkout>,
        revision: u32,
        code: Option<String>,
        plan: Option<Id<Plan>>,
    },
}

/// The open draft.
#[derive(Debug, Clone)]
pub(crate) struct Session {
    origin: Origin,
    /// As it was opened: what changes are told against.
    original: Workout,
    draft: WorkoutDraft,
    chosen: Option<NodeId>,
    drag: Option<drag::Drag>,
    /// Why the workout it was opened on cannot be written any more: it was changed or
    /// deleted meanwhile. What was made can still be kept, as a copy.
    overtaken: Option<&'static str>,
    /// What saving asks, while the rider has not answered.
    question: Option<used::Question>,
}

impl Session {
    fn of(origin: Origin, workout: &Workout) -> Self {
        let draft = WorkoutDraft::from(workout);
        let chosen = draft.steps().first().map(|node| node.id);
        Self {
            origin,
            original: workout.clone(),
            draft,
            chosen,
            drag: None,
            overtaken: None,
            question: None,
        }
    }

    /// The draft as a new workout of the rider's own. A copy that would have the name of
    /// what it was opened on says that it is one.
    fn as_copy(&self) -> LibraryWorkout {
        let mut workout = self.draft.workout();
        if workout.name == self.original.name {
            workout.name = copy_name(&workout.name);
        }
        LibraryWorkout {
            code: None,
            plan: None,
            workout,
        }
    }

    fn is_changed(&self) -> bool {
        self.draft.workout() != self.original
    }

    /// Carries a change out. A change that cannot be made is refused.
    fn change(&mut self, change: DraftChange, judge: &crate::preview::Judge) -> Result<()> {
        use DraftChange as C;
        // Whatever else is done, the edge is let go where it is.
        if !matches!(change, C::Drag(_) | C::DragEnd { .. }) {
            self.drag = None;
        }
        let gone = || AppError::NotNow("that step is not there any more");
        let before = self.question.is_some().then(|| self.draft.workout());
        match change {
            C::KeepEditing => self.question = None,
            C::Name(name) => self.draft.name = name.trim().to_owned(),
            C::Description(text) => self.draft.description = text.trim().to_owned(),
            C::AddTag(tag) => {
                let tag = tag.trim().to_owned();
                if !tag.is_empty() && !self.draft.tags.contains(&tag) {
                    self.draft.tags.push(tag);
                }
            }
            C::RemoveTag(index) => {
                let index = index as usize;
                if index < self.draft.tags.len() {
                    self.draft.tags.remove(index);
                }
            }
            C::Add(preset) => self.chosen = Some(self.draft.add(preset, self.chosen)),
            C::AddInto { repeat, preset } => {
                self.chosen = Some(
                    self.draft
                        .add_into(preset, repeat)
                        .ok_or_else(|| AppError::NotNow("a repeat is not made inside another"))?,
                );
            }
            C::Remove(id) => self.chosen = self.draft.remove(id).ok_or_else(gone)?,
            C::Duplicate(id) => self.chosen = Some(self.draft.duplicate(id).ok_or_else(gone)?),
            C::Group(id) => {
                if !self.draft.group(id) {
                    return Err(AppError::NotNow("a repeat is not made inside another"));
                }
                self.chosen = self.draft.place(id).and_then(|place| place.parent);
            }
            C::Ungroup(id) => self.chosen = Some(self.draft.ungroup(id).ok_or_else(gone)?),
            C::Carry { id, before, into } => {
                if !self.draft.carry(id, before, into) {
                    return Err(AppError::NotNow("it cannot go there"));
                }
                self.chosen = Some(id);
            }
            C::Nudge { id, down } => {
                // At an end of the list there is nowhere to go, and nothing to say.
                self.draft.nudge(id, down);
                self.chosen = Some(id);
            }
            C::Times { id, times } => {
                if !self.draft.set_times(id, times) {
                    return Err(gone());
                }
            }
            C::Step { id, change } => self.change_step(id, change, judge)?,
            C::Choose(id) => self.chosen = id.filter(|&id| self.draft.place(id).is_some()),
            C::DragStart { block, edge } => self.drag_start(block, edge, judge)?,
            C::Drag(to) => self.drag_to(to, judge)?,
            C::DragEnd { keep } => self.drag_end(keep),
        }
        // Anything edited: the question was about what is no longer there.
        if before.is_some_and(|before| before != self.draft.workout()) {
            self.question = None;
        }
        Ok(())
    }

    fn change_step(
        &mut self,
        id: NodeId,
        change: StepChange,
        judge: &crate::preview::Judge,
    ) -> Result<()> {
        let Some(step) = self.draft.step_mut(id) else {
            return Err(AppError::NotNow("that step is not there any more"));
        };
        let number = |value: f64| {
            if value.is_finite() {
                Ok(value)
            } else {
                Err(AppError::Invalid("that is not a number".to_owned()))
            }
        };
        match change {
            StepChange::Minutes(minutes) => {
                let seconds = step.duration.as_secs_f64() % 60.0;
                step.duration = length(number(minutes)?.floor() * 60.0 + seconds);
            }
            StepChange::Seconds(seconds) => {
                let minutes = (step.duration.as_secs() / 60) as f64;
                step.duration = length(minutes * 60.0 + number(seconds)?);
            }
            StepChange::Kind(kind) => step.target = kind.convert(step.target),
            StepChange::Value { index, value } => {
                step.target = draft::with_value(step.target, index as usize, number(value)?);
            }
            StepChange::Unit(unit) => {
                if draft::unit_of(step.target).is_some_and(|was| was != unit) {
                    let ftp = judge.ftp.ok_or_else(|| AppError::NotNow(view::NO_FTP))?;
                    step.target = draft::converted(step.target, unit, ftp);
                }
            }
            StepChange::AddCadence => {
                step.cadence.get_or_insert_with(draft::usual_cadence);
            }
            StepChange::RemoveCadence => step.cadence = None,
            StepChange::Cadence { index, rpm } => {
                let cadence = step.cadence.unwrap_or_else(draft::usual_cadence);
                let rpm = number(rpm)?.clamp(0.0, 1e6) as f32;
                let cadence: CadenceTarget = draft::with_cadence(cadence, index as usize, rpm);
                let single = step.cadence.is_some_and(|was| was.low == was.high);
                // A single cadence stays one.
                step.cadence = Some(if single && index == 0 {
                    CadenceTarget::between(rpm, cadence.high.0.max(Rpm(rpm).0))
                } else {
                    cadence
                });
            }
            StepChange::Cue(cue) => {
                step.cue = Some(cue.trim().to_owned()).filter(|cue| !cue.is_empty());
            }
        }
        Ok(())
    }
}

/// A length of so many seconds, to the millisecond that the format keeps.
fn length(seconds: f64) -> Duration {
    Duration::from_millis((seconds.clamp(0.0, MOST_SECONDS) * 1000.0).round() as u64)
}

/// A name for the copy of a workout of this name.
fn copy_name(name: &str) -> String {
    let kept: String = name
        .chars()
        .take(LONGEST_NAME - COPY.chars().count())
        .collect();
    format!("{kept}{COPY}")
}

/// The workout `id` as it was opened, or why it cannot be written over.
fn unchanged_since(
    reader: &coach_store::Reader<'_>,
    id: Id<LibraryWorkout>,
    seen: u32,
) -> std::result::Result<(), coach_store::Error> {
    let current = reader.get(id)?.revision;
    if current == seen {
        Ok(())
    } else {
        Err(coach_store::Error::Stale {
            what: "workout",
            seen,
            current,
        })
    }
}

impl Core {
    /// Saves the draft: in the sessions to come too if `in_sessions`; else it asks first
    /// if any ride the workout.
    fn save_draft(&self, in_sessions: bool) -> Result<()> {
        let mut editor = lock(&self.editor);
        let session = editor
            .as_mut()
            .ok_or(AppError::NotNow("no workout is being edited"))?;
        if let Some(why) = view::refusal(&session.draft) {
            return Err(AppError::Invalid(why));
        }
        let workout = session.draft.workout();
        let written = match &session.origin {
            Origin::New => {
                let data = LibraryWorkout {
                    code: None,
                    plan: None,
                    workout,
                };
                self.store
                    .write(|writer| writer.insert(Source::User, data).map(drop))
                    .map(|()| None)
                    .map_err(AppError::from)
            }
            Origin::Old {
                id,
                revision,
                code,
                plan,
            } => {
                let (id, revision) = (*id, *revision);
                let data = LibraryWorkout {
                    code: code.clone(),
                    plan: *plan,
                    workout,
                };
                let write = |writer: &mut coach_store::Writer<'_>| {
                    data.validate()
                        .map_err(|problems| coach_store::Error::Invalid {
                            what: "workout",
                            problems,
                        })?;
                    let uses = if in_sessions {
                        Some(used::Uses::of(writer, id, writer.today())?)
                    } else {
                        None
                    };
                    let record = writer.update(id, data.clone(), Some(revision))?;
                    uses.map_or(Ok(()), |uses| uses.renew(writer, &record))
                };
                let question = if in_sessions || !session.is_changed() {
                    Ok(None)
                } else {
                    self.store
                        .read(|reader| {
                            unchanged_since(reader, id, revision)?;
                            let today = self.today();
                            Ok(used::Uses::of(reader, id, today)?.question())
                        })
                        .map_err(AppError::from)
                };
                match question {
                    Ok(None) if in_sessions => {
                        // A session that is being ridden is not changed under the rider.
                        write_sparing(self, write).map(|()| None)
                    }
                    Ok(None) => self
                        .store
                        .write(write)
                        .map(|()| None)
                        .map_err(AppError::from),
                    asked => asked,
                }
            }
        };
        match written {
            Ok(None) => *editor = None,
            Ok(question) => session.question = question,
            Err(error) => {
                session.question = None;
                if let AppError::Store(error) = &error {
                    session.overtaken = match error {
                        coach_store::Error::Stale {
                            what: "workout", ..
                        } => Some("This workout was changed meanwhile."),
                        coach_store::Error::NotFound {
                            what: "workout", ..
                        } => Some("This workout was deleted meanwhile."),
                        _ => None,
                    };
                }
                drop(editor);
                self.show_editor();
                return Err(error);
            }
        }
        drop(editor);
        self.show_editor();
        Ok(())
    }

    /// Makes the state again from the open draft.
    pub(crate) fn show_editor(&self) {
        let session = lock(&self.editor).clone();
        let editor = session.map(|session| {
            self.store
                .read(|reader| Ok(self.rider(reader)))
                .map_err(AppError::from)
                .and_then(|rider| rider)
                .map(|rider| Arc::new(view::view(&session, &rider.judge())))
        });
        match editor {
            Some(Ok(editor)) => self.states.workout_editor.publish(WorkoutEditorState {
                editor: Some((*editor).clone()),
            }),
            Some(Err(error)) => self.notice(error.to_string()),
            None => self
                .states
                .workout_editor
                .publish(WorkoutEditorState::default()),
        }
    }
}

impl App {
    /// The workout that is being made.
    #[must_use]
    pub fn workout_editor(&self) -> Watch<WorkoutEditorState> {
        self.core().states.workout_editor.watch()
    }

    /// Opens the editor, on whatever was in it before.
    pub fn open_workout_editor(&self, of: EditorOpen) -> Reply<()> {
        self.submit(move |core| {
            let session = match of {
                EditorOpen::New => Session::of(Origin::New, &Workout::default()),
                EditorOpen::Edit(id) => {
                    let record = core.store.read(|reader| reader.get(id))?;
                    let origin = Origin::Old {
                        id,
                        revision: record.revision,
                        code: record.data.code,
                        plan: record.data.plan,
                    };
                    Session::of(origin, &record.data.workout)
                }
                EditorOpen::Duplicate(id) => {
                    let record = core.store.read(|reader| reader.get(id))?;
                    let mut workout = record.data.workout;
                    workout.name = copy_name(&workout.name);
                    Session::of(Origin::New, &workout)
                }
            };
            *lock(&core.editor) = Some(session);
            core.show_editor();
            Ok(())
        })
    }

    /// Changes the draft that is open.
    pub fn change_workout_draft(&self, change: DraftChange) -> Reply<()> {
        self.submit(move |core| {
            let judge = core.store.read(|reader| Ok(core.rider(reader)))??.judge();
            let done = {
                let mut editor = lock(&core.editor);
                let session = editor
                    .as_mut()
                    .ok_or(AppError::NotNow("no workout is being edited"))?;
                session.change(change, &judge)
            };
            core.show_editor();
            done
        })
    }

    /// Writes the draft into the library and closes the editor. A new workout is the
    /// rider's own; one that was changed stays whose it was. A changed workout that
    /// sessions to come ride is not written yet: the editor asks what becomes of them.
    pub fn save_workout_draft(&self) -> Reply<()> {
        self.submit(move |core| core.save_draft(false))
    }

    /// Writes the draft into the library and into every session to come that rides the
    /// workout, and closes the editor.
    pub fn save_workout_draft_in_sessions(&self) -> Reply<()> {
        self.submit(move |core| core.save_draft(true))
    }

    /// Writes the draft as a new workout, what it was opened on left as it is, and
    /// closes the editor.
    pub fn save_workout_draft_as_copy(&self) -> Reply<()> {
        self.submit(move |core| {
            let mut editor = lock(&core.editor);
            let session = editor
                .as_ref()
                .ok_or(AppError::NotNow("no workout is being edited"))?;
            if let Some(why) = view::refusal(&session.draft) {
                return Err(AppError::Invalid(why));
            }
            let data = session.as_copy();
            core.store.write(|writer| {
                writer.insert(Source::User, data)?;
                Ok(())
            })?;
            *editor = None;
            drop(editor);
            core.show_editor();
            Ok(())
        })
    }

    /// Closes the editor and forgets the draft.
    pub fn close_workout_editor(&self) -> Reply<()> {
        self.submit(move |core| {
            *lock(&core.editor) = None;
            core.show_editor();
            Ok(())
        })
    }
}
