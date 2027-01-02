//! Whole states of the pages that the example scenario of the interface shows: a season under
//! way, any week of it, several plans with their following, and an FTP test before and after
//! it was ridden.
//!
//! Unlike `states.json` nothing in them is shortened: they are drawn. `tests/golden/pages.json`
//! is made again with `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test pages`, with
//! `follow.json` for the dialog of following, and
//! `godot/ui/dev/make_fixtures.py` puts them into the scenario.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod examples;

use std::collections::BTreeMap;

use coach_app_core::CourseChoice;
use coach_app_core::calendar::{CalendarCard, CardStatus};
use coach_app_core::demo::DemoData;
use coach_app_core::follow::FollowDialog;
use coach_app_core::ftp_test::FtpProtocol;
use coach_app_core::library::FileImport;
use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::wire::{Area, Snapshot};
use coach_core::model::ProfileValue;
use common::{Bench, clock};
use examples::{check_golden, golden_files, round_trip};
use jiff::civil::{Date, date};
use serde_json::{Value, json};

/// The day of the scenario.
const TODAY: Date = date(2026, 12, 23);
/// Its first week.
const FIRST: Date = date(2026, 12, 7);

/// How steep the road of the test is. The simulated rider makes some 205 W on it, which is
/// an FTP of some 195 W.
const CLIMB_PERCENT: f64 = 2.4;

/// The demo's plan and rides with the rider of the scenario.
async fn season() -> (Bench, DemoData) {
    let bench = Bench::with(|_, options| options.clock = clock(TODAY));
    let app = &bench.app;
    let made = app.fill_with_demo().await.unwrap();
    for value in [ProfileValue::Weight(60.0), ProfileValue::Ftp(190)] {
        app.set_figure(value, Some(FIRST)).await.unwrap();
    }
    (bench, made)
}

/// Fifty kilometres to the north at one gradient.
fn even_climb() -> String {
    let mut gpx = "<gpx><trk><name>An even climb</name><trkseg>".to_owned();
    for step in 0..=450 {
        // A thousandth of a degree of the meridian is 111.2 m.
        let (lat, metres) = (50.0 + f64::from(step) * 1e-3, f64::from(step) * 111.2);
        let ele = metres * CLIMB_PERCENT / 100.0;
        gpx.push_str(&format!(
            "<trkpt lat=\"{lat}\" lon=\"4\"><ele>{ele}</ele></trkpt>"
        ));
    }
    gpx + "</trkseg></trk></gpx>"
}

/// Eight weeks without a goal, with phases, notes and workouts: what is not followed yet.
fn base_weeks() -> String {
    let step = |seconds: u32, percent: u32| {
        json!({"duration_s": seconds,
               "target": {"type": "steady", "value": percent, "unit": "percent_ftp"}})
    };
    let workout = |name: &str, steps: Vec<Value>| json!({"name": name, "steps": steps});
    let mut sessions = Vec::new();
    for week in 1..=8_u32 {
        let longer = 60 * 60 + 900 * (week % 4);
        let sweet = workout(
            "Sweet spot 3 × 12",
            vec![
                step(720, 55),
                step(720, 90),
                step(300, 50),
                step(720, 90),
                step(300, 50),
                step(720, 90),
                step(600, 50),
            ],
        );
        let endurance = workout("Endurance", vec![step(longer, 63)]);
        sessions.push(json!({"week": week, "day": "tuesday", "workout": sweet}));
        sessions.push(json!({"week": week, "day": "thursday", "workout": endurance}));
        sessions.push(
            json!({"week": week, "day": "saturday", "title": "Long ride",
                             "duration_s": longer + 5400}),
        );
    }
    json!({
        "format": "coach-plan",
        "version": 2,
        "name": "Base, 8 weeks",
        "notes": "Mostly Zone 2, one sweet-spot session a week.\nWeek 4 and week 8 are easy.",
        "weeks": 8,
        "phases": [
            {"name": "Base", "first_week": 1, "last_week": 4, "notes": "Riding again."},
            {"name": "Longer rides", "first_week": 5, "last_week": 8,
             "notes": "The long ride grows to 3 h."}
        ],
        "sessions": sessions
    })
    .to_string()
}

