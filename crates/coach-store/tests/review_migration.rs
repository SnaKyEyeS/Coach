//! Independent review of migration 10, from outside the store: a database of version 9 is
//! filled by hand with what a rider's own can hold, opened by this app, and every row that
//! was there is compared as text. It is Thursday 2026-12-24.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::Arc;

use coach_core::model::{
    Change, Draft, Id, Plan, PlanSession, PlannedSession, Proposal, Record, SessionStatus, Source,
    Standing, date_of,
};
use coach_store::{DataDir, Store};
use jiff::Timestamp;
use jiff::tz::TimeZone;
use rusqlite::Connection;
use serde_json::{Value, json};
use tempfile::TempDir;

const VERSION_9: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/v9.db");

fn now() -> Timestamp {
    "2026-12-24T18:00:00Z".parse().unwrap()
}

fn id<T>(name: &str) -> Id<T> {
    Id::derived(now(), name)
}

fn uuid(name: &str) -> String {
    id::<()>(name).to_string()
}

fn raw(root: &Path) -> Connection {
    Connection::open(root.join("coach.db")).unwrap()
}

fn open(root: &Path) -> Result<Store, coach_store::Error> {
    Store::open_in(DataDir::at(root), Arc::new(now), TimeZone::UTC)
}

fn put(connection: &Connection, table: &str, name: &str, key: Option<&str>, data: &Value) {
    let sql = format!(
        "INSERT INTO {table} (id, key, source, revision, created_ms, updated_ms, data)
         VALUES (?1, ?2, 'user', 4, 1000, 2000, ?3)"
    );
    let row = (uuid(name), key, data.to_string());
    connection.execute(&sql, row).unwrap();
}

/// An entry of the calendar, and what is known of it at intervals.icu.
fn entry(connection: &Connection, name: &str, plan: Option<&str>, more: Value) {
    let mut data = json!({"title": name, "status": "planned", "notes": format!("of {name}")});
    if let Some(plan) = plan {
        data["plan"] = json!(uuid(plan));
    }
    for (field, value) in more.as_object().unwrap() {
        data[field] = value.clone();
    }
    let key = data["ride"].as_str().map(|ride| format!("ride {ride}"));
    put(connection, "planned_session", name, key.as_deref(), &data);
    let state = json!({
        "target": "intervals.icu/i1", "entity": {"session": uuid(name)},
        "remote_id": format!("event of {name}"), "content_hash": "0123.4567.89ab",
        "last_sync": "2026-12-23T18:00:00Z"
    });
    let key = format!("planned_session {} on intervals.icu/i1", uuid(name));
    let state_name = format!("state of {name}");
    put(connection, "sync_state", &state_name, Some(&key), &state);
}

fn accepted(changes: Value, reversal: Value) -> Value {
    json!({"draft": {"changes": changes, "reason": "r"}, "status": "accepted",
           "decision": {"at": "2026-12-23T10:00:00Z", "reversal": reversal}})
}

fn former(data: &Value) -> Value {
    json!({"source": "coach", "created_at": "2026-12-20T00:00:00Z", "revision": 3, "data": data})
}

