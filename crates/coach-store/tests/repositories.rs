//! Every kind of record: kept, checked, changed, deleted.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_core::model::settings::{self, SettingValue};
use coach_core::model::{
    Bike, Conversation, CourseInfo, Device, DeviceRole, EntityLink, Id, LogEntry, Message,
    PendingOperation, Plan, PlannedSession, PlannedWorkout, ProfileEntry, ProfileField,
    ProfileValue, SessionStatus, Source, Speaker, SyncOperation, SyncState,
};
use coach_core::sample::Capability;
use coach_core::units::Watts;
use coach_store::{Editable, Error};
use common::{Bench, library};
use jiff::civil::date;

/// Stores a value, reads it back, changes it, deletes it.
fn lives<T: Editable + std::fmt::Debug>(bench: &Bench, first: T, second: T) {
    let store = &bench.store;
    let made = store
        .write(|w| w.insert(Source::Coach, first.clone()))
        .unwrap();
    assert_eq!((made.revision, made.source), (1, Source::Coach));
    assert_eq!(
        (made.created_at, made.updated_at),
        (bench.now(), bench.now())
    );
    assert_eq!(made.data, first);
    assert_eq!(store.read(|r| r.get(made.id)).unwrap(), made);
    assert_eq!(
        store.read(|r| r.all::<T>()).unwrap(),
        std::slice::from_ref(&made)
    );

    bench.wait(Duration::from_millis(1500));
    let changed = store
        .write(|w| w.update(made.id, second.clone(), Some(1)))
        .unwrap();
    assert_eq!(changed.revision, 2);
    assert_eq!(
        (changed.created_at, changed.updated_at),
        (made.created_at, bench.now())
    );
    // Another store sees the same: it is on disk.
    assert_eq!(bench.another().read(|r| r.get(made.id)).unwrap(), changed);

    // Whoever saw the first revision is too late.
    let late = store.write(|w| w.update(made.id, first.clone(), Some(1)));
    assert!(matches!(
        late,
        Err(Error::Stale {
            seen: 1,
            current: 2,
            ..
        })
    ));
    // Nothing new is no change.
    let same = store.write(|w| w.update(made.id, second.clone(), None));
    assert_eq!(same.unwrap(), changed);

    store.write(|w| w.delete(made.id)).unwrap();
    assert!(store.read(|r| r.find(made.id)).unwrap().is_none());
    let gone = store.write(|w| w.delete(made.id));
    assert!(matches!(gone, Err(Error::NotFound { .. })));
}

fn device(address: &str, roles: &[DeviceRole]) -> Device {
    Device {
        address: address.to_owned(),
        name: format!("Device {address}"),
        label: None,
        capabilities: vec![
            Capability::Power,
            Capability::Cadence,
            Capability::TrainerControl,
        ],
        roles: roles.to_vec(),
        last_seen: None,
        battery_percent: None,
    }
}

fn weight(from: jiff::civil::Date, kg: f64) -> ProfileEntry {
    ProfileEntry {
        from,
        value: ProfileValue::Weight(kg),
        note: String::new(),
    }
}

