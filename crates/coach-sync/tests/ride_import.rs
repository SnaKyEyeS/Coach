//! Rides from FIT files: the app's own, and ones made here as others write them.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::io::Cursor;

use coach_core::model::{ProfileEntry, ProfileValue, Record, Ride, RideFacts, RideOrigin, Source};
use coach_core::units::Instant;
use coach_record::journal::{
    Athlete, Body, Entry, FinishCause, Header, PauseCause, PositionRecord, TravelRecord,
};
use coach_record::recover::finalise;
use coach_record::store::RideDir;
use coach_store::imports::{ImportNote, NOTE_FILE, ORIGINAL_FILE};
use coach_store::{DataDir, Reindex, Store};
use coach_sync::ride::{ImportError, ImportOptions, Imported, Twin, import_ride};
use embedded_io_adapters::std::FromStd;
use jiff::civil::date;
use jiff::tz::TimeZone;
use rustyfit::Encoder;
use rustyfit::profile::{mesgdef, typedef};
use rustyfit::proto::{FIT, Message};
use tempfile::TempDir;

/// 2026-12-20, nine in the morning UTC.
const START: i64 = 1_797_757_200;

struct Bench {
    store: Store,
    _root: TempDir,
}

/// A store whose rider has an FTP of 200 W and weighs 60 kg.
fn bench() -> Bench {
    let bench = empty();
    let values = [ProfileValue::Ftp(200), ProfileValue::Weight(60.0)];
    for value in values {
        let entry = ProfileEntry {
            from: date(2026, 1, 1),
            value,
            note: String::new(),
        };
        bench
            .store
            .write(|w| w.set_profile(Source::User, entry))
            .unwrap();
    }
    bench
}

fn empty() -> Bench {
    let root = tempfile::tempdir().unwrap();
    Bench {
        store: Store::open(DataDir::at(root.path())).unwrap(),
        _root: root,
    }
}

fn options() -> ImportOptions {
    ImportOptions {
        zone: TimeZone::UTC,
        keep_overlapping: false,
    }
}

fn import(store: &Store, bytes: &[u8]) -> Record<Ride> {
    match import_ride(store, bytes, "ride.fit", &options()).unwrap() {
        Imported::New(record) => *record,
        known => panic!("{known:?}"),
    }
}

/// How the course of an app ride goes, if it has one.
#[derive(Clone, Copy, PartialEq)]
enum Road {
    Flat,
    Hills,
}

/// A ride as the app records it: two pauses that begin and end within a second,
/// power that is no whole number, a strap that drops out for 20 s.
fn app_ride(store: &Store, road: Road) -> RideDir {
    let athlete = Athlete {
        ftp_w: 200,
        weight_kg: Some(60.0),
    };
    let mut header = Header::new("test", "2026-12-20T09:00:00.4Z".parse().unwrap(), athlete);
    header.utc_offset_s = Some(3600);
    let (dir, mut writer) = store.ride_store().create(&header).unwrap();
    let mut put = |at: u64, body: Body| writer.append(&Entry::new(Instant(at), body)).unwrap();
    put(0, Body::Start);
    let mut distance = 0.0;
    let mut at = 0;
    for second in 0_u64..1800 {
        if second == 600 || second == 1200 {
            put(
                at + 300,
                Body::Pause {
                    reason: PauseCause::User,
                },
            );
            at += 47_700;
            put(at, Body::Resume);
        }
        let watts = 150 + (second * 37 % 120) as i16;
        put(at + 200, Body::Power { src: 1, w: watts });
        put(
            at + 700,
            Body::Power {
                src: 1,
                w: watts + (second % 2) as i16,
            },
        );
        put(at + 400, Body::Cadence { src: 1, rpm: 88.0 });
        if !(900..920).contains(&second) {
            put(
                at + 500,
                Body::HeartRate {
                    src: 2,
                    bpm: 120 + (second / 60) as u16,
                },
            );
        }
        distance += 8.0;
        put(
            at + 900,
            match road {
                Road::Flat => Body::Travel(TravelRecord {
                    distance_m: distance,
                    speed_mps: 8.0,
                }),
                Road::Hills => Body::Position(PositionRecord {
                    distance_m: distance,
                    altitude_m: 100.0 + 40.0 * (distance / 700.0).sin(),
                    gradient_pct: 2.0,
                    lat: Some(50.8),
                    lon: Some(3.6 + distance / 70_000.0),
                    speed_mps: Some(8.0),
                }),
            },
        );
        at += 1000;
    }
    put(
        at + 250,
        Body::Finished {
            reason: FinishCause::Stopped,
        },
    );
    drop(writer);
    finalise(&dir).unwrap();
    dir
}

