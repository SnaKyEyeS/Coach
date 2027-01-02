//! A trial of two corrections on the real service, which the owner has allowed once. **It
//! was run on 2026-12-24 and went as it should. It is not to be run again without his word.**
//! One planned workout is made on a day far ahead that has nothing on it, changed once,
//! looked at and deleted. What is to be seen: no `uid` is sent, and a change
//! says nothing of the type and keeps the time of day that is there.
//!
//! A test run reaches no other computer (`coach_sync::net`); the command clears that openly.
//!
//! ```text
//! COACH_LOOPBACK_ONLY=0 COACH_REAL_ICU=1 INTERVALS_ICU_ATHLETE_ID=... INTERVALS_ICU_API_KEY=... \
//!     cargo test -p coach-sync --test real_service -- \
//!     --ignored --exact trial::the_trial_of_the_two_corrections --nocapture
//! ```
//!
//! It goes through the app's own store, queue and client, and through the gate, which lets
//! one thing be made, changed once, and deleted. If anything goes wrong it stops, deletes
//! what it has made, and tries nothing again. No identifier is printed: should something be
//! left there, its name and its day tell which.

use coach_core::model::{EntityLink, PlannedSession, Source};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde_json::Value;

use crate::gate::{Gate, Limits, Made, id_of, say};
use crate::{AppSide, SESSION, field, workout, yes};

/// Days ahead of today: more than six months.
const AHEAD: i64 = 200;
/// Days looked at until one has nothing on it.
const DAYS: i64 = 10;

fn learn(what: &str, is_so: &str) {
    say(&format!("  -> {what}: {is_so}"));
}

fn on(gate: &Gate, day: Date) -> Result<Vec<Value>, String> {
    let athlete = gate.athlete();
    let path = format!("/athlete/{athlete}/events?oldest={day}&newest={day}");
    let found = gate.read(&path)?;
    let found = found.as_ref().and_then(Value::as_array);
    found
        .cloned()
        .ok_or_else(|| "the day is no list".to_owned())
}

/// Says what the service has of the entry, and gives it.
fn look(gate: &Gate, made: &Made) -> Result<Value, String> {
    let there = gate.read(&made.path(gate.athlete()))?;
    let there = there.ok_or("the entry is not there")?;
    for name in ["name", "start_date_local", "type", "category", "indoor"] {
        learn(name, &field(&there, name));
    }
    let has = |name: &str| {
        if there[name].is_null() {
            "none"
        } else {
            "there is one"
        }
    };
    learn("uid", has("uid"));
    let is_ours = there["external_id"]
        .as_str()
        .is_some_and(|id| id.starts_with("coach-session-"));
    learn("external_id is the app's", yes(is_ours));
    Ok(there)
}

/// What was sent last, and the status it was answered with.
fn tell_write(gate: &Gate, method: &str) -> Result<Value, String> {
    let seen = gate.seen();
    let last = seen.last().filter(|seen| seen.method == method);
    let last = last.ok_or_else(|| format!("no {method} was sent"))?;
    learn(
        &format!("{method} answered with status"),
        &last.status.to_string(),
    );
    let fields: Vec<&str> = last
        .sent
        .as_object()
        .map(|sent| sent.keys().map(String::as_str).collect())
        .unwrap_or_default();
    learn("fields that were sent", &fields.join(", "));
    learn(
        "nothing was sent in the address",
        yes(last.query.is_empty()),
    );
    Ok(last.sent.clone())
}

fn run(gate: &Gate, day: Date) -> Result<(), String> {
    let app = AppSide::new(gate);
    let link = |id| EntityLink::Session(id);
    let sent = |what: &str| -> Result<(), String> {
        let report = app.queue.run().map_err(|error| error.to_string())?;
        if (report.done, report.failed, report.refused, report.held) == (1, 0, 0, 0) {
            Ok(())
        } else {
            Err(format!("{what} did not go through"))
        }
    };

    say("\nIt is made");
    let session = PlannedSession::with_workout(day, workout(90.0));
    let id = app
        .store
        .write(|writer| writer.insert(Source::User, session))
        .map_err(|error| error.to_string())?
        .id;
    app.queue
        .send_session(id)
        .map_err(|error| error.to_string())?;
    sent("the new session")?;
    let new = tell_write(gate, "POST")?;
    learn("no uid was sent", yes(new.get("uid").is_none()));
    let left = gate.left();
    let [made] = &left[..] else {
        return Err("it is not known what was made".to_owned());
    };
    let before = look(gate, made)?;

    say("\nIt is changed once: its name and its steps");
    app.store
        .write(|writer| {
            writer.edit(id, |session| {
                session.title = format!("{SESSION} 2");
                session.workout = Some(workout(95.0).into());
            })
        })
        .map_err(|error| error.to_string())?;
    app.queue
        .send_session(id)
        .map_err(|error| error.to_string())?;
    sent("the change")?;
    let change = tell_write(gate, "PUT")?;
    learn("no uid was sent", yes(change.get("uid").is_none()));
    learn("no type was sent", yes(change.get("type").is_none()));
    let after = look(gate, made)?;
    for name in ["start_date_local", "type"] {
        learn(
            &format!("{name} is as it was"),
            yes(before[name] == after[name]),
        );
    }
    let is_new = after["name"] == format!("{SESSION} 2").as_str()
        && after["description"]
            .as_str()
            .is_some_and(|text| text.contains("95%"));
    learn("the new name and the new steps are there", yes(is_new));
    let changed = after.as_object().into_iter().flatten();
    let changed: Vec<&str> = changed
        .filter(|(name, value)| before[name.as_str()] != **value)
        .map(|(name, _)| name.as_str())
        .collect();
    learn("fields that are others now", &changed.join(", "));

    say("\nIt is deleted");
    let entity = link(id);
    app.store
        .write(|writer| writer.delete(id))
        .map_err(|error| error.to_string())?;
    app.queue
        .withdraw(entity)
        .map_err(|error| error.to_string())?;
    sent("the deletion")?;
    let seen = gate.seen();
    let status = seen.last().map_or(0, |seen| seen.status);
    learn("DELETE answered with status", &status.to_string());
    Ok(())
}

