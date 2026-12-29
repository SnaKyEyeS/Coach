//! The example plan brought into data that has been in use, three weeks after the plan's
//! own start: imported as a file, then followed so that it ends on its goal. These say what
//! the app does with it. Every ride here is made by the simulated devices.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_app_core::library::FileImport;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_app_core::sync::Secret;
use coach_app_core::{App, Options};
use coach_core::model::settings::SettingValue;
use coach_core::model::{
    Id, Plan, PlannedSession, ProfileField, ProfileValue, ProposalStatus, Record, Ride,
    SessionStatus, Source,
};
use coach_devices::transport::sim::SimTransport;
use common::{Bench, EXAMPLE_PLAN, clock, home, options};
use jiff::civil::{Date, date};
use serde_json::{Value, json};
use tempfile::TempDir;

/// The Wednesday of the plan's fourth week.
const NOW: Date = date(2026, 12, 30);
/// The plan's own first Monday, and its goal.
const PLAN_START: Date = date(2026, 12, 7);
const GOAL: Date = date(2027, 4, 3);
/// The Monday of the week of [`NOW`].
const THIS_MONDAY: Date = date(2026, 12, 28);
const STARTERS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../../examples/workouts");

const OWN: &str = r#"{"format": "coach-workout", "version": 1, "name": "Sweet spot 3 × 15",
    "steps": [{"duration_s": 600, "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]}"#;

/// The app on a data directory, with the starter workouts, at the evening of a day.
fn start(root: &TempDir, sim: &SimTransport, day: Date, server: Option<&str>) -> App {
    App::attach(Options {
        starters: Some(PathBuf::from(STARTERS)),
        intervals_server: server.map(str::to_owned),
        ..options(root, sim, clock(day))
    })
    .unwrap()
}

fn new_bench(server: Option<&str>) -> Bench {
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let app = start(&root, &sim, NOW, server);
    Bench { app, sim, root }
}

async fn import(app: &App) -> (Id<Plan>, String) {
    let brought = app.import_file(EXAMPLE_PLAN).await.unwrap();
    let FileImport::Plan { plan, text, .. } = brought else {
        panic!("{brought:?}");
    };
    (plan, text)
}

async fn send(app: &App, command: Value) -> Answer {
    let command: Command = serde_json::from_value(command).unwrap();
    app.dispatch(command).await.unwrap()
}

/// What the dialog of following says.
async fn dialog(app: &App, plan: Id<Plan>, ends_on_goal: bool) -> Value {
    let answer = send(
        app,
        json!({"preview_follow": {"id": plan, "starts": null, "from_week": null,
                                  "ends_on_goal": ends_on_goal}}),
    )
    .await;
    let Answer::Follow(dialog) = answer else {
        panic!("no dialog");
    };
    serde_json::to_value(dialog).unwrap()
}

/// What the box says as it opens: the answer to the offer of the plan's row.
async fn opening(app: &App, plan: Id<Plan>) -> Value {
    let plans = app.plan().latest().plans.clone();
    let row = plans.iter().find(|row| row.id == plan).unwrap();
    let offer = row
        .offers
        .iter()
        .find(|offer| offer.label == "Follow…")
        .unwrap();
    let asked = serde_json::to_value(&offer.command).unwrap();
    let Answer::Follow(dialog) = send(app, asked).await else {
        panic!("no dialog");
    };
    serde_json::to_value(dialog).unwrap()
}

/// Presses the button of the dialog with "ends on the goal" ticked.
async fn follow_to_goal(app: &App, plan: Id<Plan>) {
    let said = dialog(app, plan, true).await;
    send(app, said["offer"]["command"].clone()).await;
    app.close_plan().await.unwrap();
}

fn calendar(app: &App) -> Vec<Record<PlannedSession>> {
    let mut all = app
        .store()
        .read(|reader| reader.all::<PlannedSession>())
        .unwrap();
    all.sort_by_key(|entry| entry.data.date);
    all
}

fn rides(app: &App) -> Vec<Record<Ride>> {
    app.store().read(|reader| reader.all::<Ride>()).unwrap()
}

fn workout_names(app: &App) -> Vec<(String, String)> {
    let library = app.library().latest();
    let cards = library.workouts.iter();
    cards
        .map(|card| (card.group_text.clone(), card.name.clone()))
        .collect()
}

async fn open_week(app: &App, plan: Id<Plan>, week: u16) -> Value {
    send(app, json!({"open_plan": {"id": plan}})).await;
    send(app, json!({"open_plan_week": {"week": week}})).await;
    let area = serde_json::from_value(json!("open_plan")).unwrap();
    let snapshot = serde_json::to_value(app.snapshot(area)).unwrap();
    snapshot["state"]["open_plan"]["plan"].clone()
}

/// A short ride, saved.
async fn ride(bench: &Bench, choice: RideChoice) -> Id<Ride> {
    bench.app.choose(choice).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
}

/// A rider whose data holds a ride on each of these days, seen on [`NOW`].
async fn with_rides_on(days: &[Date]) -> Bench {
    let root = tempfile::tempdir().unwrap();
    let mut sim = SimTransport::new(3);
    for (number, day) in days.iter().enumerate() {
        sim = SimTransport::new(3);
        let app = start(&root, &sim, *day, None);
        let bench = Bench {
            app,
            sim: sim.clone(),
            root: tempfile::tempdir().unwrap(),
        };
        if number == 0 {
            bench.set_rider(190).await;
            bench.connect().await;
        } else {
            let mut devices = bench.app.devices();
            let connected = coach_app_core::devices::Connection::Connected;
            devices
                .until(|state| state.remembered.iter().all(|c| c.connection == connected))
                .await
                .unwrap();
        }
        ride(&bench, RideChoice::Free).await;
        bench.app.close().await;
    }
    let app = start(&root, &sim, NOW, None);
    Bench { app, sim, root }
}

// ---- 1. The import ----------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn the_file_is_imported_and_listed_and_nothing_goes_on_the_calendar() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (_, text) = import(app).await;
    assert_eq!(
        text,
        "Imported a plan: 13 workouts, 81 sessions. Not followed yet."
    );
    let plans = app.plan().latest().plans.clone();
    assert_eq!(plans.len(), 1);
    assert_eq!(plans[0].name, "Ronde van Vlaanderen 160 km");
    assert_eq!(plans[0].state_text, "Not followed");
    assert!(calendar(app).is_empty());
}

#[tokio::test(start_paused = true)]
async fn the_same_file_again_makes_nothing_and_says_so() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;
    let before = (calendar(app), workout_names(app));
    let (same, text) = import(app).await;
    assert_eq!(same, plan);
    assert_eq!(
        text,
        "This plan is already here: Ronde van Vlaanderen 160 km."
    );
    assert_eq!(app.plan().latest().plans.len(), 1);
    assert_eq!((calendar(app), workout_names(app)), before);
}