/// A second bench with several plans: the list, one opened that is not followed, and what
/// the dialog of following says of each.
async fn plan_pages(
    pages: &mut BTreeMap<String, Value>,
    follows: &mut BTreeMap<String, Value>,
) -> Bench {
    let (bench, made) = season().await;
    let app = &bench.app;
    let base = app
        .import("base.json", base_weeks().into_bytes())
        .await
        .unwrap();
    let FileImport::Plan { plan: base, .. } = base else {
        panic!("{base:?}");
    };
    let copy = app
        .duplicate_plan(made.plan, Some("Spring build".to_owned()))
        .await
        .unwrap();
    let mut take = |area: Area, name: &str| {
        let json = round_trip(&app.snapshot(area));
        let area = json["state"]
            .as_object()
            .unwrap()
            .keys()
            .next()
            .unwrap()
            .clone();
        pages.insert(format!("{area}, {name}"), json);
    };
    take(Area::Plan, "several");
    for (id, name) in [(base, "base"), (made.beside, "club")] {
        app.open_plan(id).await.unwrap();
        take(Area::OpenPlan, name);
        app.close_plan().await.unwrap();
    }
    // One week of a plan that is not followed, further on.
    app.open_plan(base).await.unwrap();
    app.open_plan_week(5).await.unwrap();
    take(Area::OpenPlan, "base week 5");
    app.close_plan().await.unwrap();
    app.open_plan(copy).await.unwrap();
    take(Area::OpenPlan, "copy");
    app.close_plan().await.unwrap();
    // The grids: of a plan that is not followed and of the season.
    for (id, name) in [(base, "base"), (made.plan, "a season")] {
        app.open_plan_grid(id).await.unwrap();
        take(Area::PlanGrid, name);
        app.close_plan_grid().await.unwrap();
    }

    let mut ask = async |name: &str, id, ends_on_goal| {
        let dialog = app.preview_follow(id, None, ends_on_goal, None).await;
        follows.insert(name.to_owned(), round_trip(&dialog.unwrap()));
    };
    ask("no goal", base, false).await;
    ask("with goal", copy, false).await;
    ask("ending on the goal", copy, true).await;
    app.stop_plan(made.plan).await.unwrap();
    take(Area::Plan, "stopped");
    app.open_plan(made.plan).await.unwrap();
    take(Area::OpenPlan, "stopped");
    app.close_plan().await.unwrap();
    ask("stopped before", made.plan, false).await;
    // Last year's: its goal is behind.
    let mut old: Value = serde_json::from_str(&base_weeks()).unwrap();
    old["name"] = json!("Last spring");
    old["goal"] = json!({"name": "Spring ride", "date": "2026-04-05"});
    let old = app
        .import("old.json", old.to_string().into_bytes())
        .await
        .unwrap();
    let FileImport::Plan { plan: old, .. } = old else {
        panic!("{old:?}");
    };
    let dialog = app.preview_follow(old, None, false, None).await;
    follows.insert("goal passed".to_owned(), round_trip(&dialog.unwrap()));
    // A plan made by hand, with nothing in it yet.
    let empty = app.create_plan("Spring build".to_owned(), 8, String::new(), String::new());
    app.open_plan_grid(empty.await.unwrap()).await.unwrap();
    pages.insert(
        "plan_grid, empty".to_owned(),
        round_trip(&app.snapshot(Area::PlanGrid)),
    );
    app.close_plan_grid().await.unwrap();
    // What the grid's strip lists, with workouts of the rider's own.
    for (name, percent) in [("Over-unders 3 × 9", 95), ("Short climbs 8 × 1", 120)] {
        let workout = json!({"format": "coach-workout", "version": 1, "name": name, "steps": [
            {"duration_s": 600, "target": {"type": "steady", "value": 55, "unit": "percent_ftp"}},
            {"duration_s": 2400,
             "target": {"type": "steady", "value": percent, "unit": "percent_ftp"}},
        ]});
        app.import("own.json", workout.to_string().into_bytes())
            .await
            .unwrap();
    }
    pages.insert(
        "library, with the grids".to_owned(),
        round_trip(&app.snapshot(Area::Library)),
    );
    bench
}

