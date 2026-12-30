//! Independent review: what following, stopping, changing and removing plans, and the
//! migration to plans in weeks, send to a platform. Every request is noted, and nothing is
//! deleted there but what left the calendar here. It is Thursday 2026-12-24.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use coach_core::model::{
    Change, Draft, Id, Plan, PlanDay, PlanFile, PlanSession, PlannedSession, Proposal, Record,
    SessionStatus, Source,
};
use coach_store::{DataDir, Store};
use coach_sync::platform::{
    PlatformError, Pushed, RemoteSession, RideUpload, SessionRef, SessionSource, SessionUpload,
    SyncTarget,
};
use coach_sync::queue::{Difference, SyncQueue};
use jiff::Timestamp;
use jiff::civil::{Date, date};
use jiff::tz::TimeZone;
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

const TODAY: Date = date(2026, 12, 24);
const LAST: Date = date(2028, 1, 28);
const THIS_WEEK: Date = date(2026, 12, 21);
const NEXT_WEEK: Date = date(2026, 12, 28);

/// A calendar in memory that gives each event an identifier once.
#[derive(Default)]
struct Platform {
    events: Mutex<BTreeMap<String, RemoteSession>>,
    made: AtomicUsize,
    is_offline: AtomicBool,
    log: Mutex<Vec<String>>,
}

impl Platform {
    fn said(&self, what: String) -> Result<(), PlatformError> {
        if self.is_offline.load(Ordering::Relaxed) {
            return Err(PlatformError::Offline("no".to_owned()));
        }
        self.log.lock().unwrap().push(what);
        Ok(())
    }
}

impl SyncTarget for Platform {
    fn name(&self) -> &'static str {
        "fake"
    }

    fn session_source(&self) -> Option<&dyn SessionSource> {
        Some(self)
    }

    fn text_of(&self, session: &PlannedSession) -> Result<String, PlatformError> {
        Ok(session.notes.clone())
    }

    fn push_ride(&self, _: &RideUpload<'_>) -> Result<Pushed, PlatformError> {
        panic!("no ride is sent here");
    }

    fn upsert_session(&self, upload: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        let title = &upload.session.title;
        let mut events = self.events.lock().unwrap();
        let known = upload.id.filter(|id| events.contains_key(*id));
        let what = if known.is_some() { "update" } else { "create" };
        self.said(format!("{what} {title}"))?;
        let id = known.map_or_else(
            || format!("e{}", self.made.fetch_add(1, Ordering::Relaxed)),
            str::to_owned,
        );
        let event = RemoteSession {
            id: id.clone(),
            external_id: Some(upload.external_id.to_owned()),
            date: upload.session.date,
            starts_at: upload.starts_at.unwrap_or_default(),
            title: title.clone(),
            description: upload.session.notes.clone(),
            category: None,
            has_steps: false,
            duration_s: None,
            is_kind_kept: false,
            is_replacement_refused: false,
        };
        events.insert(id, event.clone());
        Ok(event)
    }

    fn delete_session(&self, session: &SessionRef<'_>) -> Result<(), PlatformError> {
        let mut events = self.events.lock().unwrap();
        let id = session.id.expect("it is known what it is called there");
        let title = events[id].title.clone();
        self.said(format!("delete {title}"))?;
        events.remove(id);
        Ok(())
    }
}

impl SessionSource for Platform {
    fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError> {
        if self.is_offline.load(Ordering::Relaxed) {
            return Err(PlatformError::Offline("no".to_owned()));
        }
        let events = self.events.lock().unwrap();
        let there = events.values().filter(|e| (first..=last).contains(&e.date));
        Ok(there.cloned().collect())
    }

    fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError> {
        Ok(self.events.lock().unwrap().get(id).cloned())
    }
}

struct Bench {
    store: Store,
    platform: Arc<Platform>,
    root: TempDir,
}

