//! The parts of intervals.icu's answers that are used, and nothing else.
//!
//! The answer about the athlete holds the API key and tokens of other platforms.
//! Because only the fields named here are ever read, none of that gets any further
//! than the memory of the request.

use coach_core::metrics::PowerZones;
use coach_core::model::{HeartRateZones, Sex, ZoneBasis};
use coach_core::problem::Validate as _;
use jiff::civil::{Date, DateTime};
use serde::{Deserialize, Serialize};

use crate::platform::{ActivityContent, FitnessDay, RemoteActivity, RemoteRider, RemoteSession};

/// The sport the app is about.
pub(super) const SPORT: &str = "Ride";

#[derive(Deserialize)]
pub(super) struct Athlete {
    id: Option<Identifier>,
    weight: Option<f64>,
    icu_weight: Option<f64>,
    sex: Option<String>,
    icu_date_of_birth: Option<String>,
    icu_resting_hr: Option<f64>,
    #[serde(default, rename = "sportSettings")]
    sport_settings: Vec<SportSettings>,
}

#[derive(Deserialize, Default)]
struct SportSettings {
    #[serde(default)]
    types: Vec<String>,
    ftp: Option<f64>,
    indoor_ftp: Option<f64>,
    lthr: Option<f64>,
    max_hr: Option<f64>,
    power_zones: Option<Vec<f64>>,
    hr_zones: Option<Vec<f64>>,
}

/// A whole positive number, as the profile has them.
fn whole(value: Option<f64>) -> Option<u16> {
    value
        .filter(|value| (1.0..10_000.0).contains(value))
        .map(|value| value.round() as u16)
}

impl From<Athlete> for RemoteRider {
    fn from(athlete: Athlete) -> Self {
        let cycling = athlete
            .sport_settings
            .into_iter()
            .find(|settings| settings.types.iter().any(|sport| sport == SPORT))
            .unwrap_or_default();
        let threshold = cycling.lthr.filter(|bpm| *bpm > 0.0);
        Self {
            id: athlete.id.map(|id| id.0),
            weight_kg: athlete.icu_weight.or(athlete.weight).filter(|kg| *kg > 0.0),
            birth_year: athlete
                .icu_date_of_birth
                .and_then(|date| date.get(..4)?.parse().ok()),
            sex: match athlete.sex.as_deref() {
                Some("M") => Some(Sex::Male),
                Some("F") => Some(Sex::Female),
                _ => None,
            },
            ftp_w: whole(cycling.ftp),
            indoor_ftp_w: whole(cycling.indoor_ftp),
            threshold_heart_rate: whole(cycling.lthr),
            max_heart_rate: whole(cycling.max_hr),
            resting_heart_rate: whole(athlete.icu_resting_hr),
            power_zones: cycling.power_zones.and_then(power_zones),
            heart_rate_zones: cycling
                .hr_zones
                .zip(threshold)
                .and_then(|(zones, threshold)| heart_rate_zones(&zones, threshold)),
        }
    }
}

/// Upper bounds in % of FTP. The last zone has none, written as 999.
fn power_zones(bounds: Vec<f64>) -> Option<PowerZones> {
    let bounds: [f64; 7] = bounds.try_into().ok()?;
    let [upper @ .., _] = bounds;
    PowerZones::new(upper).ok()
}

/// Upper bounds in bpm, the last being the highest heart rate. Ours are in percent
/// of the threshold and leave the last one out. In whole percents, because that is what
/// [`HeartRateZones::index_of`] compares: each bound is then in its own zone, and at most
/// one beat above it as well.
fn heart_rate_zones(bounds: &[f64], threshold: f64) -> Option<HeartRateZones> {
    let (_, upper) = bounds.split_last()?;
    let zones = HeartRateZones {
        basis: ZoneBasis::Threshold,
        upper_percent: upper
            .iter()
            .map(|bpm| (bpm / threshold * 100.0).round())
            .collect(),
    };
    zones.validate().is_ok().then_some(zones)
}

#[derive(Deserialize)]
pub(super) struct Wellness {
    /// The day.
    id: Date,
    ctl: Option<f64>,
    atl: Option<f64>,
    #[serde(rename = "ctlLoad")]
    ctl_load: Option<f64>,
}

