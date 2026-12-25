//! The devices of a ride to come: which there are, and what of them is missing.

use coach_core::model::DeviceRole;
use coach_core::sample::Capability;
use coach_devices::hub::{DeviceState, Link};
use serde::{Deserialize, Serialize};

use super::PowerSource;
use crate::devices::{
    Connection, battery_low_text, connection, display_name, holder, role_label, silence,
};

/// A device of the ride to come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceReadiness {
    /// What for.
    pub role: DeviceRole,
    /// That in words: "Heart rate".
    pub role_text: String,
    /// Which; none if none is remembered that could do it.
    pub device: Option<String>,
    /// How it is connected.
    pub connection: Option<Connection>,
    /// That in words, as on the page of the devices; none without one.
    pub connection_text: Option<String>,
    /// Whether the ride can have it, in a word or two: "Ready", "Searching…", "Not set".
    pub readiness_text: String,
    /// What it does in the ride, or what to do to get it.
    pub text: String,
    /// Charge of its battery in percent.
    pub battery_percent: Option<u8>,
    /// Said when that is getting low, and only then: "Battery low, 15 %".
    pub battery_low_text: Option<String>,
    /// Whether the ride cannot do without.
    pub is_required: bool,
}

fn readiness_text(connection: Option<Connection>) -> &'static str {
    match connection {
        None => "Not set",
        Some(Connection::Connected) => "Ready",
        Some(Connection::Silent) => "No signal",
        Some(Connection::Searching) => "Searching…",
        Some(Connection::Lost) => "Lost",
    }
}

/// Which device gives the power with this source.
pub(super) fn power_device(states: &[DeviceState], source: PowerSource) -> Option<&DeviceState> {
    let trainer =
        || holder(states, DeviceRole::Trainer).filter(|trainer| trainer.can(Capability::Power));
    match source {
        PowerSource::Trainer => trainer().or_else(|| holder(states, DeviceRole::PowerReference)),
        PowerSource::PowerMeter => holder(states, DeviceRole::PowerReference),
    }
}

/// The devices, and what of them is missing.
pub(crate) fn readiness(
    states: &[DeviceState],
    needs_trainer: bool,
    source: PowerSource,
) -> (Vec<DeviceReadiness>, Vec<String>) {
    // One that connects again and again and says nothing is not.
    let is_there = |state: &DeviceState| state.link == Link::Connected;
    let row = |role, device: Option<&DeviceState>, does: &str, wake: &str, is_required| {
        let battery = device.and_then(|device| device.known.battery_percent);
        DeviceReadiness {
            role,
            role_text: role_label(role).to_owned(),
            connection_text: device.map(|device| connection(device).label().to_owned()),
            readiness_text: readiness_text(device.map(connection)).to_owned(),
            device: device.map(display_name),
            connection: device.map(connection),
            text: match device {
                None => "None is remembered: search for it among the devices.".to_owned(),
                Some(device) => match silence(device) {
                    Some(why) => why,
                    None if is_there(device) => does.to_owned(),
                    None => format!("Not seen yet. {wake}"),
                },
            },
            battery_low_text: battery_low_text(battery),
            battery_percent: battery,
            is_required,
        }
    };
    let trainer = holder(states, DeviceRole::Trainer);
    let power = power_device(states, source);
    let rows = vec![
        row(
            DeviceRole::Trainer,
            trainer,
            "Sets the resistance",
            "Plug it in, and close other apps that use it.",
            needs_trainer,
        ),
        row(
            DeviceRole::PowerReference,
            power,
            "Reference for the targets",
            "Turn the cranks to wake it.",
            // Another meter stands in for it until it is there.
            false,
        ),
        row(
            DeviceRole::HeartRate,
            holder(states, DeviceRole::HeartRate),
            "Shown and recorded",
            "Wet the strap and put it on.",
            false,
        ),
    ];
    let mut missing = Vec::new();
    if needs_trainer {
        match trainer {
            None => missing
                .push("No trainer is remembered: search for it among the devices.".to_owned()),
            Some(trainer) if !is_there(trainer) => missing.push(format!(
                "{} is not connected yet: plug it in, and close other apps that use it.",
                display_name(trainer)
            )),
            Some(_) => {}
        }
    }
    let has_power = states
        .iter()
        .any(|state| state.can(Capability::Power) && is_there(state));
    if !has_power && missing.is_empty() {
        missing.push(match power {
            Some(power) => format!(
                "Nothing measures your power yet: turn the cranks to wake {}.",
                display_name(power)
            ),
            None => "Nothing that measures power is remembered: search for it among the devices."
                .to_owned(),
        });
    }
    (rows, missing)
}

/// What to say about a device that is not there and not needed.
pub(super) fn remark(device: &DeviceReadiness) -> Option<String> {
    let name = device.device.as_ref()?;
    let is_there = matches!(
        device.connection,
        Some(Connection::Connected | Connection::Silent)
    );
    if is_there || device.is_required {
        return None;
    }
    match device.role {
        DeviceRole::HeartRate => Some(format!(
            "You can start without {name}; it joins the ride when it appears."
        )),
        DeviceRole::PowerReference => Some(format!(
            "{name} is not there yet: until it is, the trainer's power stands in."
        )),
        DeviceRole::Trainer | DeviceRole::Cadence => None,
    }
}
