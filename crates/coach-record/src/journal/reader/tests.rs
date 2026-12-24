use coach_core::units::Instant;

use super::*;
use crate::journal::{
    AnswerRecord, AnswerResult, Athlete, Capability, ControlState, ControllerRecord, DeviceRecord,
    FinishCause, GearReason, GearRecord, GearTrimRecord, JournalWriter, LapEndCause, Leg,
    LinkStatus, PauseCause, PositionRecord, ReferenceReason, Role, Setpoint, ShiftMode,
    TrainerCommand, TravelRecord,
};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn header() -> Header {
    let athlete = Athlete {
        ftp_w: 190,
        weight_kg: Some(60.0),
    };
    let mut header = Header::new("test", jiff::Timestamp::UNIX_EPOCH, athlete);
    header.devices.push(DeviceRecord {
        source: 1,
        id: "AA:BB".to_owned(),
        name: Some("Pedals".to_owned()),
        capabilities: vec![Capability::Power, Capability::Cadence],
        roles: vec![Role::PowerReference],
    });
    header
}

fn every_body() -> Vec<Body> {
    let src = 1;
    vec![
        Body::Power { src, w: -3 },
        Body::Balance {
            src,
            percent: 51.5,
            leg: Leg::Right,
        },
        Body::Cadence { src, rpm: 88.3 },
        Body::HeartRate { src, bpm: 141 },
        Body::Rr {
            src,
            ms: vec![612.304_7, 608.398_44],
        },
        Body::Speed { src, mps: 8.123 },
        Body::Temperature { src, c: 19.5 },
        Body::Start,
        Body::Pause {
            reason: PauseCause::Auto,
        },
        Body::Resume,
        Body::StepStarted { step: 2 },
        Body::Lap {
            index: 0,
            step: 2,
            timer_ms: 1,
            elapsed_ms: 2,
            end: LapEndCause::Skipped,
        },
        Body::Intensity { percent: 95 },
        Body::StepExtended { ms: 60_000 },
        Body::Finished {
            reason: FinishCause::Completed,
        },
        Body::Gear(GearRecord {
            front: 50,
            rear: 17,
            mode: ShiftMode::Synchro,
            reason: GearReason::Rider,
        }),
        Body::GearTrim(GearTrimRecord {
            expected_w: 171.25,
            measured_w: 168.5,
            trim: 1.02,
            applied: 1.01,
            development_m: 7.45,
        }),
        Body::Target(Setpoint::Erg { watts: 180 }),
        Body::Target(Setpoint::FreeRide),
        Body::Target(Setpoint::Slope { percent: 3.5 }),
        Body::Target(Setpoint::Level { percent: 40.0 }),
        Body::Target(Setpoint::None),
        Body::Command(TrainerCommand::Level { percent: 40.0 }),
        Body::Command(TrainerCommand::TargetPower { watts: 176 }),
        Body::Command(TrainerCommand::ErgOff),
        Body::Command(TrainerCommand::Gradient {
            percent: 4.5,
            rolling: 0.004,
            wind: 0.39,
        }),
        Body::Answer(AnswerRecord {
            command: TrainerCommand::TargetPower { watts: 176 },
            result: AnswerResult::Failed,
            how: None,
            error: Some("timeout".to_owned()),
            count: Some(3),
        }),
        Body::Answer(AnswerRecord {
            command: TrainerCommand::ErgOff,
            result: AnswerResult::Done,
            how: Some("reset".to_owned()),
            error: None,
            count: None,
        }),
        Body::Control {
            src,
            state: ControlState::Restored,
            detail: None,
        },
        Body::Suspended { ms: 90_000 },
        Body::Travel(TravelRecord {
            distance_m: 1234.5,
            speed_mps: 8.25,
        }),
        Body::Controller(ControllerRecord {
            state: "tracking".to_owned(),
            target: Some(180),
            command_average: Some(1.0 / 3.0),
            reference_average: None,
            trainer_average: None,
            cadence_rpm: Some(87.5),
            gain: Some(1.03),
            offset_w: Some(4.0),
            uncertainty_w: Some(0.75),
            response_ms: Some(3000),
            correction: -4.25,
            easing: 1.0,
            commanded: Some(176),
        }),
        Body::Diagnostic {
            message: "no answer".to_owned(),
        },
        Body::Device(header().devices[0].clone()),
        Body::Reference {
            src: 2,
            reason: ReferenceReason::Fallback,
        },
        Body::Link {
            src,
            state: LinkStatus::Stale,
            capability: Some(Capability::Cadence),
        },
        Body::Position(PositionRecord {
            distance_m: 12.5,
            altitude_m: 100.0,
            gradient_pct: -2.5,
            lat: Some(50.846),
            lon: Some(4.352),
            speed_mps: None,
        }),
        Body::Marker {
            text: "felt \"good\"\nreally".to_owned(),
        },
    ]
}

fn journal(entries: &[Entry]) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let mut writer = JournalWriter::create(Vec::new(), &header())?;
    for entry in entries {
        writer.append(entry)?;
    }
    Ok(writer.into_sink())
}

fn read(bytes: &[u8]) -> Result<(Header, Vec<Entry>, ReadStats), Box<dyn std::error::Error>> {
    let mut reader = JournalReader::new(bytes)?;
    let entries = reader.by_ref().collect::<io::Result<Vec<_>>>()?;
    Ok((reader.header().clone(), entries, reader.stats()))
}

#[test]
fn every_kind_of_entry_comes_back_as_written() -> TestResult {
    let entries: Vec<_> = every_body()
        .into_iter()
        .zip(0..)
        .map(|(body, at)| Entry::new(Instant(at), body))
        .collect();
    let (read_header, read_entries, stats) = read(&journal(&entries)?)?;
    assert_eq!(read_header, header());
    assert_eq!(read_entries, entries);
    assert_eq!(stats, ReadStats::default());
    Ok(())
}

