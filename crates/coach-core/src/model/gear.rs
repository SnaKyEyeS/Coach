//! Bikes and devices.

use core::ops::RangeInclusive;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::LINE;
use crate::physics::{EQUIPMENT_MASS, RidingParameters};
use crate::problem::{Report, Validate};
use crate::sample::Capability;

/// A bicycle, real or virtual: what decides how fast a power takes it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Bike {
    /// Its name.
    pub name: String,
    /// Mass of the bicycle and of what is worn and carried, in kg.
    pub mass_kg: f64,
    /// Drag area of rider and bicycle, in m².
    pub drag_area_m2: f64,
    /// Rolling resistance coefficient.
    pub rolling_resistance: f64,
    /// Share of the power that reaches the road, 0 to 1.
    pub drivetrain_efficiency: f64,
    /// Circumference of the wheels, in mm.
    pub wheel_circumference_mm: u32,
    /// Its gears, for rides with virtual shifting.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gearing: Option<Gearing>,
    /// The one gear that it has on a trainer when the shifting is virtual. If it is not said it is found
    /// out while he rides, within a minute or so where the trainer tells its speed. Nothing sets it yet, so
    /// it is neither stored nor shown to the interface: a screen for it begins with taking `skip` away and
    /// making the interface's reading layer again.
    #[serde(skip)]
    pub on_trainer: Option<TrainerGear>,
    /// Whether it is the one used unless another is chosen. At most one is.
    #[serde(default)]
    pub is_default: bool,
}

/// The gears of a bicycle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Gearing {
    /// Teeth of the chainrings, smallest first.
    pub chainrings: Vec<u8>,
    /// Teeth of the sprockets, smallest first.
    pub sprockets: Vec<u8>,
}

/// The gear that the chain is in on a trainer whose own sprocket stays as it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TrainerGear {
    /// Teeth of the chainring that the chain is on.
    pub chainring: u8,
    /// Teeth of the sprocket on the trainer: 14 on a Zwift Cog.
    pub sprocket: u8,
}

impl TrainerGear {
    /// What the trainer's wheel goes for each turn of its sprocket, in metres. It is no real wheel: a
    /// trainer tells a speed as of a bicycle's, and a KICKR CORE 2 takes it for one of 2.1 m. Of others
    /// that is assumed.
    const CIRCUMFERENCE: f64 = 2.1;

    /// Metres that the trainer's wheel goes in a turn of the cranks.
    #[must_use]
    pub fn development(self) -> f64 {
        f64::from(self.chainring) / f64::from(self.sprocket.max(1)) * Self::CIRCUMFERENCE
    }
}

impl Gearing {
    /// Most chainrings.
    pub const MOST_CHAINRINGS: usize = 3;
    /// Most sprockets.
    pub const MOST_SPROCKETS: usize = 13;
    /// Teeth a chainring can have.
    pub const CHAINRING_TEETH: RangeInclusive<u8> = 20..=70;
    /// Teeth a sprocket can have.
    pub const SPROCKET_TEETH: RangeInclusive<u8> = 9..=60;

    /// A road bicycle with compact chainrings, 50/34, and Shimano's 12-speed 11-34 cassette:
    /// the owner's, as he put it right on 2026-12-24, and what is taken where nothing is said.
    #[must_use]
    pub fn compact_road() -> Self {
        Self {
            chainrings: vec![34, 50],
            sprockets: vec![11, 12, 13, 14, 15, 17, 19, 21, 24, 27, 30, 34],
        }
    }
}

impl Bike {
    /// A road bicycle with the figures the speed model assumes when it is told
    /// nothing.
    #[must_use]
    pub fn road(name: impl Into<String>) -> Self {
        let assumed = RidingParameters::default();
        Self {
            name: name.into(),
            mass_kg: EQUIPMENT_MASS,
            drag_area_m2: assumed.drag_area,
            rolling_resistance: assumed.rolling_resistance,
            drivetrain_efficiency: assumed.efficiency,
            // 700 × 28C.
            wheel_circumference_mm: 2136,
            gearing: None,
            on_trainer: None,
            is_default: false,
        }
    }

    /// What the speed model needs, for a rider of this mass in kg.
    #[must_use]
    pub fn riding_parameters(&self, rider_mass_kg: f64) -> RidingParameters {
        RidingParameters {
            mass: rider_mass_kg + self.mass_kg,
            rolling_resistance: self.rolling_resistance,
            drag_area: self.drag_area_m2,
            efficiency: self.drivetrain_efficiency,
            ..RidingParameters::default()
        }
    }
}

