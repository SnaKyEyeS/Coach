//! What can be done in each area, and its facts in words, read and pressed as an interface
//! does it: the words come from the core, and the command that is there is sent as it is.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::command::{Answer, Command};
use coach_app_core::wire::Revisions;
use common::Bench;
use serde_json::{Value, json};

/// An app with the demo's rides, calendar and plan.
async fn demo() -> Bench {
    let bench = Bench::new();
    bench.app.fill_with_demo().await.unwrap();
    bench
}

/// An area as it is sent.
fn area(bench: &Bench, name: &str) -> Value {
    let all = bench.app.changed_since(&Revisions::new());
    let states = all
        .iter()
        .map(|one| serde_json::to_value(&one.state).unwrap());
    let mut states = states.filter_map(|state| state.get(name).cloned());
    states.next().unwrap_or_else(|| panic!("no area {name}"))
}

fn list<'a>(value: &'a Value, name: &str) -> &'a [Value] {
    let list = value[name].as_array();
    list.unwrap_or_else(|| panic!("no list {name} in {value}"))
}

fn offer<'a>(of: &'a Value, action: &str) -> &'a Value {
    let offers = list(of, "offers");
    let found = offers.iter().find(|offer| offer["action"] == action);
    found.unwrap_or_else(|| panic!("no offer {action} in {offers:?}"))
}

fn actions(of: &Value) -> Vec<&str> {
    let offers = list(of, "offers").iter();
    offers
        .map(|offer| offer["action"].as_str().unwrap())
        .collect()
}

async fn press(bench: &Bench, offer: &Value) -> Answer {
    assert_eq!(offer["refused_text"], Value::Null, "{offer}");
    let command: Command = serde_json::from_value(offer["command"].clone()).unwrap();
    bench.app.dispatch(command).await.unwrap()
}

/// Deleting always asks (the owner).
fn asks(offer: &Value) -> &str {
    offer["confirm_text"]
        .as_str()
        .unwrap_or_else(|| panic!("it does not ask: {offer}"))
}

fn cards(calendar: &Value) -> Vec<Value> {
    let weeks = list(calendar, "weeks").iter();
    let days = weeks.flat_map(|week| list(week, "days"));
    days.flat_map(|day| list(day, "cards")).cloned().collect()
}

