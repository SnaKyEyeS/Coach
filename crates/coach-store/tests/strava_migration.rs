//! Migration 12 from outside: a store of version 11 with rides is opened by this app, and
//! every row and every file that was there is compared as it was written.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use coach_core::model::Ride;
use coach_store::{DataDir, Store};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use rusqlite::Connection;
use rusqlite::types::Value;

const VERSION_11: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/v11.db");

const VERSION: &str = "SELECT max(version) FROM migration";

fn now() -> Timestamp {
    "2026-12-29T18:00:00Z".parse().unwrap()
}

/// Every row of every table, by its table.
fn rows(root: &Path) -> BTreeMap<String, Vec<Vec<String>>> {
    let connection = Connection::open(root.join("coach.db")).unwrap();
    let mut names = connection
        .prepare("SELECT name FROM sqlite_master WHERE type = 'table' ORDER BY name")
        .unwrap();
    let names: Vec<String> = names
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    let all = |name: &String| {
        let mut query = connection
            .prepare(&format!("SELECT * FROM \"{name}\""))
            .unwrap();
        let wide = query.column_count();
        let read = |row: &rusqlite::Row<'_>| {
            let cell = |at| format!("{:?}", row.get::<_, Value>(at).unwrap());
            Ok((0..wide).map(cell).collect::<Vec<_>>())
        };
        let mut rows: Vec<Vec<String>> = query
            .query_map([], read)
            .unwrap()
            .map(Result::unwrap)
            .collect();
        rows.sort();
        (name.clone(), rows)
    };
    names.iter().map(all).collect()
}

fn version(root: &Path) -> i64 {
    let connection = Connection::open(root.join("coach.db")).unwrap();
    connection.query_row(VERSION, [], |row| row.get(0)).unwrap()
}

#[test]
fn a_store_of_version_11_keeps_every_row_and_every_file_of_a_ride() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fs::copy(VERSION_11, root.join("coach.db")).unwrap();
    assert_eq!(version(root), 11);
    let before = rows(root);
    let rides = before["ride"].len();
    assert!(rides > 0 && !before["sync_state"].is_empty());
    // What a ride's folder holds, also one that the index does not know.
    let folder = root.join("rides").join("2026-12-01T18-00-00Z");
    fs::create_dir_all(&folder).unwrap();
    for name in ["journal.jsonl", "ride.fit", "state.json"] {
        fs::write(folder.join(name), format!("not a real {name}")).unwrap();
    }

    let open = || Store::open_in(DataDir::at(root), Arc::new(now), TimeZone::UTC).unwrap();
    // Twice: the second start has nothing to do.
    for _ in 0..2 {
        let store = open();
        let kept = store.read(|reader| reader.all::<Ride>()).unwrap();
        assert_eq!(kept.len(), rides);
        drop(store);
        assert_eq!(version(root), 15);
        let after = rows(root);
        // Migration 15 rewrites the reasons in what stands on a platform; see its own test.
        let rewritten = ["migration", "sync_state"];
        for (table, rows) in before
            .iter()
            .filter(|(t, _)| !rewritten.contains(&t.as_str()))
        {
            assert_eq!(after.get(table), Some(rows), "{table}");
        }
        assert_eq!(after["sync_state"].len(), before["sync_state"].len());
        for name in ["journal.jsonl", "ride.fit", "state.json"] {
            let text = fs::read_to_string(folder.join(name)).unwrap();
            assert_eq!(text, format!("not a real {name}"));
        }
    }
    // And the one from before is there still, as it was.
    let copies = fs::read_dir(root.join("backups")).unwrap();
    let is_old = |entry: fs::DirEntry| {
        let copy = Connection::open(entry.path()).ok()?;
        let version: i64 = copy.query_row(VERSION, [], |row| row.get(0)).ok()?;
        (version == 11).then_some(())
    };
    assert_eq!(copies.map(Result::unwrap).filter_map(is_old).count(), 1);
}
