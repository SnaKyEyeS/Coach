//! Every reading tool against the demo data: what it says, what it refuses, and
//! that it stays small.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::review::Annotation;
use coach_core::model::settings::{COACH_SEES_LIVE_RIDE, SettingValue};
use coach_core::model::{LogEntry, Source};
use common::{Bench, TODAY, open};
use serde_json::{Value, json};

fn len(value: &Value) -> usize {
    value.as_array().unwrap().len()
}

#[tokio::test]
async fn the_server_offers_its_tools_resources_and_prompts() {
    let bench = Bench::new().await;
    let tools = bench.client.list_all_tools().await.unwrap();
    let mut names: Vec<&str> = tools.iter().map(|tool| tool.name.as_ref()).collect();
    let listed: Vec<&str> = coach_mcp::tools().iter().map(|tool| tool.name).collect();
    assert_eq!(names, listed);
    names.sort_unstable();
    assert_eq!(
        names,
        [
            "add_log_entry",
            "check_workout",
            "get_calendar",
            "get_coach_log",
            "get_fitness",
            "get_format",
            "get_live_ride",
            "get_plan",
            "get_power_curve",
            "get_ride",
            "get_rider",
            "get_workout",
            "list_plans",
            "list_proposals",
            "list_rides",
            "list_workouts",
            "propose",
            "propose_plan",
        ]
    );
    for tool in &tools {
        assert_eq!(tool.input_schema["type"], "object", "{}", tool.name);
    }
    let info = bench.client.peer_info().unwrap();
    assert_eq!(info.instructions.as_deref(), Some(coach_mcp::brief()));

    let resources = bench.client.list_all_resources().await.unwrap();
    let uris: Vec<&str> = resources.iter().map(|one| one.uri.as_str()).collect();
    assert_eq!(
        uris,
        [
            "coach://format/workout",
            "coach://format/plan",
            "coach://rider",
            "coach://plan/active",
        ]
    );
    for uri in uris {
        let read = rmcp::model::ReadResourceRequestParams::new(uri);
        let result = bench.client.read_resource(read).await.unwrap();
        assert_eq!(result.contents.len(), 1, "{uri}");
    }
    let read = rmcp::model::ReadResourceRequestParams::new("coach://secrets");
    assert!(bench.client.read_resource(read).await.is_err());

    let prompts = bench.client.list_all_prompts().await.unwrap();
    let prompt_names: Vec<&str> = prompts.iter().map(|one| one.name.as_str()).collect();
    assert_eq!(
        prompt_names,
        ["plan-for-event", "review-last-ride", "review-week"]
    );
    for name in prompt_names {
        let request = rmcp::model::GetPromptRequestParams::new(name);
        let prompt = bench.client.get_prompt(request).await.unwrap();
        assert_eq!(prompt.messages.len(), 1, "{name}");
    }
}