/// Two plans at once, one that is over, one without a session, and entries of every kind.
fn version_9() -> TempDir {
    let root = tempfile::tempdir().unwrap();
    std::fs::copy(VERSION_9, root.path().join("coach.db")).unwrap();
    let c = &raw(root.path());
    let rides: Vec<String> = c
        .prepare("SELECT id FROM ride ORDER BY seq")
        .unwrap()
        .query_map([], |row| row.get(0))
        .unwrap()
        .map(Result::unwrap)
        .collect();

    // Begins on a Wednesday, and its phases on other days than Monday.
    let season = json!({"name": "Season", "goal": {"name": "Ride", "date": "2027-01-30"},
        "phases": [{"name": "Base", "start": "2026-12-09", "end": "2026-12-30"},
                   {"name": "Build", "start": "2026-12-31", "end": "2027-01-20"}],
        "notes": "Rules.", "is_archived": false});
    put(c, "plan", "season", None, &season);
    let of = Some("season");
    // Numbers that need all of their digits.
    let workout = json!({"origin": {"id": uuid("a workout that is gone"), "revision": 2},
        "workout": {"name": "Odd", "steps": [
            {"duration_s": 300.123_456_789_012_3, "target": {"type": "ramp",
             "from": 0.1 + 0.2 + 40.0, "to": 88.123_456_789_012_34, "unit": "percent_ftp"}}]}});
    let ridden = json!({"date": "2026-12-09", "status": "done", "ride": rides[1],
                        "duration_s": 3600});
    entry(c, "ridden", of, ridden);
    // Ridden two days before it was planned for, without a ride of its own.
    let early = json!({"date": "2026-12-23", "moved_from": "2026-12-26", "status": "done",
                       "duration_s": 3600});
    entry(c, "ridden early", of, early);
    let skipped = json!({"date": "2026-12-15", "status": "skipped", "test": "ftp"});
    entry(c, "skipped", of, skipped);
    let skipped = json!({"date": "2027-01-05", "status": "skipped", "duration_s": 3600});
    entry(c, "skipped to come", of, skipped);
    entry(c, "missed", of, json!({"date": "2026-12-16"}));
    let moved = json!({"date": "2026-12-29", "moved_from": "2026-12-27", "duration_s": 3600});
    entry(c, "moved", of, moved);
    // Before the plan's first day, and after its goal.
    let before = json!({"date": "2026-12-01", "moved_from": "2026-12-10", "duration_s": 3600});
    entry(c, "moved before the first week", of, before);
    let after = json!({"date": "2027-03-01", "moved_from": "2027-01-12", "duration_s": 3600});
    entry(c, "moved past the end", of, after);
    let changed = json!({"date": "2027-01-06", "workout": workout});
    entry(c, "changed by the coach", of, changed);
    // Two of one name on one day, and one put in by hand after the goal.
    entry(
        c,
        "twin",
        of,
        json!({"date": "2027-01-07", "duration_s": 60}),
    );
    entry(
        c,
        "other twin",
        of,
        json!({"date": "2027-01-07", "duration_s": 60, "title": "twin"}),
    );
    entry(c, "after the goal", of, json!({"date": "2027-02-10"}));

    let beside = json!({"name": "Beside", "phases": [], "is_archived": true});
    put(c, "plan", "beside", None, &beside);
    entry(c, "beside", Some("beside"), json!({"date": "2027-01-07"}));
    put(
        c,
        "plan",
        "none",
        None,
        &json!({"name": "None", "phases": []}),
    );
    put(
        c,
        "plan",
        "over",
        None,
        &json!({"name": "Over", "phases": []}),
    );
    entry(c, "long ago", Some("over"), json!({"date": "2025-06-04"}));
    entry(
        c,
        "by hand",
        None,
        json!({"date": "2026-12-25", "duration_s": 7200}),
    );

    // Waiting, of version 9: made for entries of the plan.
    let content = |title: &str, date: &str| json!({"date": date, "title": title, "plan": uuid("season"), "status": "planned"});
    let waiting = json!({"status": "pending", "draft": {"reason": "r", "changes": [
        {"move_session": {"id": uuid("moved"), "revision": 4, "to": "2026-12-31"}},
        {"replace_session": {"id": uuid("after the goal"), "revision": 4,
                             "session": content("Shorter", "2027-02-11")}},
        {"create_session": content("New", "2027-01-08")},
        {"remove_session": {"id": uuid("twin"), "revision": 4}}
    ]}});
    put(c, "proposal", "waiting", None, &waiting);
    // Carried out: an entry was removed, another was changed.
    let gone = content("gone", "2027-01-09");
    let removed = accepted(
        json!([{"remove_session": {"id": uuid("gone"), "revision": 3}}]),
        json!([{"thing": {"kind": "planned_session", "id": uuid("gone"),
                          "before": former(&gone)}}]),
    );
    put(c, "proposal", "removed", None, &removed);
    let changed = accepted(
        json!([{"replace_session": {"id": uuid("beside"), "revision": 3,
                                    "session": {"date": "2027-01-07", "title": "beside"}}}]),
        json!([{"thing": {"kind": "planned_session", "id": uuid("beside"), "after": 4,
            "before": former(&json!({"date": "2027-01-04", "title": "as it was",
                "status": "planned", "plan": uuid("beside")}))}}]),
    );
    put(c, "proposal", "changed", None, &changed);
    root
}