fn assert_same(found: &RideFacts, expected: &RideFacts) {
    let near = |a: Option<f64>, b: Option<f64>, tolerance: f64, what: &str| match (a, b) {
        (Some(a), Some(b)) => assert!((a - b).abs() <= tolerance, "{what}: {a} is not {b}"),
        (a, b) => assert_eq!(a, b, "{what}"),
    };
    assert_eq!(
        found.started_at.as_second(),
        expected.started_at.as_second()
    );
    assert_eq!(found.date, expected.date);
    assert_eq!(found.timer_s, expected.timer_s, "timer");
    assert!(found.elapsed_s.abs_diff(expected.elapsed_s) <= 1, "elapsed");
    assert_eq!(found.zone_seconds, expected.zone_seconds);
    assert_eq!(found.work_kj, expected.work_kj);
    assert_eq!(found.average_power_w, expected.average_power_w);
    assert_eq!(found.normalized_power_w, expected.normalized_power_w);
    assert_eq!(found.max_power_w, expected.max_power_w);
    assert_eq!(found.intensity, expected.intensity);
    assert_eq!(found.load, expected.load);
    assert_eq!(found.average_heart_rate, expected.average_heart_rate);
    assert_eq!(found.max_heart_rate, expected.max_heart_rate);
    // FIT has whole turns a minute, centimetres, and fifths of a metre of altitude.
    near(
        found.average_cadence,
        expected.average_cadence,
        0.5,
        "cadence",
    );
    near(found.distance_m, expected.distance_m, 0.01, "distance");
    near(found.ascent_m, expected.ascent_m, 2.0, "ascent");
}

#[test]
fn our_own_ride_comes_back_with_the_same_numbers() {
    for road in [Road::Flat, Road::Hills] {
        let from = bench();
        let dir = app_ride(&from.store, road);
        let original = from.store.index_ride(&dir).unwrap();
        let bytes = fs::read(dir.fit_path()).unwrap();
        let to = bench();
        let copy = import(&to.store, &bytes);
        assert_same(&copy.data.facts, &original.data.facts);
        assert!(copy.data.facts.average_heart_rate.is_some());
        assert_eq!(copy.data.facts.ascent_m.is_some(), road == Road::Hills);
        assert_eq!(copy.data.origin, RideOrigin::Import);
        assert_eq!(copy.source, Source::Import);
        assert_eq!(copy.data.title(), "Indoor ride");
    }
}

#[test]
fn the_original_is_kept_and_the_index_can_be_made_again() {
    let bench = bench();
    let bytes = device_file(&Device::default());
    let record = import(&bench.store, &bytes);
    let dir = bench.store.ride_dir(&record.data);
    assert_eq!(fs::read(dir.path().join(ORIGINAL_FILE)).unwrap(), bytes);
    let note = ImportNote::of(&dir).unwrap();
    assert_eq!(note.file_name, "ride.fit");
    assert_eq!(note.recorder.as_deref(), Some("Bryton"));
    assert!(
        bench
            .store
            .index_rides(Reindex::All)
            .unwrap()
            .updated
            .is_empty()
    );

    // The database is lost: the ride keeps its identity and its origin.
    let root = tempfile::tempdir().unwrap();
    let other = Store::open(DataDir::at(root.path())).unwrap();
    let target = other.data_dir().rides().join(&record.data.directory);
    fs::create_dir_all(&target).unwrap();
    for file in fs::read_dir(dir.path()).unwrap() {
        let file = file.unwrap();
        fs::copy(file.path(), target.join(file.file_name())).unwrap();
    }
    assert_eq!(
        other.index_rides(Reindex::Changed).unwrap().added,
        [record.id]
    );
    let again = other.read(|r| r.get(record.id)).unwrap();
    assert_eq!(again.data.origin, RideOrigin::Import);
    assert_eq!(again.data.facts, record.data.facts);
    assert_eq!(again.data.title(), "Outdoor ride");

    // A damaged note is still a note.
    fs::write(dir.path().join(NOTE_FILE), "{").unwrap();
    assert_eq!(ImportNote::of(&dir), Some(ImportNote::default()));

    bench.store.delete_ride(record.id).unwrap();
    assert!(!dir.path().exists());
    // Then it may come again.
    import(&bench.store, &bytes);
}

