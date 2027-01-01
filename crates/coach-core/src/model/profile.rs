//! The rider: figures that change, each with its history.
//!
//! A profile is not one set of figures but a dated series for each of them, so
//! that a ride is always looked at with the figures of its day.

use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::LINE;
use crate::metrics::PowerZones;
use crate::problem::{Report, Validate};
use crate::units::{Bpm, Watts};

/// The rider's sex, as far as reference values depend on it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sex {
    /// Female.
    Female,
    /// Male.
    Male,
}

/// The heart rate that zones are a percentage of.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ZoneBasis {
    /// The threshold heart rate.
    Threshold,
    /// The highest heart rate.
    Max,
}

/// Heart-rate zones.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeartRateZones {
    /// What the bounds are a percentage of.
    pub basis: ZoneBasis,
    /// Upper bound of every zone but the last, which has none.
    pub upper_percent: Vec<f64>,
}

impl Default for HeartRateZones {
    /// Coggan's five zones in percent of the threshold heart rate: active
    /// recovery to 68 %, endurance to 83, tempo to 94, threshold to 105, VO2 max
    /// above.
    fn default() -> Self {
        Self {
            basis: ZoneBasis::Threshold,
            upper_percent: vec![68.0, 83.0, 94.0, 105.0],
        }
    }
}

impl HeartRateZones {
    /// Position of the zone holding `bpm`, 0 for zone 1. `reference` is the
    /// rider's heart rate named by the [`basis`](Self::basis). Rounded as in
    /// [`PowerZones::index_of`].
    #[must_use]
    pub fn index_of(&self, bpm: f64, reference: Bpm) -> usize {
        let percent = (bpm / f64::from(reference.0) * 100.0).round();
        self.upper_percent
            .iter()
            .position(|&upper| percent <= upper)
            .unwrap_or(self.upper_percent.len())
    }
}

impl Validate for HeartRateZones {
    fn check(&self, report: &mut Report) {
        let bounds = &self.upper_percent;
        // Written so that NaN fails.
        let ascend = bounds.windows(2).all(|pair| pair[0] < pair[1]);
        let real = bounds.iter().all(|&bound| bound > 0.0 && bound <= 200.0);
        report.ensure(
            (1..=9).contains(&bounds.len()) && ascend && real,
            "upper_percent",
            "must be 1 to 9 percentages above 0, smallest first",
        );
    }
}

