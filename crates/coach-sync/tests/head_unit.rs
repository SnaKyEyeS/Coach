//! A ride as a Bryton head unit writes it, through the import that the app uses. The real
//! file holds the owner's positions and is not in the repository; the test with it is run
//! by hand and prints totals only:
//!
//! ```text
//! COACH_SAMPLE_FIT=/path/to/ride.fit \\
//!     cargo test -p coach-sync --test head_unit -- --ignored --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::io::Cursor;

use coach_core::model::{ProfileEntry, ProfileValue, Source};
use coach_core::problem::Validate as _;
use coach_store::imports::{ImportNote, ORIGINAL_FILE};
use coach_store::{DataDir, Store};
use coach_sync::ride::{ImportOptions, Imported, import_ride};
use embedded_io_adapters::std::FromStd;
use jiff::civil::date;
use jiff::tz::TimeZone;
use rustyfit::profile::typedef::{EventType, FitBaseType, MesgNum};
use rustyfit::profile::{lookup, mesgdef, typedef};
use rustyfit::proto::{FIT, Field, Message, Value};
use rustyfit::{Decoder, Encoder};

/// 2026-04-19, seven in the morning UTC.
const START: i64 = 1_776_582_000;
const SECONDS: i64 = 1800;

/// The fields of a record that the import reads.
const READ: [&str; 14] = [
    "timestamp",
    "position_lat",
    "position_long",
    "altitude",
    "enhanced_altitude",
    "heart_rate",
    "cadence",
    "fractional_cadence",
    "distance",
    "speed",
    "enhanced_speed",
    "power",
    "grade",
    "temperature",
];
const BALANCE: &str = "left_right_balance";
/// The messages of which it reads something.
const READ_MESSAGES: [MesgNum; 8] = [
    MesgNum::FILE_ID,
    MesgNum::DEVICE_INFO,
    MesgNum::EVENT,
    MesgNum::RECORD,
    MesgNum::LAP,
    MesgNum::SESSION,
    MesgNum::ACTIVITY,
    MesgNum::WORKOUT,
];

/// What came of a file.
struct Taken {
    timer_s: u32,
    distance_m: f64,
    average_power_w: f64,
    normalized_power_w: f64,
    average_heart_rate: f64,
    laps: usize,
    /// Seconds with a left/right balance.
    balanced_s: usize,
    recorder: Option<String>,
    /// What of the file is not read: messages and fields of records, with how many.
    unread: BTreeMap<String, usize>,
}

