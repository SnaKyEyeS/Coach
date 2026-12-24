//! What a FIT activity file says, in plain numbers.

use coach_core::course::LatLon;
use coach_record::journal::Leg;
use rustyfit::profile::{mesgdef, typedef};
use rustyfit::proto::Message;

use crate::fit::{FitReadError, decode};

/// Above this a power meter has a fault.
const MOST_WATTS: u16 = 3000;

/// Why a file is not a ride that can be taken in.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ActivityError {
    /// It cannot be read.
    #[error("the file {0}")]
    File(#[from] FitReadError),
    /// It is of another sport.
    #[error("the file is not a bicycle ride: its sport is {0}")]
    OtherSport(String),
    /// It holds nothing by the second, as one typed in by hand.
    #[error("the file has no recorded data, only totals")]
    NoRecords,
    /// Its clock is wrong, or it is several rides.
    #[error("the file goes from its first to its last record over {hours} hours: more than 48")]
    TooLong {
        /// How long.
        hours: i64,
    },
}

/// One record. The time is in seconds since the Unix epoch.
#[derive(Debug, Clone, Default)]
pub(super) struct Record {
    pub(super) at: i64,
    pub(super) power: Option<u16>,
    pub(super) heart_rate: Option<u8>,
    pub(super) cadence: Option<f32>,
    pub(super) speed: Option<f64>,
    pub(super) distance: Option<f64>,
    pub(super) altitude: Option<f64>,
    pub(super) grade: Option<f64>,
    pub(super) temperature: Option<i8>,
    pub(super) balance: Option<(f32, Leg)>,
    pub(super) position: Option<LatLon>,
}

/// The timer stood from one moment to another; the last time for good.
#[derive(Debug, Clone, Copy)]
pub(super) struct Stop {
    pub(super) from: i64,
    pub(super) to: Option<i64>,
}

/// A ride as its recorder wrote it.
#[derive(Debug, Clone, Default)]
pub(super) struct Activity {
    /// In order, at most one a second.
    pub(super) records: Vec<Record>,
    pub(super) stops: Vec<Stop>,
    /// When the timer first ran.
    pub(super) started_at: Option<i64>,
    pub(super) laps: Vec<i64>,
    /// As the recorder counted, in milliseconds.
    pub(super) timer_ms: Option<u64>,
    pub(super) elapsed_ms: Option<u64>,
    pub(super) ascent_m: Option<f64>,
    pub(super) threshold_w: Option<u16>,
    pub(super) utc_offset_s: Option<i32>,
    pub(super) recorder: Option<String>,
    pub(super) workout: Option<String>,
    pub(super) is_indoor: bool,
}

/// A value, unless it is the one that FIT keeps for "none".
macro_rules! some {
    ($value:expr, $type:ty) => {
        Some($value).filter(|value| *value != <$type>::MAX)
    };
}

fn unix(time: typedef::DateTime) -> Option<i64> {
    // Below the minimum it is the time since the device was switched on.
    time.unix_timestamp()
        .filter(|_| time.0 >= typedef::DateTime::MIN.0)
}

impl Activity {
    pub(super) fn read(bytes: &[u8]) -> Result<Self, ActivityError> {
        let messages = decode(bytes, typedef::File::ACTIVITY, "a ride")?;
        let mut activity = Self::default();
        let mut sessions = 0_u32;
        for message in &messages {
            match message.num {
                typedef::MesgNum::RECORD => activity.records.extend(record(message)),
                typedef::MesgNum::EVENT => activity.event(&mesgdef::Event::from(message)),
                typedef::MesgNum::LAP => {
                    activity
                        .laps
                        .extend(unix(mesgdef::Lap::from(message).timestamp));
                }
                typedef::MesgNum::SESSION => {
                    activity.session(&mesgdef::Session::from(message))?;
                    sessions += 1;
                }
                typedef::MesgNum::ACTIVITY => {
                    activity.local_time(&mesgdef::Activity::from(message));
                }
                typedef::MesgNum::FILE_ID => activity.file_id(&mesgdef::FileId::from(message)),
                typedef::MesgNum::DEVICE_INFO => {
                    activity.device(&mesgdef::DeviceInfo::from(message));
                }
                typedef::MesgNum::WORKOUT => {
                    activity.workout = clean(&mesgdef::Workout::from(message).wkt_name);
                }
                _ => {}
            }
        }
        // The totals of one part of a ride are not those of the whole.
        if sessions > 1 {
            (activity.timer_ms, activity.elapsed_ms, activity.ascent_m) = (None, None, None);
        }
        activity.tidy()?;
        Ok(activity)
    }

