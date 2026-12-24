//! The index of rides, against rides on disk.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;

use coach_core::model::{
    CourseInfo, Id, PlannedSession, Record, Ride, RideAnnotations, SessionStatus, Source,
};
use coach_core::units::{Instant, Watts};
use coach_core::workout::Limits;
use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header};
use coach_record::recover::finalise;
use coach_record::store::RideDir;
use coach_store::{Error, IndexReport, Reindex, Store};
use common::{Bench, workout};
use jiff::civil::date;

/// Records a ride of so many seconds at one power, and finalises it.
fn ride(store: &Store, start: &str, seconds: u64, watts: i16) -> RideDir {
    let dir = record(store, start, seconds, watts, true);
    finalise(&dir).unwrap();
    dir
}

fn record(store: &Store, start: &str, seconds: u64, watts: i16, is_finished: bool) -> RideDir {
    let athlete = Athlete {
        ftp_w: 200,
        weight_kg: Some(60.0),
    };
    let mut header = Header::new("test", start.parse().unwrap(), athlete);
    header.utc_offset_s = Some(3600);
    let resolved = workout("Tempo")
        .resolve(Watts(200), &Limits::default())
        .unwrap();
    header.workout = Some((&resolved).into());
    header.devices = Vec::new();
    let (dir, mut writer) = store.ride_store().create(&header).unwrap();
    writer.append(&Entry::new(Instant(0), Body::Start)).unwrap();
    for second in 0..seconds {
        let at = Instant(second * 1000 + 500);
        writer
            .append(&Entry::new(at, Body::Power { src: 1, w: watts }))
            .unwrap();
        writer
            .append(&Entry::new(at, Body::HeartRate { src: 2, bpm: 140 }))
            .unwrap();
    }
    if is_finished {
        let reason = FinishCause::Completed;
        let end = Instant(seconds * 1000);
        writer
            .append(&Entry::new(end, Body::Finished { reason }))
            .unwrap();
    }
    dir
}

fn index(store: &Store) -> IndexReport {
    store.index_rides(Reindex::Changed).unwrap()
}

fn all(store: &Store) -> Vec<Record<Ride>> {
    store
        .read(|r| r.rides_between(date(2000, 1, 1), date(2100, 1, 1)))
        .unwrap()
}

#[test]
fn rides_on_disk_are_found_once() {
    let bench = Bench::new();
    let store = &bench.store;
    assert_eq!(index(store), IndexReport::default());
    ride(store, "2026-12-20T09:00:00Z", 60, 150);
    // Half past midnight where the rider is.
    ride(store, "2026-12-22T23:30:00Z", 3600, 200);
    let report = index(store);
    assert_eq!(report.added.len(), 2);

    let rides = all(store);
    let ids: Vec<_> = rides.iter().map(|ride| ride.id).collect();
    assert_eq!(ids, report.added);
    let long = &rides[1].data;
    assert_eq!(
        (long.directory.as_str(), long.title()),
        ("2026-12-22T23-30-00Z", "Tempo")
    );
    let facts = &long.facts;
    assert_eq!(facts.date, date(2026, 12, 23));
    assert_eq!(facts.started_at, "2026-12-22T23:30:00Z".parse().unwrap());
    assert_eq!(
        (facts.timer_s, facts.elapsed_s, facts.ftp_w),
        (3600, 3600, 200)
    );
    assert_eq!(facts.work_kj, 720.0);
    assert_eq!(facts.average_heart_rate, Some(140.0));
    // An hour at FTP, by definition.
    assert!(
        facts.load.is_some_and(|load| (load - 100.0).abs() < 1e-6),
        "{:?}",
        facts.load
    );
    assert_eq!(facts.zone_seconds, [0, 0, 0, 3600, 0, 0, 0]);
    assert_eq!(facts.weight_kg, Some(60.0));

    // Nothing new, whichever way it is asked.
    assert_eq!(index(store), IndexReport::default());
    assert_eq!(
        store.index_rides(Reindex::All).unwrap(),
        IndexReport::default()
    );
    assert_eq!(all(store), rides);
    let days = store
        .read(|r| r.rides_between(date(2026, 12, 21), date(2026, 12, 22)))
        .unwrap();
    assert!(days.is_empty());
}

#[test]
fn a_lost_database_is_made_again_with_the_same_rides() {
    let bench = Bench::new();
    ride(&bench.store, "2026-12-20T09:00:00Z", 60, 150);
    ride(&bench.store, "2026-12-21T09:00:00Z", 90, 180);
    index(&bench.store);
    let before = all(&bench.store);

    // The same rides in another place, without a database.
    let other = Bench::new();
    fs::rename(
        bench.store.data_dir().rides(),
        other.store.data_dir().rides(),
    )
    .unwrap();
    assert_eq!(index(&other.store).added.len(), 2);
    assert_eq!(all(&other.store), before);
}