#[test]
fn every_kind_of_record_is_kept_changed_and_deleted() {
    let bench = Bench::new();
    let day = date(2026, 12, 24);
    lives(&bench, weight(day, 60.0), weight(day, 60.5));
    lives(&bench, Bike::road("Road"), Bike::road("Gravel"));
    let seen = Device {
        last_seen: Some(bench.now()),
        battery_percent: Some(80),
        ..device("a", &[DeviceRole::Trainer])
    };
    lives(&bench, device("a", &[]), seen);
    lives(&bench, library("SS1", "One"), library("SS1", "Two"));
    let plan = |name: &str| Plan {
        name: name.to_owned(),
        ..Plan::default()
    };
    lives(&bench, plan("Spring"), plan("Summer"));
    let session = PlannedSession::new(day, "Long ride");
    let skipped = PlannedSession {
        status: SessionStatus::Skipped,
        ..session.clone()
    };
    lives(&bench, session, skipped);
    let course = |name: &str| CourseInfo {
        name: name.to_owned(),
        file: "muur.gpx".to_owned(),
        length_m: 1100.0,
        ascent_m: 90.0,
        note: String::new(),
    };
    lives(&bench, course("Muur"), course("Muur van Geraardsbergen"));
    let note = |text: &str| LogEntry {
        date: day,
        text: text.to_owned(),
        links: Vec::new(),
    };
    lives(&bench, note("Slept badly."), note("Slept well."));
    let conversation = |session: Option<&str>| Conversation {
        taken_up: false,
        title: "This week".to_owned(),
        backend_session: session.map(str::to_owned),
        backend_provider: None,
        ride: None,
        told: None,
    };
    lives(&bench, conversation(None), conversation(Some("abc")));
    let state = |remote_id: Option<&str>| SyncState {
        target: "intervals.icu".to_owned(),
        entity: EntityLink::Ride(Id::derived(bench.now(), "x")),
        remote_id: remote_id.map(str::to_owned),
        content_hash: None,
        last_sync: None,
        told: None,
        pending: None,
        upload: None,
        last_error: None,
    };
    lives(&bench, state(None), state(Some("i1")));
}

#[test]
fn what_is_not_valid_is_refused_and_explained() {
    let bench = Bench::new();
    let store = &bench.store;
    let bad = LogEntry {
        date: date(2026, 12, 24),
        text: " ".to_owned(),
        links: vec![EntityLink::Plan(Id::derived(bench.now(), "no such plan"))],
    };
    let error = store.write(|w| w.insert(Source::User, bad)).unwrap_err();
    assert_eq!(
        error.to_string(),
        "log entry is not valid: text: must not be empty; links: does not exist"
    );
    let good = store
        .write(|w| w.insert(Source::User, library("SS1", "One")))
        .unwrap();
    let error = store.write(|w| w.edit(good.id, |workout| workout.workout.steps.clear()));
    assert!(
        error
            .unwrap_err()
            .to_string()
            .contains("workout.steps: the workout has no steps")
    );
    assert_eq!(store.read(|r| r.get(good.id)).unwrap(), good);
}

#[test]
fn a_failed_write_changes_nothing_at_all() {
    let bench = Bench::new();
    let result = bench.store.write(|w| {
        w.insert(Source::User, library("SS1", "One"))?;
        w.insert(Source::User, library("ss1", "Two"))
    });
    let error = result.unwrap_err();
    assert!(
        matches!(&error, Error::Duplicate { key, .. } if key == "SS1"),
        "{error}"
    );
    assert!(
        bench
            .store
            .read(|r| r.all::<coach_core::model::LibraryWorkout>())
            .unwrap()
            .is_empty()
    );
}

#[test]
fn the_profile_of_a_day() {
    let bench = Bench::new();
    let store = &bench.store;
    let day = |day| date(2026, 12, day);
    let ftp = |from, watts| ProfileEntry {
        from,
        value: ProfileValue::Ftp(watts),
        note: String::new(),
    };
    store
        .write(|w| {
            w.set_profile(Source::User, ftp(day(31), 205))?;
            w.set_profile(Source::User, ftp(day(1), 180))?;
            // Corrected on the same day: the later word counts.
            w.set_profile(Source::User, ftp(day(1), 190))?;
            w.set_profile(Source::User, weight(day(10), 60.0))
        })
        .unwrap();
    let profile = store.read(|r| r.profile()).unwrap();
    assert_eq!(profile.on(date(2026, 11, 30)).ftp, None);
    assert_eq!(profile.on(day(24)).ftp, Some(Watts(190)));
    assert_eq!(profile.on(day(24)).weight_kg, Some(60.0));
    assert_eq!(profile.on(day(31)).ftp, Some(Watts(205)));
    assert_eq!(profile.series(ProfileField::Ftp).count(), 2);
    // Only `set_profile` replaces.
    let twice = store.write(|w| w.insert(Source::User, ftp(day(31), 210)));
    assert!(matches!(twice, Err(Error::Duplicate { .. })));
}

