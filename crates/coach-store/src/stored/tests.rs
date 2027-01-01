use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use coach_core::model::settings::{self, SettingValue};
use coach_core::model::{
    Bike, Conversation, CourseInfo, Device, LastRace, LibraryWorkout, LogEntry, Message, Plan,
    PlanSession, PlannedSession, PlannedTest, ProfileEntry, Proposal, Ride, SyncState,
};
use coach_core::problem::Validate as _;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _};
use rusqlite::Connection;
use serde_json::{Value, json};

use super::{SetAside, samples};
use crate::schema::{MIGRATIONS, Migration, migrate};
use crate::{DataDir, Entity, Error, Reader, Store};

const NEXT: Migration = Migration {
    name: "next",
    sql: "UPDATE plan SET data = json_set(data, '$.name', 'Migrated')",
    step: None,
};

/// What this version knows, and one more.
fn and_next() -> Vec<Migration> {
    MIGRATIONS.iter().copied().chain([NEXT]).collect()
}

/// The database that version `version` of the app wrote, with [`samples`] in it.
fn fixture(version: usize) -> PathBuf {
    let name = format!("{}/fixtures/v{version}.db", env!("CARGO_MANIFEST_DIR"));
    name.into()
}

/// A data directory with nothing but that database, as somebody has it who used that
/// version.
fn directory_of(version: usize) -> tempfile::TempDir {
    let root = tempfile::tempdir().unwrap();
    fs::copy(fixture(version), root.path().join("coach.db")).unwrap();
    root
}

fn open_at(root: &Path, now: Timestamp) -> Store {
    Store::open_in(DataDir::at(root), Arc::new(move || now), TimeZone::UTC).unwrap()
}

fn open(root: &Path) -> Store {
    open_at(root, samples::now())
}

/// What a store has told of so far, and what it will.
fn listen(store: &Store) -> Arc<Mutex<Vec<SetAside>>> {
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&told);
    store.on_set_aside(move |rows| heard.lock().unwrap().extend_from_slice(rows));
    told
}

/// The tables of the entities.
fn tables(connection: &Connection) -> Vec<String> {
    let sql = "SELECT m.name FROM sqlite_schema m WHERE m.type = 'table' AND EXISTS
               (SELECT 1 FROM pragma_table_info(m.name) WHERE name = 'data')";
    let mut statement = connection.prepare(sql).unwrap();
    let names = statement.query_map([], |row| row.get(0)).unwrap();
    names.map(Result::unwrap).collect()
}

/// Every row of the entities' tables, as text. The names in its JSON are sorted: which crates
/// are built decides whether a value keeps the order it was made in.
fn rows(database: &Path) -> BTreeMap<String, String> {
    let connection = Connection::open(database).unwrap();
    let mut rows = BTreeMap::new();
    for table in tables(&connection) {
        let sql = format!(
            "SELECT id, format('%s %s %d %d %d', key, source, revision, created_ms,
             updated_ms), data FROM {table}"
        );
        let mut statement = connection.prepare(&sql).unwrap();
        let read = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)));
        for (id, row, data) in read
            .unwrap()
            .map(Result::<(String, String, String), _>::unwrap)
        {
            let mut value = serde_json::from_str(&data).unwrap_or(Value::String(data));
            value.sort_all_objects();
            rows.insert(format!("{table} {id}"), format!("{row} {value}"));
        }
    }
    rows
}

/// The rows of the tables that no migration since the fixtures has rewritten: version 10
/// rewrites plans and what stands for them, which the tests in `plans_migration` see to, and
/// version 15 the reasons in what stands on a platform (`sync_problem_migration`).
fn kept(mut rows: BTreeMap<String, String>) -> BTreeMap<String, String> {
    const REWRITTEN: [&str; 5] = [
        "plan ",
        "planned_session ",
        "plan_session ",
        "proposal ",
        "sync_state ",
    ];
    rows.retain(|row, _| !REWRITTEN.iter().any(|table| row.starts_with(table)));
    assert!(rows.len() > 20);
    rows
}