impl Validate for Bike {
    fn check(&self, report: &mut Report) {
        report.title("name", &self.name, LINE);
        report.within("mass_kg", self.mass_kg, 3.0, 60.0);
        report.within("drag_area_m2", self.drag_area_m2, 0.1, 1.0);
        report.within("rolling_resistance", self.rolling_resistance, 0.001, 0.05);
        report.within(
            "drivetrain_efficiency",
            self.drivetrain_efficiency,
            0.5,
            1.0,
        );
        let circumference = f64::from(self.wheel_circumference_mm);
        report.within("wheel_circumference_mm", circumference, 1000.0, 3000.0);
        if let Some(gear) = self.on_trainer {
            report.field("on_trainer", |report| {
                for (name, teeth, real) in [
                    ("chainring", gear.chainring, Gearing::CHAINRING_TEETH),
                    ("sprocket", gear.sprocket, Gearing::SPROCKET_TEETH),
                ] {
                    report.within(
                        name,
                        teeth.into(),
                        (*real.start()).into(),
                        (*real.end()).into(),
                    );
                }
            });
        }
        if let Some(gearing) = &self.gearing {
            report.field("gearing", |report| {
                for (name, teeth, most, real) in [
                    (
                        "chainrings",
                        &gearing.chainrings,
                        Gearing::MOST_CHAINRINGS,
                        Gearing::CHAINRING_TEETH,
                    ),
                    (
                        "sprockets",
                        &gearing.sprockets,
                        Gearing::MOST_SPROCKETS,
                        Gearing::SPROCKET_TEETH,
                    ),
                ] {
                    let ascend = teeth.windows(2).all(|pair| pair[0] < pair[1]);
                    let is_right = (1..=most).contains(&teeth.len())
                        && ascend
                        && teeth.iter().all(|teeth| real.contains(teeth));
                    let (low, high) = real.into_inner();
                    report.ensure(
                        is_right,
                        name,
                        format!("must be 1 to {most} numbers from {low} to {high}, smallest first"),
                    );
                }
            });
        }
    }
}

/// What a device is used for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceRole {
    /// Its power is the power of the ride.
    PowerReference,
    /// It is the trainer that is controlled.
    Trainer,
    /// It gives the heart rate.
    HeartRate,
    /// It gives the cadence.
    Cadence,
}

impl DeviceRole {
    /// What a device must be able to do for this.
    #[must_use]
    pub fn capability(self) -> Capability {
        match self {
            Self::PowerReference => Capability::Power,
            Self::Trainer => Capability::TrainerControl,
            Self::HeartRate => Capability::HeartRate,
            Self::Cadence => Capability::Cadence,
        }
    }
}

/// A device that has been used, remembered so that it is found again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Device {
    /// The transport's identifier, such as a Bluetooth address. No two devices
    /// share one.
    pub address: String,
    /// The name it gives itself.
    pub name: String,
    /// What the rider calls it, if not by that name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub label: Option<String>,
    /// What it was seen to do.
    pub capabilities: Vec<Capability>,
    /// What it is used for. Each role belongs to one device at most.
    #[serde(default)]
    pub roles: Vec<DeviceRole>,
    /// When it was last connected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub last_seen: Option<Timestamp>,
    /// Charge of its battery then, in percent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub battery_percent: Option<u8>,
}

impl Validate for Device {
    fn check(&self, report: &mut Report) {
        report.title("address", &self.address, LINE);
        report.title("name", &self.name, LINE);
        if let Some(label) = &self.label {
            report.title("label", label, LINE);
        }
        report.field("roles", |report| {
            for (index, role) in self.roles.iter().enumerate() {
                report.item(index, |report| {
                    let needed = role.capability();
                    if !self.capabilities.contains(&needed) {
                        report.problem(format!("needs a device with {needed:?}"));
                    }
                    if self.roles[..index].contains(role) {
                        report.problem("is there twice");
                    }
                });
            }
        });
        report.ensure(
            self.battery_percent.is_none_or(|percent| percent <= 100),
            "battery_percent",
            "must be from 0 to 100",
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_road_bike_is_what_the_physics_assumes() {
        let bike = Bike::road("Road");
        assert_eq!(bike.validate(), Ok(()));
        assert_eq!(
            bike.riding_parameters(70.0),
            RidingParameters::default().with_rider(70.0)
        );
    }

    #[test]
    fn a_role_needs_its_capability() {
        let device = Device {
            address: "00:11".to_owned(),
            name: "Strap".to_owned(),
            label: None,
            capabilities: vec![Capability::HeartRate],
            roles: vec![DeviceRole::HeartRate, DeviceRole::Trainer],
            last_seen: None,
            battery_percent: Some(101),
        };
        assert_eq!(
            device.validate().map_err(|e| e.to_string()),
            Err("roles[1]: needs a device with TrainerControl; \
                 battery_percent: must be from 0 to 100"
                .to_owned())
        );
    }

    #[test]
    fn gears_are_plausible_and_in_order() {
        let with = |chainrings: &[u8]| {
            Bike {
                gearing: Some(Gearing {
                    chainrings: chainrings.to_vec(),
                    sprockets: vec![11, 13, 15],
                }),
                ..Bike::road("Road")
            }
            .validate()
        };
        assert!(with(&[34, 50]).is_ok());
        for wrong in [&[][..], &[50, 34], &[34, 34], &[2], &[28, 38, 48, 58]] {
            assert!(with(wrong).is_err(), "{wrong:?}");
        }
    }

    #[test]
    fn the_gear_on_the_trainer_makes_its_way() {
        let gear = |chainring, sprocket| TrainerGear {
            chainring,
            sprocket,
        };
        assert!((gear(50, 14).development() - 7.5).abs() < 1e-9);
        assert!((gear(34, 14).development() - 5.1).abs() < 1e-9);
        let with = |gear| {
            Bike {
                on_trainer: Some(gear),
                ..Bike::road("Road")
            }
            .validate()
        };
        assert!(with(gear(34, 14)).is_ok());
        assert!(with(gear(34, 0)).is_err() && with(gear(5, 14)).is_err());
    }
}