    fn event(&mut self, event: &mesgdef::Event) {
        use typedef::EventType;
        let (typedef::Event::TIMER, Some(at)) = (event.event, unix(event.timestamp)) else {
            return;
        };
        match event.event_type {
            EventType::START => {
                self.started_at.get_or_insert(at);
                if let Some(stop) = self.stops.last_mut().filter(|stop| stop.to.is_none()) {
                    stop.to = Some(at.max(stop.from));
                }
            }
            EventType::STOP
            | EventType::STOP_ALL
            | EventType::STOP_DISABLE
            | EventType::STOP_DISABLE_ALL
                // Stopped twice is stopped once.
                if self.stops.last().is_none_or(|stop| stop.to.is_some()) =>
            {
                self.stops.push(Stop { from: at, to: None });
            }
            _ => {}
        }
    }

    fn session(&mut self, session: &mesgdef::Session) -> Result<(), ActivityError> {
        use typedef::{Sport, SubSport};
        let is_ride = matches!(
            session.sport,
            Sport::CYCLING | Sport::E_BIKING | Sport::GENERIC | Sport(u8::MAX)
        ) || (session.sport == Sport::FITNESS_EQUIPMENT
            && session.sub_sport == SubSport::INDOOR_CYCLING);
        if !is_ride {
            return Err(ActivityError::OtherSport(session.sport.to_string()));
        }
        self.is_indoor = matches!(
            session.sub_sport,
            SubSport::INDOOR_CYCLING | SubSport::VIRTUAL_ACTIVITY | SubSport::SPIN
        );
        self.timer_ms = some!(session.total_timer_time, u32).map(u64::from);
        self.elapsed_ms = some!(session.total_elapsed_time, u32).map(u64::from);
        self.ascent_m = some!(session.total_ascent, u16).map(f64::from);
        self.threshold_w = some!(session.threshold_power, u16).filter(|watts| *watts > 0);
        if self.started_at.is_none() {
            self.started_at = unix(session.start_time);
        }
        Ok(())
    }

    /// The recorder's local time tells where it was, to the quarter of an hour.
    fn local_time(&mut self, activity: &mesgdef::Activity) {
        const QUARTER_S: i64 = 900;
        if activity.local_timestamp.0 == u32::MAX || unix(activity.timestamp).is_none() {
            return;
        }
        let offset = i64::from(activity.local_timestamp.0) - i64::from(activity.timestamp.0);
        if offset.abs() <= 14 * 3600 {
            let quarters = (offset as f64 / QUARTER_S as f64).round() as i64;
            self.utc_offset_s = i32::try_from(quarters * QUARTER_S).ok();
        }
    }

    fn file_id(&mut self, id: &mesgdef::FileId) {
        self.recorder = clean(&id.product_name).or_else(|| {
            let is_named = id.manufacturer.0 != u16::MAX
                && id.manufacturer != typedef::Manufacturer::DEVELOPMENT;
            let name = is_named.then(|| id.manufacturer.to_string())?;
            // "bryton" as a name.
            let mut letters = name.replace('_', " ");
            if let Some(first) = letters.get_mut(..1) {
                first.make_ascii_uppercase();
            }
            Some(letters)
        });
    }

    fn device(&mut self, device: &mesgdef::DeviceInfo) {
        if self.recorder.is_none() && device.device_index == typedef::DeviceIndex::CREATOR {
            self.recorder = clean(&device.product_name);
        }
    }

    /// Puts the records in order, one a second, without those the recorder made
    /// while its timer stood.
    fn tidy(&mut self) -> Result<(), ActivityError> {
        self.records.sort_by_key(|record| record.at);
        self.records.dedup_by(|later, kept| {
            let is_same = later.at == kept.at;
            if is_same {
                kept.complete(later);
            }
            is_same
        });
        let stops = &self.stops;
        self.records.retain(|record| {
            !stops
                .iter()
                .any(|stop| record.at > stop.from && stop.to.is_none_or(|to| record.at < to))
        });
        let (Some(first), Some(last)) = (self.records.first(), self.records.last()) else {
            return Err(ActivityError::NoRecords);
        };
        let hours = (last.at - first.at) / 3600;
        if hours >= 48 {
            return Err(ActivityError::TooLong { hours });
        }
        self.measure_distance();
        Ok(())
    }

