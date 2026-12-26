//! The first line of a journal: who rode, with what, and what was planned.

use coach_core::sample;
use coach_core::units::Instant;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use super::race::RaceRecord;

/// Value of the header's `format` field.
pub const FORMAT: &str = "coach-journal";
/// Newest format version this code reads, and the one it writes.
pub const VERSION: u32 = 1;

/// The header of a journal.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Header {
    /// Always [`FORMAT`].
    pub format: String,
    /// Format version.
    pub version: u32,
    /// Version of the app that recorded.
    pub app_version: String,
    /// Wall-clock time (UTC) at the session time [`origin_ms`](Self::origin_ms).
    pub started_at: Timestamp,
    /// Session-clock reading that corresponds to `started_at`.
    pub origin_ms: u64,
    /// Local time minus UTC in seconds, if known; for the FIT local time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub utc_offset_s: Option<i32>,
    /// The rider as of this ride.
    pub athlete: Athlete,
    /// The workout being ridden, resolved to watts; none for a free ride.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout: Option<WorkoutRecord>,
    /// What sets the resistance and where the ride goes. Absent in journals
    /// before 2026-12-24, which are all workouts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mode: Option<ModeRecord>,
    /// The race against simulated riders, if it is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<RaceRecord>,
    /// Devices known at the start. Later ones come as `device` entries.
    pub devices: Vec<DeviceRecord>,
}

impl Header {
    /// A header without workout or devices, whose session clock reads zero at
    /// `started_at`.
    #[must_use]
    pub fn new(app_version: impl Into<String>, started_at: Timestamp, athlete: Athlete) -> Self {
        Self {
            format: FORMAT.to_owned(),
            version: VERSION,
            app_version: app_version.into(),
            started_at,
            origin_ms: 0,
            utc_offset_s: None,
            athlete,
            workout: None,
            mode: None,
            race: None,
            devices: Vec::new(),
        }
    }

    /// Wall-clock time of a session time, in milliseconds since the Unix epoch.
    #[must_use]
    pub fn unix_ms(&self, at: Instant) -> i64 {
        let since = i128::from(at.0) - i128::from(self.origin_ms);
        let unix = i128::from(self.started_at.as_millisecond()) + since;
        i64::try_from(unix).unwrap_or(i64::MAX)
    }
}

/// The rider's figures used for this ride.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Athlete {
    /// Functional threshold power in watts. Zero, and not in the file, if it is not
    /// known: a ride without a workout can do without.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub ftp_w: i16,
    /// Body mass in kg, if known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f32>,
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "as serde calls it")]
fn is_zero(value: &i16) -> bool {
    *value == 0
}

macro_rules! open_enum {
    ($(#[$doc:meta])* $name:ident { $($(#[$vdoc:meta])* $variant:ident = $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[serde(from = "String", into = "&'static str")]
        pub enum $name {
            $($(#[$vdoc])* $variant,)+
            /// Written by a newer version of the app.
            Unknown,
        }

        impl From<String> for $name {
            fn from(text: String) -> Self {
                match text.as_str() {
                    $($text => Self::$variant,)+
                    _ => Self::Unknown,
                }
            }
        }

        impl From<$name> for &'static str {
            fn from(value: $name) -> Self {
                match value {
                    $($name::$variant => $text,)+
                    $name::Unknown => "unknown",
                }
            }
        }
    };
}

open_enum!(
    /// Something a device can do.
    Capability {
        /// Reports power.
        Power = "power",
        /// Reports cadence.
        Cadence = "cadence",
        /// Reports heart rate.
        HeartRate = "heart_rate",
        /// Reports speed.
        Speed = "speed",
        /// Reports temperature.
        Temperature = "temperature",
        /// Accepts resistance commands.
        TrainerControl = "trainer_control",
        /// Has buttons to press while riding.
        Buttons = "buttons",
    }
);

open_enum!(
    /// What a device is used for in this ride.
    Role {
        /// Its power is the ride's power.
        PowerReference = "power_reference",
        /// It is the trainer being commanded.
        ControlledTrainer = "controlled_trainer",
    }
);

open_enum!(
    /// What decides how hard the trainer brakes.
    ResistanceKind {
        /// The workout's power targets.
        Workout = "workout",
        /// A constant slope.
        Slope = "slope",
        /// The gradient of the course.
        Course = "course",
        /// A fixed level of the brake.
        Level = "level",
        /// Nothing: no trainer is controlled.
        None = "none",
    }
);

/// The kind of ride.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct ModeRecord {
    /// What decides the resistance.
    pub resistance: ResistanceKind,
    /// Length of the course in metres, if there is one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course_m: Option<f64>,
}

impl From<sample::Capability> for Capability {
    fn from(capability: sample::Capability) -> Self {
        match capability {
            sample::Capability::Power => Self::Power,
            sample::Capability::Cadence => Self::Cadence,
            sample::Capability::HeartRate => Self::HeartRate,
            sample::Capability::Speed => Self::Speed,
            sample::Capability::Temperature => Self::Temperature,
            sample::Capability::TrainerControl => Self::TrainerControl,
            sample::Capability::Buttons => Self::Buttons,
        }
    }
}

/// One device.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeviceRecord {
    /// The number its samples carry.
    pub source: u32,
    /// The transport's identifier (a Bluetooth address). Not exported.
    pub id: String,
    /// Its name, if it has one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// What it can do.
    #[serde(default)]
    pub capabilities: Vec<Capability>,
    /// What it is used for.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub roles: Vec<Role>,
}

/// The workout as ridden: watts resolved, repeats expanded.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorkoutRecord {
    /// Its name.
    pub name: String,
    /// The FTP the watts were computed with.
    pub ftp_w: i16,
    /// The steps in riding order.
    pub steps: Vec<StepRecord>,
}

/// One step of a [`WorkoutRecord`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StepRecord {
    /// Planned duration.
    pub duration_ms: u64,
    /// Planned target.
    pub target: TargetRecord,
    /// Name or instruction.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cue: Option<String>,
    /// Suggested cadence range in rpm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub cadence_rpm: Option<(f32, f32)>,
}

/// The target of a step, in watts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum TargetRecord {
    /// One value.
    Steady {
        /// Watts.
        watts: i16,
    },
    /// Anywhere between two values.
    Range {
        /// Lower bound.
        low: i16,
        /// Upper bound.
        high: i16,
    },
    /// A linear change.
    Ramp {
        /// At the start.
        from: i16,
        /// At the end.
        to: i16,
    },
    /// ERG off.
    FreeRide,
}