/// How many rows of each table can be read, by table.
fn readable(store: &Store) -> BTreeMap<&'static str, u32> {
    fn count<T: Entity>(reader: &Reader<'_>, counts: &mut BTreeMap<&'static str, u32>) {
        counts.insert(T::TABLE, reader.all::<T>().unwrap().len() as u32);
    }
    let read = store.read(|reader| {
        let mut counts = BTreeMap::new();
        count::<ProfileEntry>(reader, &mut counts);
        count::<Bike>(reader, &mut counts);
        count::<Device>(reader, &mut counts);
        count::<LibraryWorkout>(reader, &mut counts);
        count::<Plan>(reader, &mut counts);
        count::<PlanSession>(reader, &mut counts);
        count::<PlannedSession>(reader, &mut counts);
        count::<Ride>(reader, &mut counts);
        count::<CourseInfo>(reader, &mut counts);
        count::<Proposal>(reader, &mut counts);
        count::<LogEntry>(reader, &mut counts);
        count::<Conversation>(reader, &mut counts);
        count::<Message>(reader, &mut counts);
        count::<SyncState>(reader, &mut counts);
        count::<LastRace>(reader, &mut counts);
        Ok(counts)
    });
    read.unwrap()
}

/// How many there are.
fn present(database: &Path) -> BTreeMap<String, u32> {
    let connection = Connection::open(database).unwrap();
    let count = |table: &String| {
        let sql = format!("SELECT count(*) FROM {table}");
        connection.query_row(&sql, [], |row| row.get(0)).unwrap()
    };
    let tables = tables(&connection);
    tables.iter().map(|t| (t.clone(), count(t))).collect()
}

/// If this fails, a stored type has changed: see "Changing what is stored" in
/// `schema.rs`.
#[test]
fn what_is_written_is_what_this_version_writes() {
    let root = tempfile::tempdir().unwrap();
    let store = open(root.path());
    store.write(samples::write).unwrap();
    let path = fixture(MIGRATIONS.len());
    if !path.exists() && std::env::var_os("COACH_WRITE_FIXTURE").is_some() {
        store.copy_to(&path).unwrap();
    }
    let (now, then) = (rows(&root.path().join("coach.db")), rows(&path));
    for (row, then) in &then {
        assert_eq!(
            now.get(row),
            Some(then),
            "{row} is stored otherwise than version {} does: this needs a migration",
            MIGRATIONS.len()
        );
    }
    assert_eq!(now.len(), then.len());
}

/// The promise to whoever has data: the directory of each version ever used opens, and
/// nothing in it is lost.
#[test]
fn the_data_of_every_version_is_read_whole() {
    for version in 1..=MIGRATIONS.len() {
        let root = directory_of(version);
        let database = root.path().join("coach.db");
        let before = present(&database);
        assert!(before.values().sum::<u32>() > 30, "{before:?}");
        let store = open(root.path());
        let told = listen(&store);
        let read = readable(&store);
        let read: BTreeMap<String, u32> = read
            .into_iter()
            .map(|(t, count)| (t.to_owned(), count))
            .collect();
        // A table that is new has nothing from before.
        for (table, count) in &before {
            assert_eq!(read.get(table), Some(count), "version {version}, {table}");
        }
        let settings = store.read(|reader| reader.settings()).unwrap();
        assert!(settings.iter().any(|state| state.is_set));
        // A tier of the worlds under its old name is not taken, and that is all that is told.
        let told: Vec<String> = told
            .lock()
            .unwrap()
            .iter()
            .map(|row| row.id.clone())
            .collect();
        // Data written since version 11 began has the new name.
        let old_name = (version <= 10).then_some(settings::WORLDS_QUALITY.spec.key);
        assert_eq!(told, Vec::from_iter(old_name), "version {version}");
        // And every setting that was set is one still, or was moved by a migration, or is
        // no setting any more.
        let connection = Connection::open(&database).unwrap();
        let mut keys = connection.prepare("SELECT key FROM setting").unwrap();
        for key in keys.query_map([], |row| row.get::<_, String>(0)).unwrap() {
            let key = key.unwrap();
            let gone = key == "worlds.directory";
            assert!(
                gone || settings::find(&key).is_some(),
                "version {version}, {key}"
            );
        }
        let has_copy = store.last_backup() == Some(samples::now());
        assert!(has_copy, "version {version}");
    }
}

