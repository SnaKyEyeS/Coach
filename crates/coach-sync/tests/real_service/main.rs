//! The first real write to intervals.icu: one planned session and one ride are written to
//! the owner's account by the app's own code, looked at, and deleted again. He has allowed
//! exactly this (decision 291). It is run by hand, once, and never by the usual tests:
//!
//! A test run reaches no other computer (`coach_sync::net`); the command clears that openly.
//!
//! ```text
//! COACH_LOOPBACK_ONLY=0 COACH_REAL_ICU=1 INTERVALS_ICU_ATHLETE_ID=... INTERVALS_ICU_API_KEY=... \
//!     cargo test -p coach-sync --test real_service -- \
//!     --ignored --exact the_first_real_write --nocapture
//! ```
//!
//! The other tests here run the very same thing against a server of our own, with all the
//! habits the real one may have, and with a failure at every single write.
//!
//! What keeps it from doing harm:
//!
//! - It begins by reading, and goes no further if anything there is called "Coach test".
//! - Everything it sends goes through a gate (`gate.rs`), which lets nothing be changed or
//!   deleted that this run has not made, and no more than twelve writes in all.
//! - Whatever is made is printed at once, and deleted at the end, also after a failure.
//!   Only if the process is killed does it stay there: then what was printed tells what to
//!   delete by hand.
//! - The entry is dated sixty days ahead, so that no head unit fetches it as a workout of
//!   the coming days; the ride is of yesterday, three in the morning.
//! - Neither the key nor any answer of the service is printed: only what is said of the two
//!   test items.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod gate;
mod server;
mod trial;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::Duration;

use coach_core::model::{EntityLink, Id, PlannedSession, Record, Ride, RideAnnotations, Source};
use coach_core::units::Instant;
use coach_core::workout::{Step, Target, Workout};
use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header};
use coach_record::recover::finalise;
use coach_store::{DataDir, Store};
use coach_sync::intervals_icu::{Account, IntervalsIcu};
use coach_sync::platform::{Pushed, RideUpload, SessionUpload, SyncTarget as _};
use coach_sync::queue::{Difference, RunReport, SyncQueue, SyncStatus};
use gate::{Gate, Made, id_of, say};
use jiff::civil::Date;
use jiff::tz::TimeZone;
use jiff::{Timestamp, ToSpan as _, Zoned};
use serde_json::{Value, json};
use server::{Habits, Server};
use tempfile::TempDir;

/// What everything that is written there is called, or begins with.
const NAME: &str = "Coach test";
const SESSION: &str = "Coach test (delete me)";
const RIDE: &str = "Coach test ride (delete me)";
const REAL_SERVER: &str = "https://intervals.icu";
/// The text that is put there as if the rider had rewritten the steps.
const REWRITTEN: &str = "- 5m 40%";

// ---- What was learned, and cleaning up ---------------------------------------------

/// The run. When it ends, however it does, what it has made is deleted and what it has
/// learned is printed.
struct Run {
    gate: Gate,
    facts: Vec<(&'static str, String)>,
    /// Nothing there bore the name before. Without that nothing is taken for its own.
    was_clean: bool,
    pause: Duration,
}

impl Run {
    fn learn(&mut self, what: &'static str, is_so: impl Into<String>) {
        let is_so = is_so.into();
        say(&format!("  -> {what}: {is_so}"));
        self.facts.push((what, is_so));
    }

    /// The entries and the rides there that bear the name, wherever they came from.
    fn named(&self) -> Result<(Vec<Value>, Vec<Value>), String> {
        let athlete = self.gate.athlete();
        let list = |path: String| {
            let found = self.gate.read(&path)?;
            let mut found = found
                .and_then(|v| v.as_array().cloned())
                .unwrap_or_default();
            found.retain(|item| {
                let name = item["name"].as_str().unwrap_or_default();
                name.to_lowercase().contains(&NAME.to_lowercase())
            });
            Ok::<_, String>(found)
        };
        let today = Zoned::now().date();
        let (first, last) = (today - 60.days(), today + 1.day());
        Ok((
            list(format!(
                "/athlete/{athlete}/events?oldest=2000-01-01&newest=2100-01-01"
            ))?,
            list(format!(
                "/athlete/{athlete}/activities?oldest={first}&newest={last}T23:59:59"
            ))?,
        ))
    }

