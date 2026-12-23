//! Finding and connecting the devices of a ride.

use std::sync::Arc;
use std::time::Duration;

use coach_core::gatt::service as svc;
use coach_core::sample::{Capability, SourceId};
use coach_devices::control::ControlSettings;
use coach_devices::select::{SelectError, find, scan_for};
use coach_devices::transport::{Discovery, Transport};
use coach_session::{ConnectedDevice, Connector, Gathered};
use tokio::time::Instant;

use crate::Result;
use crate::commands::{FIND_TIMEOUT, say, unless_interrupted};
use crate::interrupt::Interrupt;

/// How long one search lasts when no device is named.
const SEARCH: Duration = Duration::from_secs(8);
/// How often a connection is tried: one that fails often works the next time.
const ATTEMPTS: u32 = 3;
const RETRY_DELAY: Duration = Duration::from_secs(1);

/// What the ride needs.
pub(super) struct Wanted<'a> {
    /// Names or ids; empty for whatever is around.
    pub(super) selectors: &'a [String],
    /// Whether a trainer has to be controlled.
    pub(super) trainer: bool,
    /// How long to wait for devices to show up.
    pub(super) patience: Duration,
    /// How the trainer is commanded.
    pub(super) control: ControlSettings,
}

/// Finds and connects the devices. `None` if interrupted.
pub(super) async fn gather(
    transport: Arc<dyn Transport>,
    wanted: &Wanted<'_>,
    interrupt: &mut Interrupt,
) -> Result<Option<Gathered>> {
    let search = search(&*transport, wanted);
    let Some(found) = unless_interrupted(search, interrupt).await else {
        return Ok(None);
    };
    let found = found?;
    let mut connector = Connector::new(transport).with_control(wanted.control.clone());
    let connected = unless_interrupted(connect(&mut connector, &found, wanted), interrupt).await;
    match connected {
        Some(Ok(())) => Ok(Some(connector.finish())),
        Some(Err(error)) => {
            connector.close().await;
            Err(error)
        }
        None => {
            connector.close().await;
            Ok(None)
        }
    }
}

/// Searches until everything asked for is there, saying what is missing.
async fn search(transport: &dyn Transport, wanted: &Wanted<'_>) -> Result<Vec<Discovery>> {
    let deadline = Instant::now() + wanted.patience;
    say("looking for devices (turn the cranks, wear the strap, plug the trainer in)...")?;
    loop {
        let missing = if wanted.selectors.is_empty() {
            let mut found = scan_for(transport, SEARCH, |_| None).await?;
            found.retain(|device| device.rssi.is_some());
            let chosen = choose(found)?;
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
            match find(transport, wanted.selectors, FIND_TIMEOUT).await {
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

/// One trainer, one other power meter and one strap among what is around. The
/// choice between two of a kind is not ours: one may be the neighbour's.
fn choose(found: Vec<Discovery>) -> Result<Vec<Discovery>> {
    type Kind = (&'static str, fn(&Discovery) -> bool);
    let kinds: [Kind; 3] = [
        ("trainers", |d| d.advertises(svc::FITNESS_MACHINE)),
        ("power meters", |d| {
            d.advertises(svc::CYCLING_POWER) && !d.advertises(svc::FITNESS_MACHINE)
        }),
        ("heart-rate sensors", |d| {
            d.advertises(svc::HEART_RATE)
                && !d.advertises(svc::FITNESS_MACHINE)
                && !d.advertises(svc::CYCLING_POWER)
        }),
    ];
    for (kind, is_one) in kinds {
        let names: Vec<String> = found
            .iter()
            .filter(|d| is_one(d))
            .map(|d| format!("{} [{}]", d.label(), d.id))
            .collect();
        if names.len() > 1 {
            return Err(format!(
                "several {kind} found: {}. Name your devices with --device",
                names.join(", ")
            )
            .into());
        }
    }
    Ok(found
        .into_iter()
        .filter(|d| kinds.iter().any(|(_, is_one)| is_one(d)))
        .collect())
}

async fn connect(
    connector: &mut Connector,
    found: &[Discovery],
    wanted: &Wanted<'_>,
) -> Result<()> {
    for discovery in found {
        say(format_args!("connecting to {}...", discovery.label()))?;
        let mut attempt = 1;
        loop {
            match connector.connect(discovery).await {
                Ok(_) => break,
                Err(error) if attempt < ATTEMPTS => {
                    say(format_args!("  {error}; trying again"))?;
                    attempt += 1;
                    tokio::time::sleep(RETRY_DELAY).await;
                }
                Err(error) => return Err(format!("{}: {error}", discovery.label()).into()),
            }
        }
    }
    for connected in connector.devices() {
        say(format_args!(
            "  {}: {}",
            connected.name,
            abilities(connected.device.capabilities())
        ))?;
    }
    if wanted.trainer && !connector.has(Capability::TrainerControl) {
        return Err(
            "the workout sets the resistance, but none of these devices is a trainer that can be \
             controlled over FTMS"
                .into(),
        );
    }
    // A trainer always offers heart rate, but only relays a strap paired with it.
    let has_strap = connector.devices().iter().any(|connected| {
        let device = &connected.device;
        device.trainer().is_none() && device.capabilities().contains(&Capability::HeartRate)
    });
    if !has_strap {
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
pub(super) fn reference(devices: &[ConnectedDevice], selector: &str) -> Result<SourceId> {
    let wanted = selector.to_lowercase();
    devices
        .iter()
        .find(|connected| {
            (wanted == "trainer" && connected.device.trainer().is_some())
                || connected.name.to_lowercase().contains(&wanted)
                || connected.id.to_lowercase() == wanted
        })
        .map(|connected| connected.device.source())
        .ok_or_else(|| format!("no connected device is called \"{selector}\"").into())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use coach_devices::transport::{DeviceId, uuid16};

    use super::*;

    fn seen(name: &str, services: &[u16]) -> Discovery {
        Discovery {
            id: DeviceId(name.to_owned()),
            name: Some(name.to_owned()),
            rssi: Some(-50),
            services: services.iter().map(|&s| uuid16(s)).collect(),
        }
    }

    /// What the owner's scan showed on 2026-12-23.
    #[test]
    fn one_device_of_each_kind_is_chosen() {
        let found = vec![
            seen("KICKR CORE 82E5", &[0x1818, 0x1826, 0xFC82]),
            seen("Polar H10 03D14D3D", &[0x180D, 0xFEEE]),
            seen("AssiomaPRO49858L", &[0x1818]),
            seen("AssiomaPRO49859R", &[]),
            seen("Television", &[0x180F]),
        ];
        let chosen = choose(found).unwrap();
        let names: Vec<&str> = chosen.iter().map(Discovery::label).collect();
        assert_eq!(
            names,
            ["KICKR CORE 82E5", "Polar H10 03D14D3D", "AssiomaPRO49858L"]
        );
    }

    #[test]
    fn two_of_a_kind_are_not_chosen_between() {
        let found = vec![seen("Strap A", &[0x180D]), seen("Strap B", &[0x180D])];
        let error = choose(found).unwrap_err().to_string();
        assert!(
            error.contains("Strap A") && error.contains("--device"),
            "{error}"
        );
    }
}
