//! What the rider can do in a ride as it is now, ready for buttons and keys.
//!
//! They change with the step and with what he does, not with time: they are part of the
//! set-up of the ride, which follows it, and not of its live state.

use coach_core::control::Matching;
use coach_core::gears::{GearStatus, ShiftMode};
use coach_session::{RaceStage, Refusal, RideSnapshot, RideState};

use super::workout::target_text;
use super::{EndQuestion, RideAction, ShiftingWord};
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
            about_text: Some("Or just start pedalling.".to_owned()),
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
    let is_ridden = ride.state != RideState::Ready;
    let end = if is_racing(ride) {
        "End the race"
    } else {
        "Save ride"
    };
    offers.push(Offer {
        is_advised: ride.state == RideState::Finished,
        refused_text: (!is_ridden).then(|| Refusal::NotStarted.text().into()),
        ..offer(Action::Save, end, RideAction::Save)
    });
    let question = if ride.race.is_some() {
        "Discard this race? Nothing is kept. This cannot be undone."
    } else {
        "Discard this ride? Nothing is kept. This cannot be undone."
    };
    offers.push(Offer {
        confirm_text: is_ridden.then(|| question.to_owned()),
        ..offer(Action::Discard, "Discard ride", RideAction::Discard)
    });
    offers
}

/// Before the finish. Over the line he ends the ride whenever he likes, as any other.
fn is_racing(ride: &RideSnapshot) -> bool {
    ride.race
        .as_ref()
        .is_some_and(|race| race.stage == RaceStage::Racing)
}

/// The one question before the ride is ended, so that `save` asks nothing of its own.
pub(super) fn end_question(ride: &RideSnapshot) -> EndQuestion {
    // On the grid there is no race to give up yet.
    let (title, explanation) = if is_racing(ride) && ride.state != RideState::Ready {
        (
            "End the race here?",
            "Not finished: saved as an unfinished race.",
        )
    } else {
        ("End the ride?", "Saving keeps what you have ridden.")
    };
    EndQuestion {
        title: title.to_owned(),
        explanation: explanation.to_owned(),
    }
}

/// On the last step of a workout: past it the ride is over and is saved.
pub(super) fn skip_ends_ride(ride: &RideSnapshot) -> bool {
    ride.current_step().is_some() && ride.next_step().is_none()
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
            about_text: Some("Restart this step, or go back one if it just began.".to_owned()),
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

/// Shifting. These change with the gear, and stand beside it in the live ride.
pub(super) fn of_gears(status: &GearStatus) -> Vec<Offer> {
    let is_manual = status.mode == ShiftMode::Manual;
    let shift = |action, label, by, is_possible: bool, refusal: &'static str| {
        offer(action, label, RideAction::Shift { by }).unless((!is_possible).then_some(refusal))
    };
    let (hardest, easiest) = if is_manual {
        (
            "This is the smallest sprocket.",
            "This is the largest sprocket.",
        )
    } else {
        ("This is the hardest gear.", "This is the easiest gear.")
    };
    let mut offers = vec![
        shift(
            Action::ShiftUp,
            "Harder gear",
            1,
            status.can_shift_up,
            hardest,
        ),
        shift(
            Action::ShiftDown,
            "Easier gear",
            -1,
            status.can_shift_down,
            easiest,
        ),
    ];
    // With one chainring there is none to change, and both ways of shifting are the same.
    if status.chainrings < 2 {
        return offers;
    }
    if is_manual {
        let larger = offer(
            Action::LargerChainring,
            "Larger chainring",
            RideAction::ShiftFront { by: 1 },
        );
        let smaller = offer(
            Action::SmallerChainring,
            "Smaller chainring",
            RideAction::ShiftFront { by: -1 },
        );
        let (is_largest, is_smallest) = (!status.can_shift_front_up, !status.can_shift_front_down);
        offers.extend([
            larger.unless(is_largest.then_some("This is the largest chainring.")),
            smaller.unless(is_smallest.then_some("This is the smallest chainring.")),
        ]);
    }
    for (label, mode, is_chosen) in [
        ("Synchro", ShiftingWord::Synchro, !is_manual),
        ("Manual", ShiftingWord::Manual, is_manual),
    ] {
        offers.push(Offer {
            is_chosen,
            ..offer(
                Action::ChooseShifting,
                label,
                RideAction::SetShifting { mode },
            )
        });
    }
    offers
}
