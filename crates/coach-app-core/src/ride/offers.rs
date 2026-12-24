//! What the rider can do in a ride as it is now, ready for buttons and keys.
//!
//! They change with the step and with what he does, not with time: they are part of the
//! set-up of the ride, which follows it, and not of its live state.

use coach_core::control::Matching;
use coach_session::{Refusal, RideSnapshot, RideState};

use super::RideAction;
use super::workout::target_text;
use crate::command::Command;
use crate::offer::{Action, Offer};
use crate::prepare::{PowerSource, RideKind};

/// What "1 min more" adds to a step.
const LONGER_S: u32 = 60;

fn offer(action: Action, label: impl Into<String>, act: RideAction) -> Offer {
    Offer::new(action, label, Command::Act { action: act })
}

/// In the order in which they matter: going on or not, the steps, how hard it is, what
/// counts, the end.
pub(super) fn offers(ride: &RideSnapshot, kind: RideKind) -> Vec<Offer> {
    let mut offers = Vec::new();
    match ride.state {
        RideState::Ready => offers.push(Offer {
            about_text: Some("Your first pedal strokes do it as well.".to_owned()),
            ..offer(Action::Start, "Start now", RideAction::Start)
        }),
        RideState::Riding => offers.push(offer(Action::Pause, "Pause", RideAction::Pause)),
        RideState::Paused(_) => offers.push(Offer {
            is_advised: true,
            ..offer(Action::GoOn, "Carry on", RideAction::Resume)
        }),
        RideState::Finished => {}
    }
    if ride.state != RideState::Finished {
        offers.extend(of_steps(ride));
        // Along a course the road says how hard it is.
        if kind != RideKind::Course {
            offers.push(offer(Action::Easier, "Easier", RideAction::Harder(-1)));
            offers.push(offer(Action::Harder, "Harder", RideAction::Harder(1)));
        }
        offers.extend(of_sources(ride));
    }
    offers.push(Offer {
        is_advised: ride.state == RideState::Finished,
        refused_text: (ride.state == RideState::Ready).then(|| Refusal::NotStarted.text().into()),
        ..offer(Action::Save, "Save ride", RideAction::Save)
    });
    let is_ridden = ride.state != RideState::Ready;
    let question = "Discard this ride? Nothing of it is kept, and this cannot be undone.";
    offers.push(Offer {
        confirm_text: is_ridden.then(|| question.to_owned()),
        ..offer(Action::Discard, "Discard ride", RideAction::Discard)
    });
    offers
}

/// Without a workout there are none.
fn of_steps(ride: &RideSnapshot) -> Vec<Offer> {
    if ride.steps.is_empty() {
        return Vec::new();
    }
    let skip = match ride.next_step() {
        Some(next) => format!("Skip to {} · {}", next.name, target_text(ride, next)),
        None => "Skip to the end".to_owned(),
    };
    let steps = [
        offer(Action::Skip, skip, RideAction::SkipStep),
        Offer {
            about_text: Some(
                "To the beginning of this step, or of the one before if it has just begun."
                    .to_owned(),
            ),
            ..offer(Action::Back, "Back", RideAction::Back)
        },
        offer(
            Action::Extend,
            "1 min more",
            RideAction::ExtendStep(LONGER_S),
        ),
    ];
    let is_waiting = ride.state == RideState::Ready;
    let refused = is_waiting.then(|| Refusal::NotStarted.text());
    steps.map(|step| step.unless(refused)).into()
}

/// Whose power counts, if there is a choice, and whether the trainer is matched to it.
fn of_sources(ride: &RideSnapshot) -> Vec<Offer> {
    let name = |is_trainer| match PowerSource::of_trainer(is_trainer) {
        PowerSource::Trainer => "the trainer's power",
        PowerSource::PowerMeter => "the pedals' power",
    };
    let other = ride.second_power.as_ref().map(|other| {
        let label = format!("Use {}", name(other.is_trainer));
        offer(Action::SwitchPower, label, RideAction::SwitchPowerSource)
    });
    let matching = ride.control.and_then(|control| match control.matching {
        Matching::On => Some("Do not match the trainer to the pedals"),
        Matching::Off => Some("Match the trainer to the pedals"),
        // It is held to its own power.
        Matching::TrainerIsReference => None,
    });
    let matching = matching.map(|label| offer(Action::Match, label, RideAction::ToggleMatching));
    other.into_iter().chain(matching).collect()
}
