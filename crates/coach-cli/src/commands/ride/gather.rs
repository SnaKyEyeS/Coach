//! Finding and connecting the devices of a ride.

use std::time::Duration;

use coach_core::gatt::service as svc;
use coach_core::sample::{Capability, SourceId};
use coach_devices::hub::{DeviceHub, DeviceState};
use coach_devices::select::{SelectError, find, one_of_each_kind, scan_for};
use coach_devices::transport::Discovery;
use tokio::time::Instant;

use crate::Result;
use crate::commands::devices::connect;
use crate::commands::{FIND_TIMEOUT, say};

/// How long one search lasts when no device is named.
const SEARCH: Duration = Duration::from_secs(8);

/// What the ride needs.
pub(super) struct Wanted<'a> {
    /// Names or ids; empty for whatever is around.
    pub(super) selectors: &'a [String],
    /// Whether a trainer has to be controlled.
    pub(super) trainer: bool,
    /// How long to wait for devices to show up.
    pub(super) patience: Duration,
}

/// Searches until everything asked for is there, saying what is missing.
pub(super) async fn search(hub: &DeviceHub, wanted: &Wanted<'_>) -> Result<Vec<Discovery>> {
    let deadline = Instant::now() + wanted.patience;
    say("looking for devices (turn the cranks, wear the strap, plug the trainer in)...")?;
    loop {
        let scan = hub.scan().await?;
        let missing = if wanted.selectors.is_empty() {
            let around = scan_for(scan, SEARCH, |_| None).await;
            let chosen = one_of_each_kind(around).map_err(|error| match error {
                SelectError::SeveralOfAKind { .. } => {
                    format!("{error}. Name your devices with --device")
                }
                error => error.to_string(),
            })?;
            let has_trainer = chosen.iter().any(|d| d.advertises(svc::FITNESS_MACHINE));
            if has_trainer || (!wanted.trainer && !chosen.is_empty()) {
                return Ok(chosen);
            }
            if wanted.trainer {
                "no trainer found".to_owned()
            } else {
                "no sensor found".to_owned()
            }
        } else {
            match find(scan, wanted.selectors, FIND_TIMEOUT).await {
                Ok(mut found) => {
                    // Two names may mean the same device.
                    found.sort_by(|a, b| a.id.cmp(&b.id));
                    found.dedup_by(|a, b| a.id == b.id);
                    return Ok(found);
                }
                Err(SelectError::NotFound(name)) => format!("\"{name}\" not found"),
                Err(error) => return Err(error.into()),
            }
        };
        if Instant::now() >= deadline {
            return Err(format!(
                "{missing} (is it awake, and not connected to a phone, a head unit or another \
                 app? `coach scan` lists what is around)"
            )
            .into());
        }
        say(format_args!("{missing} yet, still looking..."))?;
    }
}

/// Connects the devices and says what they can do.
pub(super) async fn gather(
    hub: &DeviceHub,
    found: &[Discovery],
    wanted: &Wanted<'_>,
) -> Result<()> {
    connect(hub, found).await?;
    let states = hub.states();
    let devices = states.borrow().clone();
    for device in devices.iter() {
        let abilities = abilities(&device.known.capabilities);
        say(format_args!("  {}: {abilities}", device.known.name))?;
    }
    let is_trainer = |device: &DeviceState| device.can(Capability::TrainerControl);
    if wanted.trainer && !devices.iter().any(is_trainer) {
        return Err(
            "the ride sets the resistance, but none of these devices is a trainer that can be \
             controlled over FTMS"
                .into(),
        );
    }
    // A trainer always offers heart rate, but only relays a strap paired with it.
    let is_strap = |device: &DeviceState| !is_trainer(device) && device.can(Capability::HeartRate);
    if !devices.iter().any(is_strap) {
        say("  no heart-rate sensor: riding without")?;
    }
    Ok(())
}

fn abilities(capabilities: &[Capability]) -> String {
    let names: Vec<&str> = capabilities
        .iter()
        .map(|capability| match capability {
            Capability::Power => "power",
            Capability::Cadence => "cadence",
            Capability::HeartRate => "heart rate",
            Capability::Speed => "speed",
            Capability::Temperature => "temperature",
            Capability::TrainerControl => "resistance control",
        })
        .collect();
    if names.is_empty() {
        "nothing Coach can use".to_owned()
    } else {
        names.join(", ")
    }
}

/// The connected device that `--reference` means: `trainer`, or a part of a name
/// or an id.
pub(super) fn reference(devices: &[DeviceState], selector: &str) -> Result<SourceId> {
    let wanted = selector.to_lowercase();
    devices
        .iter()
        .find(|device| {
            (wanted == "trainer" && device.can(Capability::TrainerControl))
                || device.known.name.to_lowercase().contains(&wanted)
                || device.known.address.to_lowercase() == wanted
        })
        .map(|device| device.source)
        .ok_or_else(|| format!("no connected device is called \"{selector}\"").into())
}
