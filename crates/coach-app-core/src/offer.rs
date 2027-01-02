//! What the rider can do about something, ready for a button: its words, the command it
//! sends, and why it cannot be done now, if so.
//!
//! The core decides what makes sense, words it, and says why not. An interface draws the
//! offers it is given and sends their commands as they are; it never works out from a
//! status or a text whether something can be done. What makes no sense at all is not
//! offered.
//!
//! An offer is as old as the state it is in. The command is checked when it is carried
//! out, like any other.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

use crate::command::Command;

/// One thing that can be done.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Offer {
    /// What it is: for a picture on the button, a key, or the place it is drawn in.
    pub action: Action,
    /// It on a button: "Forget".
    pub label: String,
    /// The command to send, as it is. None if the rider has to give something first, such
    /// as a name or a day: `action` says what.
    pub command: Option<Map<String, Value>>,
    /// Why it cannot be done now, in a sentence; none if it can. The button is there, and
    /// cannot be pressed.
    pub refused_text: Option<String>,
    /// What to ask before it is sent; none if it needs no asking.
    pub confirm_text: Option<String>,
    /// What it does, or when to do it, in a sentence beside the button; none if the label
    /// says enough.
    pub about_text: Option<String>,
    /// It leads: what is best done now, and the main button of those it stands among. One at
    /// most.
    pub is_advised: bool,
    /// Of several of which one always holds, this one does.
    pub is_chosen: bool,
}

/// What an [`Offer`] is about.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Action {
    /// Sign out of the account the app keeps for a coach.
    SignOut,
    /// Take this one of several.
    Choose,
    /// Take it out of the app's data.
    Remove,
    /// Look at it.
    Open,
    /// Ride it: it is chosen, and the ride can be prepared.
    Ride,
    /// Say how a ride felt.
    RateFeel,
    /// Say how hard a ride was.
    RateEffort,
    /// Write a note on a ride. The text is to be asked for: `annotate_ride`.
    WriteNote,
    /// Ride without a plan, as he likes.
    RideFree,
    /// Ride a race against simulated riders.
    RideRace,
    /// Ride an FTP test.
    RideTest,
    /// Ride a workout. Which one is to be asked for: they are in the library.
    ChooseWorkout,
    /// Choose another world or route: the page before the ride, with its picker open.
    ChangePlace,
    /// Prepare another race: the page before it, with the road picker open.
    NewRace,
    /// Leave a session out.
    LeaveOut,
    /// Take up again what was left out.
    TakeUpAgain,
    /// Change it. A text is to be asked for: `edit_log_entry`; a workout is opened in the
    /// editor.
    Edit,
    /// Make a copy of it.
    Duplicate,
    /// Make a repeat of a step.
    Group,
    /// Put the steps of a repeat in its place.
    Ungroup,
    /// Delete it for good.
    Delete,
    /// Put a plan's sessions on the calendar. What to choose is asked for: `preview_follow`.
    Follow,
    /// Take them off again.
    Stop,
    /// Have it as a file.
    Export,
    /// Put a notice away.
    PutAway,
    /// Show what comes before.
    ShowPrevious,
    /// Show what comes after.
    ShowFollowing,
    /// Take a change back.
    Undo,
    /// Send it to intervals.icu.
    Upload,
    /// Keep it here, and do not send it.
    KeepHere,
    /// Send it to Strava, or make it ready for it.
    Publish,
    /// Link to another service (what is needed is to be asked for: `link_strava`), or a
    /// ride to the session it was.
    Link,
    /// End that link.
    Unlink,
    /// Call off what is waited for.
    CallOff,
    /// Make the file that is missing.
    MakeFile,
    /// Take it into the app.
    Import,
    /// Do not offer it again.
    Ignore,
    /// Send the last message again.
    TryAgain,
    /// Sign in to Claude.
    SignIn,
    /// Install the coach's program, or its latest version, then look again.
    Install,
    /// See the plan and the billing of the Claude account.
    CheckAccount,
    /// Choose another model for the coach, in the settings.
    ChooseModel,
    /// Have the coach started again: the host's `restart`.
    Restart,
    /// Begin a new conversation.
    BeginAnew,
    /// Say yes to a proposal.
    Accept,
    /// Say no to a proposal. A note may go with it: `decline`.
    Decline,
    /// Say yes to a question.
    Yes,
    /// Say no to a question.
    No,
    /// Do what was chosen about the differences.
    Settle,
    /// Have it here as it is at the other side.
    TakeTheirs,
    /// Have it at the other side as it is here.
    KeepMine,
    /// Read the rider's figures at the other side once, to propose those that differ.
    TakeProfile,
    /// Look for devices.
    Search,
    /// Stop that.
    StopSearch,
    /// Keep a device that was found.
    Remember,
    /// Use a device for this.
    UseAs,
    /// Give it another name. The name is to be asked for: `name_device`, `annotate_ride`,
    /// `edit_race_bot`.
    Rename,
    /// Take the load off a trainer.
    Release,
    /// Do not know a device any more.
    Forget,
    /// Begin the ride without waiting for the pedals.
    Start,
    /// Stop its clock.
    Pause,
    /// Carry on after a pause, or with a ride that was interrupted.
    GoOn,
    /// Go to the next step of the workout.
    Skip,
    /// Go back to the beginning of the step, or to the one before.
    Back,
    /// Make the step longer.
    Extend,
    /// Make the ride easier by one step.
    Easier,
    /// Make it harder by one step.
    Harder,
    /// Shift to the next harder gear.
    ShiftUp,
    /// Shift to the next easier gear.
    ShiftDown,
    /// Go to the next larger chainring.
    LargerChainring,
    /// Go to the next smaller chainring.
    SmallerChainring,
    /// Shift in this way: one of several.
    ChooseShifting,
    /// Give the bicycle other chainrings, or another cassette. The teeth are to be asked for:
    /// `set_chainrings`, `set_cassette`.
    SetTeeth,
    /// Have the other power meter count.
    SwitchPower,
    /// Match the trainer to the power meter, or stop that.
    Match,
    /// Put one more there: a rider in a race, an attack.
    Add,
    /// Let chance decide anew.
    Shuffle,
    /// Keep it: a ride that ends, a workout that was made.
    Save,
    /// Leave it behind: a ride that ends, a draft.
    Discard,
}

