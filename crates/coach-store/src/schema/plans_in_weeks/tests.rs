//! A database of version 9 with everything that version 10 has to think about, and what
//! it is afterwards. It is now 2026-12-24, a Thursday.

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{Arc, Mutex};

use coach_core::model::{
    Change, EntityLink, Id, Plan, PlanDay, PlanSession, PlannedSession, Proposal, Record, Ride,
    SessionStatus, Standing,
};
use jiff::Timestamp;
use jiff::civil::date;
use jiff::tz::TimeZone;
use rusqlite::Connection;
use serde_json::{Value, json};

use crate::schema::{MIGRATIONS, migrate};
use crate::{DataDir, Store};

fn now() -> Timestamp {
    "2026-12-24T18:00:00Z".parse().unwrap()
}

fn id<T>(name: &str) -> Id<T> {
    Id::derived(now(), name)
}

fn uuid(name: &str) -> String {
    id::<()>(name).to_string()
}

fn insert(connection: &Connection, table: &str, name: &str, data: &Value) {
    let sql = format!(
        "INSERT INTO {table} (id, source, revision, created_ms, updated_ms, data)
         VALUES (?1, 'coach', 3, 1000, 2000, ?2)"
    );
    connection
        .execute(&sql, (uuid(name), data.to_string()))
        .unwrap();
}

fn session(connection: &Connection, name: &str, plan: Option<&str>, more: Value) {
    let mut data = json!({"title": name, "duration_s": 3600, "status": "planned"});
    if let Some(plan) = plan {
        data["plan"] = json!(uuid(plan));
    }
    for (field, value) in more.as_object().unwrap() {
        data[field] = value.clone();
    }
    insert(connection, "planned_session", name, &data);
}

/// The file of a proposed plan, as version 1 wrote it.
fn old_file(first: &str) -> Value {
    json!({
        "format": "coach-plan", "version": 1, "name": "Proposed",
        "goal": {"name": "Ride", "date": "2027-01-16"},
        "phases": [{"name": "Base", "start": first, "end": "2027-01-03"}],
        "sessions": [
            {"date": first, "title": "p1", "duration_s": 3600},
            {"date": "2027-01-16", "title": "p2", "duration_s": 3600}
        ]
    })
}

fn old_plan(name: &str) -> Value {
    json!({
        "name": name,
        "goal": {"name": "Ride", "date": "2027-01-16"},
        "phases": [
            {"name": "Base", "start": "2026-12-08", "end": "2026-12-27"},
            {"name": "Build", "start": "2026-12-28", "end": "2027-01-16"}
        ],
        "is_archived": false
    })
}

fn proposal(status: &str, changes: Value, reversal: Option<Value>) -> Value {
    let mut data = json!({"draft": {"changes": changes, "reason": "r"}, "status": status});
    if let Some(reversal) = reversal {
        data["decision"] = json!({"at": "2026-12-23T10:00:00Z", "reversal": reversal});
    }
    data
}