#[test]
fn the_same_ride_is_known_again() {
    let bench = bench();
    let store = &bench.store;
    let dir = app_ride(store, Road::Flat);
    let app = store.index_ride(&dir).unwrap();
    // The app's own file, and a head unit that was started a little later.
    let own = fs::read(dir.fit_path()).unwrap();
    let later = device_file(&Device {
        start: START + 200,
        ..Device::default()
    });
    for bytes in [&own, &later] {
        assert_eq!(
            import_ride(store, bytes, "x.fit", &options()).unwrap(),
            Imported::Known {
                ride: app.id,
                because: Twin::SameTime
            }
        );
    }
    // Another ride on the same day is another ride.
    let evening = device_file(&Device {
        start: START + 9 * 3600,
        ..Device::default()
    });
    let evening_ride = import(store, &evening);
    assert_eq!(
        import_ride(store, &evening, "copy.fit", &options()).unwrap(),
        Imported::Known {
            ride: evening_ride.id,
            because: Twin::SameFile
        }
    );
    // The rider may insist, but not on the same file.
    let insist = ImportOptions {
        keep_overlapping: true,
        ..options()
    };
    assert!(matches!(
        import_ride(store, &later, "x", &insist).unwrap(),
        Imported::New(_)
    ));
    assert!(matches!(
        import_ride(store, &later, "x", &insist).unwrap(),
        Imported::Known { .. }
    ));
    let rides = store.read(|r| r.all::<Ride>()).unwrap();
    assert_eq!(rides.len(), 3);
}

/// How a head unit writes a ride of ten minutes at 200 W.
#[derive(Clone, Copy)]
struct Device {
    start: i64,
    /// A stop of two minutes in the middle: with timer events, or only seen by the
    /// missing records.
    stop: Option<bool>,
    /// A record every so many seconds.
    every: i64,
    sport: typedef::Sport,
    has_power: bool,
    /// Error of the altitudes in metres.
    noise: f64,
}

impl Default for Device {
    fn default() -> Self {
        Self {
            start: START,
            stop: None,
            every: 1,
            sport: typedef::Sport::CYCLING,
            has_power: true,
            noise: 0.0,
        }
    }
}

const SECONDS: i64 = 600;

fn time(unix: i64) -> typedef::DateTime {
    typedef::DateTime::from_unix_timestamp(unix)
}

fn timer(at: i64, event_type: typedef::EventType) -> Message {
    let mut event = mesgdef::Event::new();
    event.timestamp = time(at);
    event.event = typedef::Event::TIMER;
    event.event_type = event_type;
    event.into()
}

fn device_file(device: &Device) -> Vec<u8> {
    let mut id = mesgdef::FileId::new();
    id.r#type = typedef::File::ACTIVITY;
    id.manufacturer = typedef::Manufacturer::BRYTON;
    let mut messages: Vec<Message> =
        vec![id.into(), timer(device.start, typedef::EventType::START)];
    let mut wall = device.start;
    // A record at the start and at the stop, as most head units write.
    for ridden in 0..=SECONDS {
        if ridden == SECONDS / 2 && device.stop.is_some() {
            if device.stop == Some(true) {
                messages.push(timer(wall, typedef::EventType::STOP_ALL));
                messages.push(timer(wall + 120, typedef::EventType::START));
            }
            wall += 120;
        }
        if ridden % device.every == 0 {
            let mut record = mesgdef::Record::new();
            record.timestamp = time(wall);
            if device.has_power {
                record.power = 200;
            }
            record.heart_rate = 140;
            record.cadence = 90;
            let metres = 8.0 * ridden as f64;
            record.distance = (metres * 100.0) as u32;
            record.enhanced_speed = 8000;
            record.position_lat = 606_000_000;
            record.position_long = 43_000_000 + ridden as i32 * 1000;
            let ripple = if ridden % 2 == 0 {
                device.noise
            } else {
                -device.noise
            };
            record.enhanced_altitude =
                ((100.0 + metres * 0.05 + ripple + 500.0) * 5.0).round() as u32;
            messages.push(record.into());
        }
        wall += 1;
    }
    messages.push(timer(wall - 1, typedef::EventType::STOP_ALL));
    let mut session = mesgdef::Session::new();
    session.timestamp = time(wall - 1);
    session.start_time = time(device.start);
    session.sport = device.sport;
    session.total_timer_time = SECONDS as u32 * 1000;
    session.total_elapsed_time = (wall - 1 - device.start) as u32 * 1000;
    messages.push(session.into());
    encode(messages)
}

