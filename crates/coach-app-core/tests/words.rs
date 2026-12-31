//! The lines an interface shows as they are, so that it puts none together itself.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_core::model::{Change, Draft, PlannedSession, ProfileValue};
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, make_worlds, open};
use jiff::ToSpan as _;
use serde_json::{Value, json};

async fn planned() -> Bench {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    common::follow_example(&bench.app).await;
    bench
}

async fn send(bench: &Bench, command: &Value) -> Value {
    let command: Command = serde_json::from_value(command.clone()).unwrap();
    let answer = bench.app.dispatch(command).await.unwrap();
    serde_json::to_value(answer).unwrap()
}

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).unwrap();
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

/// The card of a day.
fn card(bench: &Bench, date: &str) -> Value {
    let calendar = area(bench, "calendar");
    let weeks = calendar["weeks"].as_array().unwrap().iter();
    let mut days = weeks.flat_map(|week| week["days"].as_array().unwrap());
    days.find(|day| day["date"] == date).unwrap()["cards"][0].clone()
}

/// Of the week of today: what stands beside its days.
fn week(bench: &Bench) -> (Value, Value, Value) {
    let calendar = area(bench, "calendar");
    let mut weeks = calendar["weeks"].as_array().unwrap().iter();
    let totals = &weeks.find(|week| week["monday"] == "2026-12-21").unwrap()["totals"];
    (
        totals["headline_text"].clone(),
        totals["detail_texts"].clone(),
        totals["load_text"].clone(),
    )
}

