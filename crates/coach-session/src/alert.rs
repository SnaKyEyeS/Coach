//! Things the rider has to know, in words.

use std::sync::Arc;

/// Something out of the ordinary that lasts. It is in the snapshot for as long
/// as it is true.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Alert {
    /// The trainer's link is down.
    TrainerLost {
        /// Its name.
        name: Arc<str>,
    },
    /// The trainer does not carry out what it is told.
    TrainerNotObeying {
        /// What it answered.
        reason: Arc<str>,
    },
    /// Another program controls the trainer.
    TrainerTaken,
    /// It did, and has been made to let go.
    TrainerTakenBack,
    /// The power reference is lost; another meter stands in.
    ReferenceFallback {
        /// The meter that should be used.
        lost: Arc<str>,
        /// The one that is.
        using: Arc<str>,
    },
    /// The power reference is lost and nothing can stand in.
    NoPower {
        /// The meter that should be used.
        lost: Arc<str>,
    },
    /// The power reference does not follow what the trainer is told.
    TrainerNotFollowing,
    /// The power reference reads far less than the trainer was told to hold.
    ReferenceImplausible,
    /// The load is held back because nothing shows that the cranks turn.
    LoadHeldBack,
    /// Nothing comes from the heart-rate sensor, or no longer.
    HeartRateLost,
    /// The journal cannot be written.
    NotRecording {
        /// Why.
        reason: Arc<str>,
    },
}

impl Alert {
    /// A few words, for a small space.
    #[must_use]
    pub fn title(&self) -> String {
        match self {
            Self::TrainerLost { .. } => "Trainer lost, reconnecting".to_owned(),
            Self::TrainerNotObeying { .. } => "Trainer does not respond".to_owned(),
            Self::TrainerTaken => "Another app has taken the trainer".to_owned(),
            Self::TrainerTakenBack => "Coach has the trainer again".to_owned(),
            Self::ReferenceFallback { lost, using } => format!("{lost} lost, using {using}"),
            Self::NoPower { lost } => format!("{lost} lost, no power"),
            Self::TrainerNotFollowing => "Power does not follow the trainer".to_owned(),
            Self::ReferenceImplausible => "Power meter reads too low".to_owned(),
            Self::LoadHeldBack => "Resistance held back".to_owned(),
            Self::HeartRateLost => "No heart rate".to_owned(),
            Self::NotRecording { .. } => "The ride is not being recorded".to_owned(),
        }
    }

    /// What it means and what the rider can do about it.
    #[must_use]
    pub fn explanation(&self) -> String {
        match self {
            Self::TrainerLost { name } => format!(
                "The connection to {name} dropped and is being made again. If the ride is paused, \
                 resume to go on without resistance control."
            ),
            Self::TrainerNotObeying { reason } => format!(
                "The trainer did not take the last command ({reason}). It is tried again. Another \
                 app or a phone may be controlling it."
            ),
            Self::TrainerTaken => {
                "The resistance is not up to Coach for the moment. Close the other app on your \
                 phone, tablet or computer. Coach takes the trainer back as soon as it can."
                    .to_owned()
            }
            Self::TrainerTakenBack => {
                "Another app had taken it for a moment. Close that app on your phone, tablet or \
                 computer, or it may happen again."
                    .to_owned()
            }
            Self::ReferenceFallback { lost, using } => format!(
                "No power from {lost}: power is now read from {using} until it is back. Turning \
                 the cranks may wake it."
            ),
            Self::NoPower { lost } => {
                format!("No power from {lost}, and no other meter to use instead.")
            }
            Self::TrainerNotFollowing => {
                "The power meter does not show what the trainer is told to hold. The trainer may be \
                 at the least or the most it can hold at this speed: pedal slower for less \
                 resistance, faster for more. If that changes nothing, the meter may be wrong: \
                 zero it."
                    .to_owned()
            }
            Self::ReferenceImplausible => {
                "The power meter reads far less than the trainer was told to hold, or drops \
                 to zero, so the resistance is no longer corrected by it; the last good correction stays. One \
                 pedal may be asleep or have a low battery, or the meter needs zeroing."
                    .to_owned()
            }
            Self::LoadHeldBack => {
                "No sensor shows that the cranks turn, so the resistance is held back. If you are \
                 pedalling, pause and resume to get it back."
                    .to_owned()
            }
            Self::HeartRateLost => {
                "Nothing from the heart-rate sensor. The ride goes on; check that the strap is \
                 worn and its electrodes are wet. Your system may also be asking you to accept a \
                 pairing request."
                    .to_owned()
            }
            Self::NotRecording { reason } => format!(
                "The ride file cannot be written ({reason}). The ride goes on, but what happens \
                 now is lost."
            ),
        }
    }
}