fn encode(messages: Vec<Message>) -> Vec<u8> {
    let mut fit = FIT {
        messages,
        ..FIT::default()
    };
    let mut file = FromStd::new(Cursor::new(Vec::new()));
    Encoder::new().encode(&mut file, &mut fit).unwrap();
    file.into_inner().into_inner()
}

#[test]
fn a_head_units_ride_has_the_numbers_it_was_made_with() {
    for (stop, every) in [(None, 1), (Some(true), 1), (Some(false), 1), (None, 5)] {
        let bench = bench();
        let device = Device {
            stop,
            every,
            ..Device::default()
        };
        let facts = import(&bench.store, &device_file(&device)).data.facts;
        let context = format!("{stop:?} {every}");
        assert_eq!(facts.timer_s, 600, "{context}");
        assert_eq!(
            facts.elapsed_s,
            if stop.is_some() { 720 } else { 600 },
            "{context}"
        );
        assert_eq!(facts.average_power_w, Some(200.0), "{context}");
        assert_eq!(facts.work_kj, 120.0, "{context}");
        assert_eq!(facts.intensity, Some(1.0), "{context}");
        assert_eq!(facts.zone_seconds, [0, 0, 0, 600, 0, 0, 0], "{context}");
        assert_eq!(facts.average_heart_rate, Some(140.0));
        assert!(
            (facts.distance_m.unwrap() - 4800.0).abs() <= 8.0 * every as f64,
            "{context}"
        );
        let ascent = facts.ascent_m.unwrap();
        assert!((ascent - 240.0).abs() < 4.0, "{context}: {ascent}");
        assert_eq!((facts.ftp_w, facts.weight_kg), (200, Some(60.0)));
    }
}

#[test]
fn rippling_altitudes_are_no_climbing() {
    let bench = bench();
    // A metre and a half up and down every second: 900 m by themselves.
    let device = Device {
        noise: 1.5,
        ..Device::default()
    };
    let ascent = import(&bench.store, &device_file(&device))
        .data
        .facts
        .ascent_m
        .unwrap();
    assert!((ascent - 240.0).abs() < 6.0, "{ascent}");
}

#[test]
fn the_day_is_that_of_the_rider() {
    let bench = bench();
    // 23:30 UTC is the next day in Brussels.
    let late = device_file(&Device {
        start: START + 14 * 3600 + 1800,
        ..Device::default()
    });
    let brussels = ImportOptions {
        zone: TimeZone::fixed(jiff::tz::offset(1)),
        keep_overlapping: false,
    };
    match import_ride(&bench.store, &late, "x", &brussels).unwrap() {
        Imported::New(ride) => assert_eq!(ride.data.facts.date, date(2026, 12, 21)),
        known => panic!("{known:?}"),
    }
}