/// The database that version 9 has written.
fn write_version_9(root: &Path) {
    let mut connection = Connection::open(root.join("coach.db")).unwrap();
    let today = now().to_zoned(TimeZone::UTC);
    migrate(&mut connection, &MIGRATIONS[..9], &today).unwrap();
    // A ride, taken from the fixture.
    let fixture = concat!(env!("CARGO_MANIFEST_DIR"), "/fixtures/v9.db");
    connection
        .execute("ATTACH DATABASE ?1 AS fixture", [fixture])
        .unwrap();
    connection
        .execute_batch(
            "INSERT INTO ride (seq, id, key, source, revision, created_ms, updated_ms, data)
             SELECT seq, id, key, source, revision, created_ms, updated_ms, data
             FROM fixture.ride;
             DETACH DATABASE fixture;",
        )
        .unwrap();
    let ride: String = connection
        .query_row("SELECT id FROM ride ORDER BY seq LIMIT 1", [], |row| {
            row.get(0)
        })
        .unwrap();

    let c = &connection;
    insert(c, "plan", "running", &old_plan("Running"));
    let done = json!({"date": "2026-12-08", "status": "done", "ride": ride});
    session(c, "done", Some("running"), done);
    let skipped = json!({"date": "2026-12-15", "status": "skipped"});
    session(c, "skipped", Some("running"), skipped);
    session(c, "missed", Some("running"), json!({"date": "2026-12-22"}));
    let moved = json!({"date": "2026-12-29", "moved_from": "2026-12-26"});
    session(c, "moved", Some("running"), moved);
    session(c, "later", Some("running"), json!({"date": "2027-01-12"}));

    let mut aside = old_plan("Aside, to come");
    aside["is_archived"] = json!(true);
    aside["phases"] = json!([]);
    insert(c, "plan", "aside", &aside);
    session(c, "to come", Some("aside"), json!({"date": "2026-12-24"}));

    insert(
        c,
        "plan",
        "over",
        &json!({"name": "Over", "is_archived": true, "phases": [
            {"name": "A", "start": "2026-11-30", "end": "2026-12-02"},
            {"name": "B", "start": "2026-12-03", "end": "2026-12-06"}
        ]}),
    );
    session(c, "old", Some("over"), json!({"date": "2026-12-01"}));
    let ended = json!({"date": "2026-12-23", "status": "done"});
    session(c, "ended", Some("over"), ended);

    let empty = json!({"name": "Empty", "goal": {"name": "Ride", "date": "2027-04-03"}});
    insert(c, "plan", "empty", &empty);
    insert(c, "plan", "bare", &json!({"name": "Bare"}));
    session(c, "own", None, json!({"date": "2026-12-25"}));

    let replace = json!({"replace_plan": {"id": uuid("running"), "plan": old_plan("Renamed")}});
    let mut pending = proposal(
        "pending",
        json!([{"create_plan": old_file("2026-12-28")}, replace]),
        None,
    );
    pending["fallen"] = json!([{"place": 2, "because": "b", "change":
        {"create_plan": old_file("2026-12-28")}}]);
    insert(c, "proposal", "pending", &pending);

    let made_plan = json!([{"thing": {"kind": "plan", "id": uuid("gone"), "after": 1}}]);
    let accepted = proposal(
        "accepted",
        json!([{"create_plan": old_file("2026-12-28")}]),
        Some(made_plan),
    );
    insert(c, "proposal", "accepted", &accepted);
    // A move that was carried out: taking it back gives the entry its content of before.
    let former = json!({"date": "2027-01-11", "title": "later", "duration_s": 3600,
        "status": "planned", "plan": uuid("running")});
    let moving = json!([{"thing": {"kind": "planned_session", "id": uuid("later"), "after": 3,
        "before": {"source": "coach", "created_at": "2026-12-20T00:00:00Z", "revision": 2,
                   "data": former}}}]);
    let change = json!([{"move_session": {"id": uuid("later"), "to": "2027-01-12"}}]);
    insert(
        c,
        "proposal",
        "moved",
        &proposal("accepted", change, Some(moving)),
    );
}

