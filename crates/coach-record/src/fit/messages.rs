//! The messages of a ride's file.

use rustyfit::profile::{mesgdef, typedef};
use rustyfit::proto::{DeveloperField, Message, Value};

use super::scale::{
    balance, balance_100, date_time, duration, i8_of, i16_of, semicircles, u8_of, u16_of, u32_of,
};
use super::{RR_PER_MESSAGE, ids, push};
use crate::replay::{Item, Ride, Second, TimerChange};
use crate::summary::{LapSummary, RideSummary};

/// Longest device name written.
const MAX_NAME_BYTES: usize = 64;

/// Figures of a lap or of the ride that the metrics do not give.
#[derive(Default)]
struct Extras {
    speed: Vec<f64>,
    temperature: Vec<f64>,
    right_balance: Vec<f64>,
}

impl Extras {
    fn add(&mut self, second: &Second) {
        self.speed.extend(second.speed);
        self.temperature.extend(second.temperature);
        self.right_balance.extend(second.right_balance);
    }
}

fn mean(values: &[f64]) -> Option<f64> {
    (!values.is_empty()).then(|| values.iter().sum::<f64>() / values.len() as f64)
}

fn highest(values: &[f64]) -> Option<f64> {
    values.iter().copied().reduce(f64::max)
}

struct Builder<'a> {
    ride: &'a Ride,
    summary: RideSummary,
    has_power2: bool,
    sub_sport: typedef::SubSport,
    messages: Vec<Message>,
}

pub(super) fn build(ride: &Ride) -> Vec<Message> {
    let mut builder = Builder {
        ride,
        summary: ride.summary(),
        has_power2: ride.seconds().any(|second| second.power2.is_some()),
        // A ride that was somewhere, in a world or along a route, is a virtual one: platforms
        // hide the map of those that are only indoors.
        sub_sport: if ride.has_places() {
            typedef::SubSport::VIRTUAL_ACTIVITY
        } else {
            typedef::SubSport::INDOOR_CYCLING
        },
        messages: Vec::new(),
    };
    builder.preamble();
    let extras = builder.body();
    builder.session(&extras);
    builder.activity();
    builder.messages
}

