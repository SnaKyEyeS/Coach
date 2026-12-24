//! Why something the rider asked for did nothing, in words.

/// A command of the rider that changed nothing. One that finds everything as it asks
/// for (a pause in a pause) is none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// The ride is over, or there is none.
    RideIsOver,
    /// It waits for the first pedal stroke.
    NotStarted,
    /// There is no workout, so there are no steps.
    NoSteps,
    /// The step has just begun: the key was meant for the one before.
    StepJustBegun,
    /// The step to go to is not further on.
    StepIsPast,
    /// The step cannot be made longer.
    StepIsLongest,
    /// It is as hard or as easy as it can be made.
    AtTheLimit,
    /// How hard it is does not depend on the rider.
    NotUpToTheRider,
    /// No other device measures power.
    NoOtherMeter,
    /// Nothing is matched without a workout.
    NothingToMatch,
    /// There are no virtual gears here.
    NoGears,
    /// There is no harder or easier gear, or no other chainring that way.
    NoFurtherGear,
    /// Chainrings are not shifted on their own in this mode.
    FrontFollows,
}

impl Refusal {
    /// It in a sentence for the rider.
    #[must_use]
    pub fn text(self) -> &'static str {
        match self {
            Self::RideIsOver => "There is no ride now.",
            Self::NotStarted => "The ride has not started yet: it begins when you pedal.",
            Self::NoSteps => "This ride has no workout, so it has no steps.",
            Self::StepJustBegun => {
                "This step has only just begun. It can be skipped after its first second."
            }
            Self::StepIsPast => "That step is not ahead of you any more.",
            Self::StepIsLongest => "This step cannot be made any longer.",
            Self::AtTheLimit => "That is as far as it goes.",
            Self::NotUpToTheRider => "How hard this ride is cannot be changed.",
            Self::NoOtherMeter => "There is no other device here that measures power.",
            Self::NothingToMatch => {
                "Only a workout matches the trainer to your power meter: there is nothing to \
                 switch."
            }
            Self::NoGears => {
                "There are no gears here. They are for riding on a road, not for the power \
                 targets of a workout."
            }
            Self::NoFurtherGear => "There is no further gear that way.",
            Self::FrontFollows => {
                "The chainring shifts together with the sprockets. Choose manual shifting to \
                 shift it on its own."
            }
        }
    }
}