/// Deletes what this run has made, once. Whatever fails is told and not tried again.
fn clean_up(gate: &Gate, day: Date) -> Result<(), String> {
    // Something may have been made whose answer never came. The day had nothing on it.
    for entry in on(gate, day)? {
        let is_mine = entry["name"]
            .as_str()
            .is_some_and(|name| name.starts_with(SESSION));
        if let Some(id) = id_of(&entry).filter(|_| is_mine) {
            gate.adopt(Made::Entry(id));
        }
    }
    for made in gate.left() {
        say("\nCleaning up");
        let (status, _) = gate.ask("DELETE", &made.path(gate.athlete()), None)?;
        learn("DELETE answered with status", &status.to_string());
    }
    Ok(())
}

/// The whole of it. True if everything went as it should and the day is as it was.
fn trial(server: &str, athlete: &str, key: &str) -> bool {
    let gate = Gate::with(server, athlete, key, Limits::TRIAL, true);
    let first = jiff::Zoned::now().date() + AHEAD.days();
    let free = (0..DAYS)
        .map(|days| first + days.days())
        .find_map(|day| match on(&gate, day) {
            Ok(found) if found.is_empty() => Some(Ok(day)),
            Ok(_) => None,
            Err(error) => Some(Err(error)),
        });
    let day = match free {
        Some(Ok(day)) => day,
        Some(Err(error)) => {
            say(&format!("Nothing was written: {error}"));
            return false;
        }
        None => {
            say("Nothing was written: every day looked at has something on it");
            return false;
        }
    };
    say(&format!("\n{day} has nothing on it"));
    let result = run(&gate, day);
    if let Err(why) = &result {
        say(&format!("\nSTOPPED: {why}"));
    }
    let cleaned = clean_up(&gate, day);
    if let Err(why) = &cleaned {
        say(&format!("\nIt could not be cleaned up: {why}"));
    }
    let is_empty = matches!(on(&gate, day), Ok(found) if found.is_empty());
    learn("the day is as it was, with nothing on it", yes(is_empty));
    if !is_empty {
        say(&format!(
            "LOOK AT {day}: \"{SESSION}\" may have to be deleted by hand"
        ));
    }
    learn("writes in all", &gate.writes().to_string());
    result.is_ok() && cleaned.is_ok() && is_empty
}

#[test]
#[ignore = "writes to a real account: see the head of this file"]
fn the_trial_of_the_two_corrections() {
    let (athlete, key) = crate::real_account();
    assert!(trial(crate::REAL_SERVER, &athlete, &key), "see above");
}

mod rehearsal {
    use serde_json::json;

    use super::trial;
    use crate::server::{ATHLETE, Habits, KEY, Server};

    fn rehearse(habits: Habits) -> (bool, usize, usize) {
        let server = Server::new(habits);
        let foreign =
            json!({"id": 77, "name": "His own", "start_date_local": "2026-12-26T00:00:00"});
        server
            .contents
            .lock()
            .unwrap()
            .entries
            .push(foreign.clone());
        let is_good = trial(&server.address, ATHLETE, KEY);
        let contents = server.contents.lock().unwrap();
        assert!(contents.entries.contains(&foreign));
        (is_good, contents.writes, contents.entries.len())
    }

    #[test]
    fn it_makes_changes_and_deletes_one_thing() {
        assert_eq!(rehearse(Habits::default()), (true, 3, 1));
    }

    #[test]
    fn whatever_fails_it_stops_and_leaves_nothing() {
        for write in 1..=3 {
            for is_done in [false, true] {
                let habits = Habits {
                    breaks_at: (!is_done).then_some(write),
                    breaks_after: is_done.then_some(write),
                    ..Habits::default()
                };
                let why = format!("{habits:?}");
                let (is_good, writes, left) = rehearse(habits);
                assert_eq!((is_good, left), (false, 1), "{why}");
                assert!((write..=4).contains(&writes), "{why}: {writes} writes");
            }
        }
    }
}