    fn entries(&self) -> Vec<Value> {
        self.named().unwrap().0
    }

    /// One entry as it is when it is asked for alone.
    fn entry(&self, id: &str) -> Option<Value> {
        let path = Made::Entry(id.to_owned()).path(self.gate.athlete());
        self.gate.read(&path).unwrap()
    }

    /// Deletes what is left of this run. Returns what could not be deleted.
    fn clean_up(&self) -> Vec<String> {
        let mut trouble = Vec::new();
        if self.was_clean {
            // Something may have been made whose answer never came.
            match self.named() {
                Ok((entries, rides)) => {
                    for id in entries.iter().filter_map(id_of) {
                        self.gate.adopt(Made::Entry(id));
                    }
                    for id in rides.iter().filter_map(id_of) {
                        self.gate.adopt(Made::Ride(id));
                    }
                }
                Err(error) => trouble.push(format!(
                    "it could not be looked whether more is there: {error}"
                )),
            }
        }
        for made in self.gate.left() {
            let path = made.path(self.gate.athlete());
            // Once more, should it fail for a moment.
            for _ in 0..2 {
                match self.gate.ask("DELETE", &path, None) {
                    Ok((200..=299, _)) => break,
                    Ok((status, _)) => say(&format!("  {made} was not deleted: status {status}")),
                    Err(error) => say(&format!("  {made} was not deleted: {error}")),
                }
                std::thread::sleep(self.pause);
            }
        }
        // What the service says now counts, and not what it answered.
        let is_there = |made: &Made| {
            let found = self.gate.read(&made.path(self.gate.athlete()));
            !matches!(found, Ok(None))
        };
        for made in self.gate.left() {
            if is_there(&made) {
                trouble.push(made.to_string());
            }
        }
        trouble
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        say("\nCleaning up");
        let trouble = self.clean_up();
        say(&format!(
            "\nWhat was written, {} in all:\n  {}",
            self.gate.writes(),
            self.gate.list_writes()
        ));
        say("\nWhat was learned:");
        for (what, is_so) in &self.facts {
            say(&format!("  {what:<58} {is_so}"));
        }
        if trouble.is_empty() {
            say("\nNothing of it is left there.\n");
            return;
        }
        say("\nLEFT THERE, TO BE DELETED BY HAND:");
        for trouble in &trouble {
            say(&format!("  {trouble}"));
        }
        assert!(
            std::thread::panicking(),
            "something is left there: see above"
        );
    }
}

// ---- The app's side ----------------------------------------------------------------

/// The app's own store, queue and client. The client talks to the gate.
struct AppSide {
    store: Store,
    client: IntervalsIcu,
    queue: SyncQueue,
    /// How far its clock is ahead, in milliseconds: it waits before it tries again.
    ahead: Arc<AtomicI64>,
    first: Date,
    last: Date,
    _root: TempDir,
}

impl AppSide {
    fn new(gate: &Gate) -> Self {
        let root = tempfile::tempdir().unwrap();
        let ahead = Arc::new(AtomicI64::new(0));
        let clock = Arc::clone(&ahead);
        let clock = move || {
            let now = Timestamp::now().as_millisecond() + clock.load(Ordering::Relaxed);
            Timestamp::from_millisecond(now).unwrap()
        };
        let store = Store::open_with_clock(DataDir::at(root.path()), Arc::new(clock)).unwrap();
        // The real key is the gate's.
        let account = Account::new(gate.athlete(), "the-gate-has-it").unwrap();
        let client = IntervalsIcu::at(&gate.address, &account);
        let queue = SyncQueue::new(store.clone(), Arc::new(client.clone()));
        let first = Zoned::now().date();
        Self {
            store,
            client,
            queue,
            ahead,
            first,
            last: first + 400.days(),
            _root: root,
        }
    }