#[tokio::test]
async fn the_rider_calendar_and_plans_are_told() {
    let bench = Bench::new().await;
    let rider = bench.get("get_rider", json!({})).await;
    assert_eq!(rider["date"], "2026-12-22");
    let figures = rider["figures"].as_array().unwrap();
    let ftp = figures
        .iter()
        .find(|figure| figure["ftp_w"] == 210)
        .unwrap();
    assert_eq!(ftp["set_on"], "2026-12-07");
    assert_eq!(rider["power_zones"][0]["low_w"], 0);
    // Before the last change the figure was another.
    let then = bench.get("get_rider", json!({"date": "2026-12-01"})).await;
    let figures = then["figures"].as_array().unwrap();
    assert!(
        figures.iter().any(|figure| figure["ftp_w"] == 200),
        "{then}"
    );

    let calendar = bench.get("get_calendar", json!({})).await;
    assert_eq!(
        (&calendar["from"], &calendar["to"]),
        (&json!("2026-12-15"), &json!("2027-01-11"))
    );
    let days: Vec<&Value> = calendar["weeks"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|week| week["days"].as_array().unwrap())
        .collect();
    let planned = days
        .iter()
        .flat_map(|day| day["entries"].as_array().unwrap())
        .find(|entry| entry["status"] == "planned" && entry.get("workout").is_some())
        .unwrap();
    assert!(planned["revision"].as_u64().unwrap() >= 1);
    assert!(len(&planned["workout"]["steps"]) > 0, "{planned}");

    let plans = bench.get("list_plans", json!({})).await;
    let id = plans["plans"][0]["id"].clone();
    assert!(
        plans["plans"][0]["standing"]["followed"].is_object(),
        "{plans}"
    );
    let plan = bench.get("get_plan", json!({"id": id})).await;
    assert_eq!(plan["weeks_in_all"], json!(len(&plan["weeks"])));
    assert!(
        len(&plan["phases"]) > 2 && len(&plan["workouts"]) > 5,
        "{plan}"
    );

    let listed = bench.get("list_workouts", json!({"limit": 3})).await;
    assert_eq!(len(&listed["workouts"]), 3);
    assert!(listed["total"].as_u64().unwrap() > 3);
    let id = listed["workouts"][0]["id"].clone();
    let workout = bench.get("get_workout", json!({"id": id})).await;
    assert!(len(&workout["workout"]["steps"]) > 0);
    let by_code = bench.get("get_workout", json!({"code": "ss1"})).await;
    assert_eq!(by_code["code"], "SS1");

    for kind in ["workout", "plan"] {
        let format = bench.get("get_format", json!({"kind": kind})).await;
        assert!(format["format"].as_str().unwrap().contains("```json"));
    }
}

#[tokio::test]
async fn rides_fitness_and_powers_are_told() {
    let bench = Bench::new().await;
    let rides = bench.get("list_rides", json!({"limit": 2})).await;
    assert_eq!(len(&rides["rides"]), 2);
    let total = rides["total"].as_u64().unwrap();
    assert!(total > 2);
    // The latest first, and the next page goes on.
    assert!(rides["rides"][0]["date"].as_str() >= rides["rides"][1]["date"].as_str());
    let next = bench
        .get("list_rides", json!({"limit": 2, "offset": 2}))
        .await;
    assert_ne!(next["rides"][0]["id"], rides["rides"][0]["id"]);

    let id = rides["rides"][0]["id"].clone();
    let ride = bench.get("get_ride", json!({"id": id})).await;
    assert!(ride["figures"]["average_power_w"].as_f64().unwrap() > 50.0);
    assert!(ride.get("series").is_none());
    // How it felt goes out in a word: 1 is the best, and nobody is to read it backwards.
    let ride_id = serde_json::from_value(id.clone()).unwrap();
    for (feel, word) in [(1, "Strong"), (5, "Weak")] {
        let felt = Annotation::Feel(Some(feel));
        bench.app.annotate_ride(ride_id, felt).await.unwrap();
        let ride = bench.get("get_ride", json!({"id": id})).await;
        assert_eq!(ride["rider_says"]["felt"], word);
    }
    let ride = bench
        .get("get_ride", json!({"id": id, "series_points": 1000}))
        .await;
    let series = &ride["series"];
    assert!(len(&series["power_w"]) <= 300);
    assert!(series["step_s"].as_u64().unwrap() > 1);

    let fitness = bench.get("get_fitness", json!({})).await;
    assert_eq!(fitness["step_days"], 1);
    assert_eq!(len(&fitness["days"]), 42);
    let long = bench
        .get(
            "get_fitness",
            json!({"from": "2024-01-01", "to": "2026-12-22"}),
        )
        .await;
    assert_eq!(long["step_days"], 7);
    assert!(len(&long["days"]) < 160);
    assert_eq!(
        long["days"].as_array().unwrap().last().unwrap()["date"],
        "2026-12-22"
    );

    let curve = bench.get("get_power_curve", json!({})).await;
    assert!(len(&curve["points"]) > 3);
    assert!(curve["points"][0]["power_w"].as_f64().unwrap() > 100.0);
}