impl Builder<'_> {
    fn time(&self, at: coach_core::units::Instant) -> typedef::DateTime {
        date_time(self.ride.header.unix_ms(at))
    }

    fn preamble(&mut self) {
        let start = self.time(self.ride.started_at);

        let mut file_id = mesgdef::FileId::new();
        file_id.r#type = typedef::File::ACTIVITY;
        file_id.manufacturer = typedef::Manufacturer::DEVELOPMENT;
        file_id.product = ids::PRODUCT;
        file_id.serial_number = ids::SERIAL;
        file_id.time_created = start;
        push(&mut self.messages, file_id);

        if self.has_power2 {
            let mut developer = mesgdef::DeveloperDataId::new();
            developer.application_id = ids::APPLICATION_ID.into();
            developer.manufacturer_id = typedef::Manufacturer::DEVELOPMENT;
            developer.developer_data_index = ids::DEVELOPER_INDEX;
            push(&mut self.messages, developer);

            let mut field = mesgdef::FieldDescription::new();
            field.developer_data_index = ids::DEVELOPER_INDEX;
            field.field_definition_number = ids::POWER2_FIELD;
            field.fit_base_type_id = typedef::FitBaseType::UINT16;
            field.field_name = Box::new([ids::POWER2_NAME.into()]);
            field.units = Box::new([ids::POWER2_UNITS.into()]);
            field.native_mesg_num = typedef::MesgNum::RECORD;
            push(&mut self.messages, field);
        }

        let mut creator = mesgdef::DeviceInfo::new();
        creator.timestamp = start;
        creator.device_index = typedef::DeviceIndex::CREATOR;
        creator.manufacturer = typedef::Manufacturer::DEVELOPMENT;
        creator.product = ids::PRODUCT;
        creator.serial_number = ids::SERIAL;
        push(&mut self.messages, creator);

        // Index 255 is reserved.
        for (index, device) in (1..u8::MAX).zip(&self.ride.devices) {
            let mut info = mesgdef::DeviceInfo::new();
            info.timestamp = start;
            info.device_index = typedef::DeviceIndex(index);
            info.source_type = typedef::SourceType::BLUETOOTH_LOW_ENERGY;
            if let Some(name) = device.name.as_deref().and_then(clean_name) {
                info.product_name = name.into();
            }
            push(&mut self.messages, info);
        }
    }

    /// Returns the figures of the whole ride that the session message needs.
    fn body(&mut self) -> Extras {
        let mut ride_extras = Extras::default();
        let mut lap_extras = Extras::default();
        let mut lap_index = 0;
        for item in &self.ride.items {
            match item {
                Item::Timer(at, change) => {
                    let mut event = mesgdef::Event::new();
                    event.timestamp = self.time(*at);
                    event.event = typedef::Event::TIMER;
                    event.event_type = match change {
                        TimerChange::Start => typedef::EventType::START,
                        TimerChange::Stop => typedef::EventType::STOP,
                        TimerChange::End => typedef::EventType::STOP_ALL,
                    };
                    push(&mut self.messages, event);
                }
                Item::Second(second) => {
                    ride_extras.add(second);
                    lap_extras.add(second);
                    let record = self.record(second);
                    push(&mut self.messages, record);
                }
                Item::Rr(ms) => {
                    // What does not fit the field (65.534 s) is no heart beat.
                    let seconds: Vec<u16> = ms
                        .iter()
                        .filter(|&&ms| ms >= 1.0 && ms < f32::from(u16::MAX))
                        .map(|&ms| u16_of(f64::from(ms)))
                        .collect();
                    for chunk in seconds.chunks(RR_PER_MESSAGE) {
                        let mut hrv = mesgdef::Hrv::new();
                        hrv.time = chunk.into();
                        push(&mut self.messages, hrv);
                    }
                }
                Item::Lap(_) => {
                    if let Some(lap) = self.summary.laps.get(lap_index) {
                        let extras = core::mem::take(&mut lap_extras);
                        let message = self.lap(lap_index, lap, &extras);
                        push(&mut self.messages, message);
                    }
                    lap_index += 1;
                }
            }
        }
        ride_extras
    }

    fn record(&self, second: &Second) -> Message {
        let mut record = mesgdef::Record::new();
        record.timestamp = self.time(second.at);
        if let Some(watts) = second.power {
            record.power = u16_of(watts);
        }
        if let Some(bpm) = second.heart_rate {
            record.heart_rate = u8_of(bpm);
        }
        if let Some(rpm) = second.cadence {
            record.cadence = u8_of(rpm);
        }
        if let Some(speed) = second.speed {
            record.speed = u16_of(speed * 1000.0);
            record.enhanced_speed = u32_of(speed * 1000.0);
        }
        if let Some(distance) = second.distance_m {
            record.distance = u32_of(distance * 100.0);
        }
        if let Some(celsius) = second.temperature {
            record.temperature = i8_of(celsius);
        }
        if let Some(right) = second.right_balance {
            record.left_right_balance = balance(right);
        }
        if let Some(position) = second.position {
            let altitude = (position.altitude_m + 500.0) * 5.0;
            record.altitude = u16_of(altitude);
            record.enhanced_altitude = u32_of(altitude);
            record.grade = i16_of(f64::from(position.gradient_pct) * 100.0);
            if let (Some(lat), Some(lon)) = (position.lat, position.lon) {
                record.position_lat = semicircles(lat);
                record.position_long = semicircles(lon);
            }
        }
        if let Some(watts) = second.power2 {
            record.developer_fields = vec![DeveloperField {
                num: ids::POWER2_FIELD,
                developer_data_index: ids::DEVELOPER_INDEX,
                value: Value::Uint16(u16_of(watts)),
            }];
        }
        record.into()
    }

    fn lap(&self, index: usize, lap: &LapSummary, extras: &Extras) -> mesgdef::Lap {
        let metrics = &lap.metrics;
        let is_last = index + 1 == self.summary.laps.len();
        let mut message = mesgdef::Lap::new();
        message.message_index = typedef::MessageIndex(u16_of(index as f64));
        message.timestamp = self.time(lap.span.ended_at);
        message.start_time = self.time(lap.span.started_at);
        message.event = typedef::Event::LAP;
        message.event_type = typedef::EventType::STOP;
        message.lap_trigger = if is_last {
            typedef::LapTrigger::SESSION_END
        } else {
            typedef::LapTrigger::MANUAL
        };
        message.sport = typedef::Sport::CYCLING;
        message.sub_sport = self.sub_sport;
        if let Some(step) = lap.span.step
            && self.ride.header.workout.is_some()
        {
            message.wkt_step_index = typedef::MessageIndex(u16_of(step as f64));
        }
        message.total_elapsed_time = duration(lap.span.elapsed);
        message.total_timer_time = duration(lap.span.timer);
        if let Some(distance) = lap.distance_m {
            message.total_distance = u32_of(distance * 100.0);
        }
        if let Some(ascent) = lap.ascent_m {
            message.total_ascent = u16_of(ascent);
        }
        if let Some(watts) = metrics.average_power {
            message.avg_power = u16_of(watts);
            message.total_work = u32_of(metrics.work_kj * 1000.0);
        }
        if let Some(watts) = metrics.max_power {
            message.max_power = u16_of(watts);
        }
        if let Some(watts) = metrics.normalized_power {
            message.normalized_power = u16_of(watts);
        }
        if let Some(bpm) = metrics.average_heart_rate {
            message.avg_heart_rate = u8_of(bpm);
        }
        if let Some(bpm) = metrics.max_heart_rate {
            message.max_heart_rate = u8_of(bpm);
        }
        if let Some(rpm) = metrics.average_cadence {
            message.avg_cadence = u8_of(rpm);
        }
        if let Some(rpm) = metrics.max_cadence {
            message.max_cadence = u8_of(rpm);
        }
        if let Some(speed) = mean(&extras.speed) {
            message.avg_speed = u16_of(speed * 1000.0);
        }
        if let Some(speed) = highest(&extras.speed) {
            message.max_speed = u16_of(speed * 1000.0);
        }
        if let Some(right) = mean(&extras.right_balance) {
            message.left_right_balance = balance_100(right);
        }
        message
    }

    fn session(&mut self, extras: &Extras) {
        let summary = &self.summary;
        let metrics = &summary.totals;
        let mut session = mesgdef::Session::new();
        session.message_index = typedef::MessageIndex(0);
        session.timestamp = self.time(self.ride.ended_at);
        session.start_time = self.time(self.ride.started_at);
        session.event = typedef::Event::SESSION;
        session.event_type = typedef::EventType::STOP;
        session.trigger = typedef::SessionTrigger::ACTIVITY_END;
        session.sport = typedef::Sport::CYCLING;
        session.sub_sport = self.sub_sport;
        session.total_elapsed_time = duration(summary.elapsed);
        session.total_timer_time = duration(summary.timer);
        session.first_lap_index = 0;
        session.num_laps = u16_of(summary.laps.len() as f64);
        if let Some(ftp) = self.ride.ftp() {
            session.threshold_power = u16_of(f64::from(ftp));
        }
        if let Some(distance) = summary.distance_m {
            session.total_distance = u32_of(distance * 100.0);
            let seconds = summary.timer.as_secs_f64();
            if seconds > 0.0 {
                session.avg_speed = u16_of(distance / seconds * 1000.0);
            }
        }
        if let Some(speed) = highest(&extras.speed) {
            session.max_speed = u16_of(speed * 1000.0);
        }
        if let Some(ascent) = summary.ascent_m {
            session.total_ascent = u16_of(ascent);
        }
        if let Some(watts) = metrics.average_power {
            session.avg_power = u16_of(watts);
            session.total_work = u32_of(metrics.work_kj * 1000.0);
        }
        if let Some(watts) = metrics.max_power {
            session.max_power = u16_of(watts);
        }
        if let Some(watts) = metrics.normalized_power {
            session.normalized_power = u16_of(watts);
        }
        if let Some(factor) = metrics.intensity_factor {
            session.intensity_factor = u16_of(factor * 1000.0);
        }
        if let Some(load) = metrics.load {
            session.training_stress_score = u16_of(load * 10.0);
        }
        if let Some(bpm) = metrics.average_heart_rate {
            session.avg_heart_rate = u8_of(bpm);
        }
        if let Some(bpm) = metrics.max_heart_rate {
            session.max_heart_rate = u8_of(bpm);
        }
        if let Some(bpm) = metrics.min_heart_rate {
            session.min_heart_rate = u8_of(bpm);
        }
        if let Some(rpm) = metrics.average_cadence {
            session.avg_cadence = u8_of(rpm);
        }
        if let Some(rpm) = metrics.max_cadence {
            session.max_cadence = u8_of(rpm);
        }
        if let Some(celsius) = mean(&extras.temperature) {
            session.avg_temperature = i8_of(celsius);
        }
        if let Some(celsius) = highest(&extras.temperature) {
            session.max_temperature = i8_of(celsius);
        }
        if let Some(right) = mean(&extras.right_balance) {
            session.left_right_balance = balance_100(right);
        }
        push(&mut self.messages, session);
    }

    fn activity(&mut self) {
        let end = self.ride.ended_at;
        let mut activity = mesgdef::Activity::new();
        activity.timestamp = self.time(end);
        activity.total_timer_time = duration(self.summary.timer);
        activity.num_sessions = 1;
        activity.r#type = typedef::Activity::MANUAL;
        activity.event = typedef::Event::ACTIVITY;
        activity.event_type = typedef::EventType::STOP;
        if let Some(offset) = self.ride.header.utc_offset_s {
            let local = i64::from(activity.timestamp.0) + i64::from(offset);
            if let Ok(local) = u32::try_from(local) {
                activity.local_timestamp = typedef::LocalDateTime(local);
            }
        }
        push(&mut self.messages, activity);
    }
}

/// A name the file can hold: no NUL, not too long.
fn clean_name(name: &str) -> Option<String> {
    let mut clean = String::new();
    for c in name.chars().filter(|&c| c != '\0') {
        if clean.len() + c.len_utf8() > MAX_NAME_BYTES {
            break;
        }
        clean.push(c);
    }
    (!clean.is_empty()).then_some(clean)
}
