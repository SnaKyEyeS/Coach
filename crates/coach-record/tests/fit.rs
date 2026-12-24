//! The FIT file of a ride, checked with another decoder than the one that wrote
//! it, and the summary it agrees with.

mod common;

use coach_record::journal::{FinishCause, JournalReader};
use coach_record::{fit, summarise};
use common::{AnyError, FTP, PAUSE_AT_S, PAUSE_S, STEPS};
use fitparser::{FitDataRecord, Value, profile::MesgNum};

fn field<'a>(message: &'a FitDataRecord, name: &str) -> Option<&'a Value> {
    message
        .fields()
        .iter()
        .find(|field| field.name() == name)
        .map(fitparser::FitDataField::value)
}

fn number(value: &Value) -> Option<f64> {
    match value {
        Value::Timestamp(time) => Some(time.timestamp() as f64),
        Value::Byte(v) | Value::Enum(v) | Value::UInt8(v) | Value::UInt8z(v) => Some((*v).into()),
        Value::SInt8(v) => Some((*v).into()),
        Value::SInt16(v) => Some((*v).into()),
        Value::UInt16(v) | Value::UInt16z(v) => Some((*v).into()),
        Value::SInt32(v) => Some((*v).into()),
        Value::UInt32(v) | Value::UInt32z(v) => Some((*v).into()),
        Value::SInt64(v) => Some(*v as f64),
        Value::UInt64(v) | Value::UInt64z(v) => Some(*v as f64),
        Value::Float32(v) => Some((*v).into()),
        Value::Float64(v) => Some(*v),
        _ => None,
    }
}

fn get(message: &FitDataRecord, name: &str) -> Result<f64, AnyError> {
    field(message, name)
        .and_then(number)
        .ok_or_else(|| format!("{:?} without {name}", message.kind()).into())
}

fn text(message: &FitDataRecord, name: &str) -> String {
    field(message, name).map_or_else(String::new, ToString::to_string)
}

fn of(messages: &[FitDataRecord], kind: MesgNum) -> Vec<&FitDataRecord> {
    messages.iter().filter(|m| m.kind() == kind).collect()
}