/// What the owner has: a data directory of version 2, with proposals that wait. It is copied
/// as it was before anything is done to it, nothing of it is lost, and an earlier proposal
/// can then give way in part.
#[test]
fn from_version_2_a_waiting_proposal_can_give_way_in_part() {
    let root = directory_of(2);
    let database = root.path().join("coach.db");
    // One that can be carried out, in the words of version 2.
    let add = |day: &str, title: &str| {
        let session = json!({"date": day, "title": title, "status": "planned"});
        json!({"create_session": session})
    };
    let changes = [
        add("2026-12-26", "One"),
        add("2026-12-27", "Two"),
        add("2026-12-28", "Three"),
    ];
    let draft = json!({"changes": changes, "reason": "Because."});
    alter(root.path(), "proposal", |data| {
        if data["status"] == "pending" {
            data["draft"] = draft.clone();
        }
    });
    let before = rows(&database);
    let store = open(root.path());
    assert_eq!(kept(rows(&database)), kept(before.clone()));

    let copies = fs::read_dir(store.data_dir().backups()).unwrap();
    let mut copies = copies.map(|entry| entry.unwrap().path());
    let suffix = format!("-before-version-{}.db", MIGRATIONS.len());
    let is_it = |path: &PathBuf| path.to_string_lossy().ends_with(&suffix);
    let copy = &copies.find(is_it).unwrap();
    assert_eq!(rows(copy), before);
    let copied = Connection::open(copy).unwrap();
    assert_eq!(crate::schema::version(&copied).unwrap(), 2);

    let waiting = store.read(|r| r.proposals(coach_core::model::ProposalStatus::Pending));
    let waiting = waiting.unwrap().remove(0);
    let count = waiting.data.draft.changes.len();
    assert!(count > 2 && waiting.data.fallen.is_empty());
    let given = store
        .write(|w| w.give_way(waiting.id, &[1], "replaced"))
        .unwrap();
    assert_eq!(given.data.draft.changes.len(), count - 1);
    assert_eq!(given.data.fallen[0].change, waiting.data.draft.changes[1]);
    drop(store);
    let again = open(root.path()).read(|r| r.get(waiting.id)).unwrap();
    assert_eq!(again.data, given.data);
}

/// What the owner has today: a data directory of version 3. It is copied as it was, everything
/// in it is there afterwards as it was, and a race can be kept in it.
#[test]
fn from_version_3_everything_is_there_and_a_race_can_be_kept() {
    let root = directory_of(3);
    let database = root.path().join("coach.db");
    let before = rows(&database);
    let store = open(root.path());
    assert_eq!(kept(rows(&database)), kept(before.clone()));
    let name = copies(root.path())
        .into_iter()
        .find(|name| name.contains("-before-version-"));
    let copy = root.path().join("backups").join(name.unwrap());
    assert_eq!(rows(&copy), before);
    let copied = Connection::open(&copy).unwrap();
    assert_eq!(crate::schema::version(&copied).unwrap(), 3);
    drop(copied);

    let last = |store: &Store| store.read(|reader| reader.last_race()).unwrap();
    assert_eq!(last(&store), None);
    let race = samples::last_race();
    let keep = |race: &LastRace| store.write(|writer| writer.set_last_race(race.clone()));
    keep(&race).unwrap();
    assert_eq!(last(&store), Some(race.clone()));
    // There is only one.
    let other = LastRace {
        is_customized: false,
        ..race
    };
    keep(&other).unwrap();
    assert_eq!(present(&database)["last_race"], 1);
    drop(store);
    assert_eq!(last(&open(root.path())), Some(other));
    let mut after = rows(&database);
    after.retain(|row, _| !row.starts_with("last_race"));
    assert_eq!(kept(after), kept(before));
}