#[tokio::test(start_paused = true)]
async fn a_plan_changed_since_is_another_and_the_file_comes_in_again() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    let session = app
        .store()
        .read(|reader| reader.plan_sessions_of(plan))
        .unwrap()[0]
        .id;
    app.remove_plan_session(session).await.unwrap();
    let (again, text) = import(app).await;
    assert_ne!(again, plan);
    assert!(text.starts_with("Imported a plan: "), "{text}");
    assert_eq!(app.plan().latest().plans.len(), 2);
    // The one just made says what the file says.
    assert_eq!(import(app).await.0, again);
}

// ---- 2. Following it to end on its goal -------------------------------------------

const PAST: &str = "Runs past the goal, Sat 3 Apr 2027.";

#[tokio::test(start_paused = true)]
async fn the_box_opens_on_ending_on_the_goal() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    let said = opening(app, plan).await;
    assert_eq!(said["ends_on_goal"], true);
    assert_eq!(said["starts_date"], json!(THIS_MONDAY));
    assert_eq!(said["from_week"], 4);
    assert_eq!(said["past_goal_text"], Value::Null);
    // The plan's own first Monday is not among those offered.
    assert_eq!(said["mondays"][0]["starts_date"], "2026-12-28");
}

#[tokio::test(start_paused = true)]
async fn a_following_that_runs_past_the_goal_is_said_to() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    // Unticked, and nothing else chosen.
    let said = dialog(app, plan, false).await;
    assert_eq!(said["starts_date"], "2027-01-04");
    assert_eq!(
        said["places_text"],
        "81 sessions go on the calendar, from Tue 5 Jan to Thu 29 Apr."
    );
    assert_eq!(said["past_goal_text"], PAST);
    assert_eq!(said["offer"]["refused_text"], Value::Null);
}