/// A command as it is sent, always an object: `{"stop_search": null}` where there is nothing
/// to say with it, and not the bare word, which is read as well.
fn ready(command: &impl Serialize) -> Option<Map<String, Value>> {
    // A command is plain data: there is nothing to fail.
    match serde_json::to_value(command).ok()? {
        Value::Object(command) => Some(command),
        Value::String(word) => Some(Map::from_iter([(word, Value::Null)])),
        _ => None,
    }
}

impl Offer {
    /// Something that can be done now, with the command that does it.
    pub(crate) fn new(action: Action, label: impl Into<String>, command: Command) -> Self {
        Self {
            command: ready(&command),
            ..Self::to_ask(action, label)
        }
    }

    /// The same for a command of another part of the app that has its own, such as the chat.
    /// It is to be sent there.
    #[must_use]
    pub fn of_another(action: Action, label: &str, command: Option<&impl Serialize>) -> Self {
        Self {
            command: command.and_then(ready),
            ..Self::to_ask(action, label)
        }
    }

    /// Something for which the rider has to give something first.
    pub(crate) fn to_ask(action: Action, label: impl Into<String>) -> Self {
        Self {
            action,
            label: label.into(),
            command: None,
            refused_text: None,
            confirm_text: None,
            about_text: None,
            is_advised: false,
            is_chosen: false,
        }
    }

    /// The same, which asks this before it is done.
    pub(crate) fn asking(self, question: impl Into<String>) -> Self {
        Self {
            confirm_text: Some(question.into()),
            ..self
        }
    }

    /// The same, which cannot be done as long as there is a reason.
    pub(crate) fn unless(self, reason: Option<impl Into<String>>) -> Self {
        Self {
            refused_text: reason.map(Into::into),
            ..self
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_ready_command_is_an_object_that_is_read_back() -> Result<(), serde_json::Error> {
        let address = "00:11:22:33:44:55".to_owned();
        for command in [Command::StopSearch, Command::ForgetDevice { address }] {
            let offer = Offer::new(Action::Forget, "Do it", command.clone());
            let sent = Value::from(offer.command.unwrap_or_default()).to_string();
            assert_eq!(serde_json::from_str::<Command>(&sent)?, command, "{sent}");
        }
        Ok(())
    }
}