/// Identity and history of every row, and its content.
fn rows(root: &Path, table: &str) -> BTreeMap<String, (String, Value)> {
    let connection = Connection::open(root.join("coach.db")).unwrap();
    let sql = format!(
        "SELECT id, format('%s %d %d %d', source, revision, created_ms, updated_ms), data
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

fn open(root: &Path) -> (Store, Arc<Mutex<Vec<String>>>) {
    let store = Store::open_in(DataDir::at(root), Arc::new(now), TimeZone::UTC).unwrap();
    let told = Arc::new(Mutex::new(Vec::new()));
    let heard = Arc::clone(&told);
    store.on_set_aside(move |rows| {
        let mut heard = heard.lock().unwrap();
        heard.extend(rows.iter().map(ToString::to_string));
    });
    (store, told)
}

fn plan(store: &Store, name: &str) -> Record<Plan> {
    store.read(|r| r.get(id(name))).unwrap()
}

#[test]
fn every_entry_of_the_calendar_is_where_it_was_and_the_plans_have_their_sessions() {
    let root = tempfile::tempdir().unwrap();
    write_version_9(root.path());
    let calendar = rows(root.path(), "planned_session");
    let rides = rows(root.path(), "ride");
    let (store, told) = open(root.path());

    assert_eq!(rows(root.path(), "ride"), rides);
    let after = rows(root.path(), "planned_session");
    assert_eq!(after.len(), calendar.len());
    for (row, (history, mut data)) in calendar {
        let (history_after, data_after) = after[&row].clone();
        assert_eq!(history_after, history, "{data}");
        if data.get("plan").is_some() {
            data["slot"] = json!(row);
        }
        assert_eq!(data_after, data);
    }
    let sessions = store.read(|r| r.all::<PlannedSession>()).unwrap();
    assert_eq!(sessions.len(), 9);
    assert_eq!(store.read(|r| r.all::<Ride>()).unwrap().len(), rides.len());

    let followed = Standing::Followed {
        starts: date(2026, 12, 7),
        from_week: 1,
    };
    let running = plan(&store, "running").data;
    assert_eq!((running.standing, running.weeks), (followed, 6));
    let phases: Vec<_> = running
        .phases
        .iter()
        .map(|p| (p.first_week, p.last_week))
        .collect();
    assert_eq!(phases, [(1, 3), (4, 6)]);
    let aside = plan(&store, "aside").data;
    assert_eq!(
        aside.standing,
        Standing::Followed {
            starts: date(2026, 12, 21),
            from_week: 1
        }
    );
    let over = plan(&store, "over").data;
    assert_eq!((over.standing, over.weeks), (Standing::NotFollowed, 4));
    // They shared a week.
    let phases: Vec<_> = over
        .phases
        .iter()
        .map(|p| (p.first_week, p.last_week))
        .collect();
    assert_eq!(phases, [(1, 1), (2, 2)]);
    let empty = plan(&store, "empty").data;
    assert_eq!((empty.standing, empty.weeks), (Standing::NotFollowed, 1));
    assert_eq!(plan(&store, "bare").data.weeks, 1);
    // The identity of a plan is as it was: what waits still applies to it.
    assert_eq!(plan(&store, "running").revision, 3);

    // Each entry of a plan is a session of it, at the day it was first planned for.
    let slots = store.read(|r| r.plan_sessions_of(id("running"))).unwrap();
    let slots: Vec<_> = slots
        .iter()
        .map(|s| (s.data.title.as_str(), s.data.week, s.data.day))
        .collect();
    assert_eq!(
        slots,
        [
            ("done", 1, PlanDay::Tuesday),
            ("skipped", 2, PlanDay::Tuesday),
            ("missed", 3, PlanDay::Tuesday),
            ("moved", 3, PlanDay::Saturday),
            ("later", 6, PlanDay::Tuesday),
        ]
    );
    let slot = store.read(|r| r.get(id::<PlanSession>("moved"))).unwrap();
    assert_eq!(slot.source, coach_core::model::Source::Coach);
    assert_eq!(store.read(|r| r.all::<PlanSession>()).unwrap().len(), 8);
    store.read(|r| r.all::<Plan>()).unwrap();
    store.read(|r| r.all::<Proposal>()).unwrap();
    assert_eq!(*told.lock().unwrap(), Vec::<String>::new());

    // And it goes on: stopped, what was ridden stays.
    store.write(|w| w.stop(id("running"))).unwrap();
    let left = store.read(|r| r.sessions_of(id("running"))).unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].data.status, SessionStatus::Done);
}