#[tokio::test(start_paused = true)]
async fn a_session_and_its_ride_have_their_lines() {
    let bench = planned().await;
    let today = "2026-12-22";
    let before = card(&bench, today);
    let load = before["numbers"]["load_text"].as_str().unwrap().to_owned();
    assert_eq!(before["load_label"], format!("Est. load {load}"));
    assert_eq!(
        before["facts_text"],
        format!("Tue 22 Dec 2026 · 1 h 05 · estimated load {load}")
    );
    let next = area(&bench, "calendar")["next"].clone();
    assert_eq!(next["heading_text"], "Today's session");
    let facts = next["facts_text"].as_str().unwrap();
    assert!(facts.starts_with("1 h 05 · "), "{facts}");
    assert!(
        facts.ends_with(&format!(" · estimated load {load}")),
        "{facts}"
    );
    assert_eq!(
        next["workout"]["facts_text"],
        format!("1 h 05 · estimated load {load}")
    );
    let (time, more, planned_load) = week(&bench);
    assert!(time.is_string());
    assert_eq!(more, json!(["planned"]));
    let planned_load = planned_load.as_str().unwrap().to_owned();
    assert!(planned_load.starts_with("Load "), "{planned_load}");

    bench.connect().await;
    send(
        &bench,
        &json!({"choose": {"ride": {"session": next["id"]}}}),
    )
    .await;
    send(&bench, &json!({"start_ride": null})).await;
    bench.ride_for(Duration::from_secs(24 * 60)).await;
    let live = area(&bench, "live_ride")["ride"].clone();
    assert_eq!(live["step_text"], "Step 3 of 8");
    assert_eq!(
        live["step_done_text"],
        format!(
            "{} of {}",
            live["step_elapsed"]["text"].as_str().unwrap(),
            live["step_length"]["text"].as_str().unwrap()
        )
    );
    let km = live["distance_m"].as_f64().unwrap() / 1000.0;
    assert_eq!(live["distance_number_text"], format!("{km:.1}"));
    bench.app.act(RideAction::Save);
    bench.end().await;

    let after = card(&bench, today);
    let load = after["numbers"]["load_text"].as_str().unwrap();
    assert_eq!(after["load_label"], format!("Load {load}"));
    let (time, more, week_load) = week(&bench);
    assert_eq!(time, "24 min");
    let more = more.as_array().unwrap();
    assert!(
        more[0].as_str().unwrap().starts_with("of ") && more.len() == 1,
        "{more:?}"
    );
    // What was ridden, of that and what is still planned.
    let week_load = week_load.as_str().unwrap();
    assert!(
        week_load.starts_with(&format!("Load {load} of ")),
        "{week_load}"
    );

    let id = area(&bench, "plan")["plans"][0]["id"].clone();
    send(&bench, &json!({"open_plan": {"id": id}})).await;
    let weeks = area(&bench, "open_plan")["plan"]["weeks"].clone();
    let told = weeks[2]["facts_text"].as_str().unwrap();
    assert!(told.starts_with("Week 3 · 21 Dec · load "), "{told}");
    assert!(told.ends_with(&format!(" planned · {load} done")), "{told}");

    let review = area(&bench, "ride_review")["ride"].clone();
    assert_eq!(review["page"], "workout");
    let efforts = review["efforts"].as_array().unwrap();
    assert_eq!(efforts[0]["head_text"], "Sweet spot 1 · 10:00");
    assert_eq!(efforts[0]["target_text"], "target 165–175 W");
    let watts = efforts[0]["average_power_w"].as_f64().unwrap();
    assert_eq!(efforts[0]["average_power_text"], format!("{watts:.0} W"));
    let bpm = efforts[0]["average_heart_rate"].as_f64().unwrap();
    assert_eq!(
        efforts[0]["average_heart_rate_text"],
        format!("{bpm:.0} bpm average")
    );
    assert_eq!(efforts[2]["head_text"], "Sweet spot 3 · not ridden");
    assert_eq!(efforts[2]["average_power_text"], Value::Null);
    let series = &review["series"];
    let top = series["power_scale_w"].as_f64().unwrap();
    assert_eq!(series["power_legend_text"], format!("Power, 0–{top:.0} W"));
    let [low, high] = [0, 1].map(|end| series["heart_rate_scale"][end].as_f64().unwrap());
    let legend = format!("Heart rate, {low:.0}–{high:.0} bpm");
    assert_eq!(series["heart_rate_legend_text"], legend);
    assert_eq!(series["time_legend_text"], "0:00 – 24:00");
    let figures = review["figure_list"].as_array().unwrap();
    let distance = figures.iter().find(|one| one["key"] == "distance").unwrap();
    let km = distance["value"].as_f64().unwrap() / 1000.0;
    assert_eq!(distance["text"], format!("{km:.1} km"));

    // Ridden, it is another one that leads.
    let next = area(&bench, "calendar")["next"].clone();
    let heading = format!("Next session · {}", next["date_text"].as_str().unwrap());
    assert_eq!(next["heading_text"], heading);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_a_proposal_does_is_told_in_lines() {
    let bench = planned().await;
    let next = bench.app.calendar().latest().next.clone().unwrap();
    let draft = Draft {
        changes: vec![
            Change::MoveSession {
                id: next.id,
                revision: None,
                to: TODAY.saturating_add(2.days()),
            },
            Change::CreateSession(PlannedSession::new(TODAY, "Rest and stretch")),
        ],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let id = bench.app.propose_as_coach(draft).await.unwrap().id;
    let preview = bench.app.proposal_preview(id).await.unwrap().unwrap();
    let preview = serde_json::to_value(preview).unwrap();
    let week = &preview["weeks"][0];
    let head = week["head_text"].as_str().unwrap();
    assert_eq!(head, "Week of Mon 21 Dec");
    let (after, before) = (&week["after"]["text"], &week["before"]["text"]);
    let told = format!(
        "{}, was {}",
        after.as_str().unwrap(),
        before.as_str().unwrap()
    );
    assert_eq!(week["change_text"], told);
    let sessions = preview["sessions"].as_array().unwrap();
    let facts: Vec<_> = sessions
        .iter()
        .map(|one| one["facts_text"].as_str().unwrap())
        .collect();
    assert_eq!(facts[0], "Tue 22 Dec · new");
    assert!(
        facts[1].starts_with("Thu 24 Dec · changed · was Tue 22 Dec · 1 h 05 · load "),
        "{facts:?}"
    );
    let lines = area(&bench, "proposals")["pending"][0]["lines"].clone();
    for field in lines
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|l| l["fields"].as_array().unwrap())
    {
        let side = |side: &str| field[side].as_str().unwrap_or("nothing").to_owned();
        let name = field["name"].as_str().unwrap();
        assert_eq!(
            field["text"],
            format!("{name}: {} → {}", side("before"), side("after"))
        );
    }
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_rider_and_the_devices_have_theirs() {
    let bench = planned().await;
    // An earlier value and one that is still to come are not the one that holds.
    for (days, ftp) in [(-30, 180), (30, 200)] {
        let from = TODAY.saturating_add(days.days());
        let value = ProfileValue::Ftp(ftp);
        bench.app.set_figure(value, Some(from)).await.unwrap();
    }
    let test = area(&bench, "rider")["next_test"]["date_text"].clone();
    let expected = format!(
        "Set on Tue 22 Dec 2026. Next test planned {}.",
        test.as_str().unwrap()
    );
    assert_eq!(area(&bench, "rider")["ftp_text"], expected);
    bench.app.search_devices().await.unwrap();
    let mut devices = bench.app.devices();
    devices
        .until(|state| state.nearby.len() == 3)
        .await
        .unwrap();
    let near = area(&bench, "devices")["nearby"][0].clone();
    let kind = near["kind_text"].as_str().unwrap();
    assert_eq!(
        near["about_text"],
        format!("{kind} · simulated · signal -55 dBm")
    );
    bench.connect().await;
    let card = area(&bench, "devices")["remembered"][0].clone();
    assert_eq!(card["about_text"], "Trainer · connected · simulated");

    send(&bench, &json!("open_routes")).await;
    let worlds = area(&bench, "route_picker")["worlds"].clone();
    let hill = &worlds[2]["routes"][0]["preview"];
    assert_eq!(hill["facts_text"], "940 m · 24 m ↑");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_interrupted_ride_has_its_figures_in_words() {
    let bench = planned().await;
    bench.connect().await;
    let next = area(&bench, "calendar")["next"]["id"].clone();
    send(&bench, &json!({"choose": {"ride": {"session": next}}})).await;
    send(&bench, &json!({"start_ride": null})).await;
    bench.ride_for(Duration::from_secs(300)).await;
    let root = bench.crashed();
    let app = open(&root, &bench.sim, clock(TODAY));
    let other = Bench {
        app,
        sim: bench.sim.clone(),
        root,
    };
    let ride = area(&other, "launch")["unfinished"][0].clone();
    assert_eq!(ride["planned_text"], "of 1 h 05");
    let km = ride["distance_m"].as_f64().unwrap() / 1000.0;
    assert_eq!(ride["distance_text"], format!("{km:.1} km"));
    let watts = ride["average_power_w"].as_f64().unwrap();
    assert_eq!(ride["average_power_text"], format!("{watts:.0} W"));
    other.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_a_file_brought_is_told_in_a_line() {
    let bench = Bench::new();
    let app = &bench.app;
    let told = async |name: &str, content: &str| {
        let brought = app.import(name, content.as_bytes().to_vec()).await.unwrap();
        let brought = serde_json::to_value(brought).unwrap();
        let mut kinds = brought.as_object().unwrap().values();
        kinds.next().unwrap()["text"].as_str().unwrap().to_owned()
    };
    let plan = std::fs::read_to_string(EXAMPLE_PLAN).unwrap();
    assert_eq!(
        told("plan.json", &plan).await,
        "Imported a plan: 13 workouts, 81 sessions. Not followed yet."
    );
    let openers = "<workout_file><name>Openers</name><workout>\
         <SteadyState Duration=\"60\" Power=\"0.8\"/></workout></workout_file>";
    assert_eq!(
        told("a.zwo", openers).await,
        "Imported the workout “Openers”."
    );
    let flat = "<gpx><trk><name>Up</name><trkseg><trkpt lat=\"50\" lon=\"4\"/>\
         <trkpt lat=\"50.01\" lon=\"4\"/><trkpt lat=\"50.02\" lon=\"4\"/></trkseg></trk></gpx>";
    assert_eq!(
        told("up.gpx", flat).await,
        "Imported the route “Up”. No altitude: the route is flat."
    );
    bench.app.close().await;
}

/// Rates the open ride with an offer of this list, as an interface does.
async fn rate(bench: &Bench, list: &str, at: usize) {
    let ride = area(bench, "ride_review")["ride"].clone();
    send(bench, &ride[list][at]["command"]).await;
}

fn chosen(ride: &Value, list: &str) -> Vec<String> {
    let offers = ride[list].as_array().unwrap().iter();
    let chosen = offers.filter(|one| one["is_chosen"] == true);
    chosen
        .map(|one| one["label"].as_str().unwrap().to_owned())
        .collect()
}

/// The scale is that of intervals.icu: 1 is the best.
#[tokio::test(start_paused = true)]
async fn how_a_ride_felt_is_said_and_changed_on_any_ride() {
    let bench = planned().await;
    bench.connect().await;
    send(&bench, &json!({"choose": {"ride": "free"}})).await;
    send(&bench, &json!({"start_ride": null})).await;
    bench.ride_for(Duration::from_secs(120)).await;
    bench.app.act(RideAction::Save);
    bench.end().await;
    let review = || area(&bench, "ride_review")["ride"].clone();
    let own = review();
    let of_a_test = [&own["test_text"], &own["test_stretch"]];
    assert_eq!(
        (&own["page"], of_a_test),
        (&json!("free"), [&Value::Null; 2])
    );
    assert_eq!(area(&bench, "ride")["over"]["title"], "Ride saved");
    let id = own["id"].clone();
    let labels = own["feel_offers"].as_array().unwrap().iter();
    let labels: Vec<_> = labels.map(|one| one["label"].as_str().unwrap()).collect();
    assert_eq!(labels, ["Strong", "Good", "Normal", "Poor", "Weak"]);
    assert_eq!(own["effort_offers"].as_array().unwrap().len(), 10);
    assert_eq!(
        own["effort_scale_text"],
        "Effort, 1 (very easy) to 10 (maximal)"
    );
    assert!(chosen(&own, "feel_offers").is_empty() && own["feel_text"].is_null());
    assert!(chosen(&own, "effort_offers").is_empty() && own["effort_text"].is_null());
    assert_eq!(
        (&own["note_text"], &own["note_offer"]["command"]),
        (&json!(""), &Value::Null)
    );

    // Another day, from the calendar: no word of it is lost, and it can be changed.
    send(&bench, &json!({"close_ride": null})).await;
    send(&bench, &json!({"open_ride": {"id": id}})).await;
    for (list, at) in [("feel_offers", 4), ("feel_offers", 1), ("effort_offers", 5)] {
        rate(&bench, list, at).await;
    }
    let note = json!({"annotate_ride": {"id": id, "annotation": {"note": "Warm."}}});
    send(&bench, &note).await;
    let after = review();
    assert_eq!(
        (&after["feel_text"], &after["effort_text"]),
        (&json!("Good"), &json!("6 of 10"))
    );
    assert_eq!(chosen(&after, "feel_offers"), ["Good"]);
    assert_eq!(chosen(&after, "effort_offers"), ["6"]);
    assert_eq!(after["note_text"], "Warm.");
    let held = &after["annotations"];
    assert_eq!((&held["feel"], &held["rpe"]), (&json!(2), &json!(6)));

    // A ride of another recorder as well.
    let file = bench
        .app
        .fit_file(serde_json::from_value(id).unwrap())
        .await
        .unwrap();
    let bytes = std::fs::read(file).unwrap();
    bench.app.close().await;
    let bench = planned().await;
    let imported = bench.app.import("bryton.fit", bytes).await.unwrap();
    let id = serde_json::to_value(imported).unwrap()["ride"]["ride"].clone();
    send(&bench, &json!({"open_ride": {"id": id}})).await;
    let review = area(&bench, "ride_review")["ride"].clone();
    assert_eq!(
        (&review["is_imported"], &review["feel_text"]),
        (&json!(true), &Value::Null)
    );
    rate(&bench, "feel_offers", 0).await;
    assert_eq!(area(&bench, "ride_review")["ride"]["feel_text"], "Strong");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_plan_and_any_week_of_it_have_their_lines() {
    let bench = planned().await;
    let row = area(&bench, "plan")["plans"][0].clone();
    assert_eq!(
        row["file_name"],
        format!("{}.json", row["name"].as_str().unwrap())
    );
    // What loses something is asked first, and nothing else.
    for offer in row["offers"].as_array().unwrap() {
        let is_asked = offer["confirm_text"].is_string();
        let loses = offer["action"] == "delete" || offer["action"] == "stop";
        assert_eq!(is_asked, loses, "{offer}");
    }
    send(&bench, &json!({"open_plan": {"id": row["id"]}})).await;
    let plan = area(&bench, "open_plan")["plan"].clone();
    let text = |name: &str| plan[name].as_str().unwrap().to_owned();
    let facts = text("facts_text");
    assert!(
        facts.starts_with(&format!("{} · ", text("state_text"))),
        "{facts}"
    );
    assert!(text("notes").starts_with(&text("notes_start_text")));
    assert!(!text("notes_start_text").contains('\n') && !text("notes_start_text").is_empty());
    let weeks = plan["weeks"].as_array().unwrap();
    for week in weeks {
        let planned = week["planned_load_text"].as_str().unwrap();
        let [label, monday] = ["label", "monday_text"].map(|n| week[n].as_str().unwrap());
        let line = format!("{label} · {monday} · load {planned} planned");
        assert!(
            week["facts_text"].as_str().unwrap().starts_with(&line),
            "{week}"
        );
    }
    let shown = plan["week"].clone();
    let [heading, about] = ["heading_text", "about_text"].map(|n| shown[n].as_str().unwrap());
    let monday = weeks[2]["monday_text"].as_str().unwrap();
    assert!(
        heading.starts_with(&format!("Week 3 · {monday} to ")),
        "{heading}"
    );
    assert!(about.starts_with("Restart: "), "{about}");
    for day in shown["days"].as_array().unwrap() {
        let is_empty = day["sessions"].as_array().unwrap().is_empty();
        assert_eq!(
            day["empty_text"],
            if is_empty { json!("Rest") } else { Value::Null }
        );
    }
    // One that is far ahead.
    let last = weeks.last().unwrap();
    send(&bench, &last["open"]["command"]).await;
    let far = area(&bench, "open_plan")["plan"]["week"].clone();
    let heading = far["heading_text"].as_str().unwrap();
    assert!(
        heading.starts_with(last["label"].as_str().unwrap()),
        "{heading}"
    );
    bench.app.close().await;
}