/// What the owner has now: a data directory of version 4. Its rides were no races, and are as
/// they were; its last race too.
#[test]
fn from_version_4_the_rides_are_what_they_were() {
    let root = directory_of(4);
    let database = root.path().join("coach.db");
    let before = rows(&database);
    let store = open(root.path());
    assert_eq!(kept(rows(&database)), kept(before));
    let copy = copies(root.path());
    assert!(copy.iter().any(|name| name.contains("-before-version-")));
    let (rides, race) = store
        .read(|reader| Ok((reader.all::<Ride>()?, reader.last_race()?)))
        .unwrap();
    assert!(!rides.is_empty() && race.is_some());
    assert!(rides.iter().all(|ride| ride.data.facts.race.is_none()));
}

/// One that cannot be read is told, and is no reason not to keep the next.
#[test]
fn a_race_that_cannot_be_read_gives_way_to_the_next() {
    let root = directory_of(MIGRATIONS.len());
    alter(root.path(), "last_race", |data| {
        data["preset"]["level"] = json!("impossible");
        // What another build has written besides is passed over.
        data["from_another_day"] = json!(1);
    });
    let store = open(root.path());
    let told = listen(&store);
    let last = || store.read(|reader| reader.last_race()).unwrap();
    assert_eq!(last(), None);
    let sentence =
        "The race you prepared last cannot be read. The next one you prepare takes its place.";
    let told: Vec<_> = told
        .lock()
        .unwrap()
        .iter()
        .map(|r| r.sentence.clone())
        .collect();
    assert_eq!(told, [sentence]);
    let race = samples::last_race();
    store
        .write(|writer| writer.set_last_race(race.clone()))
        .unwrap();
    assert_eq!(last(), Some(race));
}

/// Version 7 could keep the gear that a rider had stated for his trainer. Nothing reads it any more: it is
/// taken out, and the bicycle is read.
#[test]
fn from_version_7_the_stated_gear_is_gone() {
    let root = directory_of(7);
    let database = root.path().join("coach.db");
    let bikes = || {
        let written = rows(&database);
        let bikes = written.into_iter().filter(|(row, _)| row.contains("bike"));
        bikes.map(|(_, data)| data).collect::<Vec<_>>()
    };
    assert!(bikes().iter().any(|data| data.contains("on_trainer")));
    let store = open(root.path());
    let read = store.read(|reader| reader.all::<Bike>()).unwrap();
    assert!(!read.is_empty());
    assert_eq!(read.len(), bikes().len());
    assert!(!bikes().iter().any(|data| data.contains("on_trainer")));
}

/// A released migration is never edited: a new database is made exactly as the old ones
/// were.
#[test]
fn released_migrations_are_what_they_were() {
    let schema = |connection: &Connection| -> Vec<(String, Option<String>)> {
        let sql = "SELECT name, sql FROM sqlite_schema ORDER BY name";
        let mut statement = connection.prepare(sql).unwrap();
        let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
        rows.unwrap().map(Result::unwrap).collect()
    };
    for version in 1..=MIGRATIONS.len() {
        let mut connection = Connection::open_in_memory().unwrap();
        let now = samples::now().to_zoned(TimeZone::UTC);
        migrate(&mut connection, &MIGRATIONS[..version], &now).unwrap();
        let then = Connection::open(fixture(version)).unwrap();
        assert_eq!(schema(&connection), schema(&then), "version {version}");
    }
}

/// Changes the content of rows behind the store's back.
fn alter(root: &Path, table: &str, change: impl Fn(&mut Value)) {
    let connection = Connection::open(root.join("coach.db")).unwrap();
    let sql = format!("SELECT id, data FROM {table}");
    let mut statement = connection.prepare(&sql).unwrap();
    let rows = statement.query_map([], |row| Ok((row.get(0)?, row.get(1)?)));
    let rows: Vec<(String, String)> = rows.unwrap().map(Result::unwrap).collect();
    for (id, data) in rows {
        let mut data = serde_json::from_str(&data).unwrap();
        change(&mut data);
        let sql = format!("UPDATE {table} SET data = ?2 WHERE id = ?1");
        connection.execute(&sql, (id, data.to_string())).unwrap();
    }
}

