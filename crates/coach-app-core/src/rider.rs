//! The rider: his figures with their history, his zones, his bicycle.

use std::sync::Arc;

use coach_core::metrics::PowerZones;
use coach_core::model::settings::{FTP_TEST, VIRTUAL_GEARS};
use coach_core::model::{
    Bike, Id, PlannedSession, PlannedTest, ProfileEntry, ProfileField, ProfileValue, Record,
    RiderOn, SessionStatus, Sex, Source, ZoneBasis,
};
use coach_core::units::{Bpm, Watts};
use coach_store::Reader;
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::command::Command;
use crate::error::Result;
use crate::ftp_test::{self, FtpProtocol, PastTest, TestOffer};
use crate::offer::{Action, Offer};
use crate::prepare::{self, RideChoice};
use crate::reply::{Reply, Watch};
use crate::view::format::{day, day_of_year};
use crate::view::strip::ZoneNumber;

const POWER_ZONE_NAMES: [&str; 7] = [
    "Recovery",
    "Endurance",
    "Tempo",
    "Threshold",
    "VO2 max",
    "Anaerobic",
    "Sprint",
];
/// Names of Coggan's five heart-rate zones; another number of zones has none.
const HEART_RATE_ZONE_NAMES: [&str; 5] = ["Recovery", "Endurance", "Tempo", "Threshold", "VO2 max"];

/// The rider.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RiderState {
    /// Each figure with its history.
    pub figures: Arc<[Figure]>,
    /// FTP over body mass, if both are known.
    pub watts_per_kg: Option<f64>,
    /// That in words: "3.2 W/kg".
    pub watts_per_kg_text: Option<String>,
    /// The power zones in watts; none without an FTP.
    pub power_zones: Arc<[ZoneRange]>,
    /// The heart-rate zones in bpm; none without the heart rate they rest on.
    pub heart_rate_zones: Arc<[ZoneRange]>,
    /// The heart rate they rest on, while it is not known and there are none.
    pub heart_rate_zones_missing: Option<ZoneBasis>,
    /// That in words, with what to do.
    pub heart_rate_zones_missing_text: Option<String>,
    /// Every change of every figure, the latest first.
    pub history: Arc<[HistoryLine]>,
    /// The bicycle that gives speed and distance. Until the rider has set one it is the
    /// plain road bicycle that is assumed: changing a figure of it and giving it back
    /// ([`App::set_bike`]) makes it his.
    pub bike: Option<Bike>,
    /// Whether that is only assumed.
    pub bike_is_assumed: bool,
    /// Since when the FTP holds, and when it is tested next: "Set on Mon 7 Dec 2026. Next test
    /// planned Thu 31 Dec." None without an FTP.
    pub ftp_text: Option<String>,
    /// The way to the page of the FTP tests: to the one he prefers.
    pub test_offer: Option<Offer>,
    /// The next FTP test in the calendar.
    pub next_test: Option<NextTest>,
    /// The FTP tests there are, and which of them can be ridden.
    pub tests: Arc<[TestOffer]>,
    /// The tests that were ridden, the latest first. Old: read
    /// [`TestPage::past_tests`](crate::prepare::TestPage::past_tests).
    pub past_tests: Arc<[PastTest]>,
}

impl RiderState {
    /// The value of a figure today.
    #[must_use]
    pub fn value(&self, field: ProfileField) -> Option<&ProfileValue> {
        let figure = self.figures.iter().find(|figure| figure.field == field)?;
        Some(&figure.current.as_ref()?.value)
    }
}

/// A change of a figure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct HistoryLine {
    /// Which it is, to take it out.
    pub id: Id<ProfileEntry>,
    /// The day it holds from, its value, where it comes from.
    pub entry: ProfileEntry,
    /// It in words: "FTP set to 190 W".
    pub text: String,
    /// Which figure it is of.
    pub field: ProfileField,
    /// The day it holds from.
    pub from_date: Date,
    /// That in words: "Tue 22 Dec 2026".
    pub from_text: String,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// The next FTP test.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NextTest {
    /// The session.
    pub session: Id<PlannedSession>,
    /// Its day.
    pub date: Date,
    /// That in words: "Thu 31 Dec".
    pub day: String,
    /// The same.
    pub date_text: String,
    /// What can be done with it.
    pub offers: Vec<Offer>,
}

