//! Finding and connecting the devices of a ride.

use coach_app_core::App;
use coach_app_core::devices::Wanted;
use coach_core::sample::Capability;
use coach_devices::hub::{DeviceHub, DeviceState};
use coach_devices::transport::Discovery;

use crate::Result;
use crate::commands::devices::connect;
use crate::commands::say;

/// Searches until everything asked for is there, saying what is missing.
pub(super) async fn search(app: &App, wanted: &Wanted) -> Result<Vec<Discovery>> {
    say("looking for devices (turn the cranks, wear the strap, plug the trainer in)...")?;
    let mut said = Ok(());
    let found = app
        .find_devices(wanted, |missing| {
            said = say(format_args!("{missing} yet, still looking..."));
        })
        .await;
    said?;
    Ok(found.map_err(|error| format!("{error}. `coach scan` lists what is around"))?)
}

/// Connects the devices and says what they can do.
pub(super) async fn gather(
    hub: &DeviceHub,
    found: &[Discovery],
    needs_trainer: bool,
) -> Result<()> {
    connect(hub, found).await?;
    let states = hub.states();
    let devices = states.borrow().clone();
    for device in devices.iter() {
        let abilities = abilities(&device.known.capabilities);
        say(format_args!("  {}: {abilities}", device.known.name))?;
    }
    let is_trainer = |device: &DeviceState| device.can(Capability::TrainerControl);
    if needs_trainer && !devices.iter().any(is_trainer) {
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
            Capability::Buttons => "shifting",
        })
        .collect();
    if names.is_empty() {
        "nothing Coach can use".to_owned()
    } else {
        names.join(", ")
    }
}

/// The address of the connected device that `--reference` means: `trainer`, or a
/// part of a name or an id.
pub(super) fn reference(devices: &[DeviceState], selector: &str) -> Result<String> {
    let wanted = selector.to_lowercase();
    devices
        .iter()
        .find(|device| {
            (wanted == "trainer" && device.can(Capability::TrainerControl))
                || device.known.name.to_lowercase().contains(&wanted)
                || device.known.address.to_lowercase() == wanted
        })
        .map(|device| device.known.address.clone())
        .ok_or_else(|| format!("no connected device is called \"{selector}\"").into())
}