#[tokio::test(start_paused = true)]
async fn the_calendar_words_its_days_and_offers_what_a_card_can_do() {
    let bench = demo().await;
    let calendar = area(&bench, "calendar");
    assert_eq!(calendar["month_text"], "December 2026");
    let today: Vec<&Value> = list(&calendar, "weeks")
        .iter()
        .flat_map(|week| list(week, "days"))
        .filter(|day| day["is_today"] == true)
        .collect();
    assert_eq!(today.len(), 1);
    assert_eq!(
        (&today[0]["date"], &today[0]["is_past"]),
        (&calendar["today"], &json!(false))
    );
    assert_eq!(today[0]["date_text"], "22");

    let all = cards(&calendar);
    let of = |status: &str| {
        let card = all.iter().find(|card| card["status"] == status);
        card.unwrap_or_else(|| panic!("no card is {status}"))
            .clone()
    };
    assert_eq!(
        actions(&of("planned")),
        ["ride", "move", "leave_out", "delete"]
    );
    assert_eq!(actions(&of("done")), ["open"]);
    // The day is to be asked for.
    assert_eq!(offer(&of("planned"), "move")["command"], Value::Null);
    let numbers = &of("done")["numbers"];
    assert!(numbers["distance_text"].as_str().unwrap().ends_with(" km"));
    assert_eq!(
        numbers["load_text"],
        format!("{:.0}", numbers["load"].as_f64().unwrap())
    );

    // Left out, taken up again, and deleted, which asks.
    let planned = of("planned");
    let find = |bench: &Bench| {
        let cards = cards(&area(bench, "calendar"));
        cards
            .into_iter()
            .find(|card| card["session"] == planned["session"])
    };
    press(&bench, offer(&planned, "leave_out")).await;
    let skipped = find(&bench).unwrap();
    assert_eq!(skipped["status"], "skipped");
    press(&bench, offer(&skipped, "take_up_again")).await;
    let again = find(&bench).unwrap();
    assert_eq!(again["status"], "planned");
    let title = again["title"].as_str().unwrap();
    assert!(asks(offer(&again, "delete")).contains(title));
    press(&bench, offer(&again, "delete")).await;
    assert_eq!(find(&bench), None);

    // The months before and after, as offers.
    let of_month = |calendar: &Value, name: &str| calendar[name].clone();
    press(&bench, &of_month(&calendar, "following")).await;
    let next = area(&bench, "calendar");
    assert_eq!(next["month_text"], "January 2027");
    press(&bench, &of_month(&next, "previous")).await;
    assert_eq!(area(&bench, "calendar")["month_text"], "December 2026");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_note_of_the_log_can_be_edited_and_deleted() {
    let bench = demo().await;
    let notes = area(&bench, "coach_notes");
    let count = list(&notes, "notes").len();
    let note = &list(&notes, "notes")[0];
    assert_eq!(actions(note), ["edit", "delete"]);
    assert!(note["about_text"].as_str().unwrap().contains("Dec 2026"));
    assert!(note["written_text"].as_str().unwrap().contains(':'));
    asks(offer(note, "delete"));
    press(&bench, offer(note, "delete")).await;
    assert_eq!(list(&area(&bench, "coach_notes"), "notes").len(), count - 1);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_notice_can_be_put_away() {
    let bench = demo().await;
    bench.app.tell_rider("Something went wrong.");
    let notices = area(&bench, "notices");
    let notice = &list(&notices, "notices")[0];
    assert!(notice["at_text"].as_str().unwrap().contains(':'));
    press(&bench, offer(notice, "put_away")).await;
    assert_eq!(list(&area(&bench, "notices"), "notices").len(), 0);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_workout_of_the_library_can_be_ridden_planned_and_deleted() {
    let bench = demo().await;
    let library = area(&bench, "library");
    let card = &list(&library, "workouts")[0];
    assert_eq!(
        actions(card),
        ["ride", "edit", "duplicate", "schedule", "delete"]
    );
    assert_eq!(offer(card, "schedule")["command"], Value::Null);
    press(&bench, offer(card, "ride")).await;
    let ride = &area(&bench, "preparation")["ride"];
    assert_eq!(ride["title"], card["name"]);
    assert!(asks(offer(card, "delete")).contains(card["name"].as_str().unwrap()));
    press(&bench, offer(card, "delete")).await;
    let left = area(&bench, "library");
    assert!(
        list(&left, "workouts")
            .iter()
            .all(|other| other["id"] != card["id"])
    );
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_plan_can_be_stopped_followed_exported_and_deleted() {
    let bench = demo().await;
    let plan = area(&bench, "plan");
    let card = &list(&plan, "plans")[0];
    let id = card["id"].clone();
    // A plan that is not followed goes down the list.
    let of = |plans: &serde_json::Value| {
        let mut rows = list(plans, "plans").iter();
        rows.find(|row| row["id"] == id).unwrap().clone()
    };
    assert_eq!(
        actions(card),
        [
            "open",
            "stop",
            "edit",
            "duplicate",
            "rename",
            "export",
            "delete"
        ]
    );
    let answer = press(&bench, offer(card, "export")).await;
    assert!(matches!(answer, Answer::Text(_)), "{answer:?}");
    assert!(asks(offer(card, "stop")).contains("What was ridden stays."));
    press(&bench, offer(card, "stop")).await;
    let stopped = area(&bench, "plan");
    let card = &of(&stopped);
    assert_eq!(
        actions(card),
        [
            "open",
            "follow",
            "edit",
            "duplicate",
            "rename",
            "export",
            "delete"
        ]
    );
    // Following is chosen in a dialog, which has the offer that does it.
    let Answer::Follow(dialog) = press(&bench, offer(card, "follow")).await else {
        panic!("no dialog");
    };
    let follow = serde_json::to_value(dialog.offer).unwrap();
    press(&bench, &follow).await;
    let followed = area(&bench, "plan");
    let card = &of(&followed);
    // What goes with it, and what stays.
    let question = asks(offer(card, "delete"));
    assert!(
        question.contains("not ridden") && question.contains("stays"),
        "{question}"
    );
    press(&bench, offer(card, "delete")).await;
    assert_eq!(list(&area(&bench, "plan"), "plans").len(), 1);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_fitness_of_today_is_told_in_words() {
    let bench = demo().await;
    let fitness = area(&bench, "fitness");
    let last = list(&fitness, "days").last().unwrap();
    let today = &fitness["today"];
    for name in ["fitness", "fatigue", "form"] {
        assert_eq!(today[name], last[name]);
        let words = format!("{:.0}", last[name].as_f64().unwrap());
        assert_eq!(today[format!("{name}_text")], words);
    }
    let point = &list(&fitness, "power_curve")[0];
    let watts = format!("{:.0} W", point["power_w"].as_f64().unwrap());
    assert_eq!(point["power_text"], watts);
    assert!(point["date_text"].is_string());
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposal_is_answered_and_taken_back_by_its_offers() {
    use coach_core::model::{Change, Draft, ProfileEntry, ProfileValue};
    let bench = demo().await;
    let propose = async |watts: u16| {
        let entry = ProfileEntry {
            from: common::TODAY,
            value: ProfileValue::Ftp(watts),
            note: String::new(),
        };
        let draft = Draft {
            changes: vec![Change::SetProfile(entry)],
            reason: "Tested.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        let made = bench.app.propose_as_coach(draft).await.unwrap();
        json!(made.id)
    };
    let card = |bench: &Bench, which: &str, id: &Value| {
        let state = area(bench, "proposals");
        let cards = list(&state, which).iter();
        cards
            .clone()
            .find(|card| card["id"] == *id)
            .unwrap()
            .clone()
    };
    let id = propose(201).await;
    let open = card(&bench, "pending", &id);
    assert_eq!(actions(&open), ["accept", "decline"]);
    assert!(open["made_text"].as_str().unwrap().contains("22 Dec"));
    assert_eq!(open["decided_text"], Value::Null);
    assert!(
        open["examples"][0]["then_text"]
            .as_str()
            .unwrap()
            .ends_with(" W")
    );
    press(&bench, offer(&open, "accept")).await;
    let done = card(&bench, "recent", &id);
    assert_eq!(actions(&done), ["undo"]);
    assert!(done["decided_text"].is_string());

    // Changed again since: it is said why it cannot be taken back.
    let later = propose(205).await;
    press(&bench, offer(&card(&bench, "pending", &later), "accept")).await;
    let stuck = card(&bench, "recent", &id);
    let why = offer(&stuck, "undo")["refused_text"].as_str().unwrap();
    assert!(why.contains("changed again"), "{why}");
    press(&bench, offer(&card(&bench, "recent", &later), "undo")).await;
    assert_eq!(actions(&card(&bench, "recent", &later)), [""; 0]);

    let id = propose(210).await;
    press(&bench, offer(&card(&bench, "pending", &id), "decline")).await;
    assert_eq!(card(&bench, "recent", &id)["status"], "declined");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_rider_s_figures_have_one_shape_and_his_tests_can_be_ridden() {
    let bench = demo().await;
    let rider = area(&bench, "rider");
    let figure = |rider: &Value, field: &str| {
        let figures = list(rider, "figures").iter();
        figures
            .clone()
            .find(|one| one["field"] == field)
            .unwrap()
            .clone()
    };
    let ftp = figure(&rider, "ftp_w");
    assert_eq!(
        (&ftp["value"], &ftp["value_text"]),
        (&json!(210.0), &json!("210 W"))
    );
    assert!(ftp["from_date"].is_string() && ftp["from_text"].is_string());
    let unset = figure(&rider, "indoor_ftp_w");
    assert_eq!(
        (&unset["value"], &unset["value_text"]),
        (&Value::Null, &Value::Null)
    );
    assert!(
        rider["watts_per_kg_text"]
            .as_str()
            .unwrap()
            .ends_with(" W/kg")
    );

    let tests = list(&rider, "tests");
    assert_eq!(actions(&tests[0]), ["ride"]);
    press(&bench, offer(&tests[0], "ride")).await;
    let ride = &area(&bench, "preparation")["ride"];
    assert_eq!(ride["title"], tests[0]["name"]);

    // An entry of the history is taken out, which asks.
    let entry = list(&rider, "history")[0].clone();
    assert!(entry["from_text"].is_string() && entry["field"].is_string());
    asks(offer(&entry, "delete"));
    press(&bench, offer(&entry, "delete")).await;
    let left = area(&bench, "rider");
    assert!(
        list(&left, "history")
            .iter()
            .all(|other| other["id"] != entry["id"])
    );
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_setting_tells_its_form_and_its_value_in_words() {
    let bench = demo().await;
    let item = |key: &str| {
        let settings = area(&bench, "settings");
        let items = list(&settings, "items").iter();
        items.clone().find(|one| one["key"] == key).unwrap().clone()
    };
    let effort = item("coach.effort");
    assert_eq!(
        (&effort["form_kind"], &effort["value_text"]),
        (&json!("choice"), &json!("Medium"))
    );
    let options = list(&effort, "options");
    let chosen: Vec<_> = options
        .iter()
        .filter(|one| one["is_chosen"] == true)
        .collect();
    assert_eq!((options.len(), chosen.len()), (5, 1));
    press(&bench, &options[2]).await;
    assert_eq!(item("coach.effort")["value_text"], "High");
    let wait = item("coach.answer_wait");
    assert_eq!(
        (&wait["min"], &wait["max"], &wait["unit"]),
        (&json!(1.0), &json!(55.0), &json!("min"))
    );
    assert_eq!(
        (&wait["form_kind"], &wait["value_text"]),
        (&json!("integer"), &json!("5 min"))
    );
    let pause = item("ride.auto_pause");
    assert_eq!(
        (&pause["form_kind"], &pause["value_text"]),
        (&json!("toggle"), &json!("On"))
    );
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_system_tells_each_fact_once() {
    use coach_app_core::system::CoachConnection;
    let bench = demo().await;
    bench.app.measure_data().await.unwrap();
    let system = area(&bench, "system");
    assert!(system["data_directory_path"].is_string() && system["data_size_text"].is_string());
    assert_eq!(
        (&system["coach_state"], &system["coach_is_trouble"]),
        (&json!("unknown"), &json!(false))
    );
    bench.app.set_coach_connection(CoachConnection::NotSignedIn);
    bench
        .app
        .set_service_failure("coach", "The coach", Some("it did not start"));
    let system = area(&bench, "system");
    assert_eq!(
        (&system["coach_state"], &system["coach_is_trouble"]),
        (&json!("not_signed_in"), &json!(true))
    );
    assert!(
        system["coach_state_text"]
            .as_str()
            .unwrap()
            .contains("not signed in")
    );
    assert_eq!(list(&system, "services_down")[0]["name"], "The coach");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_is_told_in_one_shape_from_its_start_to_its_end() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let stage = |bench: &Bench| area(bench, "ride_stage")["stage"].clone();
    assert_eq!(stage(&bench), "idle");

    // Before: the ride that is chosen, and the start as an offer.
    app.choose(coach_app_core::prepare::RideChoice::Slope(3.0))
        .await
        .unwrap();
    let preparation = area(&bench, "preparation");
    let ride = &preparation["ride"];
    assert_eq!(
        (&ride["ride_kind"], &ride["slope_percent"]),
        (&json!("slope"), &json!(3.0))
    );
    assert_eq!(
        (&ride["level_percent"], &ride["protocol"]),
        (&Value::Null, &Value::Null)
    );
    assert_eq!(preparation["power_from"], "power_meter");
    let sources = list(&preparation, "power_offers");
    assert_eq!(
        (&sources[0]["label"], &sources[0]["is_chosen"]),
        (&json!("Pedals"), &json!(true))
    );
    press(&bench, &sources[1]).await;
    assert_eq!(area(&bench, "preparation")["power_from_text"], "Trainer");
    press(&bench, &sources[0]).await;
    press(&bench, &preparation["start_offer"]).await;

    // In it.
    bench.ride_for(std::time::Duration::from_secs(60)).await;
    assert_eq!(stage(&bench), "riding");
    let live = area(&bench, "live_ride")["ride"].clone();
    assert_eq!(
        (&live["held_kind"], &live["held_text"]),
        (&json!("slope"), &json!("3.0 %"))
    );
    assert_eq!(
        (&live["pause"], &live["power_from"]),
        (&Value::Null, &json!("power_meter"))
    );
    let speed = live["speed_text"].as_str().unwrap();
    assert_eq!(
        speed,
        format!("{} km/h", live["speed_number_text"].as_str().unwrap())
    );
    assert!(live["distance_text"].is_string());
    app.ask(coach_app_core::ride::RideAction::Pause)
        .await
        .unwrap();
    assert_eq!(area(&bench, "live_ride")["ride"]["pause"], "asked");
    app.act(coach_app_core::ride::RideAction::Save);
    bench.end().await;

    // After it.
    let over = area(&bench, "ride_stage");
    assert_eq!(over["stage"], "over");
    let end = &over["over"];
    assert_eq!(
        (&end["result"], &end["result_text"]),
        (&json!("saved"), &json!("Ride saved"))
    );
    assert_eq!(end["trainer_state"], "released");
    assert!(end["directory_path"].is_string());
    app.leave_ride();
    assert_eq!(
        (stage(&bench), area(&bench, "ride_stage")["over"].clone()),
        (json!("idle"), Value::Null)
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_open_ride_words_its_figures_and_offers_what_can_be_done() {
    let bench = demo().await;
    assert_eq!(area(&bench, "ride_review")["stage"], "closed");
    let calendar = area(&bench, "calendar");
    let all = cards(&calendar);
    let done = all.iter().find(|card| card["status"] == "done").unwrap();
    press(&bench, offer(done, "open")).await;
    let review = area(&bench, "ride_review");
    assert_eq!(
        (&review["stage"], &review["problem_text"]),
        (&json!("open"), &Value::Null)
    );
    let ride = &review["ride"];
    let figures = list(ride, "figure_list");
    let names: Vec<_> = figures
        .iter()
        .map(|one| one["name"].as_str().unwrap())
        .collect();
    assert_eq!(
        names[..3],
        ["Duration", "Distance", "Average speed"],
        "{names:?}"
    );
    // What was not measured is not among them.
    assert!(
        figures
            .iter()
            .all(|one| one["text"].as_str().is_some_and(|text| !text.is_empty()))
    );
    assert_eq!(
        (&ride["fit_file"], &ride["upload_state"]),
        (&json!("made"), &json!("not_sent"))
    );
    assert_eq!(actions(ride), ["publish", "rename", "delete"]);
    let question = asks(offer(ride, "delete"));
    assert!(question.contains("cannot be undone"), "{question}");
    press(&bench, offer(ride, "delete")).await;
    assert_eq!(area(&bench, "ride_review")["stage"], "closed");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_ways_into_a_ride_are_always_there() {
    let bench = demo().await;
    let ways = |bench: &Bench| list(&area(bench, "preparation"), "ride_offers").to_vec();
    let calendar = area(&bench, "calendar");
    let all = ways(&bench);
    let labels: Vec<_> = all
        .iter()
        .map(|one| one["label"].as_str().unwrap())
        .collect();
    assert_eq!(labels.len(), 5, "{labels:?}");
    // Each has a word of its own, by which an interface knows it.
    let actions: Vec<_> = all
        .iter()
        .map(|one| one["action"].as_str().unwrap())
        .collect();
    assert_eq!(
        actions,
        [
            "ride",
            "ride_free",
            "ride_race",
            "ride_test",
            "choose_workout"
        ]
    );
    // The session that is next leads, whichever day it is of, and nothing else does.
    let next = &calendar["next"];
    assert!(
        labels[0].starts_with(next["title"].as_str().unwrap()),
        "{labels:?}"
    );
    let advised: Vec<_> = all.iter().map(|one| one["is_advised"] == true).collect();
    assert_eq!(advised, [true, false, false, false, false]);
    assert_eq!(all[0]["about_text"], next["heading_text"]);
    assert_eq!(labels[1..], ["Free ride", "Race", "FTP test", "Workout"]);
    // Which workout is to be asked for.
    assert_eq!(all[4]["command"], Value::Null);
    press(&bench, &all[0]).await;
    assert_eq!(area(&bench, "preparation")["ride"]["title"], next["title"]);
    press(&bench, &all[1]).await;
    assert_eq!(area(&bench, "preparation")["ride"]["ride_kind"], "slope");
    // Also without a session, and in a ride.
    let bench = Bench::ready().await;
    assert_eq!(ways(&bench).len(), 4);
    press(&bench, &ways(&bench)[0]).await;
    bench.app.start_ride().await.unwrap();
    bench.ride_for(std::time::Duration::from_secs(5)).await;
    assert_eq!(ways(&bench).len(), 4);
    bench.app.act(coach_app_core::ride::RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn worlds_and_interrupted_rides_have_the_same_words_as_everything_else() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        common::make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    let worlds = area(&bench, "worlds");
    assert!(worlds["directory_path"].is_string());
    let hill = &list(&worlds, "worlds")[1];
    assert_eq!(
        (&hill["length_text"], &hill["ascent_text"]),
        (&json!("940 m"), &json!("24 m"))
    );
    assert_eq!(hill["climbs_text"], "1 climb");
    assert_eq!(hill["route_path"], hill["route"]);
    bench.set_rider(190).await;
    bench.connect().await;
    let mut told = bench.app.readings();
    let some = told.until(|state| !state.devices.is_empty());
    some.await.unwrap();
    let readings = area(&bench, "readings");
    let reading = &list(&readings, "devices")[0];
    assert!(
        reading["kind"].is_string() && reading["number"].is_number(),
        "{reading}"
    );

    bench
        .app
        .choose(coach_app_core::prepare::RideChoice::Free)
        .await
        .unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(std::time::Duration::from_secs(90)).await;
    let root = bench.crashed();
    bench.app.close().await;
    let sim = coach_devices::transport::sim::SimTransport::new(3);
    let app = common::open(&root, &sim, common::clock(common::TODAY));
    let again = Bench { app, sim, root };
    let mut launched = again.app.launched();
    let found = launched.until(|state| !state.unfinished.is_empty());
    found.await.unwrap();
    let launch = area(&again, "launch");
    let ride = &list(&launch, "unfinished")[0];
    assert_eq!(
        (&ride["id"], &ride["when_text"]),
        (&ride["directory"], &ride["when"])
    );
    assert_eq!(ride["strip_position"], ride["reached"]);
    again.app.close().await;
}