/// Takes a file in as the app does, prints totals, and fails if anything goes wrong.
fn take_in(bytes: &[u8]) -> Taken {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    for value in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
        let entry = ProfileEntry {
            from: date(2026, 1, 1),
            value,
            note: String::new(),
        };
        store.write(|w| w.set_profile(Source::User, entry)).unwrap();
    }
    let options = ImportOptions {
        zone: TimeZone::UTC,
        keep_overlapping: false,
        came_from: None,
    };
    let Imported::New(ride) = import_ride(&store, bytes, "ride.fit", &options).unwrap() else {
        panic!("it is known already");
    };
    let facts = &ride.data.facts;
    ride.data.validate().unwrap();
    let dir = store.ride_dir(&ride.data);
    let note = ImportNote::of(&dir).unwrap();
    assert_eq!(fs::read(dir.path().join(ORIGINAL_FILE)).unwrap(), bytes);
    let recorded = coach_record::Ride::read(&mut dir.read_journal().unwrap()).unwrap();

    let messages = Decoder::new()
        .decode(&mut &bytes[..])
        .unwrap()
        .unwrap()
        .messages;
    let session = messages
        .iter()
        .find(|message| message.num == MesgNum::SESSION);
    let session = session.map(mesgdef::Session::from).unwrap_or_default();
    let unread = unread(&messages);
    let sessions_power = Some(session.avg_power).filter(|watts| *watts != u16::MAX);
    let normalized = Some(session.normalized_power).filter(|watts| *watts != u16::MAX);
    let heart_rate = Some(session.avg_heart_rate).filter(|bpm| *bpm != u8::MAX);
    let distance = Some(session.total_distance).filter(|cm| *cm != u32::MAX);
    let distance = distance.map(|cm| f64::from(cm) / 100.0);
    let timer = Some(session.total_timer_time).filter(|ms| *ms != u32::MAX);
    let timer = timer.map(|ms| f64::from(ms) / 1000.0);
    let taken = Taken {
        timer_s: facts.timer_s,
        distance_m: facts.distance_m.unwrap_or_default(),
        average_power_w: facts.average_power_w.unwrap_or_default(),
        normalized_power_w: facts.normalized_power_w.unwrap_or_default(),
        average_heart_rate: facts.average_heart_rate.unwrap_or_default(),
        laps: recorded.laps().count(),
        balanced_s: recorded
            .seconds()
            .filter(|second| second.right_balance.is_some())
            .count(),
        recorder: note.recorder,
        unread,
    };
    println!("recorder {:?}, on {}", taken.recorder, facts.date);
    println!("                        here        as the file has it");
    println!("time ridden, s    {:>10}        {timer:?}", taken.timer_s);
    println!("time in all, s    {:>10}", facts.elapsed_s);
    println!(
        "distance, m       {:>10.0}        {distance:?}",
        taken.distance_m
    );
    println!(
        "climbed, m        {:>10.0}",
        facts.ascent_m.unwrap_or_default()
    );
    println!(
        "average power     {:>10.0}        {sessions_power:?}",
        taken.average_power_w
    );
    println!(
        "normalised power  {:>10.0}        {normalized:?}",
        taken.normalized_power_w
    );
    println!(
        "average heart r.  {:>10.0}        {heart_rate:?}",
        taken.average_heart_rate
    );
    println!(
        "average cadence   {:>10.0}",
        facts.average_cadence.unwrap_or_default()
    );
    println!("load, FTP 190 W   {:>10.0}", facts.load.unwrap_or_default());
    println!(
        "laps              {:>10}        {}",
        taken.laps, session.num_laps
    );
    println!("with a balance, s {:>10}", taken.balanced_s);
    println!("bars of its shape {:>10}", facts.shape.len());
    println!("\nin the file and not read (kept in the original):");
    for (what, count) in &taken.unread {
        println!("  {what:<50} {count:>7}");
    }
    // Its own totals and ours are of the same ride.
    for (what, ours, theirs) in [
        ("time", f64::from(taken.timer_s), timer),
        ("distance", taken.distance_m, distance),
    ] {
        if let Some(theirs) = theirs.filter(|theirs| *theirs > 0.0) {
            let off = (ours - theirs).abs() / theirs;
            assert!(off < 0.05, "{what}: {ours} here, {theirs} in the file");
        }
    }
    taken
}

/// The messages of which nothing is read, and the fields of records that are not.
fn unread(messages: &[Message]) -> BTreeMap<String, usize> {
    let mut unread = BTreeMap::new();
    let mut count = |what: String| *unread.entry(what).or_default() += 1;
    for message in messages {
        if !READ_MESSAGES.contains(&message.num) {
            count(format!("message {}", message.num));
        }
        if message.num == MesgNum::EVENT {
            let event = mesgdef::Event::from(message).event;
            if event != typedef::Event::TIMER {
                count(format!("event {event}"));
            }
        }
        if message.num == MesgNum::RECORD {
            for field in message.fields.iter().filter(|field| !field.is_expanded) {
                let known = lookup::field_reference(message.num, field.num);
                let name = known.map_or("unknown".to_owned(), |known| known.name().to_owned());
                if !READ.contains(&&*name) && name != BALANCE {
                    count(format!("record: {name} ({})", field.num));
                }
            }
            if !message.developer_fields.is_empty() {
                count("record: developer fields".to_owned());
            }
        }
    }
    unread
}

fn time(unix: i64) -> typedef::DateTime {
    typedef::DateTime::from_unix_timestamp(unix)
}

fn event(at: i64, event: typedef::Event, kind: EventType, data: u32) -> Message {
    let mut message = mesgdef::Event::new();
    message.timestamp = time(at);
    message.event = event;
    message.event_type = kind;
    message.data = data;
    message.into()
}

/// A message of the maker's own.
fn own_message(number: u16) -> Message {
    Message {
        num: MesgNum(number),
        fields: vec![Field {
            num: 0,
            base_type: FitBaseType::UINT16,
            value: Value::Uint16(number),
            is_expanded: false,
        }],
        ..Message::default()
    }
}