fn open(root: &TempDir) -> Store {
    let now: Timestamp = "2026-12-24T18:00:00Z".parse().unwrap();
    Store::open_in(
        DataDir::at(root.path()),
        Arc::new(move || now),
        TimeZone::UTC,
    )
    .unwrap()
}

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        Self {
            store: open(&root),
            platform: Arc::default(),
            root,
        }
    }

    /// As the app does it: compared, what is agreed on noted, and that carried out. What
    /// was asked of the platform, sorted, and what the rider has to settle.
    fn sync(&self) -> (Vec<String>, Vec<Difference>) {
        let queue = SyncQueue::new(self.store.clone(), self.platform.clone());
        let queue = queue.in_zone(TimeZone::UTC);
        let found = queue.reconcile(&*self.platform, TODAY, LAST);
        let differences = found.unwrap_or_default();
        queue.run().unwrap();
        let mut log = std::mem::take(&mut *self.platform.log.lock().unwrap());
        log.sort();
        (log, differences)
    }

    /// The same where there is nothing to settle.
    fn sends(&self) -> Vec<String> {
        let (log, differences) = self.sync();
        assert_eq!(differences, []);
        log
    }

    fn there(&self) -> Vec<(Date, String)> {
        let events = self.platform.events.lock().unwrap();
        let mut there: Vec<_> = events.values().map(|e| (e.date, e.title.clone())).collect();
        there.sort();
        there
    }

    /// The entries to do from today on: what the calendar there has to be.
    fn here(&self) -> Vec<(Date, String)> {
        let entries = self.entries().into_iter();
        let mut here: Vec<_> = entries
            .filter(|e| e.data.status == SessionStatus::Planned && e.data.date >= TODAY)
            .map(|e| (e.data.date, e.data.title))
            .collect();
        here.sort();
        here
    }

    fn entries(&self) -> Vec<Record<PlannedSession>> {
        self.store.read(|r| r.all::<PlannedSession>()).unwrap()
    }

    fn entry(&self, title: &str) -> Record<PlannedSession> {
        let mut entries = self.entries().into_iter();
        entries.find(|e| e.data.title == title).unwrap()
    }

    fn import(&self, file: &PlanFile) -> Id<Plan> {
        let made = self.store.write(|w| w.import_plan(Source::User, file));
        made.unwrap().plan
    }

    fn slot(&self, plan: Id<Plan>, title: &str) -> Record<PlanSession> {
        let sessions = self.store.read(|r| r.plan_sessions_of(plan)).unwrap();
        sessions
            .into_iter()
            .find(|s| s.data.title == title)
            .unwrap()
    }

    fn accept(&self, change: Change) -> Id<Proposal> {
        let draft = Draft {
            changes: vec![change],
            reason: "r".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        self.store
            .write(|w| {
                let made = w.propose(Source::Coach, draft)?;
                Ok(w.accept(made.id, "")?.id)
            })
            .unwrap()
    }
}

/// A plan of these sessions: week, day, title.
fn file(name: &str, sessions: &[(u16, &str, &str)]) -> PlanFile {
    let steps = json!([{"duration_s": 300.123_456_789_012_3, "target": {"type": "ramp",
        "from": 0.1 + 0.2 + 40.0, "to": 88.123_456_789_012_34, "unit": "percent_ftp"}}]);
    let sessions: Vec<Value> = sessions
        .iter()
        .map(|(week, day, title)| {
            json!({"week": week, "day": day, "title": title, "workout": {"name": "W", "steps": steps}})
        })
        .collect();
    let file = json!({"format": "coach-plan", "version": 2, "name": name, "weeks": 4,
        "sessions": sessions});
    PlanFile::from_json(&file.to_string()).unwrap()
}

fn two_weeks(name: &str) -> PlanFile {
    file(
        name,
        &[(1, "friday", "a"), (1, "sunday", "b"), (2, "friday", "c")],
    )
}

fn log(of: &[&str]) -> Vec<String> {
    of.iter().map(|&line| line.to_owned()).collect()
}

/// Puts a database of version 10 back to what version 9 wrote: the same rows under the same
/// identifiers, without slots, weeks and standings.
fn back_to_version_9(root: &TempDir) {
    let connection = Connection::open(root.path().join("coach.db")).unwrap();
    connection
        .execute_batch(
            "PRAGMA foreign_keys = OFF;
             CREATE TABLE old (
                seq INTEGER PRIMARY KEY, id TEXT NOT NULL UNIQUE, key TEXT UNIQUE,
                source TEXT NOT NULL, revision INTEGER NOT NULL, created_ms INTEGER NOT NULL,
                updated_ms INTEGER NOT NULL, data TEXT NOT NULL CHECK (json_valid(data)),
                date TEXT GENERATED ALWAYS AS (data ->> '$.date') VIRTUAL,
                plan TEXT GENERATED ALWAYS AS (data ->> '$.plan') STORED REFERENCES plan (id),
                ride TEXT GENERATED ALWAYS AS (data ->> '$.ride') STORED UNIQUE
                    REFERENCES ride (id)
             ) STRICT;
             INSERT INTO old (seq, id, key, source, revision, created_ms, updated_ms, data)
             SELECT seq, id, key, source, revision, created_ms, updated_ms,
                    json_remove(data, '$.slot') FROM planned_session;
             DROP TABLE planned_session;
             ALTER TABLE old RENAME TO planned_session;
             CREATE INDEX planned_session_date ON planned_session (date);
             CREATE INDEX planned_session_plan ON planned_session (plan);
             DROP TABLE plan_session;
             DROP TABLE left_alone;
             UPDATE plan SET data = json_set(json_remove(data, '$.weeks', '$.standing'),
                                             '$.is_archived', json('false'));
             DELETE FROM migration WHERE version >= 10;",
        )
        .unwrap();
}