/// Defines the fields of the profile once: the value with its type, and its
/// name.
macro_rules! profile_fields {
    ($($(#[$doc:meta])* $variant:ident($type:ty) = $name:literal),+ $(,)?) => {
        /// A figure of the profile.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
        pub enum ProfileField {
            $($(#[$doc])* #[serde(rename = $name)] $variant,)+
        }

        impl ProfileField {
            /// Every figure.
            pub const ALL: &[Self] = &[$(Self::$variant),+];

            /// Its name in JSON, which says the unit.
            #[must_use]
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$variant => $name,)+
                }
            }
        }

        /// A figure of the profile with a value.
        #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
        pub enum ProfileValue {
            $($(#[$doc])* #[serde(rename = $name)] $variant($type),)+
        }

        impl ProfileValue {
            /// Which figure it is.
            #[must_use]
            pub fn field(&self) -> ProfileField {
                match self {
                    $(Self::$variant(_) => ProfileField::$variant,)+
                }
            }
        }
    };
}

profile_fields! {
    /// Body mass in kg.
    Weight(f64) = "weight_kg",
    /// Height in cm.
    Height(f64) = "height_cm",
    /// Year of birth.
    BirthYear(u16) = "birth_year",
    /// Sex.
    Sex(Sex) = "sex",
    /// Functional threshold power in watts.
    Ftp(u16) = "ftp_w",
    /// The same indoors, where it differs; `null` where it does not any more.
    IndoorFtp(Option<u16>) = "indoor_ftp_w",
    /// Highest heart rate in bpm.
    MaxHeartRate(u16) = "max_heart_rate",
    /// Heart rate at threshold in bpm.
    ThresholdHeartRate(u16) = "threshold_heart_rate",
    /// Heart rate at rest in bpm.
    RestingHeartRate(u16) = "resting_heart_rate",
    /// Upper bounds of power zones 1 to 6, in percent of FTP.
    PowerZones(PowerZones) = "power_zones",
    /// Heart-rate zones.
    HeartRateZones(HeartRateZones) = "heart_rate_zones",
}

impl Validate for ProfileValue {
    fn check(&self, report: &mut Report) {
        let (value, low, high): (f64, f64, f64) = match self {
            Self::Weight(kg) => (*kg, 30.0, 200.0),
            Self::Height(cm) => (*cm, 100.0, 230.0),
            Self::BirthYear(year) => ((*year).into(), 1900.0, 2100.0),
            // What a workout may be resolved with.
            Self::Ftp(watts) | Self::IndoorFtp(Some(watts)) => ((*watts).into(), 50.0, 600.0),
            Self::MaxHeartRate(bpm) => ((*bpm).into(), 100.0, 240.0),
            Self::ThresholdHeartRate(bpm) => ((*bpm).into(), 80.0, 230.0),
            Self::RestingHeartRate(bpm) => ((*bpm).into(), 25.0, 120.0),
            Self::HeartRateZones(zones) => {
                return report.field(self.field().name(), |report| zones.check(report));
            }
            // Ascending as constructed; far past anybody's power is a mistake.
            Self::PowerZones(zones) => {
                let [.., highest] = zones.upper_percent();
                (highest, 1.0, 1000.0)
            }
            // Valid as constructed.
            Self::Sex(_) | Self::IndoorFtp(None) => return,
        };
        report.within(self.field().name(), value, low, high);
    }
}

/// A value of the profile and the day it holds from.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProfileEntry {
    /// First day.
    pub from: Date,
    /// The value.
    pub value: ProfileValue,
    /// Where it comes from: "ramp test", "morning scales".
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

impl Validate for ProfileEntry {
    fn check(&self, report: &mut Report) {
        report.field("value", |report| self.value.check(report));
        report.text("note", &self.note, LINE);
    }
}

/// The rider's figures on one day; `None` where nothing was known yet.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RiderOn {
    /// Body mass in kg.
    pub weight_kg: Option<f64>,
    /// Height in cm.
    pub height_cm: Option<f64>,
    /// Year of birth.
    pub birth_year: Option<u16>,
    /// Sex.
    pub sex: Option<Sex>,
    /// Functional threshold power.
    pub ftp: Option<Watts>,
    /// The same indoors, only where it differs.
    pub indoor_ftp: Option<Watts>,
    /// Highest heart rate.
    pub max_heart_rate: Option<Bpm>,
    /// Heart rate at threshold.
    pub threshold_heart_rate: Option<Bpm>,
    /// Heart rate at rest.
    pub resting_heart_rate: Option<Bpm>,
    /// Power zones; the default ones unless others were set.
    pub power_zones: PowerZones,
    /// Heart-rate zones, likewise.
    pub heart_rate_zones: HeartRateZones,
}

impl RiderOn {
    /// The FTP that counts indoors.
    #[must_use]
    pub fn ftp_indoors(&self) -> Option<Watts> {
        self.indoor_ftp.or(self.ftp)
    }

    /// Takes a value as if it held on the day.
    pub fn set(&mut self, value: ProfileValue) {
        // Within the range of the type: see the checks above.
        let watts = |watts: u16| Watts(i16::try_from(watts).unwrap_or(i16::MAX));
        match value {
            ProfileValue::Weight(kg) => self.weight_kg = Some(kg),
            ProfileValue::Height(cm) => self.height_cm = Some(cm),
            ProfileValue::BirthYear(year) => self.birth_year = Some(year),
            ProfileValue::Sex(sex) => self.sex = Some(sex),
            ProfileValue::Ftp(ftp) => self.ftp = Some(watts(ftp)),
            ProfileValue::IndoorFtp(ftp) => self.indoor_ftp = ftp.map(watts),
            ProfileValue::MaxHeartRate(bpm) => self.max_heart_rate = Some(Bpm(bpm)),
            ProfileValue::ThresholdHeartRate(bpm) => self.threshold_heart_rate = Some(Bpm(bpm)),
            ProfileValue::RestingHeartRate(bpm) => self.resting_heart_rate = Some(Bpm(bpm)),
            ProfileValue::PowerZones(zones) => self.power_zones = zones,
            ProfileValue::HeartRateZones(zones) => self.heart_rate_zones = zones,
        }
    }
}

/// Every value the profile ever had.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Profile {
    /// Oldest first.
    entries: Vec<ProfileEntry>,
}

impl FromIterator<ProfileEntry> for Profile {
    fn from_iter<I: IntoIterator<Item = ProfileEntry>>(entries: I) -> Self {
        let mut entries: Vec<_> = entries.into_iter().collect();
        // Stable: of two values for one day, the later given one counts.
        entries.sort_by_key(|entry| entry.from);
        Self { entries }
    }
}

impl Profile {
    /// The value of a figure on a day: the last one from that day or before.
    /// `None` if there is none yet; a later value says nothing about an earlier
    /// day.
    #[must_use]
    pub fn value_on(&self, field: ProfileField, date: Date) -> Option<&ProfileValue> {
        self.series(field)
            .take_while(|entry| entry.from <= date)
            .last()
            .map(|entry| &entry.value)
    }

    /// Every figure on a day.
    #[must_use]
    pub fn on(&self, date: Date) -> RiderOn {
        let mut rider = RiderOn::default();
        for entry in self.entries.iter().take_while(|entry| entry.from <= date) {
            rider.set(entry.value.clone());
        }
        rider
    }

    /// The history of a figure, oldest first.
    pub fn series(&self, field: ProfileField) -> impl Iterator<Item = &ProfileEntry> {
        self.entries
            .iter()
            .filter(move |entry| entry.value.field() == field)
    }
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn entry(from: Date, value: ProfileValue) -> ProfileEntry {
        ProfileEntry {
            from,
            value,
            note: String::new(),
        }
    }

    #[test]
    fn a_day_has_the_last_value_from_before_it() {
        let day = |day| date(2026, 12, day);
        // Not in order, as they may have been entered.
        let profile: Profile = [
            entry(day(20), ProfileValue::Ftp(200)),
            entry(day(1), ProfileValue::Ftp(190)),
            entry(day(10), ProfileValue::Weight(60.5)),
            entry(day(10), ProfileValue::IndoorFtp(Some(180))),
            entry(day(15), ProfileValue::IndoorFtp(None)),
        ]
        .into_iter()
        .collect();

        let ftp = |date| profile.value_on(ProfileField::Ftp, date);
        assert_eq!(ftp(date(2026, 11, 30)), None);
        assert_eq!(ftp(day(1)), Some(&ProfileValue::Ftp(190)));
        assert_eq!(ftp(day(19)), Some(&ProfileValue::Ftp(190)));
        assert_eq!(ftp(day(20)), Some(&ProfileValue::Ftp(200)));
        assert_eq!(ftp(date(2030, 1, 1)), Some(&ProfileValue::Ftp(200)));

        let rider = profile.on(day(12));
        assert_eq!(rider.ftp, Some(Watts(190)));
        assert_eq!(rider.ftp_indoors(), Some(Watts(180)));
        assert_eq!(rider.weight_kg, Some(60.5));
        assert_eq!(rider.max_heart_rate, None);
        assert_eq!(rider.power_zones, PowerZones::default());
        // Taken back.
        assert_eq!(profile.on(day(15)).ftp_indoors(), Some(Watts(190)));

        let days: Vec<_> = profile
            .series(ProfileField::Ftp)
            .map(|entry| entry.from)
            .collect();
        assert_eq!(days, [day(1), day(20)]);
    }

    #[test]
    fn a_power_zone_bound_has_a_ceiling() {
        let zones = |last| PowerZones::new([55.0, 75.0, 90.0, 105.0, 120.0, last]);
        let value = |last| zones(last).map(ProfileValue::PowerZones);
        assert!(value(1000.0).is_ok_and(|v| v.validate().is_ok()));
        assert!(value(30_000.0).is_ok_and(|v| v.validate().is_err()));
    }

    #[test]
    fn values_are_written_by_name() -> Result<(), serde_json::Error> {
        for (value, json) in [
            (ProfileValue::Ftp(190), r#"{"ftp_w":190}"#),
            (ProfileValue::IndoorFtp(None), r#"{"indoor_ftp_w":null}"#),
            (
                ProfileValue::PowerZones(PowerZones::default()),
                r#"{"power_zones":[55.0,75.0,90.0,105.0,120.0,150.0]}"#,
            ),
        ] {
            assert_eq!(serde_json::to_string(&value)?, json);
            assert_eq!(serde_json::from_str::<ProfileValue>(json)?, value);
        }
        for field in ProfileField::ALL {
            assert_eq!(serde_json::to_value(field)?, field.name());
        }
        assert!(serde_json::from_str::<ProfileValue>(r#"{"power_zones":[9,8,7,6,5,4]}"#).is_err());
        Ok(())
    }

    #[test]
    fn impossible_values_are_refused() {
        for value in [
            ProfileValue::Weight(6.0),
            ProfileValue::Weight(f64::NAN),
            ProfileValue::Ftp(19),
            ProfileValue::IndoorFtp(Some(1900)),
            ProfileValue::MaxHeartRate(60),
            ProfileValue::HeartRateZones(HeartRateZones {
                basis: ZoneBasis::Max,
                upper_percent: vec![80.0, 70.0],
            }),
        ] {
            assert!(value.validate().is_err(), "{value:?}");
        }
        assert_eq!(
            entry(date(2026, 1, 1), ProfileValue::Ftp(19))
                .validate()
                .map_err(|e| e.to_string()),
            Err("value.ftp_w: must be from 50 to 600, not 19".to_owned())
        );
    }

    #[test]
    fn heart_rate_zones_count_from_zero() {
        let zones = HeartRateZones::default();
        assert_eq!(zones.validate(), Ok(()));
        for (bpm, index) in [(100.0, 0), (116.0, 0), (118.0, 1), (170.0, 3), (190.0, 4)] {
            assert_eq!(zones.index_of(bpm, Bpm(170)), index, "{bpm}");
        }
    }
}
