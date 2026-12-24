//! Rides that ended badly.

mod common;

use std::fs;

use coach_core::units::Instant;
use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header, JournalReader};
use coach_record::recover::{FinaliseError, finalise};
use coach_record::store::{ReopenError, RideDir, RideStore, Upload};
use coach_record::{Ride, fit};
use common::AnyError;
use proptest::prelude::*;

/// The FIT file of whatever is left of a journal, or `None` if that is nothing.
fn salvage(journal: &[u8]) -> Result<Option<Vec<u8>>, TestCaseError> {
    let Ok(mut reader) = JournalReader::new(journal) else {
        return Ok(None);
    };
    let Ok(ride) = Ride::read(&mut reader) else {
        return Ok(None);
    };
    let bytes = fit::encode(&ride).map_err(|e| TestCaseError::fail(e.to_string()))?;
    fitparser::from_bytes(&bytes).map_err(|e| TestCaseError::fail(e.to_string()))?;
    Ok(Some(bytes))
}

fn journal() -> Result<&'static [u8], TestCaseError> {
    static JOURNAL: std::sync::OnceLock<Option<Vec<u8>>> = std::sync::OnceLock::new();
    JOURNAL
        .get_or_init(|| common::ride().ok().map(|synthetic| synthetic.journal))
        .as_deref()
        .ok_or_else(|| TestCaseError::fail("no synthetic ride"))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(48))]

    #[test]
    fn a_journal_cut_anywhere_gives_a_file_or_nothing(share in 0.0..1.0_f64) {
        let journal = journal()?;
        let cut = (share * journal.len() as f64) as usize;
        let salvaged = salvage(&journal[..cut])?;
        // A header and two seconds of riding are always enough.
        prop_assert!(salvaged.is_some() || cut < 6000, "nothing from {cut} bytes");
    }

    #[test]
    fn a_damaged_journal_never_panics(
        damage in prop::collection::vec((0.0..1.0_f64, any::<u8>()), 1..40),
    ) {
        let mut bytes = journal()?.to_vec();
        for (share, byte) in damage {
            let at = (share * bytes.len() as f64) as usize;
            bytes[at] = byte;
        }
        salvage(&bytes)?;
    }
}

fn header() -> Result<Header, AnyError> {
    let athlete = Athlete {
        ftp_w: 190,
        weight_kg: Some(60.0),
    };
    Ok(Header::new(
        "test",
        "2026-12-22T17:00:00Z".parse()?,
        athlete,
    ))
}

/// A ride directory whose writer died after `seconds`, mid-line.
fn crashed(store: &RideStore, seconds: u64) -> Result<RideDir, AnyError> {
    let (dir, mut writer) = store.create(&header()?)?;
    writer.append(&Entry::new(Instant(0), Body::Start))?;
    for second in 0..seconds {
        let at = Instant(second * 1000 + 500);
        writer.append(&Entry::new(at, Body::Power { src: 1, w: 150 }))?;
    }
    drop(writer);
    let mut bytes = fs::read(dir.journal_path())?;
    bytes.extend_from_slice(b"{\"t\":999999,\"k\":\"pow");
    fs::write(dir.journal_path(), bytes)?;
    Ok(dir)
}

