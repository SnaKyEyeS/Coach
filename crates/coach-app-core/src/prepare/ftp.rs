//! The FTP tests before a ride: the way to them, and the choice between them on their page.
//! They are apart from the workouts (the owner).

use coach_core::model::settings::{FTP_TEST, SettingValue};

use super::RideChoice;
use crate::command::Command;
use crate::ftp_test::FtpProtocol;
use crate::offer::{Action, Offer};
use crate::view::format::length;

/// The way to their page: to the test he prefers.
pub(super) fn way(preferred: FtpProtocol) -> Offer {
    let ride = RideChoice::FtpTest(preferred);
    Offer::new(Action::Ride, "FTP test", Command::Choose { ride })
}

/// The tests to choose from, while `chosen` is what is about to be ridden as `choice`. A
/// session that is planned stays the one that is ridden: then the choice is that of the
/// setting, by which planned tests go.
pub(super) fn offers(choice: &RideChoice, chosen: FtpProtocol, has_gears: bool) -> Vec<Offer> {
    let is_planned = matches!(choice, RideChoice::Session(_));
    let offer = |protocol: FtpProtocol| {
        let command = if is_planned {
            Command::SetSetting {
                key: FTP_TEST.spec.key.to_owned(),
                value: SettingValue::Text(protocol.setting().to_owned()),
            }
        } else {
            Command::Choose {
                ride: RideChoice::FtpTest(protocol),
            }
        };
        let long = length(protocol.workout().duration());
        let label = format!("{} · {long}", protocol.name());
        Offer {
            is_chosen: protocol == chosen,
            about_text: Some(protocol.description().to_owned()),
            ..Offer::new(Action::Choose, label, command)
        }
        .unless(protocol.unavailable(has_gears))
    };
    FtpProtocol::ALL.into_iter().map(offer).collect()
}