/// What the box says after its "ends on the goal" is clicked.
async fn click_goal(app: &App, said: &Value) -> Value {
    let Answer::Follow(dialog) = send(app, said["goal_offer"]["command"].clone()).await else {
        panic!("no dialog");
    };
    serde_json::to_value(dialog).unwrap()
}

#[tokio::test(start_paused = true)]
async fn unticked_at_once_it_starts_as_it_would_have_without_the_tick() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    let said = click_goal(app, &opening(app, plan).await).await;
    assert_eq!(said["ends_on_goal"], false);
    assert_eq!(said["starts_date"], "2027-01-04");
    assert_eq!(said["from_week"], 1);
    // And ticked again it ends on the goal.
    let said = click_goal(app, &said).await;
    assert_eq!(said["starts_date"], json!(THIS_MONDAY));
    assert_eq!(said["from_week"], 4);
}

#[tokio::test(start_paused = true)]
async fn unticked_again_it_starts_on_the_monday_he_chose() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    let unticked = click_goal(app, &opening(app, plan).await).await;
    // As the list of Mondays asks.
    let wish = json!({"preview_follow": {"id": plan, "starts": "2027-01-11",
        "ends_on_goal": false, "from_week": unticked["from_week"]}});
    let Answer::Follow(chosen) = send(app, wish).await else {
        panic!("no dialog");
    };
    let chosen = serde_json::to_value(chosen).unwrap();
    let ticked = click_goal(app, &chosen).await;
    assert_eq!(ticked["starts_date"], json!(THIS_MONDAY));
    let said = click_goal(app, &ticked).await;
    assert_eq!(said["ends_on_goal"], false);
    assert_eq!(said["starts_date"], "2027-01-11");
}

#[tokio::test(start_paused = true)]
async fn a_plan_without_a_dated_goal_opens_as_before() {
    let bench = new_bench(None);
    let app = &bench.app;
    let text = std::fs::read_to_string(EXAMPLE_PLAN).unwrap();
    let mut undated: Value = serde_json::from_str(&text).unwrap();
    undated["goal"].as_object_mut().unwrap().remove("date");
    let bytes = undated.to_string().into_bytes();
    let brought = app.import("undated.json", bytes).await.unwrap();
    let FileImport::Plan { plan, .. } = brought else {
        panic!("{brought:?}");
    };
    let said = opening(app, plan).await;
    assert_eq!(said["ends_on_goal"], false);
    assert_eq!(said["starts_date"], "2027-01-04");
    assert_eq!(said["from_week"], 1);
    assert_eq!(said["past_goal_text"], Value::Null);
}

