//! Which device does what in a ride. Decided from what devices can do, never
//! from who made them.

use coach_core::sample::{Capability, SourceId};
use coach_devices::hub::{DeviceRole, DeviceState};

use crate::device::DeviceInfo;

/// The user's wishes. What is not set is chosen by capability.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Roles {
    /// Whose power is the ride's power. By default a meter that is not the
    /// controlled trainer, if there is one.
    pub power_reference: Option<SourceId>,
    /// Which trainer is controlled. By default the first that can be.
    pub trainer: Option<SourceId>,
    /// Whose cadence is used. By default the power reference's, then the
    /// trainer's, then any.
    pub cadence: Option<SourceId>,
    /// Whose heart rate is used. By default any sensor's; one relayed by the
    /// trainer comes last.
    pub heart_rate: Option<SourceId>,
}

/// The roles in force at the start of a ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Assignment {
    /// The power reference.
    pub power_reference: SourceId,
    /// The controlled trainer, if there is one.
    pub trainer: Option<SourceId>,
}

/// The devices cannot fill the roles.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum RoleError {
    /// Nothing measures power.
    #[error("no connected device reports power")]
    NoPower,
    /// A device chosen for a role is not there.
    #[error("the device chosen for {role} is not connected")]
    NotConnected {
        /// The role.
        role: &'static str,
    },
    /// A device chosen for a role cannot fill it.
    #[error("{device} cannot be used for {role}")]
    Incapable {
        /// Its name.
        device: String,
        /// The role.
        role: &'static str,
    },
}

impl Roles {
    /// The roles the rider gave to devices of the hub, where the device was
    /// ever seen to be up to it.
    #[must_use]
    pub fn of(devices: &[DeviceState]) -> Self {
        let with = |role: DeviceRole| {
            devices
                .iter()
                .find(|device| device.known.roles.contains(&role) && device.can(role.capability()))
                .map(|device| device.source)
        };
        Self {
            power_reference: with(DeviceRole::PowerReference),
            trainer: with(DeviceRole::Trainer),
            cadence: with(DeviceRole::Cadence),
            heart_rate: with(DeviceRole::HeartRate),
        }
    }

    /// Assigns the roles.
    ///
    /// # Errors
    /// [`RoleError`].
    pub fn assign(&self, devices: &[DeviceInfo]) -> Result<Assignment, RoleError> {
        let pinned = |wish: Option<SourceId>, capability, role| match wish {
            None => Ok(None),
            Some(source) => {
                let device = devices
                    .iter()
                    .find(|device| device.source == source)
                    .ok_or(RoleError::NotConnected { role })?;
                if device.can(capability) {
                    Ok(Some(source))
                } else {
                    Err(RoleError::Incapable {
                        device: device.name.clone(),
                        role,
                    })
                }
            }
        };
        pinned(self.cadence, Capability::Cadence, "cadence")?;
        pinned(self.heart_rate, Capability::HeartRate, "heart rate")?;
        let able = |capability| devices.iter().filter(move |device| device.can(capability));
        let trainer = pinned(self.trainer, Capability::TrainerControl, "trainer control")?
            .or_else(|| able(Capability::TrainerControl).next().map(|d| d.source));
        let power_reference = pinned(
            self.power_reference,
            Capability::Power,
            "the power reference",
        )?
        .or_else(|| {
            able(Capability::Power)
                .map(|device| device.source)
                .find(|&source| Some(source) != trainer)
        })
        .or_else(|| able(Capability::Power).next().map(|device| device.source))
        .ok_or(RoleError::NoPower)?;
        Ok(Assignment {
            power_reference,
            trainer,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Capability::{Cadence, HeartRate, Power, TrainerControl};

    fn device(source: u32, capabilities: &[Capability]) -> DeviceInfo {
        DeviceInfo::new(
            SourceId(source),
            "id",
            format!("device {source}"),
            capabilities,
        )
    }

    fn devices() -> Vec<DeviceInfo> {
        vec![
            device(0, &[Power, Cadence, HeartRate, TrainerControl]),
            device(1, &[HeartRate]),
            device(2, &[Power, Cadence]),
        ]
    }

    #[test]
    fn a_separate_meter_is_the_reference() {
        assert_eq!(
            Roles::default().assign(&devices()),
            Ok(Assignment {
                power_reference: SourceId(2),
                trainer: Some(SourceId(0)),
            })
        );
    }

    #[test]
    fn a_trainer_alone_is_its_own_reference() {
        assert_eq!(
            Roles::default().assign(&devices()[..2]),
            Ok(Assignment {
                power_reference: SourceId(0),
                trainer: Some(SourceId(0)),
            })
        );
    }

    #[test]
    fn a_meter_without_trainer_will_do() {
        let assigned = Roles::default().assign(&devices()[1..]);
        assert_eq!(
            assigned,
            Ok(Assignment {
                power_reference: SourceId(2),
                trainer: None,
            })
        );
    }

    #[test]
    fn a_wish_is_followed_or_refused() {
        let wish = Roles {
            power_reference: Some(SourceId(0)),
            ..Roles::default()
        };
        assert_eq!(
            wish.assign(&devices()).map(|a| a.power_reference),
            Ok(SourceId(0))
        );
        let strap = Roles {
            power_reference: Some(SourceId(1)),
            ..Roles::default()
        };
        assert!(matches!(
            strap.assign(&devices()),
            Err(RoleError::Incapable { .. })
        ));
        let absent = Roles {
            heart_rate: Some(SourceId(9)),
            ..Roles::default()
        };
        assert!(matches!(
            absent.assign(&devices()),
            Err(RoleError::NotConnected { .. })
        ));
    }

    #[test]
    fn without_power_there_is_no_ride() {
        assert_eq!(
            Roles::default().assign(&devices()[1..2]),
            Err(RoleError::NoPower)
        );
    }
}