/// Half an hour, made up, with everything in it that the real files have: both legs, the
/// phases of the pedal stroke, electronic shifting, seven kinds of messages of the
/// maker's own, no laps, and a session that says so.
fn bryton_file() -> Vec<u8> {
    let mut id = mesgdef::FileId::new();
    id.r#type = typedef::File::ACTIVITY;
    id.manufacturer = typedef::Manufacturer::BRYTON;
    id.product = 2404;
    id.time_created = time(START);
    let mut messages = vec![id.into()];
    messages.extend((65_282..=65_288).map(own_message));
    messages.push(event(START, typedef::Event::TIMER, EventType::START, 0));
    for second in 0..=SECONDS {
        let mut record = mesgdef::Record::new();
        record.timestamp = time(START + second);
        record.power = if second % 2 == 0 { 150 } else { 170 };
        record.heart_rate = 135;
        record.cadence = 88;
        record.temperature = 14;
        record.distance = second as u32 * 700;
        record.enhanced_speed = 7000;
        record.enhanced_altitude = 2600;
        record.position_lat = 606_000_000;
        record.position_long = 43_000_000 + second as i32 * 1000;
        // 48 % by the right leg.
        record.left_right_balance =
            typedef::LeftRightBalance(typedef::LeftRightBalance::RIGHT.0 | 48);
        record.left_torque_effectiveness = 160;
        record.right_torque_effectiveness = 164;
        record.left_pedal_smoothness = 44;
        record.right_pedal_smoothness = 46;
        record.left_pco = 2;
        record.right_pco = -1;
        record.left_power_phase = Box::new([10, 140]);
        record.left_power_phase_peak = Box::new([40, 90]);
        record.right_power_phase = Box::new([12, 141]);
        record.right_power_phase_peak = Box::new([42, 91]);
        messages.push(record.into());
        if second % 120 == 60 {
            let gear = typedef::Event::REAR_GEAR_CHANGE;
            messages.push(event(START + second, gear, EventType::MARKER, 0x0B0C_0232));
        }
    }
    let end = START + SECONDS;
    messages.push(event(end, typedef::Event::TIMER, EventType::STOP_ALL, 0));
    let mut session = mesgdef::Session::new();
    session.timestamp = time(end);
    session.start_time = time(START);
    session.sport = typedef::Sport::CYCLING;
    session.total_timer_time = SECONDS as u32 * 1000;
    session.total_elapsed_time = SECONDS as u32 * 1000;
    session.total_distance = SECONDS as u32 * 700;
    session.avg_power = 160;
    session.num_laps = 0;
    messages.push(session.into());
    let mut activity = mesgdef::Activity::new();
    activity.timestamp = time(end);
    activity.num_sessions = 1;
    messages.push(activity.into());
    let mut fit = FIT {
        messages,
        ..FIT::default()
    };
    let mut file = FromStd::new(Cursor::new(Vec::new()));
    Encoder::new().encode(&mut file, &mut fit).unwrap();
    file.into_inner().into_inner()
}

#[test]
fn a_ride_of_that_shape_is_taken_in() {
    let taken = take_in(&bryton_file());
    assert_eq!(taken.timer_s, SECONDS as u32);
    assert!((taken.distance_m - 12_600.0).abs() < 10.0);
    assert!((taken.average_power_w - 160.0).abs() < 1.0);
    assert!((taken.normalized_power_w - 160.0).abs() < 1.0);
    assert_eq!(taken.average_heart_rate, 135.0);
    // Without any in the file the whole ride is one.
    assert_eq!(taken.laps, 1);
    assert!(taken.balanced_s >= SECONDS as usize - 1);
    assert_eq!(taken.recorder.as_deref(), Some("Bryton"));
    // What is not read is known, and no more is lost than that.
    let own = taken
        .unread
        .keys()
        .filter(|what| what.starts_with("message"));
    assert_eq!(own.count(), 7);
    let gears = taken
        .unread
        .iter()
        .find(|(what, _)| what.starts_with("event"));
    assert_eq!(gears.map(|(_, count)| *count), Some(15));
    let of_records = taken
        .unread
        .keys()
        .filter(|what| what.starts_with("record"));
    assert_eq!(of_records.count(), 10, "{:?}", taken.unread);
}

#[test]
#[ignore = "needs the owner's file: COACH_SAMPLE_FIT"]
fn the_owners_ride_is_taken_in() {
    let path = std::env::var_os("COACH_SAMPLE_FIT").expect("COACH_SAMPLE_FIT is not set");
    let taken = take_in(&fs::read(path).unwrap());
    assert!(taken.timer_s > 0);
}