#[test]
fn after_the_migration_nothing_is_sent_and_every_event_is_still_known() {
    let mut bench = Bench::new();
    let plan = bench.import(&two_weeks("P"));
    let other = bench.import(&file("Q", &[(1, "friday", "q"), (4, "monday", "r")]));
    bench.store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    bench
        .store
        .write(|w| w.follow(other, NEXT_WEEK, 1))
        .unwrap();
    assert_eq!(bench.sends().len(), 5);
    let moved = bench.entry("b").id;
    let to = date(2026, 12, 30);
    bench.store.write(|w| w.move_session(moved, to)).unwrap();
    assert_eq!(bench.sends(), log(&["update b"]));
    let there = bench.platform.events.lock().unwrap().clone();
    let entries = bench.entries();

    let Bench {
        store,
        platform,
        root,
    } = bench;
    drop(store);
    back_to_version_9(&root);
    bench = Bench {
        store: open(&root),
        platform,
        root,
    };
    let plain = |entries: Vec<Record<PlannedSession>>| -> Vec<_> {
        let entries = entries.into_iter();
        entries
            .map(|e| {
                (
                    e.id,
                    e.revision,
                    PlannedSession {
                        slot: None,
                        ..e.data
                    },
                )
            })
            .collect()
    };
    assert!(
        bench
            .entries()
            .iter()
            .all(|entry| entry.data.slot.is_some())
    );
    assert_eq!(plain(bench.entries()), plain(entries));
    assert_eq!(bench.sends(), Vec::<String>::new());
    assert_eq!(*bench.platform.events.lock().unwrap(), there);

    // They are the same events: a change goes to the one that is there, and stopping
    // deletes those and no others.
    let entry = bench.entry("c").id;
    let day = date(2027, 1, 2);
    bench.store.write(|w| w.move_session(entry, day)).unwrap();
    assert_eq!(bench.sends(), log(&["update c"]));
    bench.store.write(|w| w.stop(plan)).unwrap();
    assert_eq!(bench.sends(), log(&["delete a", "delete b", "delete c"]));
    assert_eq!(bench.there(), bench.here());
    drop(bench.root);
}

#[test]
fn each_change_of_a_plan_sends_what_changed_and_no_more() {
    let bench = Bench::new();
    let plan = bench.import(&two_weeks("P"));
    assert_eq!(bench.sends(), log(&[]));
    bench.store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    assert_eq!(bench.sends(), log(&["create a", "create b", "create c"]));
    assert_eq!(bench.sends(), log(&[]));

    // A copy, and a plan that is only written.
    let copy = bench
        .store
        .write(|w| w.duplicate_plan(Source::User, plan, None));
    assert_eq!(bench.sends(), log(&[]));
    // Followed beside it on the same days: only its own are made, and only those go.
    let copy = copy.unwrap();
    bench.store.write(|w| w.follow(copy, THIS_WEEK, 1)).unwrap();
    assert_eq!(bench.sends(), log(&["create a", "create b", "create c"]));
    bench.store.write(|w| w.delete(copy)).unwrap();
    assert_eq!(bench.sends(), log(&["delete a", "delete b", "delete c"]));
    assert_eq!(bench.there(), bench.here());

    // Moved by hand on the calendar, and moved in the plan.
    let b = bench.entry("b").id;
    let day = date(2027, 1, 3);
    bench.store.write(|w| w.move_session(b, day)).unwrap();
    assert_eq!(bench.sends(), log(&["update b"]));
    let slot = bench.slot(plan, "c");
    let monday = PlanSession {
        week: 3,
        day: PlanDay::Monday,
        ..slot.data
    };
    let changed = bench
        .store
        .write(|w| w.change_plan_session(slot.id, monday, None));
    changed.unwrap();
    assert_eq!(bench.sends(), log(&["update c"]));

    // Stopped and followed from another Monday between two looks at it.
    bench.store.write(|w| w.stop(plan)).unwrap();
    bench.store.write(|w| w.follow(plan, NEXT_WEEK, 1)).unwrap();
    let all = [
        "create a", "create b", "create c", "delete a", "delete b", "delete c",
    ];
    assert_eq!(bench.sends(), log(&all));
    assert_eq!(bench.there(), bench.here());

    // Written anew by the coach, and taken back.
    let rewritten = bench.accept(Change::RewritePlan {
        id: plan,
        revision: None,
        plan: file("P", &[(1, "monday", "x")]),
        follow: None,
    });
    let sent = ["create x", "delete a", "delete b", "delete c"];
    assert_eq!(bench.sends(), log(&sent));
    bench.store.write(|w| w.undo(rewritten)).unwrap();
    let back = ["create a", "create b", "create c", "delete x"];
    assert_eq!(bench.sends(), log(&back));
    assert_eq!(bench.there(), bench.here());
}