/// One figure of the profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Figure {
    /// Which.
    pub field: ProfileField,
    /// Its name on the screen.
    pub name: String,
    /// Its unit; empty if it has none.
    pub unit: String,
    /// Its value today, and since when. None if it is not set.
    pub current: Option<ProfileEntry>,
    /// Its value today, if it is one number; none if it is not set.
    pub value: Option<f64>,
    /// Its value in words, whatever it is: "190 W". None if it is not set.
    pub value_text: Option<String>,
    /// The day it holds from.
    pub from_date: Option<Date>,
    /// That in words: "Tue 22 Dec 2026".
    pub from_text: Option<String>,
}

/// A value that is one number.
fn number(value: &ProfileValue) -> Option<f64> {
    match value {
        ProfileValue::Weight(kg) => Some(*kg),
        ProfileValue::Height(cm) => Some(*cm),
        ProfileValue::BirthYear(year) => Some(f64::from(*year)),
        ProfileValue::Ftp(watts) | ProfileValue::IndoorFtp(Some(watts)) => Some(f64::from(*watts)),
        ProfileValue::MaxHeartRate(bpm)
        | ProfileValue::ThresholdHeartRate(bpm)
        | ProfileValue::RestingHeartRate(bpm) => Some(f64::from(*bpm)),
        ProfileValue::Sex(_)
        | ProfileValue::IndoorFtp(None)
        | ProfileValue::PowerZones(_)
        | ProfileValue::HeartRateZones(_) => None,
    }
}

/// A value and its unit in words.
fn in_words(value: &ProfileValue) -> String {
    let (value, unit) = value_text(value);
    format!("{value} {unit}").trim_end().to_owned()
}

/// A zone and what it covers. The bounds belong to it; the first zone begins at 0,
/// the last has no end.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ZoneRange {
    /// Its number, from 1.
    pub zone: ZoneNumber,
    /// Its name; empty if it has none.
    pub name: String,
    /// Lowest whole value.
    pub low: u16,
    /// Highest whole value.
    pub high: Option<u16>,
    /// The bounds in words: "under 106 W", "106–143 W", "over 285 W".
    pub text: String,
}

/// What a figure is called on the screen.
#[must_use]
pub fn field_name(field: ProfileField) -> &'static str {
    match field {
        ProfileField::Weight => "Weight",
        ProfileField::Height => "Height",
        ProfileField::BirthYear => "Birth year",
        ProfileField::Sex => "Sex",
        ProfileField::Ftp => "FTP",
        ProfileField::IndoorFtp => "FTP indoors",
        ProfileField::MaxHeartRate => "Maximum heart rate",
        ProfileField::ThresholdHeartRate => "Threshold heart rate",
        ProfileField::RestingHeartRate => "Resting heart rate",
        ProfileField::PowerZones => "Power zones",
        ProfileField::HeartRateZones => "Heart-rate zones",
    }
}

/// The unit of a figure that is one number.
fn field_unit(field: ProfileField) -> &'static str {
    match field {
        ProfileField::Weight => "kg",
        ProfileField::Height => "cm",
        ProfileField::Ftp | ProfileField::IndoorFtp => "W",
        ProfileField::MaxHeartRate
        | ProfileField::ThresholdHeartRate
        | ProfileField::RestingHeartRate => "bpm",
        ProfileField::BirthYear
        | ProfileField::Sex
        | ProfileField::PowerZones
        | ProfileField::HeartRateZones => "",
    }
}

fn history_text(entry: &ProfileEntry) -> String {
    let (value, unit) = value_text(&entry.value);
    let text = format!("{} set to {value} {unit}", field_name(entry.value.field()));
    text.trim_end().to_owned()
}

/// A value as text and its unit; the unit may be empty.
#[must_use]
pub fn value_text(value: &ProfileValue) -> (String, &'static str) {
    let bounds = |bounds: &[f64]| {
        let bounds: Vec<String> = bounds.iter().map(ToString::to_string).collect();
        bounds.join(" / ")
    };
    match value {
        ProfileValue::Weight(kg) => (kg.to_string(), "kg"),
        ProfileValue::Height(cm) => (cm.to_string(), "cm"),
        ProfileValue::BirthYear(year) => (year.to_string(), ""),
        ProfileValue::Sex(Sex::Female) => ("female".to_owned(), ""),
        ProfileValue::Sex(Sex::Male) => ("male".to_owned(), ""),
        ProfileValue::Ftp(watts) | ProfileValue::IndoorFtp(Some(watts)) => (watts.to_string(), "W"),
        ProfileValue::IndoorFtp(None) => ("as outdoors".to_owned(), ""),
        ProfileValue::MaxHeartRate(bpm)
        | ProfileValue::ThresholdHeartRate(bpm)
        | ProfileValue::RestingHeartRate(bpm) => (bpm.to_string(), "bpm"),
        ProfileValue::PowerZones(zones) => (bounds(&zones.upper_percent()), "% of FTP"),
        ProfileValue::HeartRateZones(zones) => (
            bounds(&zones.upper_percent),
            match zones.basis {
                ZoneBasis::Threshold => "% of threshold",
                ZoneBasis::Max => "% of maximum",
            },
        ),
    }
}