#[test]
fn a_role_and_the_default_bike_belong_to_one() {
    let bench = Bench::new();
    let store = &bench.store;
    let (pedals, trainer) = store
        .write(|w| {
            let both = [DeviceRole::PowerReference, DeviceRole::Cadence];
            let pedals = w.insert(Source::App, device("pedals", &both))?;
            let roles = [DeviceRole::Trainer, DeviceRole::PowerReference];
            Ok((pedals, w.insert(Source::App, device("trainer", &roles))?))
        })
        .unwrap();
    let roles = |id: Id<Device>| store.read(|r| r.get(id)).unwrap().data.roles;
    assert_eq!(roles(pedals.id), [DeviceRole::Cadence]);
    store
        .write(|w| w.edit(pedals.id, |d| d.roles = vec![DeviceRole::PowerReference]))
        .unwrap();
    assert_eq!(roles(trainer.id), [DeviceRole::Trainer]);

    let default = |name: &str| Bike {
        is_default: true,
        ..Bike::road(name)
    };
    let bikes = store
        .write(|w| {
            w.insert(Source::User, default("Road"))?;
            w.insert(Source::User, Bike::road("Old"))?;
            w.insert(Source::User, default("New"))?;
            w.all::<Bike>()
        })
        .unwrap();
    let defaults: Vec<_> = bikes.iter().map(|bike| bike.data.is_default).collect();
    assert_eq!(defaults, [false, false, true]);
}

#[test]
fn a_session_keeps_its_copy_of_the_workout() {
    let bench = Bench::new();
    let store = &bench.store;
    let day = date(2026, 12, 29);
    let (workout, session) = store
        .write(|w| {
            let workout = w.insert(Source::Coach, library("SS1", "Before"))?;
            let session = PlannedSession::with_workout(day, PlannedWorkout::from(&workout));
            Ok((workout, w.insert(Source::Coach, session)?))
        })
        .unwrap();
    store
        .write(|w| {
            w.edit(workout.id, |workout| {
                workout.workout.name = "After".to_owned()
            })?;
            w.delete(workout.id)
        })
        .unwrap();
    let kept = store.read(|r| r.get(session.id)).unwrap();
    assert_eq!(kept, session);
    assert_eq!(kept.data.title, "Before");
    // And can still be changed, although what it was copied from is gone.
    let moved = store
        .write(|w| w.move_session(session.id, date(2026, 12, 30)))
        .unwrap();
    assert_eq!(moved.data.moved_from, Some(day));
}

#[test]
fn the_calendar_is_read_by_day() {
    let bench = Bench::new();
    let store = &bench.store;
    store
        .write(|w| {
            for (day, title) in [(26, "c"), (24, "a"), (31, "d"), (24, "b"), (23, "z")] {
                w.insert(
                    Source::User,
                    PlannedSession::new(date(2026, 12, day), title),
                )?;
            }
            Ok(())
        })
        .unwrap();
    let titles: Vec<String> = store
        .read(|r| r.sessions_between(date(2026, 12, 24), date(2026, 12, 30)))
        .unwrap()
        .into_iter()
        .map(|session| session.data.title)
        .collect();
    assert_eq!(titles, ["a", "b", "c"]);
}

