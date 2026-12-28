//! An edge of a block pulled by the pointer: the value it stands for, snapped, and the
//! words shown at the pointer. The axis and the height of the plot are those of the moment
//! the edge was taken hold of, so that nothing moves under the hand.

use std::time::Duration;

use coach_core::units::Watts;
use coach_core::workout::draft::{
    self, Item, NodeId, TargetKind, WorkoutDraft, snapped_length, snapped_value,
};
use coach_core::workout::{Limits, PowerUnit, Step, Target};
use serde::{Deserialize, Serialize};

use super::Session;
use super::view::{NOMINAL_FTP, axis_seconds, percent_of, top_percent};
use crate::error::{AppError, Result};
use crate::preview::Judge;
use crate::view::format::length;

/// Which edge of a block is taken hold of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Edge {
    /// The right one: how long the step is.
    Length,
    /// The top one: the target, both ends of a range together.
    Target,
    /// The left corner of a ramp: where it starts.
    From,
    /// The right corner of a ramp: where it ends.
    To,
}

/// An edge that is held.
#[derive(Debug, Clone)]
pub(super) struct Drag {
    pub(super) edge: Edge,
    pub(super) id: NodeId,
    /// The draft as it was, for letting go without keeping.
    before: WorkoutDraft,
    /// How often the step had been ridden up to the end of the block that is held: its
    /// right edge moves by so many times the change of its length.
    times: f64,
    /// How often the step is ridden in all.
    pub(super) in_all: u64,
    /// Where the right edge was, in seconds from the start.
    right_s: f64,
    /// The step's length and target as they were.
    pub(super) was: Step,
    /// The end of the time axis at the start.
    pub(super) axis_s: f64,
    /// The percent of FTP at the top of the plot at the start.
    pub(super) top: f64,
}

impl Session {
    pub(super) fn drag_start(&mut self, block: u32, edge: Edge, judge: &Judge) -> Result<()> {
        let laid = self.draft.laid_out();
        let index = block as usize;
        let gone = || AppError::NotNow("that block is not there any more");
        let held = *laid.get(index).ok_or_else(gone)?;
        let upto = &laid[..=index];
        let right_s: f64 = upto.iter().map(|one| one.step.duration.as_secs_f64()).sum();
        let times = upto.iter().filter(|one| one.id == held.id).count() as f64;
        let in_all = laid.iter().filter(|one| one.id == held.id).count() as u64;
        let ftp = judge.ftp.unwrap_or(NOMINAL_FTP);
        let drag = Drag {
            edge,
            id: held.id,
            before: self.draft.clone(),
            times,
            in_all,
            right_s,
            was: held.step.clone(),
            axis_s: axis_seconds(&self.draft),
            top: top_percent(&self.draft, ftp),
        };
        let fits = match edge {
            Edge::Length => true,
            Edge::Target => TargetKind::of(drag.was.target) != TargetKind::FreeRide,
            Edge::From | Edge::To => TargetKind::of(drag.was.target) == TargetKind::Ramp,
        };
        if !fits {
            return Err(AppError::NotNow("it has no such edge"));
        }
        self.chosen = Some(held.id);
        self.drag = Some(drag);
        Ok(())
    }

    pub(super) fn drag_to(&mut self, to: f64, judge: &Judge) -> Result<()> {
        let Some(drag) = self.drag.as_ref() else {
            return Err(AppError::NotNow("no edge is held"));
        };
        if !to.is_finite() {
            return Err(AppError::Invalid("that is not a number".to_owned()));
        }
        let ftp = judge.ftp.unwrap_or(NOMINAL_FTP);
        let step = self.draft.step_mut(drag.id);
        let step = step.ok_or(AppError::NotNow("that step is not there any more"))?;
        match drag.edge {
            Edge::Length => {
                let was = drag.was.duration.as_secs_f64();
                let now = was + (to * drag.axis_s - drag.right_s) / drag.times;
                step.duration = snapped_length(now, Limits::default().max_step);
            }
            edge => step.target = pulled(drag.was.target, edge, to * drag.top, ftp),
        }
        Ok(())
    }

    pub(super) fn drag_end(&mut self, keep: bool) {
        if let Some(drag) = self.drag.take()
            && !keep
        {
            self.draft = drag.before;
        }
    }
}

/// `target` with its top edge at `percent` of FTP, snapped, and within what a step may ask.
fn pulled(target: Target, edge: Edge, percent: f64, ftp: Watts) -> Target {
    let Some(unit) = draft::unit_of(target) else {
        return target;
    };
    let limits = Limits::default();
    let most = match unit {
        PowerUnit::PercentFtp => limits.max_percent_ftp,
        PowerUnit::Watts => limits.max_percent_ftp / 100.0 * limits.max_ftp.as_f64(),
    };
    let at = match unit {
        PowerUnit::PercentFtp => percent,
        PowerUnit::Watts => percent / 100.0 * ftp.as_f64(),
    };
    let values = draft::values_of(target);
    let within = |value: f64| snapped_value(value, unit).clamp(1.0, most);
    match (edge, target) {
        (Edge::From, _) => draft::with_value(target, 0, within(at)),
        (Edge::To, _) => draft::with_value(target, 1, within(at)),
        // A range keeps its width.
        (_, Target::Range { low, high, unit }) => {
            let by = snapped_value(at - f64::midpoint(low, high), unit);
            let by = by.max(1.0 - low).min(most - high);
            Target::Range {
                low: low + by,
                high: high + by,
                unit,
            }
        }
        // A ramp pulled in its middle keeps its rise.
        (_, Target::Ramp { from, to, unit }) => {
            let by = snapped_value(at - f64::midpoint(from, to), unit);
            let by = by.max(1.0 - from.min(to)).min(most - from.max(to));
            Target::Ramp {
                from: from + by,
                to: to + by,
                unit,
            }
        }
        _ => values
            .first()
            .map_or(target, |_| draft::with_value(target, 0, within(at))),
    }
}

/// The words at the pointer while an edge is held: what it stands for now.
pub(super) fn words(session: &Session, judge: &Judge) -> Option<String> {
    let drag = session.drag.as_ref()?;
    let step = session.draft.place(drag.id)?;
    let Item::Step(step) = &step.node.item else {
        return None;
    };
    let often = if drag.in_all > 1 {
        format!("in all {}", drag.in_all)
    } else {
        String::new()
    };
    if drag.edge == Edge::Length {
        let (now, was) = (step.duration, drag.was.duration);
        let change = change_of(now, was);
        let aside: Vec<String> = [change, often]
            .into_iter()
            .filter(|part| !part.is_empty())
            .collect();
        let aside = if aside.is_empty() {
            String::new()
        } else {
            format!("  ({})", aside.join(", "))
        };
        return Some(format!("{}{aside}", length(now)));
    }
    let percent = percent_of(step.target, judge.ftp.unwrap_or(NOMINAL_FTP));
    let percent = super::view::target_words(percent);
    let watts = judge.ftp.map(|ftp| {
        let watts = draft::converted(step.target, PowerUnit::Watts, ftp);
        super::view::target_words(watts)
    });
    Some(watts.map_or_else(|| percent.clone(), |watts| format!("{percent}  ·  {watts}")))
}

fn change_of(now: Duration, was: Duration) -> String {
    match now.cmp(&was) {
        std::cmp::Ordering::Equal => String::new(),
        std::cmp::Ordering::Greater => format!("+{}", length(now - was)),
        std::cmp::Ordering::Less => format!("−{}", length(was - now)),
    }
}
