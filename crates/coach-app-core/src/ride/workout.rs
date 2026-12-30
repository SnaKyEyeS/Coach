//! The workout of a ride as it is now: its steps with their lengths and targets, where
//! they are on the strip, and the sets they make. What the rider adds to a step and the
//! intensity he has chosen are in it.

use std::ops::RangeInclusive;
use std::time::Duration;

use coach_core::metrics::PowerZones;
use coach_core::units::Watts;
use coach_session::{RideSnapshot, RideState, Step, StepTarget};
use serde::{Deserialize, Serialize};

use crate::view::format::length;
use crate::view::strip::{Block, Stretch, ZoneNumber, blocks, top, without_zones};
use crate::wire::Span;

/// Up to so many steps of a round are named in the text of a set: "3 × 10 / 5 min". Of
/// more it is said how long a round takes.
const STEPS_TOLD: usize = 3;

/// The workout of a ride.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideWorkout {
    /// How long it is, with what the rider has added.
    pub length: Span,
    /// How long it was planned to be.
    pub planned_length: Span,
    /// Its steps, repeats laid out. [`LiveRide::step`](super::LiveRide::step) counts them
    /// from 0.
    pub steps: Vec<RideStep>,
    /// Its sets, in order: what is repeated.
    pub sets: Vec<RideSet>,
}

/// A step of the workout as it is ridden. Places are fractions of the strip.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideStep {
    /// Its name, as the rider counts: "Sweet spot 1 of 3".
    pub name: String,
    /// How long it is, with what was added.
    pub length: Span,
    /// Its target at the start, intensity applied; none if the power is up to the rider.
    pub from_w: Option<i16>,
    /// Its target at the end: another one in a ramp. Of a range, both have the middle,
    /// which is what the trainer aims at.
    pub to_w: Option<i16>,
    /// Its target in words: "171 W", "95 → 133 W", "165–175 W", "your choice".
    pub target_text: String,
    /// The same against the FTP: "90 % FTP"; none without a target.
    pub share_text: Option<String>,
    /// The zone of its middle; none without a target.
    pub zone: Option<ZoneNumber>,
    /// Left edge on the strip.
    pub left: f32,
    /// Right edge.
    pub right: f32,
    /// Height of the left side: the tallest step, or the FTP, is 1.
    pub left_height: f32,
    /// Height of the right side.
    pub right_height: f32,
    /// It has no target on purpose: the rider chooses his power, and its height is the power
    /// it is meant for, if there is one.
    pub is_free: bool,
    /// Its height means something; if not, there is none to draw.
    pub has_height: bool,
    /// Which of the sets it belongs to, from 0; none if it is not repeated.
    pub set: Option<usize>,
    /// In which round of the set it is, from 1.
    pub round: Option<u32>,
    /// It is behind the rider, ridden or skipped.
    pub is_done: bool,
}

/// Steps that are ridden several times over. Where one repeat holds another, the outer one.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RideSet {
    /// Its first step, from 0.
    pub first_step: usize,
    /// Its last step.
    pub last_step: usize,
    /// How often it is ridden.
    pub rounds: u32,
    /// Where it begins in the workout, in seconds.
    pub from_s: f64,
    /// Where it ends.
    pub to_s: f64,
    /// It in words: "3 × 10 / 5 min".
    pub text: String,
}

/// The target of a step at the intensity of the ride, start and end; none if it has none.
fn aims(ride: &RideSnapshot, step: &Step) -> Option<(Watts, Watts)> {
    match step.target {
        StepTarget::Power { from, to } => Some((ride.at_intensity(from), ride.at_intensity(to))),
        StepTarget::FreeRide => None,
    }
}

/// A target in words, at the intensity of the ride.
pub(super) fn target_text(ride: &RideSnapshot, step: &Step) -> String {
    let Some((from, to)) = aims(ride, step) else {
        return "your choice".to_owned();
    };
    let range = step
        .range
        .map(|(low, high)| (ride.at_intensity(low), ride.at_intensity(high)));
    match range {
        Some((low, high)) if low != high => format!("{}–{} W", low.0, high.0),
        _ if from != to => format!("{} → {} W", from.0, to.0),
        _ => format!("{} W", from.0),
    }
}

fn stretches(ride: &RideSnapshot, aim: Option<f64>) -> Vec<Stretch> {
    let aim_w = aim.zip(ride.ftp).map(|(share, ftp)| share * ftp.as_f64());
    let stretch = |step: &Step| {
        let watts = aims(ride, step).map(|(from, to)| (from.as_f64(), to.as_f64()));
        Stretch {
            duration: step.length(),
            watts,
            is_free: watts.is_none(),
            aim_w: aim_w.filter(|_| watts.is_none()),
        }
    };
    ride.steps.iter().map(stretch).collect()
}