/// Starts what is chosen.
async fn begin(bench: &Bench, choice: RideChoice) {
    let app = &bench.app;
    app.choose(choice).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_pages_of_the_scenario_are_what_the_core_says() {
    let (bench, made) = season().await;
    let app = &bench.app;
    let mut pages: BTreeMap<String, Value> = BTreeMap::new();
    let mut take = |area: Area, name: &str| {
        let json = round_trip(&app.snapshot(area));
        let state = json["state"].as_object().unwrap();
        let (area, content) = state.iter().next().unwrap();
        let content = content.clone();
        pages.insert(format!("{area}, {name}"), json);
        content
    };

    let list = take(Area::Plan, "a season");
    assert_eq!(list["plans"].as_array().unwrap().len(), 2);
    assert_eq!(list["goals"].as_array().unwrap().len(), 2);
    app.open_plan(made.plan).await.unwrap();
    let plan = take(Area::OpenPlan, "a season")["plan"].clone();
    let weeks = plan["weeks"].as_array().unwrap();
    assert_eq!((weeks.len(), &plan["current_week"]), (17, &2.into()));
    assert_eq!(plan["phases"].as_array().unwrap().len(), 5);
    assert!(plan["notes_start_text"].as_str().unwrap().len() > 20);
    // What is behind was ridden, nearly as it was planned.
    for week in &weeks[..2] {
        let [done, planned] = ["done_load", "planned_load"].map(|n| week[n].as_f64().unwrap());
        assert!(done > planned * 0.5 && planned > 0.0, "{week}");
    }
    let offers = plan["offers"].as_array().unwrap();
    let stop = offers.iter().find(|offer| offer["action"] == "stop");
    assert!(stop.unwrap()["confirm_text"].is_string());
    for week in 1..=17 {
        app.open_plan_week(week).await.unwrap();
        take(Area::OpenPlan, &format!("week {week}"));
    }
    app.close_plan().await.unwrap();

    // An FTP test, ridden to its end. Up an even climb, where the simulated rider makes more
    // than on the flat: enough for an FTP above the one he has.
    let climb = app
        .import("climb.gpx", even_climb().into_bytes())
        .await
        .unwrap();
    let FileImport::Course { course, .. } = climb else {
        panic!("{climb:?}");
    };
    let place = Place::Course(CourseChoice::Library(course));
    app.choose_place(place).await.unwrap();
    begin(&bench, RideChoice::FtpTest(FtpProtocol::TwentyMinutes)).await;
    bench.end().await;
    app.choose_place(Place::Numbers).await.unwrap();
    let over = take(Area::Ride, "after a test");
    assert_eq!(over["over"]["title"], "Test saved");
    let review = take(Area::RideReview, "after a test")["ride"].clone();
    assert!(review["test_text"].is_string() && review["test_stretch"].is_object());
    assert!(review["publication_question"].is_object());
    let proposals = take(Area::Proposals, "after a test");
    let mut pending = proposals["pending"].as_array().unwrap().iter();
    let new_ftp = pending.find(|card| !card["power_zones_after"].as_array().unwrap().is_empty());
    let id = &new_ftp.unwrap()["id"];
    let change = new_ftp.unwrap()["changes"][0].as_str().unwrap();
    assert!(change.starts_with("FTP 190 → 19"), "{change}");
    assert!(review["proposals"].as_array().unwrap().contains(id));

    // Before another, which would be ridden today.
    let ramp = RideChoice::FtpTest(FtpProtocol::Ramp);
    app.choose(ramp).await.unwrap();
    let preparation = take(Area::Preparation, "a test");
    let command = &preparation["test_page"]["tests"][1]["offer"]["command"];
    assert!(command["choose"].is_object(), "{command}");
    // Before the one that is planned; the first is among the past ones.
    let session = app.rider().latest().next_test.clone().unwrap().session;
    app.choose(RideChoice::Session(session)).await.unwrap();
    let preparation = take(Area::Preparation, "a planned test");
    let page = &preparation["test_page"];
    assert!(
        page["head_text"]
            .as_str()
            .unwrap()
            .starts_with("Planned for Thu 31 Dec · FTP 190 W")
    );
    assert_eq!(page["past_tests"][0]["ride"], review["id"]);

    // An ordinary ride, asked about once it is saved.
    let calendar = app.calendar().latest();
    let cards = calendar.weeks.iter().flat_map(|week| &week.days);
    let mut cards = cards.flat_map(|day| &day.cards);
    let is_wanted = |card: &&CalendarCard| {
        card.status == CardStatus::Planned && card.title.starts_with("Sweet spot")
    };
    let sweet_spot = cards.find(is_wanted).unwrap().session.unwrap();
    begin(&bench, RideChoice::Session(sweet_spot)).await;
    bench.end().await;
    let review = take(Area::RideReview, "after a ride")["ride"].clone();
    assert!(review["planned"].is_object() && review["publication_question"].is_object());
    app.close().await;

    let mut follows = BTreeMap::new();
    let plans = plan_pages(&mut pages, &mut follows).await;
    golden_files(
        "pages",
        &[("pages.json", &pages), ("follow.json", &follows)],
        &[bench.root.path(), plans.root.path()],
    );
    check_golden::<Snapshot>("pages.json", &pages);
    check_golden::<FollowDialog>("follow.json", &follows);
    plans.app.close().await;
}