#[test]
fn a_conversation_keeps_its_order_and_goes_with_its_messages() {
    let bench = Bench::new();
    let store = &bench.store;
    let conversation = Conversation {
        taken_up: false,
        title: "Knee".to_owned(),
        backend_session: None,
        backend_provider: None,
        ride: None,
        told: None,
    };
    let id = store
        .write(|w| w.insert(Source::User, conversation))
        .unwrap()
        .id;
    let message = |speaker, text: String| Message {
        conversation: id,
        speaker,
        text,
        proposals: Vec::new(),
        looked: None,
    };
    store
        .write(|w| {
            // All within one millisecond.
            for number in 0..20 {
                w.insert(Source::User, message(Speaker::Rider, number.to_string()))?;
            }
            Ok(())
        })
        .unwrap();
    let texts = || -> Vec<String> {
        let messages = store.read(|r| r.messages(id)).unwrap();
        messages
            .into_iter()
            .map(|message| message.data.text)
            .collect()
    };
    let expected: Vec<String> = (0..20).map(|number: i32| number.to_string()).collect();
    assert_eq!(texts(), expected);
    store.write(|w| w.delete(id)).unwrap();
    assert!(texts().is_empty());
    let orphan = store.write(|w| w.insert(Source::User, message(Speaker::Coach, "?".to_owned())));
    assert!(matches!(orphan, Err(Error::Invalid { .. })));
}

#[test]
fn what_waits_for_a_platform_comes_longest_first() {
    let bench = Bench::new();
    let store = &bench.store;
    let state = |name: &str, waits_s: Option<i64>| SyncState {
        target: "intervals.icu".to_owned(),
        entity: EntityLink::Ride(Id::derived(bench.now(), name)),
        remote_id: None,
        content_hash: None,
        last_sync: None,
        told: None,
        pending: waits_s.map(|seconds| PendingOperation {
            operation: SyncOperation::Push,
            since: bench.now() - jiff::SignedDuration::from_millis(seconds * 1000 + 500),
            attempts: 0,
            not_before: None,
        }),
        upload: None,
        last_error: None,
    };
    store
        .write(|w| {
            w.set_sync_state(state("a", Some(60)))?;
            w.set_sync_state(state("b", Some(3600)))?;
            w.set_sync_state(state("c", Some(5)))?;
            w.set_sync_state(state("d", None))?;
            // Done with: one state for each thing and platform.
            w.set_sync_state(state("c", None))
        })
        .unwrap();
    let waiting = store.read(|r| r.sync_waiting("intervals.icu")).unwrap();
    let entities: Vec<_> = waiting.iter().map(|state| state.data.entity).collect();
    assert_eq!(entities, [state("b", None).entity, state("a", None).entity]);
    assert!(store.read(|r| r.sync_waiting("strava")).unwrap().is_empty());
    assert_eq!(store.read(|r| r.all::<SyncState>()).unwrap().len(), 4);
}

#[test]
fn settings_have_a_default_until_they_are_set() {
    let bench = Bench::new();
    let store = &bench.store;
    let zoom = || store.read(|r| r.setting(&settings::ZOOM)).unwrap();
    assert_eq!(zoom(), 100);
    store
        .write(|w| w.set_setting(Source::User, "interface.zoom", &SettingValue::Integer(125)))
        .unwrap();
    assert_eq!(zoom(), 125);
    assert_eq!(
        bench
            .another()
            .read(|r| r.setting(&settings::ZOOM))
            .unwrap(),
        125
    );

    let states = store.read(|r| r.settings()).unwrap();
    assert_eq!(states.len(), settings::ALL.len());
    let set: Vec<_> = states
        .iter()
        .filter(|s| s.is_set)
        .map(|s| s.spec.key)
        .collect();
    assert_eq!(set, ["interface.zoom"]);

    for (key, value) in [
        ("interface.zoom", SettingValue::Integer(1000)),
        ("no.such", SettingValue::Bool(true)),
    ] {
        let refused = store.write(|w| w.set_setting(Source::User, key, &value));
        assert!(matches!(refused, Err(Error::Setting(_))));
    }
    store.write(|w| w.reset_setting("interface.zoom")).unwrap();
    assert_eq!(zoom(), 100);
}