    fn session(&self, id: Id<PlannedSession>) -> PlannedSession {
        self.store.read(|reader| reader.get(id)).unwrap().data
    }

    fn remote_id(&self, entity: EntityLink) -> Option<String> {
        let state = self
            .store
            .read(|reader| reader.sync_state(self.queue.key(), entity));
        state.unwrap()?.data.remote_id
    }

    fn compare(&self) -> Vec<Difference> {
        self.queue
            .compare(&self.client, self.first, self.last)
            .unwrap()
    }

    /// Compares and sends, as the app does when the calendar has changed. Whatever is
    /// said to be different is answered with "keep mine".
    fn send(&self) -> RunReport {
        for difference in self.compare() {
            self.queue.keep_ours(&difference).unwrap();
        }
        self.queue
            .send_calendar_but(self.first, self.last, &[])
            .unwrap();
        self.queue.run().unwrap()
    }
}

fn workout(watts: f64) -> Workout {
    Workout::new(SESSION)
        .step(Step::new(Duration::from_secs(600), Target::percent(50.0)).with_cue("Easy"))
        .repeat(
            3,
            &[
                Step::new(Duration::from_secs(120), Target::percent(watts)),
                Step::new(Duration::from_secs(60), Target::percent(55.0)),
            ],
        )
}

/// A ride of three minutes, yesterday at three in the morning.
fn ride(store: &Store) -> Record<Ride> {
    let zone = TimeZone::system();
    let start = (Zoned::now().date() - 1.day()).at(3, 0, 0, 0);
    let start = start.to_zoned(zone).unwrap();
    let athlete = Athlete {
        ftp_w: 200,
        weight_kg: Some(60.0),
    };
    let mut header = Header::new("test", start.timestamp(), athlete);
    header.utc_offset_s = Some(start.offset().seconds());
    let (dir, mut writer) = store.ride_store().create(&header).unwrap();
    let mut put = |at, body| writer.append(&Entry::new(Instant(at), body)).unwrap();
    put(0, Body::Start);
    for second in 0..180_u64 {
        let at = second * 1000;
        let watts = 120 + (second % 30) as i16;
        put(at + 400, Body::Power { src: 1, w: watts });
        put(at + 500, Body::Cadence { src: 1, rpm: 85.0 });
        let bpm = 100 + (second / 10) as u16;
        put(at + 600, Body::HeartRate { src: 2, bpm });
    }
    let reason = FinishCause::Stopped;
    put(180_000, Body::Finished { reason });
    drop(writer);
    finalise(&dir).unwrap();
    let ride = store.index_ride(&dir).unwrap();
    let annotations = RideAnnotations {
        title: Some(RIDE.to_owned()),
        ..RideAnnotations::default()
    };
    store
        .write(|writer| writer.annotate_ride(ride.id, annotations))
        .unwrap()
}

// ---- The run -------------------------------------------------------------------------

fn yes(is_so: bool) -> &'static str {
    if is_so { "yes" } else { "NO" }
}