impl Wellness {
    pub(super) fn into_day(self) -> Option<FitnessDay> {
        Some(FitnessDay {
            date: self.id,
            fitness: self.ctl?,
            fatigue: self.atl?,
            load: self.ctl_load.unwrap_or(0.0),
        })
    }
}

#[derive(Deserialize)]
pub(super) struct Activity {
    /// A number for some, a text for most.
    id: Identifier,
    start_date_local: DateTime,
    source: Option<String>,
    #[serde(rename = "_note")]
    note: Option<String>,
    #[serde(rename = "type")]
    sport: Option<String>,
    name: Option<String>,
    external_id: Option<String>,
    elapsed_time: Option<f64>,
    distance: Option<f64>,
    icu_training_load: Option<f64>,
}

impl From<Activity> for RemoteActivity {
    fn from(activity: Activity) -> Self {
        let source = activity.source.unwrap_or_default();
        // A stub has this note and nothing to go by. That one from Strava would
        // ever come without it is not known, so its emptiness counts too.
        let is_stub = activity.note.is_some()
            || (source == "STRAVA" && activity.name.is_none() && activity.elapsed_time.is_none());
        Self {
            id: activity.id.0,
            started_at: activity.start_date_local,
            content: if is_stub {
                ActivityContent::Withheld { owner: source }
            } else {
                ActivityContent::Open {
                    name: activity.name.unwrap_or_default(),
                    // `Ride`, `VirtualRide`, `GravelRide`, ... One that does not say
                    // is taken for one.
                    is_ride: activity
                        .sport
                        .is_none_or(|sport| sport.ends_with("Ride") || sport == "Cyclocross"),
                    external_id: activity.external_id,
                    elapsed_s: activity
                        .elapsed_time
                        .filter(|seconds| *seconds >= 0.0)
                        .map(|seconds| seconds.round() as u32),
                    distance_m: activity.distance,
                    load: activity.icu_training_load,
                }
            },
        }
    }
}

/// An identifier that comes as a number or as text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Identifier(pub(super) String);

impl<'de> Deserialize<'de> for Identifier {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Either {
            Number(i64),
            Text(String),
        }
        Ok(Self(match Either::deserialize(deserializer)? {
            Either::Number(number) => number.to_string(),
            Either::Text(text) => text,
        }))
    }
}

/// An entry of the calendar, as it is read.
#[derive(Deserialize)]
pub(super) struct Event {
    id: Identifier,
    start_date_local: DateTime,
    uid: Option<String>,
    external_id: Option<String>,
    name: Option<String>,
    description: Option<String>,
}

impl Event {
    /// Whether the app made it, under this identifier.
    pub(super) fn is(&self, external_id: &str) -> bool {
        [&self.external_id, &self.uid]
            .into_iter()
            .any(|id| id.as_deref() == Some(external_id))
    }
}

impl From<Event> for RemoteSession {
    fn from(event: Event) -> Self {
        Self {
            id: event.id.0,
            external_id: event.external_id.or(event.uid),
            date: event.start_date_local.date(),
            title: event.name.unwrap_or_default(),
            description: event.description.unwrap_or_default(),
        }
    }
}

/// An entry of the calendar, as it is sent.
#[derive(Serialize)]
pub(super) struct NewEvent<'a> {
    pub(super) category: &'static str,
    #[serde(rename = "type")]
    pub(super) sport: &'static str,
    pub(super) start_date_local: String,
    pub(super) name: &'a str,
    pub(super) description: String,
    pub(super) external_id: &'a str,
    /// The same once more. Whether `external_id` identifies an entry made with an
    /// API key and not through a registered application is doubtful: the
    /// specification says that it does for the latter.
    pub(super) uid: &'a str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(super) moving_time: Option<u32>,
}

#[derive(Deserialize)]
pub(super) struct Uploaded {
    id: Option<Identifier>,
    #[serde(default)]
    activities: Vec<UploadedActivity>,
}

#[derive(Deserialize)]
struct UploadedActivity {
    id: Option<Identifier>,
}

impl Uploaded {
    pub(super) fn into_id(self) -> Option<String> {
        let first = self.activities.into_iter().find_map(|activity| activity.id);
        self.id.or(first).map(|id| id.0)
    }
}
