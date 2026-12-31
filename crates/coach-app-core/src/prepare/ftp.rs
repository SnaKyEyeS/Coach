//! The FTP tests before a ride: the way to them, and the choice between them on their page.
//! They are apart from the workouts (the owner).

use coach_core::model::settings::{FTP_TEST, SettingValue};
use coach_core::units::Watts;

use serde::{Deserialize, Serialize};

use super::RideChoice;
use crate::command::Command;
use crate::ftp_test::{FtpProtocol, PastTest};
use crate::offer::{Action, Offer};
use crate::preview::{WorkoutPreview, resolve};
use crate::view::format::length;

/// The way to their page: to the test he prefers.
pub(crate) fn way(preferred: FtpProtocol) -> Offer {
    let ride = RideChoice::FtpTest(preferred);
    Offer::new(
        Action::RideTest,
        "FTP test",
        Command::Choose { ride, place: None },
    )
}

/// What the ramp asks first of a rider whose FTP is not known, by the stand-in that it is
/// ridden by.
pub(super) fn first_watts(
    protocol: FtpProtocol,
    stand_in: Watts,
    intensity: u16,
) -> Option<String> {
    let workout = resolve(&protocol.workout(), stand_in).ok()?;
    let share = f64::from(intensity) / 100.0;
    let at = |step: usize| {
        let watts = workout.steps().get(step)?.target.watts_at(0.0)?;
        Some((watts * share).round())
    };
    let ramp = protocol.counted_steps().start;
    let (warm_up, first, second) = (at(0)?, at(ramp)?, at(ramp + 1)?);
    let more = second - first;
    Some(format!(
        "FTP not set: {warm_up} W to warm up, then {first} W and {more} W more each minute. \
         No zones or load; the test finds your FTP."
    ))
}

/// The page of the FTP tests.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestPage {
    /// Where the rider stands: "Planned for Thu 31 Dec · FTP 190 W, set on Mon 7 Dec 2026".
    pub head_text: String,
    /// The tests to choose from.
    pub tests: Vec<TestCard>,
    /// Those that were ridden, the latest first, each with the offer that opens its ride.
    pub past_tests: Vec<PastTest>,
}

/// A test to choose, with what it looks like.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TestCard {
    /// Which.
    pub protocol: FtpProtocol,
    /// Its name.
    pub name: String,
    /// How long it takes at most: "35 min".
    pub duration_text: String,
    /// Its workout as it would be ridden, drawn and in words.
    pub workout: WorkoutPreview,
    /// Takes it. What it is like is its `about_text`, and why it cannot be ridden its
    /// `refused_text`.
    pub offer: Offer,
}

/// The tests to choose from, while `chosen` is what is about to be ridden as `choice`. A
/// session that is planned stays the one that is ridden: then the choice is that of the
/// setting, by which planned tests go.
pub(super) fn cards(
    choice: &RideChoice,
    chosen: FtpProtocol,
    has_gears: bool,
    preview: impl Fn(FtpProtocol) -> WorkoutPreview,
) -> Vec<TestCard> {
    let is_planned = matches!(choice, RideChoice::Session(_));
    let card = |protocol: FtpProtocol| {
        let command = if is_planned {
            Command::SetSetting {
                key: FTP_TEST.spec.key.to_owned(),
                value: SettingValue::Text(protocol.setting().to_owned()),
            }
        } else {
            Command::Choose {
                ride: RideChoice::FtpTest(protocol),
                place: None,
            }
        };
        let long = length(protocol.workout().duration());
        let label = format!("{} · {long}", protocol.name());
        let offer = Offer {
            is_chosen: protocol == chosen,
            about_text: Some(protocol.description().to_owned()),
            ..Offer::new(Action::Choose, label, command)
        }
        .unless(protocol.unavailable(has_gears));
        TestCard {
            protocol,
            name: protocol.name().to_owned(),
            duration_text: long,
            workout: preview(protocol),
            offer,
        }
    };
    FtpProtocol::ALL.into_iter().map(card).collect()
}