#[test]
fn the_event_of_what_was_ridden_is_never_deleted() {
    let bench = Bench::new();
    let plan = bench.import(&two_weeks("P"));
    bench.store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    bench.sends();
    // Ridden today, a day early.
    let a = bench.entry("a").id;
    let done = bench.store.write(|w| {
        w.move_session(a, TODAY)?;
        w.edit(a, |session| session.status = SessionStatus::Done)
    });
    let done = done.unwrap();
    assert_eq!(bench.sends(), log(&[]));
    bench.store.write(|w| w.stop(plan)).unwrap();
    assert_eq!(bench.sends(), log(&["delete b", "delete c"]));
    bench.store.write(|w| w.follow(plan, NEXT_WEEK, 1)).unwrap();
    bench.sends();
    bench.store.write(|w| w.delete(plan)).unwrap();
    assert_eq!(bench.sends(), log(&["delete a", "delete b", "delete c"]));
    // That of the ride of today is left, here and there.
    let left = bench.entries();
    assert_eq!(left.len(), 1);
    assert_eq!((left[0].id, left[0].data.date), (done.id, TODAY));
    assert_eq!(bench.platform.events.lock().unwrap().len(), 1);
}

#[test]
fn without_a_connection_the_last_word_counts_once_it_is_back() {
    let bench = Bench::new();
    let plan = bench.import(&two_weeks("P"));
    bench.store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    bench.sends();
    let offline = |is: bool| bench.platform.is_offline.store(is, Ordering::Relaxed);
    offline(true);
    let stopped = bench.accept(Change::StopPlan {
        id: plan,
        revision: None,
    });
    let queue = SyncQueue::new(bench.store.clone(), bench.platform.clone());
    assert_eq!(queue.send_calendar(TODAY, LAST).unwrap(), 3);
    queue.run().unwrap();
    bench.store.write(|w| w.undo(stopped)).unwrap();
    offline(false);
    assert_eq!(bench.sends(), log(&[]));
    assert_eq!(bench.there(), bench.here());
}

/// What the rider changed there himself is not deleted because its plan was stopped here.
#[test]
fn what_the_rider_changed_there_is_put_to_him_when_the_plan_stops() {
    let bench = Bench::new();
    let plan = bench.import(&two_weeks("P"));
    bench.store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    bench.sends();
    for event in bench.platform.events.lock().unwrap().values_mut() {
        if event.title == "b" {
            event.description = "With the club.".to_owned();
        }
    }
    bench.store.write(|w| w.stop(plan)).unwrap();
    let (sent, differences) = bench.sync();
    assert_eq!(sent, log(&["delete a", "delete c"]));
    let [Difference::DeletedHere { theirs, .. }] = &differences[..] else {
        panic!("{differences:?}");
    };
    assert_eq!(theirs.title, "b");
}

/// A session that is put on a day gone by is moved there, too (issue 109). It is then like
/// any other of the past: its event stays when the plan stops.
#[test]
fn the_event_of_a_session_moved_to_a_day_gone_by_is_moved_and_stays() {
    let bench = Bench::new();
    let plan = bench.import(&two_weeks("P"));
    bench.store.write(|w| w.follow(plan, THIS_WEEK, 1)).unwrap();
    bench.sends();
    let slot = bench.slot(plan, "c");
    let gone_by = PlanSession {
        week: 1,
        day: PlanDay::Monday,
        ..slot.data
    };
    let changed = bench
        .store
        .write(|w| w.change_plan_session(slot.id, gone_by, None));
    changed.unwrap();
    assert_eq!(bench.sends(), log(&["update c"]));
    bench.store.write(|w| w.stop(plan)).unwrap();
    assert_eq!(bench.sends(), log(&["delete a", "delete b"]));
}