/// Every column of every row, by identifier; the content apart.
fn rows(root: &Path, table: &str) -> BTreeMap<String, (String, Value)> {
    let connection = raw(root);
    let sql = format!(
        "SELECT id, format('%d|%s|%s|%d|%d|%d', seq, coalesce(key, '-'), source, revision,
                           created_ms, updated_ms), data
         FROM {table}"
    );
    let mut statement = connection.prepare(&sql).unwrap();
    let rows = statement.query_map([], |row| {
        let data: String = row.get(2)?;
        let data = serde_json::from_str(&data).unwrap();
        Ok((row.get::<_, String>(0)?, (row.get::<_, String>(1)?, data)))
    });
    rows.unwrap().map(Result::unwrap).collect()
}

/// Migration 15 rewrites why something has not gone to a platform, and nothing else.
fn without_reasons<K: Ord>(mut rows: BTreeMap<K, (String, Value)>) -> BTreeMap<K, (String, Value)> {
    for (_, data) in rows.values_mut() {
        if let Some(data) = data.as_object_mut() {
            data.remove("last_error");
        }
        if let Some(told) = data.get_mut("told").and_then(Value::as_object_mut) {
            told.remove("refused");
        }
    }
    rows
}

const UNTOUCHED: [&str; 7] = [
    "ride",
    "sync_state",
    "workout",
    "log_entry",
    "message",
    "course",
    "profile_entry",
];

fn is_same_calendar(before: &BTreeMap<String, (String, Value)>, root: &Path) {
    let after = rows(root, "planned_session");
    assert_eq!(after.len(), before.len());
    for (row, (history, mut data)) in before.clone() {
        let (history_after, data_after) = &after[&row];
        assert_eq!(*history_after, history, "{data}");
        if data.get("plan").is_some() {
            assert!(data_after["slot"].is_string(), "{data_after}");
            data["slot"] = data_after["slot"].clone();
        }
        assert_eq!(*data_after, data);
    }
}

fn entries(store: &Store) -> Vec<Record<PlannedSession>> {
    store.read(|r| r.all::<PlannedSession>()).unwrap()
}

#[test]
fn nothing_of_the_calendar_moves_or_is_made_anew_and_a_second_start_changes_nothing() {
    let root = version_9();
    let calendar = rows(root.path(), "planned_session");
    let others = UNTOUCHED.map(|table| rows(root.path(), table));
    let store = open(root.path()).unwrap();
    is_same_calendar(&calendar, root.path());
    for (table, before) in UNTOUCHED.iter().zip(&others) {
        let after = without_reasons(rows(root.path(), table));
        assert_eq!(after, without_reasons(before.clone()), "{table}");
    }
    assert!(root.path().join("backups").read_dir().unwrap().count() > 0);

    // Each entry of a followed plan has its session where following would have put it.
    let plans = store.read(|r| r.all::<Plan>()).unwrap();
    assert_eq!(plans.len(), 5);
    let mut followed = Vec::new();
    for plan in &plans {
        let Standing::Followed { starts, from_week } = plan.data.standing else {
            continue;
        };
        followed.push(plan.data.name.as_str());
        for row in store.read(|r| r.sessions_of(plan.id)).unwrap() {
            let slot: Record<PlanSession> = store.read(|r| r.get(row.data.slot.unwrap())).unwrap();
            let planned_for = row.data.moved_from.unwrap_or(row.data.date);
            let placed = date_of(starts, from_week, slot.data.week, slot.data.day);
            assert_eq!(placed, Some(planned_for), "{}", row.data.title);
            assert!(slot.data.week <= plan.data.weeks);
            assert_eq!(slot.data.title, row.data.title);
            assert_eq!(slot.data.workout, row.data.workout);
        }
    }
    // The plan of the fixture is followed too: it has a session to come.
    followed.sort_unstable();
    assert_eq!(followed, ["Beside", "Season", "To the goal"]);
    store.read(|r| r.all::<Proposal>()).unwrap();
    drop(store);

    let all = |root: &Path| {
        let tables = [
            "plan",
            "plan_session",
            "planned_session",
            "proposal",
            "sync_state",
        ];
        tables.map(|table| rows(root, table))
    };
    let once = all(root.path());
    drop(open(root.path()).unwrap());
    assert_eq!(all(root.path()), once);
}