#[test]
fn what_the_rider_wrote_survives_new_numbers() {
    let bench = Bench::new();
    let store = &bench.store;
    let dir = record(store, "2026-12-20T09:00:00Z", 60, 150, false);
    finalise(&dir).unwrap();
    let id = index(store).added[0];
    let annotations = RideAnnotations {
        title: Some("With Jan".to_owned()),
        rpe: Some(7),
        feel: Some(4),
        ..RideAnnotations::default()
    };
    store
        .write(|w| w.annotate_ride(id, annotations.clone()))
        .unwrap();

    // More of the ride turns up.
    let mut journal = fs::read_to_string(dir.journal_path()).unwrap();
    journal = journal.replace("\"w\":150", "\"w\":160");
    journal.push('\n');
    fs::write(dir.journal_path(), journal).unwrap();
    assert_eq!(index(store).updated, [id]);
    let ride = store.read(|r| r.get(id)).unwrap().data;
    assert_eq!(ride.facts.average_power_w, Some(160.0));
    assert_eq!(ride.annotations, annotations);
    assert_eq!(ride.title(), "With Jan");

    let too_hard = RideAnnotations {
        rpe: Some(11),
        ..annotations
    };
    let refused = store.write(|w| w.annotate_ride(id, too_hard));
    assert!(matches!(refused, Err(Error::Invalid { .. })));
}

#[test]
fn rides_that_are_not_ready_are_reported() {
    let bench = Bench::new();
    let store = &bench.store;
    ride(store, "2026-12-20T09:00:00Z", 60, 150);
    record(store, "2026-12-21T09:00:00Z", 60, 150, false);
    let empty = record(store, "2026-12-22T09:00:00Z", 0, 0, false);
    assert!(finalise(&empty).is_err());
    let broken = ride(store, "2026-12-23T09:00:00Z", 60, 150);
    fs::write(broken.journal_path(), "nonsense").unwrap();

    let report = index(store);
    assert_eq!(report.added.len(), 1);
    assert_eq!(report.unfinished, ["2026-12-21T09-00-00Z"]);
    let unreadable: Vec<_> = report
        .unreadable
        .iter()
        .map(|(name, _)| name.as_str())
        .collect();
    assert_eq!(unreadable, ["2026-12-22T09-00-00Z", "2026-12-23T09-00-00Z"]);

    // A disk that is away does not cost what the rider wrote.
    let rides = store.data_dir().rides();
    fs::rename(&rides, bench.path("away")).unwrap();
    assert_eq!(index(store).missing, report.added);
    assert_eq!(all(store).len(), 1);
}

#[test]
fn a_ride_fulfils_one_session_and_frees_it_when_deleted() {
    let bench = Bench::new();
    let store = &bench.store;
    let dir = ride(store, "2026-12-24T09:00:00Z", 60, 150);
    let id = store.index_ride(&dir).unwrap().id;
    let day = date(2026, 12, 24);
    let (first, second) = store
        .write(|w| {
            let first = w.insert(Source::User, PlannedSession::new(day, "One"))?;
            let second = w.insert(Source::User, PlannedSession::new(day, "Two"))?;
            w.fulfil_session(first.id, id)?;
            Ok((first, second))
        })
        .unwrap();
    let done = store.read(|r| r.session_of_ride(id)).unwrap().unwrap();
    assert_eq!((done.id, done.data.status), (first.id, SessionStatus::Done));
    let twice = store.write(|w| w.fulfil_session(second.id, id));
    assert!(matches!(twice, Err(Error::Duplicate { .. })), "{twice:?}");
    let unknown = store.write(|w| w.fulfil_session(second.id, Id::derived(bench.now(), "?")));
    assert!(matches!(unknown, Err(Error::Invalid { .. })));

    store.delete_ride(id).unwrap();
    assert!(!dir.path().exists());
    assert!(all(store).is_empty());
    let free = store.read(|r| r.get(first.id)).unwrap().data;
    assert_eq!((free.status, free.ride), (SessionStatus::Planned, None));
    assert_eq!(index(store), IndexReport::default());
}

#[test]
fn a_ride_can_name_its_course() {
    let bench = Bench::new();
    let store = &bench.store;
    let id = store
        .index_ride(&ride(store, "2026-12-24T09:00:00Z", 60, 150))
        .unwrap()
        .id;
    let course = CourseInfo {
        name: "Muur".to_owned(),
        file: "muur.gpx".to_owned(),
        length_m: 1100.0,
        ascent_m: 90.0,
        note: String::new(),
    };
    let course = store
        .write(|w| w.insert(Source::Import, course))
        .unwrap()
        .id;
    let on = |course| RideAnnotations {
        course: Some(course),
        ..RideAnnotations::default()
    };
    store.write(|w| w.annotate_ride(id, on(course))).unwrap();
    let unknown = store.write(|w| w.annotate_ride(id, on(Id::derived(bench.now(), "?"))));
    assert!(matches!(unknown, Err(Error::Invalid { .. })));
}
