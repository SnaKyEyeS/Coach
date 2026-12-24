//! Several users of one database: notification, polling, opening at once.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::collections::BTreeSet;
use std::sync::{Arc, Barrier, Mutex};
use std::thread;

use coach_core::model::settings::SettingValue;
use coach_core::model::{Bike, LibraryWorkout, PlannedSession, Source};
use coach_store::{Area, DataDir, Error, Store};
use common::{Bench, example_plan, library};
use jiff::civil::date;

/// Everything a store has told so far.
fn listen(store: &Store) -> Arc<Mutex<Vec<BTreeSet<Area>>>> {
    let told = Arc::new(Mutex::new(Vec::new()));
    let sink = Arc::clone(&told);
    let reader = store.clone();
    store.on_change(move |areas| {
        // The store can be used from here: the write is over.
        reader.read(|r| r.all::<Bike>()).unwrap();
        sink.lock().unwrap().push(areas.clone());
    });
    told
}

#[test]
fn a_write_tells_which_areas_it_changed() {
    let bench = Bench::new();
    let store = &bench.store;
    let told = listen(store);
    let take = || std::mem::take(&mut *told.lock().unwrap());

    store
        .write(|w| w.import_plan(Source::User, &example_plan()))
        .unwrap();
    assert_eq!(take(), [BTreeSet::from([Area::Library, Area::Calendar])]);
    store
        .write(|w| w.set_setting(Source::User, "ride.auto_pause", &SettingValue::Bool(false)))
        .unwrap();
    assert_eq!(take(), [BTreeSet::from([Area::Settings])]);

    // Reading, writing nothing, and failing tell nothing.
    store.read(|r| r.all::<PlannedSession>()).unwrap();
    store.write(|_| Ok(())).unwrap();
    let failed: Result<(), Error> = store.write(|w| {
        w.insert(Source::User, Bike::road("Road"))?;
        w.insert(Source::User, Bike::road(""))?;
        Ok(())
    });
    assert!(failed.is_err());
    assert_eq!(take(), []);
    // One's own writes are not news to be polled.
    assert!(store.poll().unwrap().is_empty());
    assert_eq!(take(), []);
}

#[test]
fn what_another_process_writes_is_found_by_polling() {
    let bench = Bench::new();
    let (ours, theirs) = (&bench.store, bench.another());
    let told = listen(ours);
    assert!(ours.poll().unwrap().is_empty());

    theirs
        .write(|w| w.insert(Source::User, Bike::road("Theirs")))
        .unwrap();
    // A write of our own in between hides nothing of theirs.
    ours.write(|w| w.insert(Source::User, library("SS1", "Ours")))
        .unwrap();
    let changed = BTreeSet::from([Area::Bikes]);
    assert_eq!(ours.poll().unwrap(), changed);
    assert!(ours.poll().unwrap().is_empty());
    assert_eq!(
        *told.lock().unwrap(),
        [BTreeSet::from([Area::Library]), changed]
    );
    assert_eq!(ours.read(|r| r.all::<Bike>()).unwrap().len(), 1);

    assert_eq!(theirs.poll().unwrap(), BTreeSet::from([Area::Library]));
}

#[test]
fn many_can_open_a_new_database_at_once_and_write() {
    let root = tempfile::tempdir().unwrap();
    let dir = DataDir::at(root.path());
    let start = Barrier::new(8);
    thread::scope(|scope| {
        for number in 0..8 {
            let (dir, start) = (dir.clone(), &start);
            scope.spawn(move || {
                start.wait();
                let store = Store::open(dir).unwrap();
                for turn in 0..10 {
                    let code = format!("W{number}-{turn}");
                    store
                        .write(|w| w.insert(Source::User, library(&code, "w")))
                        .unwrap();
                }
            });
        }
    });
    let store = Store::open(dir).unwrap();
    assert_eq!(store.read(|r| r.all::<LibraryWorkout>()).unwrap().len(), 80);
}

#[test]
fn a_reader_is_not_held_up_and_sees_one_moment() {
    let bench = Bench::new();
    let other = bench.another();
    // What makes this possible: write-ahead logging.
    let log = bench.store.data_dir().root().join("coach.db-wal");
    assert!(log.exists());
    let session = |title: &str| PlannedSession::new(date(2026, 12, 24), title);
    bench
        .store
        .write(|w| w.insert(Source::User, session("One")))
        .unwrap();
    let count = |store: &Store| store.read(|r| r.all::<PlannedSession>()).unwrap().len();
    bench
        .store
        .write(|w| {
            w.insert(Source::User, session("Two"))?;
            // Not kept yet, and the other does not wait.
            assert_eq!(count(&other), 1);
            Ok(())
        })
        .unwrap();
    assert_eq!(count(&other), 2);
    other
        .read(|r| {
            assert_eq!(r.all::<PlannedSession>()?.len(), 2);
            bench
                .store
                .write(|w| w.insert(Source::User, session("Three")))?;
            assert_eq!(r.all::<PlannedSession>()?.len(), 2);
            Ok(())
        })
        .unwrap();
    assert_eq!(count(&other), 3);
}

#[test]
fn a_panic_in_a_write_leaves_the_store_usable() {
    let bench = Bench::new();
    let store = bench.store.clone();
    let result = thread::spawn(move || {
        let _: Result<(), Error> = store.write(|w| {
            w.insert(Source::User, Bike::road("Half"))?;
            panic!("on purpose");
        });
    })
    .join();
    assert!(result.is_err());
    assert!(bench.store.read(|r| r.all::<Bike>()).unwrap().is_empty());
    bench
        .store
        .write(|w| w.insert(Source::User, Bike::road("Whole")))
        .unwrap();
}