#[test]
fn what_waited_can_be_accepted_and_what_was_done_taken_back() {
    let root = version_9();
    let store = open(root.path()).unwrap();
    let day = |name: &str| {
        let entry = store.read(|r| r.find(id::<PlannedSession>(name))).unwrap();
        entry.map(|entry| (entry.data.date.to_string(), entry.data.title))
    };
    let on = |day: &str, title: &str| Some((day.to_owned(), title.to_owned()));
    store.write(|w| w.accept(id("waiting"), "")).unwrap();
    assert_eq!(day("moved"), on("2026-12-31", "moved"));
    assert_eq!(day("after the goal"), on("2027-02-11", "Shorter"));
    assert_eq!(day("twin"), None);
    assert_eq!(
        entries(&store)
            .iter()
            .filter(|e| e.data.title == "New")
            .count(),
        1
    );
    store.write(|w| w.undo(id("waiting"))).unwrap();
    assert_eq!(day("moved"), on("2026-12-29", "moved"));
    assert_eq!(day("twin"), on("2027-01-07", "twin"));

    store.write(|w| w.undo(id("removed"))).unwrap();
    assert_eq!(day("gone"), on("2027-01-09", "gone"));
    store.write(|w| w.undo(id("changed"))).unwrap();
    assert_eq!(day("beside"), on("2027-01-04", "as it was"));
}

#[test]
fn stopping_the_plan_of_before_leaves_what_was_ridden() {
    let root = version_9();
    let store = open(root.path()).unwrap();
    let ridden = |store: &Store| {
        let of = store.read(|r| r.sessions_of(id("season"))).unwrap();
        let done = of
            .into_iter()
            .filter(|e| e.data.status == SessionStatus::Done);
        done.collect::<Vec<_>>()
    };
    let before = ridden(&store);
    assert_eq!(before.len(), 2);
    store.write(|w| w.stop(id("season"))).unwrap();
    assert_eq!(ridden(&store), before);
    assert_eq!(store.read(|r| r.sessions_of(id("season"))).unwrap(), before);
    // Another plan and what is of none are nobody's business.
    let left = |name| entries(&store).iter().any(|entry| entry.data.title == name);
    assert!(left("beside") && left("by hand") && left("long ago"));
}

/// It fails in the SQL after the old table is gone, and in the step after it.
#[test]
fn a_migration_that_fails_half_way_leaves_the_old_database() {
    for (obstacle, remove) in [
        (
            "CREATE INDEX planned_session_slot ON plan (seq)",
            "DROP INDEX planned_session_slot",
        ),
        (
            "CREATE TRIGGER full BEFORE UPDATE ON proposal
             BEGIN SELECT RAISE(ABORT, 'the disk is full'); END",
            "DROP TRIGGER full",
        ),
    ] {
        let root = version_9();
        // Something of the last step that is to be converted.
        let plan = json!({"format": "coach-plan", "version": 1, "name": "P",
            "sessions": [{"date": "2027-01-05", "title": "s"}]});
        let proposal = json!({"status": "pending",
            "draft": {"reason": "r", "changes": [{"create_plan": plan}]}});
        put(&raw(root.path()), "proposal", "plan", None, &proposal);
        raw(root.path()).execute_batch(obstacle).unwrap();
        let tables = ["plan", "planned_session", "proposal", "sync_state", "ride"];
        let before = tables.map(|table| rows(root.path(), table));
        open(root.path()).unwrap_err();
        assert_eq!(tables.map(|table| rows(root.path(), table)), before);
        let version: u32 = raw(root.path())
            .query_row("SELECT max(version) FROM migration", [], |row| row.get(0))
            .unwrap();
        assert_eq!(version, 9);
        raw(root.path()).execute_batch(remove).unwrap();
        open(root.path()).unwrap();
        is_same_calendar(&before[1], root.path());
    }
}