#[tokio::test(start_paused = true)]
async fn ending_on_the_goal_keeps_the_plan_s_own_dates_from_today_on() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    let said = dialog(app, plan, true).await;
    assert_eq!(said["starts_date"], json!(THIS_MONDAY));
    assert_eq!(said["from_week"], 4);
    assert_eq!(said["left_out_text"], "Weeks 1 to 3 are left out.");
    assert_eq!(
        said["places_text"],
        "66 sessions go on the calendar, from Wed 30 Dec to Thu 1 Apr."
    );
    assert_eq!(said["offer"]["label"], "Follow from Mon 28 Dec");
    assert_eq!(said["mirror_text"], Value::Null);
    follow_to_goal(app, plan).await;

    let entries = calendar(app);
    assert_eq!(entries.len(), 66);
    assert!(entries.iter().all(|e| e.data.date >= NOW));
    assert!(
        entries
            .iter()
            .all(|e| e.data.status == SessionStatus::Planned)
    );
    // Every week from the fourth is on the date it has when the plan starts on its own
    // first Monday.
    let sessions = app
        .store()
        .read(|reader| reader.plan_sessions_of(plan))
        .unwrap();
    for entry in &entries {
        let session = sessions
            .iter()
            .find(|s| Some(s.id) == entry.data.slot)
            .unwrap();
        let days = i64::from(session.data.week - 1) * 7 + session.data.day.after_monday();
        let own = PLAN_START
            .checked_add(jiff::Span::new().days(days))
            .unwrap();
        assert_eq!(entry.data.date, own);
    }
    assert!(entries.last().unwrap().data.date < GOAL);

    let row = app.plan().latest().plans[0].clone();
    assert_eq!(row.state_text, "Following · week 4 of 17");

    // The weeks before have no dates, and nothing is said to be missed.
    let opened = open_week(app, plan, 1).await;
    assert_eq!(opened["weeks"][0]["monday_date"], Value::Null);
    assert_eq!(opened["week"]["heading_text"], "Week 1");
    let tuesday = &opened["week"]["days"][1];
    assert_eq!(tuesday["sessions"][0]["card"], Value::Null);
    assert_eq!(
        tuesday["sessions"][0]["calendar_text"],
        "Before the first week that was followed"
    );
    // This week's Tuesday is past: no card, and no word about it.
    let opened = open_week(app, plan, 4).await;
    let tuesday = &opened["week"]["days"][1];
    assert_eq!(tuesday["is_past"], true);
    assert_eq!(tuesday["sessions"][0]["card"], Value::Null);
    assert_eq!(tuesday["sessions"][0]["calendar_text"], Value::Null);
}

#[tokio::test(start_paused = true)]
async fn home_shows_today_s_session_and_the_rest_of_the_week() {
    let bench = new_bench(None);
    let app = &bench.app;
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;
    let state = home(app).await;
    let today = state.today.as_ref().unwrap();
    assert_eq!(today.sessions.len(), 1);
    assert_eq!(today.sessions[0].title, "Endurance 60 min");
    let goal = &state.goals[0];
    assert_eq!(goal.name, "We Ride Flanders 160 km");
    assert_eq!(goal.days_to_goal_text, "in 94 days");
    let week = state.week.as_ref().unwrap();
    let titles: Vec<Option<&str>> = week.days.iter().map(|d| d.title_text.as_deref()).collect();
    assert_eq!(titles[0], None);
    assert_eq!(titles[1], None);
    assert_eq!(titles[2], Some("Endurance 60 min"));
    assert_eq!(titles[3], Some("FTP test"));
    assert!(week.days.iter().all(|d| d.status_text.is_none()));
    eprintln!("week: {titles:?} · {:?}", week.totals_text);
}

// ---- 3. Rides already recorded ----------------------------------------------------

#[tokio::test(start_paused = true)]
async fn rides_of_the_past_weeks_stand_on_their_own() {
    // A day with a session in week 3, one without, and the Tuesday of this week.
    let days = [date(2026, 12, 22), date(2026, 12, 25), date(2026, 12, 29)];
    let bench = with_rides_on(&days).await;
    let app = &bench.app;
    let before = rides(app);
    assert_eq!(before.len(), 3);
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;

    assert_eq!(rides(app), before);
    assert!(calendar(app).iter().all(|e| e.data.ride.is_none()));
    send(
        app,
        json!({"show_weeks": {"from": "2026-12-21", "weeks": 2}}),
    )
    .await;
    let shown = app.calendar().latest();
    for day in days {
        let cards = &shown.day(day).unwrap().cards;
        assert_eq!(cards.len(), 1, "{day}");
        assert_eq!(cards[0].status_text, "Not planned", "{day}");
        assert_eq!(cards[0].session, None);
    }
    // The plan's page counts none of week 3, and this week's ride in its week.
    let opened = open_week(app, plan, 3).await;
    assert_eq!(opened["weeks"][2]["done_load"], 0.0);
    let tuesday = &opened["week"]["days"][1]["sessions"][0];
    assert_eq!(tuesday["card"], Value::Null);
    let opened = open_week(app, plan, 4).await;
    assert!(opened["weeks"][3]["done_load"].as_f64().unwrap() > 0.0);
}