/// What a build of another day has written besides is no reason not to read a row.
#[test]
fn a_field_that_is_not_known_is_passed_over() {
    let root = directory_of(1);
    let path = root.path();
    // Each kind of object there is, by the place where it is found.
    let places: &[(&str, &[&str])] = &[
        ("profile_entry", &["", "/value/heart_rate_zones"]),
        ("bike", &["", "/gearing"]),
        ("device", &[""]),
        ("plan", &["", "/goal", "/phases/0"]),
        ("workout", &[""]),
        ("course", &[""]),
        (
            "ride",
            &[
                "",
                "/journal",
                "/facts",
                "/facts/shape/0",
                "/facts/best_powers/0",
                "/annotations",
            ],
        ),
        ("planned_session", &["", "/workout", "/workout/origin"]),
        (
            "proposal",
            &[
                "",
                "/draft",
                "/draft/changes/0/set_profile",
                "/draft/changes/1/set_setting",
                "/draft/changes/4/replace_session",
                "/draft/changes/4/replace_session/session",
                "/draft/changes/10/create_plan",
                "/draft/changes/10/create_plan/sessions/0",
                "/draft/changes/10/create_plan/workouts/0",
                "/decision",
                "/decision/reversal/0/thing",
                "/decision/reversal/0/thing/before",
            ],
        ),
        ("log_entry", &[""]),
        ("conversation", &[""]),
        ("message", &[""]),
        ("sync_state", &["", "/pending"]),
    ];
    for (table, places) in places {
        let found = Mutex::new(0);
        alter(path, table, |data| {
            for place in *places {
                if let Some(Value::Object(object)) = data.pointer_mut(place) {
                    object.insert("from_another_day".to_owned(), json!({"a": [1]}));
                    *found.lock().unwrap() += 1;
                }
            }
        });
        assert!(*found.lock().unwrap() >= places.len(), "{table}");
    }
    let store = open(path);
    let told = listen(&store);
    let present = present(&path.join("coach.db"));
    for (table, count) in readable(&store) {
        assert_eq!(present[table], count, "{table}: {:?}", told.lock().unwrap());
    }
}

/// The scenario of the review: one row of the calendar does not parse any more.
#[test]
fn a_row_that_cannot_be_read_is_told_and_the_others_are_there() {
    let root = directory_of(1);
    alter(root.path(), "planned_session", |data| {
        if data["title"] == "Skipped" {
            data["status"] = json!("somewhere else");
        }
    });
    let store = open(root.path());
    let sessions = || {
        let read = store.read(|reader| reader.all::<PlannedSession>());
        read.unwrap()
    };
    assert_eq!(sessions().len(), 2);
    let told = listen(&store);
    // Once, however often it is come upon.
    sessions();
    let told = told.lock().unwrap().clone();
    let [row] = &told[..] else {
        panic!("{told:?}");
    };
    assert_eq!(
        row.sentence,
        "The planned session \"Skipped\" of 2026-12-26 cannot be read and is left out. \
         It is still in the data."
    );
    assert!(row.reason.contains("somewhere else"), "{}", row.reason);

    // Asked for by name it is not taken for missing, and it is not written over.
    let id = row.id.parse().unwrap();
    let found = store.read(|reader| reader.get::<PlannedSession>(id));
    assert!(matches!(found, Err(Error::Unreadable { .. })), "{found:?}");
    // To whoever only looks at something else with it, it is not there.
    let found = store.read(|reader| reader.find::<PlannedSession>(id));
    assert_eq!(found.unwrap(), None);
    let found = store.write(|writer| writer.find::<PlannedSession>(id));
    assert!(matches!(found, Err(Error::Unreadable { .. })), "{found:?}");
    let edited = store.write(|writer| writer.edit::<PlannedSession>(id, |_| {}));
    assert!(matches!(edited, Err(Error::Unreadable { .. })));
    assert_eq!(present(&root.path().join("coach.db"))["planned_session"], 3);
}