/// A field in a few words.
fn field(entry: &Value, name: &str) -> String {
    match &entry[name] {
        Value::Null => "none".to_owned(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn text_of(entry: &Value) -> &str {
    entry["description"].as_str().unwrap_or_default()
}

fn first_real_write(server: &str, athlete: &str, key: &str, pause: Duration) {
    let gate = Gate::new(server, athlete, key);
    let mut run = Run {
        gate: gate.clone(),
        facts: Vec::new(),
        was_clean: false,
        pause,
    };
    say("\nLooking whether the name is free");
    let (entries, rides) = run.named().unwrap();
    assert!(
        entries.is_empty() && rides.is_empty(),
        "something there is called \"{NAME}\" already ({} entries, {} rides): nothing was written",
        entries.len(),
        rides.len()
    );
    run.was_clean = true;
    let app = AppSide::new(&gate);
    planned_session(&mut run, &app);
    recorded_ride(&mut run, &app);
    gate.check();
}

/// Part one: a planned session.
fn planned_session(run: &mut Run, app: &AppSide) {
    let gate = run.gate.clone();
    say("\nA session is planned, and the answer to it is lost");
    let day = app.first + 60.days();
    let session = PlannedSession::with_workout(day, workout(90.0));
    assert_eq!(session.title, SESSION);
    let id = app
        .store
        .write(|writer| writer.insert(Source::User, session))
        .unwrap()
        .id;
    let link = EntityLink::Session(id);
    gate.lose_answer();
    app.queue.send_session(id).unwrap();
    let report = app.queue.run().unwrap();
    assert_eq!((report.done, report.failed), (0, 1), "{report:?}");
    assert_eq!(run.entries().len(), 1, "it was not made");

    say("\nThe app tries again");
    app.ahead.fetch_add(120_000, Ordering::Relaxed);
    let report = app.queue.run().unwrap();
    gate.check();
    let made = gate.writes_like("POST");
    run.learn(
        "after a lost answer the app finds what it has made",
        yes(made == 1),
    );
    run.learn(
        "and knows it for what it sent, without asking the rider",
        yes(report.done == 1),
    );
    let entries = run.entries();
    run.learn(
        "entries there after the second attempt",
        entries.len().to_string(),
    );
    let remote_id = app.remote_id(link).expect("the app does not know it");

    say("\nIs it the same, asked for alone and in the list?");
    let external_id = format!("coach-session-{id}");
    let alone = run.entry(&remote_id).expect("it cannot be read");
    let is_it = |entry: &&Value| id_of(entry).as_deref() == Some(&*remote_id);
    let listed = entries.iter().find(is_it).expect("it is not in the list");
    for (what, name) in [
        ("uid comes back (alone / in the list)", "uid"),
        (
            "external_id comes back (alone / in the list)",
            "external_id",
        ),
    ] {
        let has = |entry: &Value| yes(entry[name] == *external_id);
        run.learn(what, format!("{} / {}", has(&alone), has(listed)));
    }
    let is_same = text_of(&alone) == text_of(listed);
    run.learn("the text is the same alone and in the list", yes(is_same));
    let sent = app.client.text_of(&app.session(id)).unwrap();
    let is_as_sent = text_of(&alone).trim() == sent.trim();
    run.learn("the text is the one that was sent", yes(is_as_sent));
    if !is_as_sent {
        say(&format!("  sent:\n{sent}\n  there:\n{}", text_of(&alone)));
    }

    if made == 1 {
        say("\nThe same is made once more, as if the app had not looked");
        let upload = SessionUpload {
            external_id: &external_id,
            id: None,
            starts_at: None,
            session: &app.session(id),
            keeps_category: false,
            clears_duration: false,
        };
        let again = app.client.upsert_session(&upload);
        gate.check();
        let entries = run.entries();
        run.learn(
            "made again, there are",
            format!("{} entries", entries.len()),
        );
        let is_same = again.is_ok_and(|again| again.id == remote_id);
        run.learn("and it is still called the same", yes(is_same));
    }
    // Copies are of no further use.
    for copy in gate.left() {
        if copy != Made::Entry(remote_id.clone()) {
            let path = copy.path(gate.athlete());
            gate.ask("DELETE", &path, None).unwrap();
        }
    }

    say("\nChanged there in what the app does not look at, then its steps changed here");
    let path = Made::Entry(remote_id.clone()).path(gate.athlete());
    let theirs = json!({
        "start_date_local": format!("{day}T18:30:00"),
        "type": "VirtualRide",
        "indoor": true,
    });
    let (status, _) = gate.ask("PUT", &path, Some(&theirs)).unwrap();
    let before = run.entry(&remote_id).expect("it is gone");
    run.learn(
        "a change of only some fields is taken (status)",
        status.to_string(),
    );
    let is_kept = text_of(&before) == text_of(&alone) && before["name"] == alone["name"];
    run.learn("and leaves name and text alone", yes(is_kept));
    let differences = app.compare();
    run.learn(
        "the app sees no difference in it (time of day, type)",
        yes(differences.is_empty()),
    );
    app.store
        .write(|writer| {
            writer.edit(id, |session| {
                session.workout = Some(workout(95.0).into());
            })
        })
        .unwrap();
    let report = app.send();
    gate.check();
    assert_eq!(report.done, 1, "the change was not sent: {report:?}");
    let remote_id = app.remote_id(link).unwrap();
    let after = run.entry(&remote_id).expect("it is gone");
    let is_new = text_of(&after).contains("95%") && !text_of(&after).contains("90%");
    run.learn("the new steps are there", yes(is_new));
    for (what, name) in [
        ("our change makes of the time of day", "start_date_local"),
        ("our change makes of the type", "type"),
        (
            "our change makes of a field that is not sent (indoor)",
            "indoor",
        ),
        ("our change makes of uid", "uid"),
        ("our change makes of external_id", "external_id"),
    ] {
        let (before, after) = (field(&before, name), field(&after, name));
        run.learn(what, format!("{before} -> {after}"));
    }
    let changed: Vec<&str> = after
        .as_object()
        .unwrap()
        .iter()
        .filter(|(name, value)| before[name.as_str()] != **value)
        .map(|(name, _)| name.as_str())
        .collect();
    run.learn("all fields that changed by it", changed.join(", "));

    say("\nThe steps are rewritten there, and the session is renamed here");
    let path = Made::Entry(remote_id.clone()).path(gate.athlete());
    let (status, _) = gate
        .ask("PUT", &path, Some(&json!({"description": REWRITTEN})))
        .unwrap();
    assert!((200..300).contains(&status), "status {status}");
    let differences = app.compare();
    let is_told = matches!(
        &differences[..],
        [Difference::ChangedThere {
            is_text_changed: true,
            ..
        }]
    );
    assert!(is_told, "the app does not see it: {differences:?}");
    let rewritten = run.entry(&remote_id).expect("it is gone");
    assert!(text_of(&rewritten).contains("40%"), "it was not rewritten");
    let writes = gate.writes();
    app.store
        .write(|writer| {
            writer.edit(id, |session| {
                session.title = format!("{SESSION} 2");
            })
        })
        .unwrap();
    // Even if it were sent without a comparison before.
    app.queue.send_session(id).unwrap();
    let report = app.queue.run().unwrap();
    assert_eq!((report.done, report.held), (0, 1), "{report:?}");
    assert_eq!(gate.writes(), writes, "it was overwritten");
    let theirs = run.entry(&remote_id).expect("it is gone");
    assert_eq!(text_of(&theirs), text_of(&rewritten));
    run.learn(
        "steps rewritten there are told and not replaced (B1)",
        "yes",
    );

    say("\nIt is deleted here, and there on the rider's word");
    app.store.write(|writer| writer.delete(id)).unwrap();
    let differences = app.compare();
    let is_told = matches!(&differences[..], [Difference::DeletedHere { .. }]);
    assert!(is_told, "{differences:?}");
    let report = app.send();
    gate.check();
    assert_eq!(report.done, 1, "it was not deleted: {report:?}");
    run.learn("deleted, it is gone", yes(run.entry(&remote_id).is_none()));
    run.learn("entries left", run.entries().len().to_string());
}

/// Part two: a ride.
fn recorded_ride(run: &mut Run, app: &AppSide) {
    let gate = run.gate.clone();
    say("\nA ride is sent");
    let ride = ride(&app.store);
    let link = EntityLink::Ride(ride.id);
    app.queue.send_ride(ride.id).unwrap();
    let report = app.queue.run().unwrap();
    gate.check();
    let status = app.queue.status(link).unwrap();
    assert_eq!(report.done, 1, "{report:?}, {status:?}");
    assert!(matches!(status, SyncStatus::Done { .. }));
    let remote_id = app.remote_id(link);
    run.learn(
        "a ride that was sent is given an identifier",
        yes(remote_id.is_some()),
    );
    let remote_id = remote_id.expect("without it the ride cannot be found again");
    let path = Made::Ride(remote_id.clone()).path(gate.athlete());
    let there = gate.read(&path).unwrap().unwrap_or_default();
    for (what, name) in [
        ("its name", "name"),
        ("its type", "type"),
        ("its external_id", "external_id"),
        ("its source", "source"),
        ("its begin", "start_date_local"),
    ] {
        run.learn(what, field(&there, name));
    }
    let mut is_listed = false;
    for _ in 0..5 {
        is_listed = !run.named().unwrap().1.is_empty();
        if is_listed {
            break;
        }
        std::thread::sleep(run.pause);
    }
    run.learn("it is in the list of rides", yes(is_listed));

    say("\nThe same file is sent once more, under another identifier");
    let file = std::fs::read(app.store.ride_dir(&ride.data).fit_path()).unwrap();
    let again = app.client.push_ride(&RideUpload {
        external_id: "coach-ride-test-again",
        name: RIDE,
        description: "",
        file: &file,
        session: None,
        is_virtual: false,
    });
    gate.check();
    match again {
        Ok(Pushed::Underway(upload)) => run.learn("the service is still at work on it", upload),
        Ok(Pushed::Arrived(again)) => {
            run.learn("the service says it had the file", yes(again.was_known));
            let is_same = again.id.as_deref() == Some(&*remote_id);
            run.learn("and gives the first ride's identifier", yes(is_same));
        }
        Err(error) => run.learn("the same file again is answered with", error.to_string()),
    }

    say("\nIt is deleted by the test: the app never deletes a ride");
    std::thread::sleep(run.pause);
    for made in gate.left() {
        let (status, _) = gate
            .ask("DELETE", &made.path(gate.athlete()), None)
            .unwrap();
        run.learn(
            "deleting a ride is answered with status",
            status.to_string(),
        );
    }
    std::thread::sleep(run.pause);
    let is_gone = gate.read(&path).unwrap().is_none();
    run.learn("deleted, it is gone", yes(is_gone));
    let left = run.named().unwrap().1.len();
    run.learn("rides left in the list", left.to_string());
}

// ---- The tests -----------------------------------------------------------------------

#[test]
#[ignore = "writes to a real account: see the head of this file"]
fn the_first_real_write() {
    let (athlete, key) = real_account();
    first_real_write(REAL_SERVER, &athlete, &key, Duration::from_secs(2));
}

/// Whose account it is, and its key. Neither is ever printed.
fn real_account() -> (String, String) {
    let variable = |name: &str| std::env::var(name).unwrap_or_default();
    assert_eq!(
        variable("COACH_REAL_ICU"),
        "1",
        "this writes to a real account: say so with COACH_REAL_ICU=1"
    );
    let athlete = variable("INTERVALS_ICU_ATHLETE_ID");
    let key = variable("INTERVALS_ICU_API_KEY");
    assert!(
        !athlete.is_empty() && !key.is_empty(),
        "INTERVALS_ICU_ATHLETE_ID or INTERVALS_ICU_API_KEY is not set"
    );
    (athlete.trim().to_owned(), key.trim().to_owned())
}

/// Runs it against a server of our own; whether it came to its end.
fn rehearse(server: &Server) -> bool {
    let run = || {
        first_real_write(
            &server.address,
            server::ATHLETE,
            server::KEY,
            Duration::ZERO,
        )
    };
    catch_unwind(AssertUnwindSafe(run)).is_ok()
}

fn assert_empty(server: &Server, why: &str) {
    let contents = server.contents.lock().unwrap();
    assert!(
        contents.entries.is_empty() && contents.rides.is_empty(),
        "{why}: {:?} {:?}",
        contents.entries,
        contents.rides
    );
    assert!(contents.writes <= 12, "{why}: {} writes", contents.writes);
}

#[test]
fn it_leaves_nothing_behind_whatever_the_habits_of_the_service() {
    for bits in 0..32_u8 {
        let has = |bit: u8| bits & (1 << bit) != 0;
        let habits = Habits {
            forgets_names: has(0),
            makes_copies: has(1),
            makes_second_rides: has(2),
            rewrites: has(3),
            is_slow: has(4),
            ..Habits::default()
        };
        let why = format!("{habits:?}");
        let server = Server::new(habits);
        assert!(rehearse(&server), "{why}");
        assert_empty(&server, &why);
    }
}

#[test]
fn it_leaves_nothing_behind_when_a_write_fails() {
    for write in 1..=12 {
        for is_done in [false, true] {
            for is_bad in [false, true] {
                let habits = Habits {
                    forgets_names: is_bad,
                    makes_copies: is_bad,
                    makes_second_rides: is_bad,
                    breaks_at: (!is_done).then_some(write),
                    breaks_after: is_done.then_some(write),
                    ..Habits::default()
                };
                let why = format!("{habits:?}");
                let server = Server::new(habits);
                rehearse(&server);
                assert_empty(&server, &why);
            }
        }
    }
}

#[test]
fn it_does_not_begin_if_the_name_is_taken() {
    for is_ride in [false, true] {
        let server = Server::new(Habits::default());
        {
            let mut contents = server.contents.lock().unwrap();
            let mine = json!({"id": 5, "name": "My coach test", "description": "mine"});
            if is_ride {
                contents.rides.push(mine);
            } else {
                contents.entries.push(mine);
            }
        }
        assert!(!rehearse(&server));
        let contents = server.contents.lock().unwrap();
        assert_eq!(contents.writes, 0);
        assert_eq!(contents.entries.len() + contents.rides.len(), 1);
    }
}

#[test]
fn the_gate_lets_nothing_else_through() {
    let server = Server::new(Habits::default());
    let foreign = json!({"id": 77, "name": "His own", "description": "his"});
    server
        .contents
        .lock()
        .unwrap()
        .entries
        .push(foreign.clone());
    let gate = Gate::new(&server.address, server::ATHLETE, server::KEY);
    let named = json!({"name": SESSION, "uid": "u", "description": "x"});
    let other = json!({"name": "Else", "uid": "v", "description": "x"});
    for (method, path, body) in [
        ("DELETE", "/athlete/i7/events/77", None),
        ("PUT", "/athlete/i7/events/77", Some(&named)),
        ("PUT", "/athlete/i7", Some(&named)),
        ("POST", "/athlete/i7/events", Some(&other)),
        ("POST", "/athlete/i8/events", Some(&named)),
        ("POST", "/athlete/i7/events/bulk", Some(&named)),
        ("POST", "/athlete/i7/activities?name=Else", Some(&named)),
        ("DELETE", "/activity/77", None),
        ("DELETE", "/athlete/i7/events?oldest=2000-01-01", None),
    ] {
        assert!(gate.ask(method, path, body).is_err(), "{method} {path}");
    }
    assert_eq!(gate.writes(), 0);
    assert_eq!(server.contents.lock().unwrap().entries, [foreign]);
    // Five things may be made, and not one more; then there is room to delete them all.
    for _ in 0..5 {
        gate.ask("POST", "/athlete/i7/events", Some(&named))
            .unwrap();
    }
    assert!(
        gate.ask("POST", "/athlete/i7/events", Some(&named))
            .is_err()
    );
    assert!(catch_unwind(AssertUnwindSafe(|| gate.check())).is_err());
    assert_eq!(gate.left().len(), 1);
}