#[tokio::test(start_paused = true)]
async fn a_ride_of_today_from_before_following_is_not_paired() {
    let bench = with_rides_on(&[NOW]).await;
    let app = &bench.app;
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;
    send(
        app,
        json!({"show_weeks": {"from": "2026-12-28", "weeks": 1}}),
    )
    .await;
    let shown = app.calendar().latest();
    let cards = &shown.day(NOW).unwrap().cards;
    let said: Vec<&str> = cards.iter().map(|c| &*c.status_text).collect();
    assert_eq!(said, ["Planned", "Not planned"]);
}

// ---- 4. The workouts --------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn the_plan_s_workouts_stand_beside_the_rider_s_and_the_starters() {
    let bench = new_bench(None);
    let app = &bench.app;
    app.import("own.json", OWN.into()).await.unwrap();
    let before = app.library().latest().workouts.clone();
    assert_eq!(before.len(), 7);
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;

    let after = app.library().latest().workouts.clone();
    assert_eq!(after.len(), 7 + 13);
    for card in before.iter() {
        let now = app.library().latest().workout(card.id).cloned().unwrap();
        assert_eq!(&now, card, "unchanged");
    }
    let names = workout_names(app);
    let mut doubled: Vec<&str> = names
        .iter()
        .filter(|(_, name)| names.iter().filter(|(_, other)| other == name).count() > 1)
        .map(|(_, name)| name.as_str())
        .collect();
    doubled.sort_unstable();
    doubled.dedup();
    // Told apart by their group only.
    assert_eq!(
        doubled,
        [
            "Endurance with tempo",
            "Recovery spin",
            "Sweet spot 3 × 10",
            "Sweet spot 3 × 15",
            "Threshold 2 × 15",
        ]
    );
}

// ---- 5. What stands in the calendar already ---------------------------------------

#[tokio::test(start_paused = true)]
async fn a_session_put_in_the_calendar_by_hand_stays_beside_the_plan_s() {
    let bench = new_bench(None);
    let app = &bench.app;
    let own = app.import("own.json", OWN.into()).await.unwrap();
    let FileImport::Workout { workout, .. } = own else {
        panic!("{own:?}");
    };
    // A Saturday with a session of the plan, and a Friday without.
    let with = date(2027, 1, 9);
    let without = date(2027, 1, 8);
    app.schedule(workout, with).await.unwrap();
    app.schedule(workout, without).await.unwrap();
    let before = calendar(app);
    let (plan, _) = import(app).await;
    let said = dialog(app, plan, true).await;
    // The dialog says nothing of it: only other followed plans are named.
    assert_eq!(said["shared_days_text"], Value::Null);
    follow_to_goal(app, plan).await;

    let after = calendar(app);
    for entry in &before {
        assert!(after.contains(entry), "unchanged");
    }
    let on = |day| after.iter().filter(|e| e.data.date == day).count();
    assert_eq!((on(with), on(without)), (2, 1));
    // Stopping takes the plan's and leaves his.
    send(app, json!({"stop_plan": {"id": plan}})).await;
    assert_eq!(calendar(app), before);
}