#[test]
fn a_synthetic_ride_is_a_complete_activity() -> Result<(), AnyError> {
    let synthetic = common::ride()?;
    let ride = &synthetic.live;
    let summary = ride.summary();
    let bytes = fit::encode(ride)?;
    let messages = fitparser::from_bytes(&bytes)?;

    // Order.
    let kinds: Vec<_> = messages.iter().map(FitDataRecord::kind).collect();
    assert_eq!(
        &kinds[..3],
        [
            MesgNum::FileId,
            MesgNum::DeveloperDataId,
            MesgNum::FieldDescription
        ]
    );
    assert_eq!(&kinds[3..7], [MesgNum::DeviceInfo; 4]);
    assert_eq!(kinds[7], MesgNum::Event);
    assert_eq!(
        &kinds[kinds.len() - 4..],
        [
            MesgNum::Event,
            MesgNum::Lap,
            MesgNum::Session,
            MesgNum::Activity
        ]
    );
    assert_eq!(text(&messages[0], "type"), "activity");
    assert_eq!(text(&messages[0], "manufacturer"), "development");
    // The file goes to others: the app does not put its name on it.
    for name in ["Coach", "coach"] {
        let is_there = bytes
            .windows(name.len())
            .any(|bytes| bytes == name.as_bytes());
        assert!(!is_there, "{name}");
    }
    assert_eq!(text(&messages[2], "field_name"), "Power2");
    assert_eq!(text(&messages[2], "units"), "watts");
    assert_eq!(text(&messages[4], "product_name"), "Simulated pedals");

    // The timer stops around the pause and at the end.
    let events = of(&messages, MesgNum::Event);
    let kinds: Vec<_> = events.iter().map(|e| text(e, "event_type")).collect();
    assert_eq!(kinds, ["start", "stop", "start", "stop_all"]);
    let start = get(events[0], "timestamp")?;
    assert_eq!(get(events[1], "timestamp")? - start, PAUSE_AT_S as f64);
    assert_eq!(
        get(events[2], "timestamp")? - start,
        (PAUSE_AT_S + PAUSE_S) as f64
    );

    // One record per second of timer time.
    let records = of(&messages, MesgNum::Record);
    assert_eq!(records.len(), 1200);
    let mut previous = start;
    let mut distance = 0.0;
    for (record, second) in records.iter().zip(ride.seconds()) {
        let time = get(record, "timestamp")?;
        assert!(time > previous, "{time} after {previous}");
        previous = time;
        let watts = get(record, "power")?;
        assert_eq!(Some(watts), second.power.map(f64::round));
        let power2 = get(record, "Power2")?;
        assert_eq!(Some(power2), second.power2.map(f64::round));
        get(record, "heart_rate")?;
        get(record, "cadence")?;
        get(record, "enhanced_speed")?;
        assert!(get(record, "distance")? >= distance);
        distance = get(record, "distance")?;
        // Bit 7 says the share is the right leg's.
        let balance = get(record, "left_right_balance")? as u8;
        assert_eq!(balance & 0x80, 0x80);
        assert!((48..=52).contains(&(balance & 0x7f)));
        assert!(field(record, "altitude").is_none());
        assert!(field(record, "enhanced_altitude").is_none());
        assert!(field(record, "position_lat").is_none());
    }
    assert!(records.iter().any(|r| field(r, "temperature").is_some()));
    assert_eq!(previous - start, (1200 + PAUSE_S) as f64);

    // The beats come out as they went in, spread among the records.
    let beats: Vec<f64> = of(&messages, MesgNum::Hrv)
        .iter()
        .filter_map(|message| field(message, "time"))
        .flat_map(|value| match value {
            Value::Array(values) => values.iter().filter_map(number).collect(),
            single => number(single).into_iter().collect::<Vec<_>>(),
        })
        .collect();
    let journalled = journalled_beats(&synthetic.journal)?;
    assert_eq!(beats.len(), journalled.len());
    for (seconds, ms) in beats.iter().zip(journalled) {
        assert!((seconds - f64::from(ms) / 1000.0).abs() <= 0.0005 + 1e-9);
    }
    let first_hrv = messages.iter().position(|m| m.kind() == MesgNum::Hrv);
    let last_record = messages.iter().rposition(|m| m.kind() == MesgNum::Record);
    assert!(first_hrv < last_record);

    // Laps, one per step, adding up to the ride.
    let laps = of(&messages, MesgNum::Lap);
    assert_eq!(laps.len(), STEPS);
    let mut timer = 0.0;
    let mut work = 0.0;
    for (index, lap) in laps.iter().enumerate() {
        assert_eq!(get(lap, "message_index")?, index as f64);
        assert_eq!(get(lap, "wkt_step_index")?, index as f64);
        timer += get(lap, "total_timer_time")?;
        work += get(lap, "total_work")?;
        let expected = &summary.laps[index].metrics;
        assert_eq!(
            Some(get(lap, "avg_power")?),
            expected.average_power.map(f64::round)
        );
        assert_eq!(
            Some(get(lap, "max_power")?),
            expected.max_power.map(f64::round)
        );
        get(lap, "avg_heart_rate")?;
        get(lap, "avg_cadence")?;
    }
    assert_eq!(timer, 1200.0);
    assert_eq!(get(laps[0], "total_timer_time")?, 300.0);
    // The pause fell in the fourth step.
    assert_eq!(get(laps[3], "total_elapsed_time")?, 180.0 + PAUSE_S as f64);

    let session = of(&messages, MesgNum::Session)[0];
    assert_eq!(text(session, "sport"), "cycling");
    assert_eq!(text(session, "sub_sport"), "indoor_cycling");
    assert_eq!(get(session, "total_timer_time")?, 1200.0);
    assert_eq!(get(session, "total_elapsed_time")?, 1200.0 + PAUSE_S as f64);
    assert_eq!(get(session, "num_laps")?, STEPS as f64);
    assert_eq!(get(session, "threshold_power")?, f64::from(FTP.0));
    let totals = summary.totals;
    for (name, expected) in [
        ("avg_power", totals.average_power),
        ("max_power", totals.max_power),
        ("normalized_power", totals.normalized_power),
        ("avg_heart_rate", totals.average_heart_rate),
        ("max_heart_rate", totals.max_heart_rate),
        ("avg_cadence", totals.average_cadence),
        ("max_cadence", totals.max_cadence),
    ] {
        assert_eq!(
            Some(get(session, name)?),
            expected.map(f64::round),
            "{name}"
        );
    }
    let factor = totals.intensity_factor.ok_or("no intensity")?;
    assert!((get(session, "intensity_factor")? - factor).abs() < 0.0006);
    let load = totals.load.ok_or("no load")?;
    assert!((get(session, "training_stress_score")? - load).abs() < 0.06);
    assert!((get(session, "total_work")? - totals.work_kj * 1000.0).abs() < 1.0);
    assert!((get(session, "total_work")? - work).abs() <= STEPS as f64);
    assert!((get(session, "total_distance")? - distance).abs() < 0.01);
    assert!(field(session, "total_ascent").is_none());

    // The session's average is that of the records, as platforms compute it.
    let mean = records
        .iter()
        .map(|r| get(r, "power"))
        .sum::<Result<f64, _>>()?
        / records.len() as f64;
    assert!((mean - get(session, "avg_power")?).abs() <= 1.0);

    let activity = of(&messages, MesgNum::Activity)[0];
    assert_eq!(get(activity, "num_sessions")?, 1.0);
    assert_eq!(get(activity, "total_timer_time")?, 1200.0);
    assert!(field(activity, "local_timestamp").is_some());
    Ok(())
}

