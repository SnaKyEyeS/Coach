//! The lead car of a race's neutral start, as it is told: where it is, for whoever draws it, and how
//! the rider is to its pace, for the bar that stands where the shelter's does later.

use coach_core::race::pace::{ON_PACE, PaceState};
use coach_session::RaceStatus;
use serde::{Deserialize, Serialize};

/// What is said where everybody waits for the rider, or goes slower for him.
pub(super) const THE_FIELD_WAITS: &str = "The field waits for you";
/// ... and where he gives more than the pace takes, right behind the car.
const HELD: &str = "Held behind the car";

/// The lead car, to be drawn on the road. Between two states it glides on with its speed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LiveCar {
    /// How far its rear is ahead of the rider's front wheel, along the road.
    pub ahead_m: f64,
    /// Where its rear is, counted as `place_m`: below 0 before the line of a loop.
    pub rear_m: f64,
    /// How far its middle is to the right of the middle of the road; negative to the left.
    pub aside_m: f64,
    /// How long it is: its front is so far beyond its rear.
    pub length_m: f64,
    /// Its speed; 0 while the race waits.
    pub speed_mps: f64,
    /// The flag has dropped, and it drives away ahead.
    pub is_leaving: bool,
}

/// How the rider is to the pace of the lead car: between "the field waits for him" and "held behind the
/// car". It is no power that he ought to give: there is none.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LivePace {
    /// Where he is, 0 to 1. The more below the middle band, the slower the field goes for him, and at 0
    /// it stands; the more above, the more of his power is braked away right behind the car.
    pub value: f64,
    /// The middle band, in which he is on the pace: from here ...
    pub on_pace_from: f64,
    /// ... to here.
    pub on_pace_to: f64,
    /// Which of the three it is. Near an end of the band it keeps the word that it had, so that it does
    /// not go back and forth: it is not to be worked out from `value`.
    pub state: PaceWord,
    /// What to say of the outer two: "The field waits for you", "Held behind the car". None on the pace,
    /// before the first stroke, and while the clock stands.
    pub state_text: Option<String>,
}

/// How the rider is to the pace.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PaceWord {
    /// The field goes slower for him, or stands.
    FieldWaits,
    /// Neither that nor held.
    OnPace,
    /// He is right behind the car, gives more than that takes, and is held there.
    Held,
}

/// The car, as long as there is one.
pub(super) fn car(race: &RaceStatus, is_riding: bool) -> Option<LiveCar> {
    let car = race.lead_car?;
    // A centimetre is enough to draw by.
    let rounded = |value: f64| (value * 100.0).round() / 100.0;
    Some(LiveCar {
        ahead_m: rounded(car.ahead_m),
        rear_m: rounded(car.rear.along_m),
        aside_m: rounded(car.rear.aside_m),
        length_m: car.length_m,
        speed_mps: if is_riding { rounded(car.speed) } else { 0.0 },
        is_leaving: car.is_leaving,
    })
}

/// How he is to its pace, until the flag drops.
pub(super) fn pace(race: &RaceStatus, is_riding: bool) -> Option<LivePace> {
    let pace = race.roll_out?.pace;
    let (state, text) = match pace.state {
        PaceState::FieldWaits => (PaceWord::FieldWaits, Some(THE_FIELD_WAITS)),
        PaceState::OnPace => (PaceWord::OnPace, None),
        PaceState::Held => (PaceWord::Held, Some(HELD)),
    };
    let (on_pace_from, on_pace_to) = ON_PACE;
    Some(LivePace {
        value: (pace.value * 1000.0).round() / 1000.0,
        on_pace_from,
        on_pace_to,
        state,
        state_text: text.filter(|_| is_riding).map(str::to_owned),
    })
}