// ---- 6. The FTP test --------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn the_ftp_test_is_a_session_and_following_sets_nothing_of_the_rider() {
    let bench = new_bench(None);
    let app = &bench.app;
    bench.set_rider(190).await;
    let profile = app.rider().latest().value(ProfileField::Ftp).cloned();
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;
    let test = calendar(app)
        .into_iter()
        .find(|e| e.data.date == date(2026, 12, 31))
        .unwrap();
    assert_eq!(test.data.title, "FTP test");
    assert!(test.data.test.is_some() && test.data.workout.is_none());
    assert_eq!(profile, Some(ProfileValue::Ftp(190)));
    assert_eq!(
        app.rider().latest().value(ProfileField::Ftp).cloned(),
        profile
    );
    let proposed = app
        .store()
        .read(|reader| reader.proposals(ProposalStatus::Pending))
        .unwrap();
    assert!(proposed.is_empty());
    let opened = open_week(app, plan, 4).await;
    let thursday = &opened["week"]["days"][3]["sessions"][0];
    eprintln!(
        "ftp test: {} · {}",
        thursday["title"], thursday["facts_text"]
    );
    eprintln!("ftp card: {}", thursday["card"]["description"]);
}

// ---- 7. intervals.icu --------------------------------------------------------------

/// The first line of every request to a server that answers as intervals.icu does, as far
/// as an empty account and a calendar go.
fn server() -> (String, Arc<Mutex<Vec<String>>>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let address = format!("http://{}", listener.local_addr().unwrap());
    let requests = Arc::new(Mutex::new(Vec::new()));
    let seen = Arc::clone(&requests);
    std::thread::spawn(move || {
        let events = Mutex::new(Vec::<Value>::new());
        for stream in listener.incoming() {
            answer(&mut stream.unwrap(), &seen, &events);
        }
    });
    (address, requests)
}

fn answer(stream: &mut TcpStream, seen: &Mutex<Vec<String>>, events: &Mutex<Vec<Value>>) {
    let mut bytes = Vec::new();
    let mut buffer = [0; 65536];
    let (head, mut body) = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
            break (head, bytes[end + 4..].to_vec());
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(count) => bytes.extend_from_slice(&buffer[..count]),
        }
    };
    let length = head.lines().find_map(|line| {
        let line = line.to_lowercase();
        line.strip_prefix("content-length:")?.trim().parse().ok()
    });
    while body.len() < length.unwrap_or(0) {
        let count = stream.read(&mut buffer).unwrap();
        body.extend_from_slice(&buffer[..count]);
    }
    let line = head.lines().next().unwrap().to_owned();
    seen.lock().unwrap().push(line.clone());
    let path = line.split(' ').nth(1).unwrap().split('?').next().unwrap();
    let mut events = events.lock().unwrap();
    let said = if path.ends_with("/activities") {
        json!([])
    } else if let Some((_, id)) = path.split_once("/events") {
        let id: Option<usize> = id.trim_start_matches('/').parse().ok();
        let at = events.iter().position(|e| e["id"] == json!(id));
        if line.starts_with("POST") {
            let mut event: Value = serde_json::from_slice(&body).unwrap();
            event["id"] = seen.lock().unwrap().len().into();
            events.push(event.clone());
            event
        } else if let Some(at) = at {
            if line.starts_with("DELETE") {
                events.remove(at)
            } else {
                events[at].clone()
            }
        } else {
            json!(events.clone())
        }
    } else {
        json!({"id": "i7", "sportSettings": []})
    };
    let said = said.to_string();
    let _ = write!(
        stream,
        "HTTP/1.1 200 X\r\nConnection: close\r\nContent-Type: application/json\r\n\
         Content-Length: {}\r\n\r\n{said}",
        said.len()
    );
}

fn count(requests: &Mutex<Vec<String>>, beginning: &str) -> usize {
    let requests = requests.lock().unwrap();
    requests.iter().filter(|r| r.starts_with(beginning)).count()
}

async fn until_in_sync(app: &App) {
    // Long enough in simulated time for what waits to have gone.
    tokio::time::sleep(Duration::from_secs(60)).await;
    let mut sync = app.sync();
    let state = sync.until(|s| s.status == "in sync" && !s.is_busy).await;
    assert!(state.is_some());
}

const EVENTS: &str = "POST /api/v1/athlete/i7/events";