/// The power zones in watts.
pub(crate) fn power_zone_ranges(zones: &PowerZones, ftp: Watts) -> Vec<ZoneRange> {
    let is_in = |zone: usize, watts: u16| zones.index_of(f64::from(watts), ftp) <= zone;
    ranges(
        &zones.upper_percent(),
        ftp.as_f64(),
        is_in,
        &POWER_ZONE_NAMES,
        "W",
    )
}

/// The heart rate a rider's zones are a share of, if it is known.
pub(crate) fn zone_reference(rider: &RiderOn) -> Option<Bpm> {
    match rider.heart_rate_zones.basis {
        ZoneBasis::Threshold => rider.threshold_heart_rate,
        ZoneBasis::Max => rider.max_heart_rate,
    }
}

/// The heart rate the rider's zones rest on, if he has not set it.
fn missing_heart_rate(rider: &RiderOn) -> Option<ZoneBasis> {
    let basis = rider.heart_rate_zones.basis;
    zone_reference(rider).is_none().then_some(basis)
}

fn set_the_heart_rate(basis: ZoneBasis) -> String {
    let which = match basis {
        ZoneBasis::Threshold => "threshold",
        ZoneBasis::Max => "maximum",
    };
    format!("Set your {which} heart rate to see your heart-rate zones.")
}

pub(crate) fn heart_rate_zone_ranges(rider: &RiderOn) -> Vec<ZoneRange> {
    let Some(reference) = zone_reference(rider) else {
        return Vec::new();
    };
    let zones = &rider.heart_rate_zones;
    let is_in = |zone: usize, bpm: u16| zones.index_of(f64::from(bpm), reference) <= zone;
    let names: &[&'static str] = if zones.upper_percent.len() + 1 == HEART_RATE_ZONE_NAMES.len() {
        &HEART_RATE_ZONE_NAMES
    } else {
        &[]
    };
    ranges(
        &zones.upper_percent,
        f64::from(reference.0),
        is_in,
        names,
        "bpm",
    )
}

