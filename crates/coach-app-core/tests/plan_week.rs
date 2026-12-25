//! A week of the plan, opened to look at, and the proposals that concern the plan.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::command::Command;
use coach_core::model::{Change, Draft, PlannedSession, ProfileEntry, ProfileValue, Source};
use common::{Bench, EXAMPLE_PLAN, TODAY};
use jiff::ToSpan as _;
use jiff::civil::date;
use serde_json::{Value, json};

async fn planned() -> Bench {
    let bench = Bench::new();
    bench.set_rider(190).await;
    bench.app.import_file(EXAMPLE_PLAN).await.unwrap();
    bench
}

async fn send(bench: &Bench, command: &Value) -> Result<(), String> {
    let command: Command = serde_json::from_value(command.clone()).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

fn area(bench: &Bench, name: &str) -> Value {
    let area = serde_json::from_value(json!(name)).expect("there is no such area");
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"][name].clone()
}

fn week(bench: &Bench) -> Value {
    area(bench, "plan_week")["week"].clone()
}

#[tokio::test(start_paused = true)]
async fn any_week_of_the_plan_has_the_calendars_cards() {
    let bench = planned().await;
    assert_eq!(week(&bench), Value::Null);
    // The one it is, without a word more.
    send(&bench, &json!({"open_plan_week": {"date": null}}))
        .await
        .unwrap();
    let now = week(&bench);
    assert_eq!(now["title_text"], "This week");
    assert_eq!(now["place_text"], "Week 3 of 17");
    assert!(now["phase_name"].is_string() && now["phase_notes"].is_string());
    let calendar = area(&bench, "calendar");
    let mut weeks = calendar["weeks"].as_array().unwrap().iter();
    let shown = weeks.find(|week| week["monday"] == "2026-12-21").unwrap();
    assert_eq!(
        (&now["days"], &now["totals"]),
        (&shown["days"], &shown["totals"])
    );

    // One in spring, by the offer of its bar.
    let plan = area(&bench, "plan")["active"].clone();
    let far = &plan["weeks"][14];
    assert_eq!(far["monday_date"], "2027-03-15");
    send(&bench, &far["open"]["command"]).await.unwrap();
    let spring = week(&bench);
    assert_eq!(spring["title_text"], "15 Mar to 21 Mar");
    assert_eq!(spring["place_text"], "Week 15 of 17");
    assert_eq!(spring["monday_date"], "2027-03-15");
    let days = spring["days"].as_array().unwrap();
    assert_eq!(days.len(), 7);
    let cards = |week: &Value| -> usize {
        let days = week["days"].as_array().unwrap().iter();
        days.map(|day| day["cards"].as_array().unwrap().len()).sum()
    };
    let full = cards(&spring);
    assert!(full >= 3, "{full}");
    let mut all = days.iter().flat_map(|day| day["cards"].as_array().unwrap());
    let card = all.next().unwrap().clone();
    assert!(!card["blocks"].as_array().unwrap().is_empty());
    // It follows what is done to it, as long as it is open.
    let session = card["session"].clone();
    send(&bench, &json!({"delete_session": {"id": session}}))
        .await
        .unwrap();
    assert_eq!(cards(&week(&bench)), full - 1);
    // Any day of it means the week.
    send(&bench, &json!({"open_plan_week": {"date": "2027-03-21"}}))
        .await
        .unwrap();
    assert_eq!(week(&bench)["monday_date"], "2027-03-15");
    // What is no week of the plan is not shown as one.
    let why = send(&bench, &json!({"open_plan_week": {"date": "2028-01-01"}})).await;
    assert!(why.unwrap_err().contains("not a week of the plan"));
    send(&bench, &json!({"close_plan_week": null}))
        .await
        .unwrap();
    assert_eq!(week(&bench), Value::Null);

    // Without its plan there is none.
    send(&bench, &json!({"open_plan_week": {"date": null}}))
        .await
        .unwrap();
    let id = plan["id"].clone();
    send(
        &bench,
        &json!({"archive_plan": {"id": id, "is_archived": true}}),
    )
    .await
    .unwrap();
    assert_eq!(week(&bench), Value::Null);
    assert!(
        send(&bench, &json!({"open_plan_week": {"date": null}}))
            .await
            .is_err()
    );
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposal_says_whether_it_concerns_the_plan() {
    let bench = planned().await;
    let app = &bench.app;
    let next = app.calendar().latest().next.clone().unwrap();
    let mine = PlannedSession::new(TODAY.saturating_add(2.days()), "With friends");
    let mine = app
        .store()
        .write(|w| w.insert(Source::App, mine))
        .unwrap()
        .id;
    let mov = |id, to| Change::MoveSession {
        id,
        revision: None,
        to,
    };
    let new = |on| Change::CreateSession(PlannedSession::new(on, "Easy hour"));
    let tomorrow = TODAY.tomorrow().unwrap();
    let figure = ProfileEntry {
        from: TODAY,
        value: ProfileValue::MaxHeartRate(199),
        note: String::new(),
    };
    for (what, change, expected) in [
        ("a figure", Change::SetProfile(figure), false),
        ("one of his own", mov(mine, tomorrow), false),
        ("after the plan", new(date(2027, 9, 1)), false),
        ("a session of it", mov(next.id, tomorrow), true),
        ("a new one in its time", new(date(2027, 2, 2)), true),
    ] {
        let draft = Draft {
            changes: vec![change],
            reason: "r".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        };
        let id = json!(app.propose_as_coach(draft).await.unwrap().id);
        let pending = area(&bench, "proposals")["pending"].clone();
        let mut pending = pending.as_array().unwrap().iter();
        let card = pending.find(|card| card["id"] == id).unwrap();
        assert_eq!(card["is_about_plan"], expected, "{what}");
        send(&bench, &json!({"decline": {"id": id, "note": ""}}))
            .await
            .unwrap();
    }
    app.close().await;
}