/// Whatever it is that cannot be read: the rider learns which one.
#[test]
fn every_kind_has_something_to_be_known_by() {
    let root = directory_of(1);
    let connection = Connection::open(root.path().join("coach.db")).unwrap();
    for (table, name) in [
        (
            "profile_entry",
            "The profile value \"birth_year from 2026-12-03\"",
        ),
        ("device", "The device \"Everything\""),
        ("workout", "The workout \"Sweet spot\""),
        ("ride", "The ride \"Before dinner\" of 2026-12-24"),
        ("message", "The message \"Words."),
        ("sync_state", "The sync state \"course "),
    ] {
        // One field less, whichever comes first that the type cannot do without.
        let sql = format!("UPDATE {table} SET data = json_remove(data, ?1)");
        let field = match table {
            "profile_entry" => "$.value",
            "device" => "$.capabilities",
            "workout" => "$.workout.steps",
            "ride" => "$.origin",
            "message" => "$.speaker",
            _ => "$.target",
        };
        connection.execute(&sql, [field]).unwrap();
        let store = open(root.path());
        readable(&store);
        let told = listen(&store);
        let told = told.lock().unwrap();
        let is_told = told.iter().any(|row| row.sentence.starts_with(name));
        assert!(is_told, "{name}: {told:#?}");
    }
}

/// A field renamed without a migration: the rider has one sentence, not a hundred.
#[test]
fn many_of_a_kind_are_told_as_one() {
    let root = directory_of(1);
    alter(root.path(), "sync_state", |data| {
        data.as_object_mut().unwrap().remove("target");
    });
    alter(root.path(), "bike", |data| {
        data.as_object_mut().unwrap().remove("name");
    });
    let store = open(root.path());
    readable(&store);
    let told = listen(&store);
    let sentences = SetAside::tell(&told.lock().unwrap());
    assert_eq!(sentences.len(), 2, "{sentences:#?}");
    assert!(sentences[0].starts_with("The bike cannot be read"));
    assert!(sentences[1].starts_with("7 things of the kind \"sync state\""));
}

#[test]
fn a_setting_that_is_not_taken_any_more_is_told() {
    let root = directory_of(1);
    let connection = Connection::open(root.path().join("coach.db")).unwrap();
    let sql = "UPDATE setting SET value = '\"huge\"' WHERE key = 'interface.zoom'";
    connection.execute(sql, []).unwrap();
    let store = open(root.path());
    let told = listen(&store);
    let settings = store.read(|reader| reader.settings()).unwrap();
    let zoom = settings
        .iter()
        .find(|state| state.spec.key == "interface.zoom");
    assert!(matches!(zoom.unwrap().value, SettingValue::Integer(100)));
    let told = told.lock().unwrap();
    assert!(told[0].sentence.contains("is at its default"), "{told:?}");
}

/// The names of the copies.
fn copies(root: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(root.join("backups")) else {
        return Vec::new();
    };
    let mut names: Vec<_> = entries
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[test]
fn there_is_a_copy_of_each_day_and_not_of_all_days() {
    let root = tempfile::tempdir().unwrap();
    let path = root.path();
    let day = |days: i64| {
        let time = samples::now() + (days * 24).hours();
        open_at(path, time)
    };
    let store = day(0);
    store.write(samples::write).unwrap();
    assert_eq!(copies(path), [""; 0]);
    assert_eq!(store.last_backup(), None);
    drop(store);
    // At the next start, and once a day.
    assert_eq!(day(0).last_backup(), Some(samples::now()));
    day(0);
    assert_eq!(copies(path), ["2026-12-24T18-00-00Z.db"]);
    let copy = path.join("backups").join(&copies(path)[0]);
    let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode(&copy), 0o600);
    assert_eq!(mode(&path.join("backups")), 0o700);
    assert_eq!(rows(&copy), rows(&path.join("coach.db")));

    for days in 1..20 {
        assert_eq!(day(days).backup_problem(), None);
    }
    let kept = copies(path);
    assert_eq!(kept.len(), 14, "{kept:?}");
    assert_eq!(kept[13], "2027-01-12T18-00-00Z.db");
    assert_eq!(kept[0], "2026-12-30T18-00-00Z.db");
}