#[test]
fn power_needs_an_ftp_and_the_rest_does_not() {
    let bench = empty();
    let with_power = device_file(&Device::default());
    assert!(matches!(
        import_ride(&bench.store, &with_power, "x", &options()),
        Err(ImportError::NoFtp)
    ));
    let without = device_file(&Device {
        has_power: false,
        ..Device::default()
    });
    let facts = import(&bench.store, &without).data.facts;
    assert_eq!((facts.average_power_w, facts.load), (None, None));
    assert_eq!(facts.average_heart_rate, Some(140.0));
    // The profile begins after the ride: its oldest value is the best there is.
    let late = ProfileEntry {
        from: date(2027, 1, 1),
        value: ProfileValue::Ftp(210),
        note: String::new(),
    };
    bench
        .store
        .write(|w| w.set_profile(Source::User, late))
        .unwrap();
    let keep = ImportOptions {
        keep_overlapping: true,
        ..options()
    };
    match import_ride(&bench.store, &with_power, "x", &keep).unwrap() {
        Imported::New(ride) => assert_eq!(ride.data.facts.ftp_w, 210),
        known => panic!("{known:?}"),
    }
}

#[test]
fn what_is_no_ride_is_refused_and_leaves_nothing() {
    let bench = bench();
    let good = device_file(&Device::default());
    let mut damaged = good.clone();
    damaged[1000] ^= 0xff;
    let run = device_file(&Device {
        sport: typedef::Sport::RUNNING,
        ..Device::default()
    });
    let mut id = mesgdef::FileId::new();
    id.r#type = typedef::File::ACTIVITY;
    let empty = encode(vec![id.clone().into()]);
    id.r#type = typedef::File::COURSE;
    let course = encode(vec![id.into()]);
    for (bytes, words) in [
        (&b""[..], "is not a FIT file"),
        (b"<gpx/>", "is not a FIT file"),
        (&good[..good.len() / 2], "is cut off"),
        (&good[..good.len() - 1], "is cut off"),
        (&damaged, "is damaged"),
        (&run, "its sport is running"),
        (&empty, "no recorded data"),
        (&course, "is a FIT file of type course, not a ride"),
    ] {
        let error = import_ride(&bench.store, bytes, "x", &options())
            .unwrap_err()
            .to_string();
        assert!(error.contains(words), "{error}");
    }
    assert!(bench.store.read(|r| r.all::<Ride>()).unwrap().is_empty());
    assert!(bench.store.ride_store().rides().unwrap().is_empty());
}

#[test]
fn no_damage_brings_the_import_down() {
    let good = device_file(&Device {
        stop: Some(true),
        ..Device::default()
    });
    let bench = bench();
    for seed in 0..60_usize {
        let mut bytes = good.clone();
        let length = bytes.len();
        for k in 0..3 {
            bytes[(seed * 7919 + k * 104_729) % (length - 2)] ^= (seed * 31 + k) as u8 | 1;
        }
        // With the checksum put right, so that the content is looked at.
        let sum = crc(&bytes[..length - 2]);
        bytes[length - 2..].copy_from_slice(&sum.to_le_bytes());
        let _ = import_ride(&bench.store, &bytes, "x", &options());
    }
}

/// The checksum of FIT, as its specification gives it.
fn crc(bytes: &[u8]) -> u16 {
    const TABLE: [u16; 16] = [
        0x0000, 0xCC01, 0xD801, 0x1400, 0xF001, 0x3C00, 0x2800, 0xE401, 0xA001, 0x6C00, 0x7800,
        0xB401, 0x5000, 0x9C01, 0x8801, 0x4400,
    ];
    bytes.iter().fold(0, |mut crc, byte| {
        for nibble in [byte & 0xf, byte >> 4] {
            let carry = TABLE[usize::from(crc & 0xf)];
            crc = ((crc >> 4) & 0x0fff) ^ carry ^ TABLE[usize::from(nibble)];
        }
        crc
    })
}

/// A real file: `COACH_FIT_FILE=… cargo test -p coach-sync --test ride_import -- --ignored --nocapture`.
/// Prints totals only.
#[test]
#[ignore = "needs a file: COACH_FIT_FILE"]
fn a_real_file() {
    let path = std::env::var_os("COACH_FIT_FILE").expect("COACH_FIT_FILE");
    let bench = bench();
    let ride = import(&bench.store, &fs::read(path).unwrap());
    let note = ImportNote::of(&bench.store.ride_dir(&ride.data)).unwrap();
    println!("recorder: {:?}, title: {:?}", note.recorder, note.title);
    println!("{:#?}", ride.data.facts);
}