/// `is_in` says whether a value belongs to a zone (from 0) or a lower one: the
/// bounds shown are those that are used, whatever the rounding.
fn ranges(
    upper_percent: &[f64],
    reference: f64,
    is_in: impl Fn(usize, u16) -> bool,
    names: &[&'static str],
    unit: &str,
) -> Vec<ZoneRange> {
    let mut low = 0;
    (0..=upper_percent.len())
        .map(|index| {
            let high = upper_percent.get(index).map(|percent| {
                // Within a value or two of the exact bound.
                let mut high = ((percent / 100.0 * reference).round() as u16).saturating_add(2);
                while high > low && !is_in(index, high) {
                    high -= 1;
                }
                high
            });
            let range = ZoneRange {
                zone: index as ZoneNumber + 1,
                name: names.get(index).copied().unwrap_or_default().to_owned(),
                low,
                high,
                text: match high {
                    Some(high) if low == 0 => format!("under {} {unit}", high.saturating_add(1)),
                    Some(high) => format!("{low}–{high} {unit}"),
                    None => format!("over {} {unit}", low.saturating_sub(1)),
                },
            };
            low = high.map_or(low, |high| high.saturating_add(1));
            range
        })
        .collect()
}

/// The bicycle to use: the one chosen, or the only one there is.
pub(crate) fn default_bike(reader: &Reader<'_>) -> Result<Option<Record<Bike>>> {
    let bikes = reader.all::<Bike>()?;
    let chosen = bikes.iter().find(|bike| bike.data.is_default).cloned();
    Ok(chosen.or_else(|| bikes.into_iter().next()))
}

/// What speed and distance are computed with as long as no bicycle is stored: the figures
/// the speed model assumes by itself.
pub(crate) fn assumed_bike() -> Bike {
    Bike::road("Road bike")
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<RiderState> {
    let today = core.today();
    as_of(core, reader, today)
}

/// The rider as he was, or will be, on a day.
pub(crate) fn as_of(core: &Core, reader: &Reader<'_>, today: Date) -> Result<RiderState> {
    let rider = core.rider(reader)?;
    let mut history = reader.all::<ProfileEntry>()?;
    history.sort_by_key(|record| (record.data.from, record.updated_at));
    history.reverse();
    let on = rider.profile.on(today);
    let figures = ProfileField::ALL
        .iter()
        .map(|&field| {
            let series = rider.profile.series(field);
            let current = series.take_while(|entry| entry.from <= today).last();
            Figure {
                field,
                name: field_name(field).to_owned(),
                unit: field_unit(field).to_owned(),
                value: current.and_then(|entry| number(&entry.value)),
                value_text: current.map(|entry| in_words(&entry.value)),
                from_date: current.map(|entry| entry.from),
                from_text: current.map(|entry| day_of_year(entry.from)),
                current: current.cloned(),
            }
        })
        .collect();
    let next_test = next_test(reader, today)?;
    let ftp = on.ftp_indoors();
    let entries = rider.profile.series(ProfileField::Ftp);
    let since = entries.take_while(|entry| entry.from <= today).last();
    let ftp_text = since.map(|entry| {
        let next = next_test.as_ref();
        let next = next.map(|test| format!(" Next test planned {}.", day(test.data.date)));
        format!(
            "Set on {}.{}",
            day_of_year(entry.from),
            next.unwrap_or_default()
        )
    });
    let bike = default_bike(reader)?;
    let watts_per_kg = ftp.zip(on.weight_kg).map(|(ftp, kg)| ftp.as_f64() / kg);
    Ok(RiderState {
        figures,
        watts_per_kg,
        watts_per_kg_text: watts_per_kg.map(|share| format!("{share:.1} W/kg")),
        power_zones: ftp
            .map(|ftp| power_zone_ranges(&on.power_zones, ftp))
            .unwrap_or_default()
            .into(),
        heart_rate_zones: heart_rate_zone_ranges(&on).into(),
        heart_rate_zones_missing: missing_heart_rate(&on),
        heart_rate_zones_missing_text: missing_heart_rate(&on).map(set_the_heart_rate),
        history: history
            .into_iter()
            .map(|record| HistoryLine {
                id: record.id,
                text: history_text(&record.data),
                field: record.data.value.field(),
                from_date: record.data.from,
                from_text: day_of_year(record.data.from),
                offers: vec![
                    Offer::new(
                        Action::Delete,
                        "Take out",
                        Command::RemoveFigure { id: record.id },
                    )
                    .asking(format!(
                        "Remove \"{}\" of {} from history? The previous value applies again.",
                        history_text(&record.data),
                        day_of_year(record.data.from)
                    )),
                ],
                entry: record.data,
            })
            .collect(),
        bike_is_assumed: bike.is_none(),
        bike: Some(bike.map_or_else(assumed_bike, |bike| bike.data)),
        ftp_text,
        test_offer: Some(prepare::ftp::way(FtpProtocol::from_setting(
            &reader.setting(&FTP_TEST)?,
        ))),
        next_test: next_test.map(|session| NextTest {
            session: session.id,
            date: session.data.date,
            day: day(session.data.date),
            date_text: day(session.data.date),
            offers: vec![Offer::new(
                Action::Ride,
                "Ride it",
                Command::Choose {
                    ride: RideChoice::Session(session.id),
                    place: None,
                },
            )],
        }),
        tests: ftp_test::offers(reader.setting(&VIRTUAL_GEARS)?).into(),
        past_tests: ftp_test::past(core, reader, today)?.into(),
    })
}

/// The next FTP test in the calendar.
fn next_test(reader: &Reader<'_>, today: Date) -> Result<Option<Record<PlannedSession>>> {
    let sessions = reader.sessions_between(today, today.saturating_add(1.year()))?;
    Ok(sessions
        .into_iter()
        .find(|session| session.data.status == SessionStatus::Planned && is_test(&session.data)))
}

/// Where he stands before a test: "Planned for Thu 31 Dec · FTP 190 W, set on Mon 7 Dec 2026".
pub(crate) fn test_text(core: &Core, reader: &Reader<'_>) -> Result<String> {
    let today = core.today();
    let planned =
        next_test(reader, today)?.map(|session| format!("Planned for {}", day(session.data.date)));
    let rider = core.rider(reader)?;
    let entries = rider.profile.series(ProfileField::Ftp);
    let since = entries.take_while(|entry| entry.from <= today).last();
    let ftp = since.map_or_else(
        || "Your FTP is not set".to_owned(),
        |entry| {
            let set_on = day_of_year(entry.from);
            format!("FTP {}, set on {set_on}", in_words(&entry.value))
        },
    );
    let parts: Vec<String> = planned.into_iter().chain([ftp]).collect();
    Ok(parts.join(" · "))
}

/// Whether a session is an FTP test: it says so, or its workout is one.
fn is_test(session: &PlannedSession) -> bool {
    match &session.workout {
        Some(planned) => FtpProtocol::of(&planned.workout).is_some(),
        None => session.test == Some(PlannedTest::Ftp),
    }
}

/// Changes the bicycle that is used, or makes the assumed one the rider's with the change.
pub(crate) fn change_bike(core: &Core, change: impl FnOnce(&mut Bike)) -> Result<()> {
    let known = core.store.read(|reader| Ok(default_bike(reader)))??;
    let (id, mut bike) = match known {
        Some(known) => (Some(known.id), known.data),
        None => (None, assumed_bike()),
    };
    change(&mut bike);
    bike.is_default = true;
    core.store.write(|writer| match id {
        Some(id) => writer.update(id, bike, None),
        None => writer.insert(Source::User, bike),
    })?;
    Ok(())
}

impl App {
    /// The rider.
    #[must_use]
    pub fn rider(&self) -> Watch<RiderState> {
        self.core().states.rider.watch()
    }

    /// Gives a figure a value from a day on; today, if none is given. Rides before
    /// that day keep the value they had.
    pub fn set_figure(&self, value: ProfileValue, from: Option<Date>) -> Reply<()> {
        self.submit(move |core| {
            let entry = ProfileEntry {
                from: from.unwrap_or_else(|| core.today()),
                value,
                note: String::new(),
            };
            core.store
                .write(|writer| writer.set_profile(Source::User, entry))?;
            Ok(())
        })
    }

    /// Takes a value out of the history, as if it had never been set.
    pub fn remove_figure(&self, id: Id<ProfileEntry>) -> Reply<()> {
        self.submit(move |core| Ok(core.store.write(|writer| writer.delete(id))?))
    }

    /// Changes the bicycle that speed and distance are computed for, or makes one.
    pub fn set_bike(&self, bike: Bike) -> Reply<()> {
        self.submit(move |core| change_bike(core, |known| *known = bike))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zones_are_told_in_whole_values_without_holes() {
        // Those of the mock-up, at an FTP of 190 W.
        let zones = power_zone_ranges(&PowerZones::default(), Watts(190));
        let bounds: Vec<_> = zones.iter().map(|zone| (zone.low, zone.high)).collect();
        for (zone, watts) in (0..).zip([0, 106, 144, 172, 201, 229, 286]) {
            assert_eq!(bounds[zone].0, watts, "{bounds:?}");
        }
        assert_eq!(bounds[6].1, None);
        assert_eq!(zones[3].name, "Threshold");
        let told = [0, 1, 6].map(|zone: usize| &*zones[zone].text);
        assert_eq!(told, ["under 106 W", "106–143 W", "over 285 W"]);
        for watts in 0..400_u16 {
            let zone = PowerZones::default().index_of(f64::from(watts), Watts(190));
            let range = &zones[zone];
            assert!(
                range.low <= watts && range.high.is_none_or(|high| watts <= high),
                "{watts}"
            );
        }
        let rider = RiderOn {
            threshold_heart_rate: Some(Bpm(180)),
            ..RiderOn::default()
        };
        let zones = heart_rate_zone_ranges(&rider);
        assert_eq!(zones.len(), 5);
        assert_eq!(zones[0].high, Some(123));
        assert!(heart_rate_zone_ranges(&RiderOn::default()).is_empty());
    }

    /// A bound that was stored before there was a ceiling is shown, not fallen over.
    #[test]
    #[allow(clippy::unwrap_used)]
    fn a_huge_stored_power_zone_does_not_overflow() {
        let zones = PowerZones::new([55.0, 75.0, 90.0, 105.0, 120.0, 100_000.0]).unwrap();
        let ranges = power_zone_ranges(&zones, Watts(250));
        assert_eq!(ranges[6].low, u16::MAX);
    }
}