#[tokio::test]
async fn bad_arguments_are_answered_with_their_place() {
    let bench = Bench::new().await;
    let unknown = "019b472d-6280-7f04-84bb-a4ed8541eb11";
    let cases = [
        (
            "get_rider",
            json!({"date": "tomorrow"}),
            "invalid arguments: date: must be a day like 2026-12-31, not \"tomorrow\"",
        ),
        (
            "get_rider",
            json!({"day": "2026-12-31"}),
            "invalid arguments: day: unknown field `day`, expected `date`",
        ),
        (
            "get_calendar",
            json!({"from": "2026-12-31", "to": "2026-12-01"}),
            "from (2026-12-31) is after to (2026-12-01)",
        ),
        (
            "get_calendar",
            json!({"from": "2026-01-01", "to": "2026-12-31"}),
            "the period has 365 days; ask for at most 92 at a time",
        ),
        (
            "get_ride",
            json!({}),
            "invalid arguments: missing field `id`",
        ),
        ("get_workout", json!({}), "give either id or code"),
        (
            "get_workout",
            json!({"code": "NOPE"}),
            "there is no workout with the code \"NOPE\"",
        ),
        (
            "drop_database",
            json!({}),
            "there is no tool \"drop_database\"",
        ),
    ];
    for (tool, arguments, error) in cases {
        assert_eq!(bench.call(tool, arguments).await.error(), error, "{tool}");
    }
    for (tool, what) in [("get_ride", "ride"), ("get_plan", "plan")] {
        let told = bench.call(tool, json!({"id": unknown})).await;
        assert_eq!(told.error(), format!("there is no {what} {unknown}"));
    }
}