#[test]
fn a_crashed_ride_is_found_and_finalised() -> Result<(), AnyError> {
    let root = tempfile::tempdir()?;
    let store = RideStore::new(root.path().join("rides"));
    assert!(store.rides()?.is_empty());

    let dir = crashed(&store, 10)?;
    assert!(dir.path().ends_with("2026-12-22T17-00-00Z"));
    assert_eq!(store.unfinished()?, std::slice::from_ref(&dir));

    let finalised = finalise(&dir)?;
    assert!(finalised.skipped.torn_tail);
    assert_eq!(finalised.summary.finished, Some(FinishCause::Recovered));
    // Ended at the last entry, 9.5 s: nine whole seconds.
    assert_eq!(finalised.summary.totals.duration.as_secs(), 9);
    assert!(store.unfinished()?.is_empty());
    let state = dir.state();
    assert!(state.finished && state.exported);
    let first = fs::read(dir.fit_path())?;
    fitparser::from_bytes(&first)?;

    // The stop was written on its own line, and doing it again changes nothing.
    let journal = fs::read(dir.journal_path())?;
    let again = finalise(&dir)?;
    assert_eq!(again.summary, finalised.summary);
    assert_eq!(fs::read(dir.fit_path())?, first);
    assert_eq!(fs::read(dir.journal_path())?, journal);

    let upload = Upload {
        at: "2026-12-22T18:00:00Z".parse()?,
        remote_id: Some("i123".to_owned()),
    };
    dir.mark_uploaded("intervals.icu", upload.clone())?;
    assert_eq!(dir.state().uploads.get("intervals.icu"), Some(&upload));
    assert!(dir.state().exported);
    Ok(())
}

#[test]
fn a_ride_being_recorded_is_left_alone() -> Result<(), AnyError> {
    let root = tempfile::tempdir()?;
    let store = RideStore::new(root.path());
    let (dir, writer) = store.create(&header()?)?;
    assert!(store.unfinished()?.is_empty());
    assert!(matches!(finalise(&dir), Err(FinaliseError::StillRecording)));
    drop(writer);
    assert_eq!(store.unfinished()?, [dir]);
    Ok(())
}

#[test]
fn a_ride_with_nothing_in_it_is_dismissed() -> Result<(), AnyError> {
    let root = tempfile::tempdir()?;
    let store = RideStore::new(root.path());
    let empty = crashed(&store, 0)?;
    // A second ride started in the same second gets its own directory.
    let torn = crashed(&store, 0)?;
    assert!(torn.path().ends_with("2026-12-22T17-00-00Z-2"));
    fs::write(torn.journal_path(), b"{\"format\":\"coach")?;
    for dir in [empty, torn] {
        assert!(matches!(
            finalise(&dir),
            Err(FinaliseError::NothingToRecover)
        ));
        assert!(!dir.fit_path().exists());
    }
    assert!(store.unfinished()?.is_empty());
    assert_eq!(store.rides()?.len(), 2);
    Ok(())
}

#[test]
fn an_interrupted_ride_can_be_opened_again_and_goes_on_in_the_same_file() -> Result<(), AnyError> {
    let root = tempfile::tempdir()?;
    let store = RideStore::new(root.path());
    let dir = crashed(&store, 20)?;
    let before = fs::read(dir.journal_path())?;
    let mut reopened = dir.reopen()?;
    assert_eq!(reopened.header, header()?);
    assert_eq!(reopened.entries.len(), 21);
    // Nobody else may touch it meanwhile.
    assert!(matches!(dir.reopen(), Err(ReopenError::StillRecording)));
    assert!(store.unfinished()?.is_empty());
    let last = reopened.entries.last().ok_or("no entry")?.at;
    for body in [
        Body::Pause {
            reason: coach_record::journal::PauseCause::User,
        },
        Body::Resume,
    ] {
        let at = Instant(last.0 + if body == Body::Resume { 600_000 } else { 0 });
        reopened.writer.append(&Entry::new(at, body))?;
    }
    for second in 1..=10 {
        let at = Instant(last.0 + 600_000 + second * 1000);
        let power = Body::Power { src: 1, w: 200 };
        reopened.writer.append(&Entry::new(at, power))?;
    }
    drop(reopened);
    // Only added to; the line cut off by the crash is skipped.
    assert!(fs::read(dir.journal_path())?.starts_with(&before));
    let finalised = finalise(&dir)?;
    let summary = &finalised.summary;
    assert_eq!(finalised.skipped.corrupt_lines, 1);
    assert_eq!((summary.elapsed - summary.timer).as_secs(), 600);
    assert_eq!(summary.timer.as_secs(), 29);
    // Now it is over.
    assert!(matches!(dir.reopen(), Err(ReopenError::Finished)));
    Ok(())
}
