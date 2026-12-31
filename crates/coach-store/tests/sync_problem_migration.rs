//! Migration 15: a store of version 14 whose states hold the reasons as sentences.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::sync::Arc;

use coach_core::model::{ProblemKind, SyncState};
use coach_store::{DataDir, Store};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use rusqlite::Connection;

const VERSION_14: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/v14.db");

#[test]
fn a_stored_sentence_becomes_its_kind_and_what_was_given_up_stays_given_up() {
    let root = tempfile::tempdir().unwrap();
    let root = root.path();
    fs::copy(VERSION_14, root.join("coach.db")).unwrap();
    let sentences = [
        (
            "no connection: the server was not found",
            ProblemKind::Offline,
        ),
        ("no answer: it took too long", ProblemKind::NoAnswer),
        ("the credentials were refused", ProblemKind::Unauthorised),
        ("too many requests", ProblemKind::RateLimited),
        (
            "nothing is taken from this account for now",
            ProblemKind::Suspended,
        ),
        ("the platform has not finished it", ProblemKind::Unfinished),
        (
            "given up after 12 attempts: the server has a fault (status 502)",
            ProblemKind::Earlier,
        ),
    ];
    let connection = Connection::open(root.join("coach.db")).unwrap();
    let ids: Vec<String> = connection
        .prepare("SELECT id FROM sync_state ORDER BY id")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();
    assert!(ids.len() >= sentences.len(), "{ids:?}");
    for (id, (sentence, _)) in ids.iter().zip(sentences) {
        let set = "UPDATE sync_state SET data = json_set(data, '$.last_error', ?2,
                   '$.told.refused', 'duplicate of activity 12') WHERE id = ?1";
        assert_eq!(connection.execute(set, [id.as_str(), sentence]).unwrap(), 1);
    }
    drop(connection);

    let now = || "2026-12-31T12:00:00Z".parse::<Timestamp>().unwrap();
    let store = Store::open_in(DataDir::at(root), Arc::new(now), TimeZone::UTC).unwrap();
    let states = store.read(|reader| reader.all::<SyncState>()).unwrap();
    assert_eq!(states.len(), ids.len());
    for (id, (sentence, kind)) in ids.iter().zip(sentences) {
        let state = states.iter().find(|s| s.id.to_string() == *id).unwrap();
        let problem = state.data.last_error.as_ref().unwrap();
        assert_eq!(problem.kind, kind, "{sentence}");
        let refused = state.data.told.as_ref().unwrap().refused.as_ref().unwrap();
        assert_eq!(refused.kind, ProblemKind::Earlier);
    }
}