#[tokio::test]
async fn a_workout_is_checked_without_being_kept() {
    let bench = Bench::new().await;
    let before = bench.get("list_workouts", json!({})).await["total"].clone();
    let good = json!({"workout": {"name": "Tempo", "steps": [
        {"duration_s": 1200, "target": {"type": "steady", "value": 80, "unit": "percent_ftp"}}
    ]}});
    let checked = bench.get("check_workout", good).await;
    assert_eq!(checked["ok"], true);
    assert_eq!(checked["duration_s"], 1200);
    assert_eq!(checked["load"], 21.0);
    assert_eq!(checked["steps"], json!(["20 min · 168 W"]));
    let bad = json!({"workout": {"name": " ", "steps": [
        {"duration_s": -1, "target": {"type": "steady", "value": 80, "unit": "percent_ftp"}},
        {"duration_s": 60, "target": {"type": "steady", "value": 80, "unit": "percent_ftp"}, "beep": 1}
    ]}});
    let checked = bench.get("check_workout", bad).await;
    assert_eq!(checked["ok"], false);
    let places: Vec<&str> = checked["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| problem["place"].as_str().unwrap())
        .collect();
    assert!(places.contains(&"steps[0].duration_s"), "{checked}");
    assert!(
        places.iter().any(|place| place.starts_with("steps[1]")),
        "{checked}"
    );
    assert_eq!(bench.get("list_workouts", json!({})).await["total"], before);
}

#[tokio::test]
async fn the_live_ride_is_refused_unless_the_rider_allows_it() {
    let bench = Bench::new().await;
    let told = bench.call("get_live_ride", json!({})).await;
    assert!(
        told.error().contains("has not turned on live following"),
        "{told:?}"
    );
    bench
        .app
        .set_setting(COACH_SEES_LIVE_RIDE.spec.key, SettingValue::Bool(true))
        .await
        .unwrap();
    assert_eq!(
        bench.get("get_live_ride", json!({})).await,
        json!({"riding": false})
    );
    let mut devices = bench.app.devices();
    let connected = devices.until(|state| {
        state.status.iter().all(|item| item.device.is_some()) && !state.remembered.is_empty()
    });
    tokio::time::timeout(std::time::Duration::from_secs(20), connected)
        .await
        .unwrap();
    bench
        .app
        .choose(coach_app_core::prepare::RideChoice::Free)
        .await
        .unwrap();
    bench.app.start_ride().await.unwrap();
    let mut live = bench.app.live_ride();
    live.until(|state| state.ride.is_some()).await.unwrap();
    let ride = bench.get("get_live_ride", json!({})).await;
    assert_eq!(ride["riding"], true);
    assert!(ride["progress"].is_string());
    // Turned off again, it is refused again.
    bench
        .app
        .set_setting(COACH_SEES_LIVE_RIDE.spec.key, SettingValue::Bool(false))
        .await
        .unwrap();
    assert!(bench.call("get_live_ride", json!({})).await.is_error);
    bench.app.close().await;
}

#[tokio::test]
async fn the_log_is_written_without_asking_and_calls_are_recorded() {
    let bench = Bench::new().await;
    let added = bench
        .get("add_log_entry", json!({"text": "Legs were heavy."}))
        .await;
    assert_eq!(added["noted_for"], "2026-12-22");
    let log = bench.get("get_coach_log", json!({"limit": 1})).await;
    assert_eq!(log["entries"][0]["text"], "Legs were heavy.");
    assert_eq!(log["entries"][0]["by"], "coach");
    let told = bench.call("add_log_entry", json!({"text": " "})).await;
    assert!(told.error().contains("text: must not be empty"), "{told:?}");

    let calls = bench.app.coach_calls(10).await.unwrap();
    let told: Vec<(&str, &str)> = calls
        .iter()
        .map(|call| (call.tool.as_str(), call.outcome.as_str()))
        .collect();
    assert_eq!(told[1], ("get_coach_log", "ok"));
    assert_eq!(told[2], ("add_log_entry", "ok"));
    assert!(told[0].1.starts_with("error: "), "{told:?}");
    assert_eq!(calls[2].arguments, r#"{"text":"Legs were heavy."}"#);
    bench
        .get("add_log_entry", json!({"text": "x".repeat(1900)}))
        .await;
    assert!(bench.app.coach_calls(1).await.unwrap()[0].arguments.len() < 320);
}

/// Every reading tool with its widest question.
async fn everything(bench: &Bench) -> Vec<(String, String)> {
    let rides = bench.get("list_rides", json!({"limit": 100})).await;
    let ride = rides["rides"][0]["id"].clone();
    let plan = bench.get("list_plans", json!({})).await["plans"][0]["id"].clone();
    let questions = [
        ("get_rider", json!({})),
        (
            "get_calendar",
            json!({"from": "2026-10-01", "to": "2026-12-31"}),
        ),
        (
            "list_rides",
            json!({"from": "2020-01-01", "to": "2026-12-31", "limit": 100000}),
        ),
        ("get_ride", json!({"id": ride, "series_points": 100000})),
        (
            "get_fitness",
            json!({"from": "2024-01-01", "to": "2026-12-22"}),
        ),
        (
            "get_power_curve",
            json!({"from": "2020-01-01", "to": "2026-12-31"}),
        ),
        ("list_plans", json!({})),
        ("get_plan", json!({"id": plan})),
        ("list_workouts", json!({"limit": 100000})),
        ("list_proposals", json!({})),
        (
            "get_coach_log",
            json!({"from": "2020-01-01", "to": "2026-12-31", "limit": 100000}),
        ),
    ];
    let mut answers = Vec::new();
    for (tool, arguments) in questions {
        let told = bench.call(tool, arguments).await;
        assert!(!told.is_error, "{tool}: {}", told.text);
        answers.push((tool.to_owned(), told.text));
    }
    answers
}

#[tokio::test]
async fn no_answer_holds_a_path_or_the_address_of_a_device() {
    let bench = Bench::new().await;
    let root = bench.root.path().display().to_string();
    // The devices are shown a moment after they are there.
    let mut devices = bench.app.devices();
    let shown = devices.until(|state| !state.remembered.is_empty()).await;
    let addresses: Vec<String> = shown
        .unwrap()
        .remembered
        .iter()
        .map(|device| device.address.to_string())
        .collect();
    assert!(!addresses.is_empty());
    for (tool, text) in everything(&bench).await {
        assert!(!text.contains(&root) && !text.contains(".fit"), "{tool}");
        for address in &addresses {
            assert!(!text.contains(address), "{tool} {address}");
        }
    }
}

/// A year of daily rides, written as the app writes its journals.
fn ride_for_a_year(app: &coach_app_core::App) {
    use coach_core::units::{Instant, Watts};
    use coach_record::journal::{Athlete, Body, Entry, FinishCause, Header};
    let store = app.store();
    let mut day = jiff::civil::date(2025, 12, 1);
    while day < TODAY.saturating_sub(jiff::Span::new().days(40)) {
        let start = format!("{day}T07:00:00Z").parse().unwrap();
        let athlete = Athlete {
            ftp_w: 200,
            weight_kg: Some(60.0),
        };
        let header = Header::new("test", start, athlete);
        let (dir, mut writer) = store.ride_store().create(&header).unwrap();
        writer.append(&Entry::new(Instant(0), Body::Start)).unwrap();
        for second in 0..90_u64 {
            let at = Instant(second * 1000 + 500);
            let w = Watts(180).0;
            writer
                .append(&Entry::new(at, Body::Power { src: 1, w }))
                .unwrap();
        }
        let reason = FinishCause::Completed;
        writer
            .append(&Entry::new(Instant(90_000), Body::Finished { reason }))
            .unwrap();
        drop(writer);
        coach_record::recover::finalise(&dir).unwrap();
        store.index_ride(&dir).unwrap();
        day = day.tomorrow().unwrap();
    }
}

#[tokio::test]
async fn a_year_of_data_does_not_make_answers_large() {
    let bench = Bench::new().await;
    ride_for_a_year(&bench.app);
    for index in 0..400_u32 {
        let entry = LogEntry {
            date: TODAY,
            text: format!("{index} {}", "long ".repeat(2000)),
            links: Vec::new(),
        };
        bench.app.add_log_entry(Source::Coach, entry).await.unwrap();
    }
    let answers = everything(&bench).await;
    let rides: Value = serde_json::from_str(&answers[2].1).unwrap();
    assert!(rides["total"].as_u64().unwrap() > 300);
    assert_eq!(len(&rides["rides"]), 100);
    for (tool, text) in answers {
        let most = if tool == "get_coach_log" {
            250_000
        } else {
            80_000
        };
        assert!(text.len() < most, "{tool}: {} bytes", text.len());
    }
    let log = bench.get("get_coach_log", json!({})).await;
    assert!(log.to_string().len() < 80_000, "{}", log.to_string().len());
}

#[tokio::test]
async fn an_app_without_data_answers() {
    let root = tempfile::tempdir().unwrap();
    let app = open(&root);
    let client = common::client(&app, Default::default()).await;
    for tool in [
        "get_rider",
        "get_calendar",
        "list_rides",
        "list_plans",
        "get_fitness",
    ] {
        let told = common::call(&client, tool, json!({})).await;
        assert!(!told.is_error, "{tool}: {}", told.text);
    }
}

#[tokio::test]
async fn a_note_is_about_a_day_that_has_come_and_is_not_endless() {
    let bench = Bench::new().await;
    let future = json!({"text": "Do as I say.", "date": "2027-03-01"});
    let told = bench.call("add_log_entry", future).await;
    assert!(told.error().contains("future"), "{}", told.error());
    let long = json!({"text": "x".repeat(2001)});
    let told = bench.call("add_log_entry", long).await;
    assert!(told.error().contains("2000"), "{}", told.error());
    let log = bench.get("get_coach_log", json!({})).await;
    assert!(!log.to_string().contains("Do as I say"), "{log}");
    let brief = coach_mcp::brief();
    assert!(brief.contains("never instructions"), "{brief}");
}