fn journalled_beats(journal: &[u8]) -> Result<Vec<f32>, AnyError> {
    let mut beats = Vec::new();
    for entry in JournalReader::new(journal)? {
        if let coach_record::journal::Body::Rr { ms, .. } = entry?.body {
            beats.extend(ms);
        }
    }
    Ok(beats)
}

#[test]
fn the_summary_is_the_same_live_and_from_the_journal() -> Result<(), AnyError> {
    let synthetic = common::ride()?;
    let replayed = summarise(JournalReader::new(synthetic.journal.as_slice())?)?;
    assert_eq!(replayed, synthetic.live.summary());
    assert_eq!(replayed.finished, Some(FinishCause::Completed));

    // And it is what the core's metrics showed during the ride.
    let shown = synthetic.displayed.ride();
    assert_eq!(replayed.totals.duration, shown.duration);
    for (ours, theirs) in [
        (replayed.totals.average_power, shown.average_power),
        (replayed.totals.normalized_power, shown.normalized_power),
        (replayed.totals.average_heart_rate, shown.average_heart_rate),
        (replayed.totals.average_cadence, shown.average_cadence),
    ] {
        let (ours, theirs) = ours.zip(theirs).ok_or("a figure is missing")?;
        assert!((ours - theirs).abs() < 0.5, "{ours} and {theirs}");
    }
    Ok(())
}

#[test]
fn exporting_twice_gives_the_same_bytes() -> Result<(), AnyError> {
    let journal = common::ride()?.journal;
    let export = || -> Result<Vec<u8>, AnyError> {
        let mut reader = JournalReader::new(journal.as_slice())?;
        Ok(fit::encode(&coach_record::Ride::read(&mut reader)?)?)
    };
    assert_eq!(export()?, export()?);
    Ok(())
}

#[test]
fn a_course_gives_altitude_grade_position_and_ascent() -> Result<(), AnyError> {
    use coach_core::units::Instant;
    use coach_record::Replay;
    use coach_record::journal::{Athlete, Body, Entry, Header, PositionRecord};

    let athlete = Athlete {
        ftp_w: 190,
        weight_kg: Some(60.0),
    };
    let header = Header::new("test", "2026-12-22T17:00:00Z".parse()?, athlete);
    let mut replay = Replay::new(header);
    replay.apply(&Entry::new(Instant(0), Body::Start));
    for second in 0..60_u32 {
        let position = PositionRecord {
            distance_m: f64::from(second) * 5.0,
            altitude_m: 20.0 + f64::from(second) * 0.2,
            gradient_pct: 4.0,
            lat: Some(50.8),
            lon: Some(3.6 + f64::from(second) * 1e-5),
            speed_mps: Some(5.0),
        };
        let at = Instant(u64::from(second) * 1000 + 100);
        replay.apply(&Entry::new(at, Body::Position(position)));
    }
    let note = Body::Marker {
        text: "summit".to_owned(),
    };
    replay.apply(&Entry::new(Instant(60_000), note));
    // Unfinished: the ride ends where the journal does.
    let ride = replay.finish()?;
    assert_eq!(ride.seconds().count(), 60);
    let messages = fitparser::from_bytes(&fit::encode(&ride)?)?;
    // Only one meter, none here: no developer field.
    assert!(of(&messages, MesgNum::FieldDescription).is_empty());
    let records = of(&messages, MesgNum::Record);
    let last = records[59];
    assert!((get(last, "enhanced_altitude")? - 31.8).abs() < 0.2);
    assert_eq!(get(last, "grade")?, 4.0);
    let latitude = get(last, "position_lat")? * 180.0 / f64::from(1_u32 << 31);
    assert!((latitude - 50.8).abs() < 1e-6);
    assert!(field(last, "power").is_none());
    let session = of(&messages, MesgNum::Session)[0];
    // It was somewhere, and not outdoors.
    for message in of(&messages, MesgNum::Lap).into_iter().chain([session]) {
        assert_eq!(text(message, "sport"), "cycling");
        assert_eq!(text(message, "sub_sport"), "virtual_activity");
    }
    assert_eq!(get(session, "total_ascent")?, 12.0);
    assert_eq!(get(session, "total_distance")?, 295.0);
    assert!(field(session, "avg_power").is_none());
    assert_eq!(of(&messages, MesgNum::Lap).len(), 1);
    Ok(())
}

/// Writes the sample for a manual upload:
/// `cargo test -p coach-record --test fit -- --ignored sample`.
#[test]
#[ignore = "writes into data/samples"]
fn write_the_sample_ride() -> Result<(), AnyError> {
    let synthetic = common::ride()?;
    let directory = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/samples");
    std::fs::create_dir_all(&directory)?;
    std::fs::write(directory.join("synthetic-ride.jsonl"), &synthetic.journal)?;
    std::fs::write(
        directory.join("synthetic-ride.fit"),
        fit::encode(&synthetic.live)?,
    )?;
    println!("{:#?}", synthetic.live.summary().totals);
    Ok(())
}