/// The steps side by side. `aim` is what those without a target are meant for, as a share of
/// the FTP ([`FtpProtocol::aim`](crate::ftp_test::FtpProtocol::aim)).
pub(super) fn strip(
    ride: &RideSnapshot,
    ftp: Watts,
    zones: &PowerZones,
    aim: Option<f64>,
) -> Vec<Block> {
    let blocks = blocks(&stretches(ride, aim), ftp, zones);
    match ride.ftp {
        Some(_) => blocks,
        None => without_zones(blocks),
    }
}

/// The FTP that the workout is drawn by: the rider's, or the one that stands in for it.
pub(super) fn drawn_by(ride: &RideSnapshot) -> Option<Watts> {
    ride.ftp.or(ride.assumed_ftp)
}

/// The watts that reach the top of the strip; none without a workout.
pub(super) fn full_height(ride: &RideSnapshot, aim: Option<f64>) -> Option<f64> {
    let ftp = drawn_by(ride).filter(|_| !ride.steps.is_empty())?;
    Some(top(&stretches(ride, aim), ftp) * ftp.as_f64())
}

/// The sets of a workout, as the steps they are made of.
fn spans(steps: &[Step]) -> Vec<RangeInclusive<usize>> {
    let mut spans: Vec<RangeInclusive<usize>> = Vec::new();
    for (index, step) in steps.iter().enumerate() {
        let Some(place) = step.set else { continue };
        let is_first = (place.iteration, place.step) == (1, 1);
        match spans.last_mut() {
            Some(last) if !is_first && *last.end() + 1 == index => *last = *last.start()..=index,
            _ => spans.push(index..=index),
        }
    }
    spans
}

/// "3 × 10 / 5 min", or "3 × 14 min" for rounds of many steps.
fn set_text(steps: &[Step]) -> String {
    let Some(place) = steps.first().and_then(|step| step.set) else {
        return String::new();
    };
    let round = &steps[..steps.len().min(place.steps as usize)];
    let lengths: Vec<String> = if round.len() <= STEPS_TOLD {
        round.iter().map(|step| length(step.duration)).collect()
    } else {
        vec![length(round.iter().map(|step| step.duration).sum())]
    };
    // "10 min / 5 min" says the unit once too often.
    let unit = |text: &String| text.split_once(' ').map(|(_, unit)| unit.to_owned());
    let is_one = |text: &String| text.split(' ').count() == 2 && unit(text) == unit(&lengths[0]);
    let told = match lengths.split_last() {
        Some((last, before)) if lengths.iter().all(is_one) => {
            let numbers = before.iter().filter_map(|text| text.split(' ').next());
            numbers.chain([&**last]).collect::<Vec<_>>().join(" / ")
        }
        _ => lengths.join(" / "),
    };
    format!("{} × {told}", place.iterations)
}

/// The workout as it is now; none in a ride without one, or without an FTP.
pub(super) fn workout(
    ride: &RideSnapshot,
    zones: &PowerZones,
    aim: Option<f64>,
) -> Option<RideWorkout> {
    let ftp = drawn_by(ride).filter(|_| !ride.steps.is_empty())?;
    let spans = spans(&ride.steps);
    let set_of = |index: usize| spans.iter().position(|span| span.contains(&index));
    let now = match ride.state {
        RideState::Finished => ride.steps.len(),
        _ => ride.step.map_or(0, |step| step.index),
    };
    let steps = ride
        .steps
        .iter()
        .zip(strip(ride, ftp, zones, aim))
        .enumerate();
    let steps = steps.map(|(index, (step, block))| {
        let aims = aims(ride, step);
        RideStep {
            name: step.name.to_string(),
            length: Span::length(step.length()),
            from_w: aims.map(|(from, _)| from.0),
            to_w: aims.map(|(_, to)| to.0),
            target_text: target_text(ride, step),
            share_text: aims.filter(|_| ride.ftp.is_some()).map(|(from, to)| {
                let share = |watts: Watts| (watts.as_f64() / ftp.as_f64() * 100.0).round();
                match (share(from), share(to)) {
                    (from, to) if from == to => format!("{from} % FTP"),
                    (from, to) => format!("{from} → {to} % FTP"),
                }
            }),
            zone: block.zone,
            left: block.left,
            right: block.right,
            left_height: block.left_height,
            right_height: block.right_height,
            is_free: block.is_free,
            has_height: block.has_height,
            set: set_of(index),
            round: step.set.map(|place| place.iteration),
            is_done: index < now,
        }
    });
    let steps: Vec<RideStep> = steps.collect();
    let until = |index: usize| -> Duration { ride.steps[..index].iter().map(Step::length).sum() };
    let sets = spans.iter().map(|span| {
        let of_it = &ride.steps[span.clone()];
        RideSet {
            first_step: *span.start(),
            last_step: *span.end(),
            rounds: of_it[0].set.map_or(1, |place| place.iterations),
            from_s: until(*span.start()).as_secs_f64(),
            to_s: until(*span.end() + 1).as_secs_f64(),
            text: set_text(of_it),
        }
    });
    Some(RideWorkout {
        length: Span::length(coach_session::total_duration(&ride.steps)),
        planned_length: Span::length(ride.steps.iter().map(|step| step.duration).sum()),
        sets: sets.collect(),
        steps,
    })
}