/// Whoever takes a copy back has what there was.
#[test]
fn a_copy_can_take_the_place_of_the_database() {
    let root = directory_of(1);
    let path = root.path();
    drop(open(path));
    let before = rows(&path.join("coach.db"));
    fs::write(path.join("coach.db"), "no database").unwrap();
    for extra in ["coach.db-wal", "coach.db-shm"] {
        let _ = fs::remove_file(path.join(extra));
    }
    let failed = Store::open(DataDir::at(path)).unwrap_err().to_string();
    assert!(failed.contains("not a database"), "{failed}");
    let copy = path.join("backups").join(&copies(path)[0]);
    fs::copy(copy, path.join("coach.db")).unwrap();
    open(path);
    assert_eq!(rows(&path.join("coach.db")), before);
}

#[test]
fn a_copy_that_cannot_be_made_is_told_and_no_migration_goes_without() {
    let root = directory_of(MIGRATIONS.len());
    let path = root.path();
    fs::write(path.join("backups"), "in the way").unwrap();
    let store = open(path);
    assert!(store.backup_problem().is_some());
    drop(store);
    let before = rows(&path.join("coach.db"));
    let known = and_next();
    let next = || {
        let clock = Arc::new(samples::now);
        Store::open_with_migrations(DataDir::at(path), clock, TimeZone::UTC, &known)
    };
    assert!(matches!(next(), Err(Error::Io { .. })));
    assert_eq!(rows(&path.join("coach.db")), before);

    fs::remove_file(path.join("backups")).unwrap();
    let store = next().unwrap();
    let plans = store.read(|reader| reader.all::<Plan>()).unwrap();
    assert_eq!(plans[0].data.name, "Migrated");
    let all = copies(path);
    assert_eq!(
        all,
        [
            format!("2026-12-24T18-00-00Z-before-version-{}.db", known.len()),
            "2026-12-24T18-00-00Z.db".to_owned()
        ]
    );
    // What was before: the app of that day can go on with it.
    assert_eq!(rows(&path.join("backups").join(&all[0])), before);
}

/// The owner starts yesterday's Coach on today's data.
#[test]
fn the_data_of_a_newer_app_is_left_alone() {
    let root = directory_of(MIGRATIONS.len());
    let path = root.path();
    let clock = Arc::new(samples::now);
    let next = and_next();
    let opened = Store::open_with_migrations(DataDir::at(path), clock, TimeZone::UTC, &next);
    drop(opened.unwrap());
    let files = || (copies(path), rows(&path.join("coach.db")));
    let before = files();
    let refused = Store::open(DataDir::at(path)).unwrap_err();
    let now = MIGRATIONS.len() as u32;
    assert!(matches!(
        refused,
        Error::NewerDatabase { found, known } if (found, known) == (now + 1, now)
    ));
    let words = refused.to_string();
    assert!(words.contains("newer Coach"), "{words}");
    assert_eq!(files(), before);
}

/// Version 1 took a session without a workout for an FTP test by its name.
#[test]
fn a_test_session_of_version_1_becomes_one_that_says_so() {
    let root = directory_of(1);
    alter(root.path(), "planned_session", |data| {
        let object = data.as_object_mut().unwrap();
        object.remove("workout");
        object.insert("duration_s".to_owned(), json!(2700));
        let title = match object["status"].as_str().unwrap() {
            "planned" => "My FTP test",
            // What is done stays as it was.
            "done" => "FTP test",
            _ => "Outdoors",
        };
        object.insert("title".to_owned(), json!(title));
    });
    let store = open(root.path());
    let sessions = store.read(|reader| reader.all::<PlannedSession>()).unwrap();
    assert_eq!(sessions.len(), 3);
    for session in sessions.into_iter().map(|record| record.data) {
        let is_test = session.title == "My FTP test";
        assert_eq!(
            session.test,
            is_test.then_some(PlannedTest::Ftp),
            "{session:?}"
        );
        assert_eq!(session.duration_s, (!is_test).then_some(2700));
        assert_eq!(session.validate(), Ok(()));
    }
}