/// Phases of version 9 could begin on any day. Two that share a week must not make the plan
/// longer than it is: "ends on the goal" counts back from its last week.
#[test]
fn phases_that_share_the_last_week_do_not_make_the_plan_longer() {
    let root = version_9();
    let plan = json!({"name": "Taper", "goal": {"name": "Race", "date": "2027-01-09"},
        "phases": [{"name": "Base", "start": "2026-12-28", "end": "2027-01-06"},
                   {"name": "Race days", "start": "2027-01-07", "end": "2027-01-09"}]});
    let c = &raw(root.path());
    put(c, "plan", "taper", None, &plan);
    entry(c, "first", Some("taper"), json!({"date": "2026-12-29"}));
    entry(c, "last", Some("taper"), json!({"date": "2027-01-08"}));
    let store = open(root.path()).unwrap();
    let plan = store.read(|r| r.get(id::<Plan>("taper"))).unwrap().data;
    assert_eq!(plan.weeks, 2, "{:?}", plan.phases);
}

/// The coach's proposal to remove a plan, as version 9 kept it: with the revision the plan
/// had. A removal is now made for the plan with all it holds, so this one is refused, says
/// why, and can be proposed anew: the app is in beta, and no effort goes into upgrade paths.
#[test]
fn a_removal_that_waited_through_the_migration_is_refused_and_proposed_anew() {
    let root = version_9();
    let waiting = json!({"status": "pending", "draft": {"reason": "r", "changes": [
        {"remove_plan": {"id": uuid("beside"), "revision": 4}}
    ]}});
    put(&raw(root.path()), "proposal", "removal", None, &waiting);
    let store = open(root.path()).unwrap();
    let plan = id::<Plan>("beside");
    let refused = store.write(|w| w.accept(id("removal"), "")).unwrap_err();
    assert_eq!(
        refused.to_string(),
        "the plan has changed since: ask for it again"
    );
    let anew = Draft {
        changes: vec![Change::RemovePlan {
            id: plan,
            revision: None,
        }],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = store.write(|w| w.propose(Source::Coach, anew)).unwrap();
    store.write(|w| w.accept(made.id, "")).unwrap();
    assert!(store.read(|r| r.find(plan)).unwrap().is_none());
}

/// Four hundred plans whose phases follow one another by days, as version 9 let them, of any
/// length and with any gaps. In weeks they are in order and within the plan, none is lost,
/// and every week that had a phase has one.
#[test]
fn any_phases_of_before_are_phases_in_weeks() {
    let root = version_9();
    let monday = jiff::civil::date(2027, 1, 4);
    let mut dice = 7_u64;
    let mut below = |limit: u64| {
        dice = dice.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1);
        i64::try_from((dice >> 33) % limit).unwrap()
    };
    let mut made = Vec::new();
    let connection = raw(root.path());
    connection.execute_batch("BEGIN").unwrap();
    for number in 0..400 {
        let mut day = below(5);
        let mut phases = Vec::new();
        let mut had = std::collections::BTreeSet::new();
        for index in 0..=below(6) {
            let end = day + below(if number % 2 == 0 { 4 } else { 24 });
            let on = |day: i64| {
                monday
                    .saturating_add(jiff::Span::new().days(day))
                    .to_string()
            };
            phases.push(
                json!({"name": format!("<{index}>"), "notes": format!("[{index}]"),
                               "start": on(day), "end": on(end)}),
            );
            had.extend(day / 7 + 1..=end / 7 + 1);
            day = end + 1 + below(9) * below(2);
        }
        let name = format!("random {number}");
        let plan = json!({"name": name, "phases": phases});
        put(&connection, "plan", &name, None, &plan);
        made.push((name, phases, had));
    }
    connection.execute_batch("COMMIT").unwrap();
    let store = open(root.path()).unwrap();
    for (name, phases, had) in made {
        let plan = store.read(|r| r.get(id::<Plan>(&name))).unwrap().data;
        let last = *had.last().unwrap();
        assert_eq!(i64::from(plan.weeks), last, "{phases:?}");
        let told = format!("{:?}", plan.phases);
        for index in 0..phases.len() {
            assert!(told.contains(&format!("<{index}>")), "{phases:?}: {told}");
            assert!(told.contains(&format!("[{index}]")), "{phases:?}: {told}");
        }
        let has: std::collections::BTreeSet<i64> = plan
            .phases
            .iter()
            .flat_map(|phase| phase.first_week..=phase.last_week)
            .map(i64::from)
            .collect();
        let lost: Vec<_> = had.difference(&has).collect();
        assert!(
            lost.is_empty(),
            "weeks {lost:?} have no phase any more: {phases:?}: {told}"
        );
    }
}