#[test]
fn the_proposals_are_read_and_the_waiting_one_can_be_accepted() {
    let root = tempfile::tempdir().unwrap();
    write_version_9(root.path());
    let (store, told) = open(root.path());
    let read = |name: &str| {
        let record = store.read(|r| r.get(id::<Proposal>(name))).unwrap();
        record.data
    };

    let pending = read("pending");
    let Change::CreatePlan { plan, follow } = &pending.draft.changes[0] else {
        panic!("{:?}", pending.draft.changes);
    };
    assert_eq!(plan.weeks, 3);
    let sessions: Vec<_> = plan.sessions.iter().map(|s| (s.week, s.day)).collect();
    assert_eq!(sessions, [(1, PlanDay::Monday), (3, PlanDay::Saturday)]);
    let follow = follow.unwrap();
    assert_eq!(follow.starts, Some(date(2026, 12, 28)));
    let Change::ReplacePlan { plan, .. } = &pending.draft.changes[1] else {
        panic!("{:?}", pending.draft.changes);
    };
    assert_eq!((plan.name.as_str(), plan.weeks), ("Renamed", 6));
    assert!(matches!(
        pending.fallen[0].change,
        Change::CreatePlan { follow: None, .. }
    ));
    // Carried out on plans: it cannot be taken back.
    let accepted = read("accepted");
    assert_eq!(accepted.decision.unwrap().reversal, []);
    assert_eq!(*told.lock().unwrap(), Vec::<String>::new());

    let made = store.write(|w| w.accept(id("pending"), "")).unwrap();
    let created = made.data.decision.unwrap().created;
    let [EntityLink::Plan(new)] = created[..] else {
        panic!("{created:?}");
    };
    let entries = store.read(|r| r.sessions_of(new)).unwrap();
    let days: Vec<_> = entries.iter().map(|s| s.data.date).collect();
    assert_eq!(days, [date(2026, 12, 28), date(2027, 1, 16)]);
    assert_eq!(plan_of(&store, "running").name, "Renamed");
    assert!(matches!(
        plan_of(&store, "running").standing,
        Standing::Followed { .. }
    ));

    // What was not on a plan can still be taken back, and leaves the entry its slot.
    store.write(|w| w.undo(id("moved"))).unwrap();
    let entry = store
        .read(|r| r.get(id::<PlannedSession>("later")))
        .unwrap();
    assert_eq!(entry.data.date, date(2027, 1, 11));
    assert_eq!(entry.data.slot, Some(id("later")));
}

fn plan_of(store: &Store, name: &str) -> Plan {
    plan(store, name).data
}

/// A session of a plan made by the migration has the identifier of its entry: a change of
/// both at once must not take the one for the other.
#[test]
fn a_session_of_a_plan_and_its_entry_share_an_identifier_and_nothing_else() {
    let root = tempfile::tempdir().unwrap();
    write_version_9(root.path());
    let (store, _) = open(root.path());
    let slot: Id<PlanSession> = id("later");
    let mut session = store.read(|r| r.get(slot)).unwrap().data;
    session.title = "Changed".to_owned();
    let changes = vec![
        Change::MoveSession {
            id: id("later"),
            revision: None,
            to: date(2027, 1, 13),
        },
        Change::ChangePlanSession {
            id: slot,
            revision: None,
            session,
        },
    ];
    let draft = coach_core::model::Draft {
        changes,
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = store
        .write(|w| {
            let proposal = w.propose(coach_core::model::Source::Coach, draft)?;
            w.accept(proposal.id, "")
        })
        .unwrap();
    let entry = || {
        store
            .read(|r| r.get(id::<PlannedSession>("later")))
            .unwrap()
    };
    assert_eq!(
        (entry().data.title, entry().data.date),
        ("Changed".to_owned(), date(2027, 1, 13))
    );
    store.write(|w| w.undo(made.id)).unwrap();
    assert_eq!(
        (entry().data.title, entry().data.date),
        ("later".to_owned(), date(2027, 1, 12))
    );
    assert_eq!(store.read(|r| r.get(slot)).unwrap().data.title, "later");
}