    /// Without a distance in the file: from the positions, or from the speed.
    fn measure_distance(&mut self) {
        if self.records.iter().any(|record| record.distance.is_some()) {
            return;
        }
        let has_positions = self.records.iter().any(|record| record.position.is_some());
        let mut covered = 0.0;
        let mut last: Option<LatLon> = None;
        let mut last_at = None;
        for record in &mut self.records {
            if has_positions {
                if let Some(position) = record.position {
                    covered += last.map_or(0.0, |last| crate::route::distance(last, position));
                    last = Some(position);
                }
            } else if let Some(speed) = record.speed {
                // A pause is no riding.
                let seconds = last_at.map_or(1, |last| record.at - last).min(10);
                covered += speed * seconds as f64;
            } else {
                continue;
            }
            last_at = Some(record.at);
            record.distance = Some(covered);
        }
    }

    pub(super) fn has_power(&self) -> bool {
        self.records.iter().any(|record| record.power.is_some())
    }

    pub(super) fn has_positions(&self) -> bool {
        self.records.iter().any(|record| record.position.is_some())
    }
}

impl Record {
    /// Takes over what the other one of the same second has and this one has not.
    fn complete(&mut self, other: &Self) {
        self.power = self.power.or(other.power);
        self.heart_rate = self.heart_rate.or(other.heart_rate);
        self.cadence = self.cadence.or(other.cadence);
        self.speed = self.speed.or(other.speed);
        self.distance = self.distance.or(other.distance);
        self.altitude = self.altitude.or(other.altitude);
        self.grade = self.grade.or(other.grade);
        self.temperature = self.temperature.or(other.temperature);
        self.balance = self.balance.or(other.balance);
        self.position = self.position.or(other.position);
    }
}

fn record(message: &Message) -> Option<Record> {
    use typedef::LeftRightBalance;
    let record = mesgdef::Record::from(message);
    let degrees = |semicircles: i32| f64::from(semicircles) * (180.0 / f64::from(1_u32 << 31));
    let position = some!(record.position_lat, i32)
        .zip(some!(record.position_long, i32))
        // Zero, zero is a receiver that knows nothing.
        .filter(|position| *position != (0, 0))
        .map(|(latitude, longitude)| LatLon {
            latitude: degrees(latitude),
            longitude: degrees(longitude),
        });
    let fraction = some!(record.fractional_cadence, u8).map_or(0.0, |part| f32::from(part) / 128.0);
    let altitude = some!(record.enhanced_altitude, u32)
        .or(some!(record.altitude, u16).map(u32::from))
        .map(|altitude| f64::from(altitude) / 5.0 - 500.0);
    Some(Record {
        at: unix(record.timestamp)?,
        power: some!(record.power, u16).filter(|watts| *watts <= MOST_WATTS),
        // Zero is a strap without contact.
        heart_rate: some!(record.heart_rate, u8).filter(|bpm| *bpm > 0),
        cadence: some!(record.cadence, u8).map(|rpm| f32::from(rpm) + fraction),
        speed: some!(record.enhanced_speed, u32)
            .or(some!(record.speed, u16).map(u32::from))
            .map(|speed| f64::from(speed) / 1000.0),
        distance: some!(record.distance, u32).map(|distance| f64::from(distance) / 100.0),
        altitude: altitude.filter(|altitude| (-500.0..=9000.0).contains(altitude)),
        grade: some!(record.grade, i16).map(|grade| f64::from(grade) / 100.0),
        temperature: some!(record.temperature, i8),
        balance: some!(record.left_right_balance.0, u8).map(|balance| {
            let is_right = balance & LeftRightBalance::RIGHT.0 != 0;
            let percent = f32::from(balance & !LeftRightBalance::RIGHT.0);
            (percent, if is_right { Leg::Right } else { Leg::Unknown })
        }),
        position,
    })
}

/// A name, if it is one.
fn clean(text: &str) -> Option<String> {
    let text: String = text.chars().filter(|c| !c.is_control()).take(100).collect();
    Some(text.trim().to_owned()).filter(|text| !text.is_empty())
}