#[test]
fn the_documented_lines_are_what_is_written() -> TestResult {
    let entry = Entry::new(Instant(1000), Body::Power { src: 1, w: 84 });
    let text = String::from_utf8(journal(&[entry])?)?;
    let line = text.lines().nth(1).unwrap_or_default();
    assert_eq!(line, r#"{"t":1000,"k":"power","src":1,"w":84}"#);
    let target = Entry::new(Instant(0), Body::Target(Setpoint::Erg { watts: 86 }));
    let line = serde_json::to_string(&target)?;
    assert_eq!(line, r#"{"t":0,"k":"target","mode":"erg","watts":86}"#);
    Ok(())
}

#[test]
fn what_a_newer_writer_adds_is_skipped_and_counted() -> TestResult {
    let mut bytes = journal(&[])?;
    bytes.extend_from_slice(b"{\"t\":1,\"k\":\"lactate\",\"mmol\":2.1}\n");
    bytes.extend_from_slice(b"{\"t\":2,\"k\":\"power\",\"src\":1,\"w\":5,\"new\":true}\n");
    bytes.extend_from_slice(b"{\"t\":3,\"k\":\"marker\"}\n");
    bytes.extend_from_slice(b"\0\0\0\0\n\n\xff\xfe\n");
    let (_, entries, stats) = read(&bytes)?;
    assert_eq!(
        entries,
        [Entry::new(Instant(2), Body::Power { src: 1, w: 5 })]
    );
    assert_eq!(stats.unknown_kinds, 1);
    assert_eq!(stats.corrupt_lines, 3);
    assert!(!stats.torn_tail);
    Ok(())
}

#[test]
fn an_unknown_capability_or_role_does_not_lose_the_header() -> TestResult {
    let text = String::from_utf8(journal(&[])?)?;
    let text = text
        .replace("\"cadence\"", "\"radar\"")
        .replace("\"power_reference\"", "\"lead_out\"");
    let (header, ..) = read(text.as_bytes())?;
    assert_eq!(
        header.devices[0].capabilities,
        [Capability::Power, Capability::Unknown]
    );
    assert_eq!(header.devices[0].roles, [Role::Unknown]);
    Ok(())
}

#[test]
fn a_torn_last_line_is_reported() -> TestResult {
    let entry = Entry::new(Instant(1), Body::Power { src: 1, w: 5 });
    let mut bytes = journal(&[entry.clone(), entry.clone()])?;
    bytes.truncate(bytes.len() - 8);
    let (_, entries, stats) = read(&bytes)?;
    assert_eq!(entries, [entry]);
    assert!(stats.torn_tail);
    assert_eq!(stats.corrupt_lines, 0);
    Ok(())
}

#[test]
fn what_is_not_a_journal_is_refused() {
    for bytes in [&b""[..], b"{\"format\":\"coach-jour", b"{}\n", b"hello\n"] {
        assert!(matches!(
            JournalReader::new(bytes),
            Err(ReadError::NotAJournal)
        ));
    }
    let newer = b"{\"format\":\"coach-journal\",\"version\":2,\"shape\":\"other\"}\n";
    assert!(matches!(
        JournalReader::new(&newer[..]),
        Err(ReadError::UnsupportedVersion(2))
    ));
}

#[test]
fn a_controller_entry_from_before_the_pedals_closed_the_loop_is_read() -> TestResult {
    let mut bytes = journal(&[])?;
    bytes.extend_from_slice(
        br#"{"t":1000,"k":"controller","state":"frozen_trainer_flat","trainer_average":120.2,"reference_average":124.0,"offset":-3.8,"cadence_rpm":85.0,"gain":1.02,"offset_w":0.5,"correction":-2.1,"easing":1.0,"commanded":118,"flat_readings":15,"trainer_measures":true}"#,
    );
    bytes.push(b'\n');
    let entries: Vec<Entry> = JournalReader::new(&bytes[..])?.collect::<Result<_, _>>()?;
    let [
        Entry {
            body: Body::Controller(record),
            ..
        },
    ] = &entries[..]
    else {
        return Err(format!("{entries:?}").into());
    };
    assert_eq!(record.state, "frozen_trainer_flat");
    assert_eq!((record.gain, record.commanded), (Some(1.02), Some(118)));
    // This is what tells the two kinds apart.
    assert_eq!(record.command_average, None);
    Ok(())
}

/// The first rides with gears were partly shifted by the app, which it does no more. They
/// are read in full all the same.
#[test]
fn a_ride_that_was_shifted_by_the_app_is_read() -> TestResult {
    let mut journal = serde_json::to_string(&header())?;
    journal.push_str(concat!(
        "\n",
        r#"{"t":1,"k":"gear","front":34,"rear":25,"mode":"automatic","reason":"automatic"}"#,
        "\n",
        r#"{"t":2,"k":"gear","front":34,"rear":27,"mode":"automatic","reason":"rider"}"#,
        "\n",
    ));
    let mut reader = JournalReader::new(journal.as_bytes())?;
    let gears: Vec<_> = reader
        .by_ref()
        .filter_map(|entry| match entry.ok()?.body {
            Body::Gear(gear) => Some((gear.rear, gear.mode, gear.reason)),
            _ => None,
        })
        .collect();
    assert_eq!(
        gears,
        [
            (25, ShiftMode::Synchro, GearReason::Other),
            (27, ShiftMode::Synchro, GearReason::Rider),
        ]
    );
    assert_eq!(reader.stats(), ReadStats::default());
    Ok(())
}