#[tokio::test(start_paused = true)]
async fn with_mirroring_on_following_sends_the_sessions_by_itself() {
    let (address, requests) = server();
    let bench = new_bench(Some(&address));
    let app = &bench.app;
    app.connect_intervals("i7", Secret::new("not-a-real-key"))
        .await
        .unwrap();
    app.set_setting("sync.calendar", SettingValue::Bool(true))
        .await
        .unwrap();
    let (plan, _) = import(app).await;
    until_in_sync(app).await;
    assert_eq!(count(&requests, "POST"), 0, "an import sends nothing");
    let said = dialog(app, plan, true).await;
    assert_eq!(
        said["mirror_text"],
        "Its sessions still to come are sent to intervals.icu."
    );
    assert_eq!(count(&requests, "POST"), 0, "nor does the dialog");
    send(app, said["offer"]["command"].clone()).await;
    until_in_sync(app).await;
    assert_eq!(count(&requests, EVENTS), 66);
    // Stopping takes them away there, too.
    send(app, json!({"stop_plan": {"id": plan}})).await;
    until_in_sync(app).await;
    assert_eq!(count(&requests, "DELETE"), 66);
}

#[tokio::test(start_paused = true)]
async fn without_a_yes_to_mirroring_nothing_is_sent() {
    for answered in [false, true] {
        let (address, requests) = server();
        let bench = new_bench(Some(&address));
        let app = &bench.app;
        app.connect_intervals("i7", Secret::new("not-a-real-key"))
            .await
            .unwrap();
        if answered {
            app.set_setting("sync.calendar", SettingValue::Bool(false))
                .await
                .unwrap();
        }
        let (plan, _) = import(app).await;
        let said = dialog(app, plan, true).await;
        assert_eq!(said["mirror_text"], Value::Null);
        send(app, said["offer"]["command"].clone()).await;
        tokio::time::sleep(Duration::from_secs(4000)).await;
        let writes = ["POST", "PUT", "DELETE"].map(|m| count(&requests, m));
        assert_eq!(writes, [0; 3], "answered: {answered}");
    }
}

// ---- 8. Undoing it -----------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn stopping_and_deleting_leave_his_rides_and_his_workouts() {
    let bench = with_rides_on(&[date(2026, 12, 22)]).await;
    let app = &bench.app;
    app.import("own.json", OWN.into()).await.unwrap();
    let library = app.library().latest().workouts.clone();
    let before = rides(app);
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;

    let stop = app.plan().latest().plans[0]
        .offers
        .iter()
        .map(|offer| (offer.label.clone(), offer.confirm_text.clone()))
        .find(|(label, _)| label == "Stop following")
        .unwrap();
    assert_eq!(
        stop.1.as_deref(),
        Some(
            "Stop following \"Ronde van Vlaanderen 160 km\"? Its 66 unridden sessions leave the \
             calendar. Ridden ones stay."
        )
    );
    send(app, json!({"stop_plan": {"id": plan}})).await;
    assert!(calendar(app).is_empty());
    assert_eq!(app.plan().latest().plans[0].state_text, "Not followed");
    send(app, json!({"delete_plan": {"id": plan}})).await;
    assert!(app.plan().latest().plans.is_empty());
    assert_eq!(app.library().latest().workouts, library);
    assert_eq!(rides(app), before);
}

#[tokio::test(start_paused = true)]
async fn what_was_ridden_of_it_stays_after_it_is_deleted() {
    let bench = new_bench(None);
    let app = &bench.app;
    bench.set_rider(190).await;
    bench.connect().await;
    let (plan, _) = import(app).await;
    follow_to_goal(app, plan).await;
    let today = calendar(app)
        .into_iter()
        .find(|e| e.data.date == NOW)
        .unwrap();
    let ridden = ride(&bench, RideChoice::Session(today.id)).await;
    send(app, json!({"delete_plan": {"id": plan}})).await;
    let left = calendar(app);
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].data.ride, Some(ridden));
    assert_eq!(left[0].data.status, SessionStatus::Done);
    assert_eq!(left[0].data.plan, None);
    assert_eq!(rides(app).len(), 1);
    assert!(
        app.library()
            .latest()
            .workouts
            .iter()
            .all(|card| card.source == Source::App)
    );
}
