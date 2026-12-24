//! Worlds and their routes, to choose from before a ride: read as an interface reads them,
//! and chosen with the commands they come with.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::CourseChoice;
use coach_app_core::command::Command;
use coach_app_core::prepare::{Place, RideChoice, RideKind};
use coach_app_core::ride::RideAction;
use common::{Bench, TODAY, clock, make_worlds, open};
use serde_json::{Value, json};

const GPX: &str = r#"<gpx version="1.1"><trk><name>Up</name><trkseg>
    <trkpt lat="50.80" lon="3.60"><ele>20</ele></trkpt>
    <trkpt lat="50.81" lon="3.60"><ele>50</ele></trkpt>
    <trkpt lat="50.82" lon="3.60"><ele>90</ele></trkpt></trkseg></trk></gpx>"#;

async fn ready() -> Bench {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.open_routes().await.unwrap();
    bench
}

/// What the open picker shows.
fn worlds(bench: &Bench) -> Vec<Value> {
    let picker = serde_json::to_value(bench.app.route_picker().latest()).unwrap();
    let worlds = picker["worlds"].as_array();
    worlds.expect("the picker is closed").clone()
}

fn routes(world: &Value) -> &[Value] {
    world["routes"].as_array().unwrap()
}

/// The names of the world and of the route that are chosen: one of each, and that in it.
fn chosen(bench: &Bench) -> (String, String) {
    let worlds = worlds(bench);
    let is_chosen = |it: &&Value| it["is_chosen"] == true;
    let mut found = worlds.iter().filter(is_chosen);
    let world = found.next().unwrap();
    assert_eq!(found.next(), None);
    let all = worlds.iter().flat_map(routes);
    assert_eq!(all.filter(is_chosen).count(), 1);
    let route = routes(world).iter().find(is_chosen).unwrap();
    assert_eq!(route["choose"]["is_chosen"], true);
    let name = |it: &Value| it["name"].as_str().unwrap().to_owned();
    // The start screen has the same without the picker.
    let place = bench
        .app
        .preparation()
        .latest()
        .chosen_place
        .clone()
        .unwrap();
    assert_eq!(
        (&place.world_name, &place.route_name),
        (&name(world), &name(route))
    );
    assert_eq!(json!(place.world_id), world["id"]);
    assert_eq!(json!(place.route_id), route["id"]);
    (name(world), name(route))
}

async fn send(bench: &Bench, command: &Value) -> Result<(), String> {
    let command: Command = serde_json::from_value(command.clone()).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

/// Presses what chooses this route.
async fn choose(bench: &Bench, route: &str) {
    let worlds = worlds(bench);
    let mut all = worlds.iter().flat_map(routes);
    let route = all.find(|it| it["name"] == route).unwrap();
    assert_eq!(route["choose"]["refused_text"], Value::Null);
    send(bench, &route["choose"]["command"]).await.unwrap();
}

fn is(world: &str, route: &str) -> (String, String) {
    (world.to_owned(), route.to_owned())
}

#[tokio::test(start_paused = true)]
async fn the_flat_road_is_chosen_until_the_rider_chooses() {
    let bench = ready().await;
    let app = &bench.app;
    let all = worlds(&bench);
    let names: Vec<_> = all.iter().map(|world| world["name"].clone()).collect();
    assert_eq!(names, ["No world", "The Climb", "The Round Hill"]);
    assert_eq!(all[0]["id"], Value::Null);
    assert_eq!(chosen(&bench), is("No world", "Flat road"));
    let [flat] = routes(&all[0]) else {
        panic!("{:?}", all[0]);
    };
    assert_eq!(flat["preview"], Value::Null);
    assert_eq!(flat["about_text"], "Level and without an end.");
    assert_eq!(
        (&flat["source_text"], &flat["remove"]),
        (&json!("Plain road"), &Value::Null)
    );

    // Each can be looked at, though it is not the one chosen.
    let [lap] = routes(&all[2]) else {
        panic!("{:?}", all[2]);
    };
    let preview = &lap["preview"];
    for (field, expected) in [
        ("length_text", "940 m"),
        ("ascent_text", "24 m"),
        ("lowest_text", "0 m"),
        ("highest_text", "24 m"),
        ("steepest_text", "8 % at its steepest"),
        ("climbs_text", "1 climb"),
    ] {
        assert_eq!(preview[field], expected, "{field}");
    }
    assert_eq!(preview["slices"].as_array().unwrap().len(), 200);
    assert!(preview["map"].as_array().unwrap().len() > 100);
    // It is nowhere on Earth.
    assert_eq!(preview["track"], Value::Null);
    assert_eq!(all[2]["picture_path"], Value::Null);

    choose(&bench, lap["name"].as_str().unwrap()).await;
    assert_eq!(chosen(&bench).0, "The Round Hill");
    let preparation = app.preparation().latest();
    assert_eq!(preparation.place, Place::World("round_hill".to_owned()));
    assert_eq!(preparation.ride.as_ref().unwrap().kind, RideKind::Course);

    // A road that only goes up ends at its top, though it begins again at its foot.
    let slices = &routes(&all[1])[0]["preview"]["slices"];
    assert_eq!(
        (&slices[0]["from"], &slices[199]["to"]),
        (&json!(0.0), &json!(1.0))
    );
    choose(&bench, "The Climb").await;
    let climb = app.preparation().latest().course.clone().unwrap();
    assert!(
        climb.slices.last().unwrap().to > 0.99,
        "{:?}",
        climb.slices.last()
    );

    choose(&bench, "Flat road").await;
    assert_eq!(chosen(&bench), is("No world", "Flat road"));
    assert_eq!(app.preparation().latest().place, Place::Numbers);
    // The command from before does the same.
    app.choose_place(Place::World("The Climb".to_owned()))
        .await
        .unwrap();
    assert_eq!(chosen(&bench).0, "The Climb");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_imported_route_is_ridden_without_a_world() {
    let bench = ready().await;
    let app = &bench.app;
    app.import("up.gpx", GPX.into()).await.unwrap();
    let all = worlds(&bench);
    let [_, up] = routes(&all[0]) else {
        panic!("{:?}", all[0]);
    };
    let preview = &up["preview"];
    assert_eq!(
        (&up["name"], &preview["length_text"]),
        (&json!("Up"), &json!("2.2 km"))
    );
    assert_eq!(preview["climbs_text"], "1 climb");
    // It can be drawn over a map.
    let track = &preview["track"];
    let points = track["points"].as_array().unwrap();
    assert_eq!(points.len(), 400);
    assert_eq!(
        (&points[0], &points[399]),
        (&json!([50.8, 3.6]), &json!([50.82, 3.6]))
    );
    let bounds = ["south", "west", "north", "east"].map(|side| track[side].as_f64().unwrap());
    assert_eq!(bounds, [50.8, 3.6, 50.82, 3.6]);
    // The first kilometre rises by 2.7 %: that is no part of it.
    assert_eq!(preview["climbs"][0]["text"], "1.1 km at 4 % · 40 m");
    choose(&bench, "Up").await;
    assert_eq!(chosen(&bench), is("No world", "Up"));
    let preparation = app.preparation().latest();
    assert_eq!(preparation.course.as_ref().unwrap().name, "Up");
    assert!(preparation.can_start, "{:?}", preparation.missing);

    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(30)).await;
    assert!(bench.live().altitude_m.unwrap() > 20.0);
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_route_replaces_the_course_that_was_the_ride() {
    let bench = ready().await;
    let app = &bench.app;
    app.import("up.gpx", GPX.into()).await.unwrap();
    let course = app.library().latest().courses[0].id;
    let course = CourseChoice::Library(course);
    app.choose(RideChoice::Course(course)).await.unwrap();
    assert_eq!(chosen(&bench), is("No world", "Up"));
    choose(&bench, "Flat road").await;
    assert_eq!(chosen(&bench), is("No world", "Flat road"));
    let preparation = app.preparation().latest();
    assert_eq!(preparation.course, None);
    assert!(preparation.can_start, "{:?}", preparation.missing);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_is_not_there_cannot_be_chosen() {
    let bench = ready().await;
    choose(&bench, "Flat road").await;
    for (world, route, expected) in [
        (json!("atlantis"), "main", "world"),
        (json!("round_hill"), "flat", "route"),
        (json!(null), "nonsense", "route"),
        (json!(null), "0197c0de-0000-7000-8000-000000000000", "route"),
    ] {
        let command = json!({"choose_route": {"world_id": world, "route_id": route}});
        let why = send(&bench, &command).await.unwrap_err();
        assert!(
            why.contains(expected) && why.ends_with("any more."),
            "{why}"
        );
        assert_eq!(chosen(&bench), is("No world", "Flat road"));
    }
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_route_whose_file_is_gone_says_so_and_cannot_be_chosen() {
    let bench = ready().await;
    bench.app.import("up.gpx", GPX.into()).await.unwrap();
    let file = bench.app.library().latest().courses[0].data.file.clone();
    let courses = bench.app.store().data_dir().courses();
    bench.app.close().await;
    std::fs::remove_file(courses.join(file)).unwrap();
    let app = open(&bench.root, &bench.sim, clock(TODAY));
    let bench = Bench { app, ..bench };
    bench.app.open_routes().await.unwrap();
    let all = worlds(&bench);
    let up = &routes(&all[0])[1];
    assert_eq!(up["name"], "Up");
    assert_eq!(up["preview"], Value::Null);
    let why = up["choose"]["refused_text"].as_str().unwrap();
    assert!(why.contains("cannot be read"), "{why}");
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_closed_picker_costs_nothing_and_the_start_screen_knows_the_choice() {
    let bench = ready().await;
    let app = &bench.app;
    send(&bench, &json!("close_routes")).await.unwrap();
    let mut picker = app.route_picker();
    assert_eq!(picker.latest().worlds, None);
    app.choose_place(Place::World("round_hill".to_owned()))
        .await
        .unwrap();
    app.import("up.gpx", GPX.into()).await.unwrap();
    let again = tokio::time::timeout(Duration::from_millis(1), picker.changed());
    assert!(again.await.is_err());
    let place = app.preparation().latest().chosen_place.clone().unwrap();
    assert_eq!(place.world_name, "The Round Hill");
    send(&bench, &json!("open_routes")).await.unwrap();
    assert_eq!(routes(&worlds(&bench)[0]).len(), 2);
    assert_eq!(chosen(&bench).0, "The Round Hill");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_world_shows_a_picture_of_its_own_and_no_other() {
    let bench = ready().await;
    let app = &bench.app;
    let world = bench.root.path().join("worlds/round_hill");
    std::fs::write(world.join("still.jpg"), "a picture").unwrap();
    let descriptor = std::fs::read_to_string(world.join("world.json")).unwrap();
    let shown = async |picture: &str| {
        let text = descriptor.replacen('{', &format!("{{\"picture\": \"{picture}\","), 1);
        std::fs::write(world.join("world.json"), text).unwrap();
        app.reload_worlds().await.unwrap();
        let problems = app.worlds().latest().problems.join(" ");
        (
            worlds(&bench)[2]["picture_path"].clone(),
            problems.contains("no picture"),
        )
    };
    let path = world.join("still.jpg").display().to_string();
    assert_eq!(shown("still.jpg").await, (json!(path), false));
    assert_eq!(shown("../climb/route.json").await, (Value::Null, true));
    assert_eq!(shown("gone.jpg").await, (Value::Null, true));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_imported_route_can_be_removed_and_nothing_else() {
    let bench = ready().await;
    let app = &bench.app;
    app.import("up.gpx", GPX.into()).await.unwrap();
    let all = worlds(&bench);
    let every = all.iter().flat_map(routes);
    let removable: Vec<_> = every.filter(|route| !route["remove"].is_null()).collect();
    assert_eq!(removable.len(), 1);
    let up = removable[0];
    assert_eq!(
        (&up["name"], &up["source_text"]),
        (&json!("Up"), &json!("Imported GPX"))
    );
    // Deleting always asks.
    let question = up["remove"]["confirm_text"].as_str().unwrap();
    assert!(question.starts_with("Remove \"Up\"?"), "{question}");
    assert!(question.contains("keep their own recording"), "{question}");

    // It was the one chosen: the flat road is ridden instead, and that is said.
    choose(&bench, "Up").await;
    send(&bench, &up["remove"]["command"]).await.unwrap();
    assert_eq!(routes(&worlds(&bench)[0]).len(), 1);
    assert_eq!(chosen(&bench), is("No world", "Flat road"));
    let told = || {
        let preparation = app.preparation().latest();
        assert!(preparation.can_start, "{:?}", preparation.missing);
        preparation.remarks.join(" ")
    };
    assert!(
        told().contains("The route you had chosen was removed"),
        "{}",
        told()
    );
    // Until he chooses again.
    choose(&bench, "Flat road").await;
    assert!(!told().contains("removed"), "{}", told());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn each_route_tells_how_far_the_workout_gets_on_it() {
    use coach_core::workout::{Step, Target, Workout};
    let bench = ready().await;
    let app = &bench.app;
    app.import("up.gpx", GPX.into()).await.unwrap();
    let reach = |bench: &Bench, world: usize, route: usize| {
        routes(&worlds(bench)[world])[route]["reach"].clone()
    };
    // Without a workout there is no telling.
    assert_eq!(reach(&bench, 2, 0), Value::Null);
    let steady = Step::new(Duration::from_secs(600), Target::percent(80.0));
    let ride = RideChoice::Given(Box::new(Workout::new("Steady").step(steady)));
    app.choose(ride.clone()).await.unwrap();
    let hill = reach(&bench, 2, 0);
    let (metres, laps) = (
        hill["distance_m"].as_f64().unwrap(),
        hill["laps"].as_f64().unwrap(),
    );
    assert!((metres / 942.0 - laps).abs() < 0.05, "{hill}");
    assert_eq!(
        hill["text"],
        format!(
            "This workout gets about {laps:.1} laps far, {:.1} km",
            metres / 1000.0
        )
    );
    // Flat it is further than up a hill.
    let flat = reach(&bench, 0, 0);
    assert!(flat["distance_m"].as_f64().unwrap() > metres);
    assert_eq!(flat["laps"], Value::Null);
    let up = reach(&bench, 0, 1);
    assert_eq!((&up["laps"], &up["is_whole"]), (&Value::Null, &json!(true)));
    assert!(
        up["text"].as_str().unwrap().contains("the whole route"),
        "{up}"
    );

    // It is what the ride then comes to.
    choose(&bench, "The Round Hill").await;
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(598)).await;
    let ridden = bench.live().distance_m.unwrap();
    assert!(
        (ridden / metres - 1.0).abs() < 0.05,
        "{ridden} and not {metres}"
    );
    app.act(RideAction::Discard);
    bench.end().await;
    // Harder is further.
    app.choose(ride).await.unwrap();
    app.choose_intensity(120).await.unwrap();
    assert!(reach(&bench, 2, 0)["distance_m"].as_f64().unwrap() > metres);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_world_has_its_landmarks_on_the_plan() {
    let bench = ready().await;
    let file = bench.root.path().join("worlds/round_hill/world.json");
    let mut world: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    world["landmarks"] = json!([
        {"name": "The Old Mill", "at_m": 471.0},
        {"name": "Too far", "at_m": 5000.0},
    ]);
    std::fs::write(&file, world.to_string()).unwrap();
    bench.app.reload_worlds().await.unwrap();
    let preview = routes(&worlds(&bench)[2])[0]["preview"].clone();
    let [mill] = &preview["landmarks"].as_array().unwrap()[..] else {
        panic!("{}", preview["landmarks"]);
    };
    assert_eq!(
        (&mill["name"], &mill["at_m"]),
        (&json!("The Old Mill"), &json!(471.0))
    );
    // Half way round, on the road that is drawn.
    let place = [mill["x"].as_f64().unwrap(), mill["y"].as_f64().unwrap()];
    let map = preview["map"].as_array().unwrap();
    let half: Vec<f64> = map[map.len() / 2]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_f64().unwrap())
        .collect();
    assert!(
        (place[0] - half[0]).abs() < 0.02 && (place[1] - half[1]).abs() < 0.02,
        "{place:?} {half:?}"
    );
    let problems = bench.app.worlds().latest().problems.join(" ");
    assert!(problems.contains("\"Too far\""), "{problems}");
    bench.app.close().await;
}

/// The area of the route that is chosen, as the interface has it.
fn shown(bench: &Bench) -> (Value, Value) {
    let area = serde_json::from_value(json!("chosen_route")).expect("there is no such area");
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    let state = &snapshot["state"]["chosen_route"];
    (state["route"].clone(), snapshot["revision"].clone())
}

fn near(value: &Value, expected: f64) {
    let is = value.as_f64().unwrap_or(f64::NAN);
    assert!((is - expected).abs() < 0.006, "{is} is not {expected}");
}

#[tokio::test(start_paused = true)]
async fn the_route_that_is_chosen_is_shown_without_a_picker() {
    let bench = ready().await;
    let app = &bench.app;
    app.close_routes().await.unwrap();
    // The flat road has a name and nothing to draw.
    let (flat, _) = shown(&bench);
    assert_eq!(
        (&flat["title"], &flat["preview"]),
        (&json!("Flat road"), &Value::Null)
    );
    assert_eq!(
        (&flat["world_id"], &flat["route_id"]),
        (&Value::Null, &json!("flat"))
    );
    assert!(
        flat["about_text"]
            .as_str()
            .unwrap()
            .starts_with("A flat road, no scenery.")
    );

    let place = Place::World("round_hill".to_owned());
    app.choose_place(place).await.unwrap();
    let (hill, revision) = shown(&bench);
    assert_eq!(hill["title"], "The Round Hill");
    assert_eq!(hill["about_text"], "Up and down");
    assert_eq!(
        (&hill["world_id"], &hill["route_id"]),
        (&json!("round_hill"), &json!("main"))
    );
    let preview = &hill["preview"];
    let figures = preview["figures"].as_array().unwrap().iter();
    let figures: Vec<_> = figures
        .map(|f| (f["text"].as_str().unwrap(), f["name"].as_str().unwrap()))
        .collect();
    assert_eq!(
        figures,
        [
            ("940 m", "distance a lap"),
            ("24 m", "climbing a lap"),
            ("24 m", "highest point"),
            ("8 %", "steepest 100 m"),
            ("1", "climb"),
        ]
    );
    assert_eq!(
        (&preview["start_text"], &preview["end_text"]),
        (&json!("0 km"), &json!("940 m"))
    );
    // Its bands lie one after the other on the way up, and nowhere else.
    let bands = preview["bands"].as_array().unwrap();
    assert!(!bands.is_empty());
    let mut before = 0.0;
    for band in bands {
        let (from, to) = (band["from"].as_f64().unwrap(), band["to"].as_f64().unwrap());
        assert!(before <= from + 1e-6 && from < to && to < 0.6, "{band}");
        assert_ne!(band["steepness"], "downhill");
        assert!(band["text"].as_str().unwrap().ends_with(" %"), "{band}");
        before = to;
    }
    // A circle of 300 m: that is what one of the map's units is long.
    assert!(
        (preview["map_unit_m"].as_f64().unwrap() - 300.0).abs() < 2.0,
        "{}",
        preview["map_unit_m"]
    );
    assert!(preview["backdrop"].is_object());
    // It is laid somewhere, and is not to be shown on a map of that place.
    assert_eq!(preview["track"], Value::Null);

    // The picker has the very same.
    app.open_routes().await.unwrap();
    assert_eq!(&routes(&worlds(&bench)[2])[0]["preview"], preview);
    app.close_routes().await.unwrap();
    // It is not told again for what has nothing to do with it.
    app.choose_intensity(110).await.unwrap();
    app.choose(RideChoice::Free).await.unwrap();
    assert_eq!(shown(&bench).1, revision);

    app.import("up.gpx", GPX.into()).await.unwrap();
    let id = app.library().latest().courses[0].id;
    let course = coach_app_core::CourseChoice::Library(id);
    app.choose_place(Place::Course(course)).await.unwrap();
    let (up, _) = shown(&bench);
    assert_eq!((&up["title"], &up["route_id"]), (&json!("Up"), &json!(id)));
    assert_eq!(up["about_text"], "Your route, without a world");
    assert_eq!(
        (&up["world_id"], &up["picture_path"]),
        (&Value::Null, &Value::Null)
    );
    // It has an end, and no laps.
    assert_eq!(up["preview"]["figures"][0]["name"], "distance");
    assert_eq!(up["preview"]["figures"][1]["name"], "climbing");
    assert!(up["preview"]["track"].is_object());
    let unit = up["preview"]["map_unit_m"].as_f64().unwrap();
    assert!((unit - 2224.0).abs() < 10.0, "{unit}");
    app.delete_course(id).await.unwrap();
    assert_eq!(shown(&bench).0["title"], "Flat road");

    // Another smoothing makes another road of a bump.
    let bump = [
        (50.80, 20),
        (50.801, 20),
        (50.802, 30),
        (50.803, 20),
        (50.82, 20),
    ];
    let bump = bump.map(|(lat, height)| {
        format!(r#"<trkpt lat="{lat}" lon="3.6"><ele>{height}</ele></trkpt>"#)
    });
    let bump = format!(
        r#"<gpx version="1.1"><trk><name>Bump</name><trkseg>{}</trkseg></trk></gpx>"#,
        bump.concat()
    );
    app.import("bump.gpx", bump.into()).await.unwrap();
    let id = app.library().latest().courses[0].id;
    let course = coach_app_core::CourseChoice::Library(id);
    app.choose_place(Place::Course(course)).await.unwrap();
    let ascent = || shown(&bench).0["preview"]["ascent_m"].as_f64().unwrap();
    let before = ascent();
    let smoothing = coach_core::model::settings::SettingValue::Integer(300);
    app.set_setting("route.smoothing", smoothing).await.unwrap();
    assert!(ascent() < before - 1.0, "{} {before}", ascent());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_worlds_map_lies_under_its_line() {
    let bench = ready().await;
    let folder = bench.root.path().join("worlds/round_hill");
    let file = folder.join("world.json");
    let plain: Value = serde_json::from_str(&std::fs::read_to_string(&file).unwrap()).unwrap();
    // The road is a circle of 150 m around the plan's middle. The map goes 60 m further, and
    // 210 m to the south.
    let good = json!({"dark": "map-dark.webp", "light": "map-light.webp",
        "west": -210, "east": 210, "south": -360, "north": 210.0,
        "paper": {"dark": "#23272b", "light": "#f1efe9"}});
    let with = async |map: Value| {
        let mut world = plain.clone();
        world["map"] = map;
        std::fs::write(&file, world.to_string()).unwrap();
        bench.app.reload_worlds().await.unwrap();
        let problems = bench.app.worlds().latest().problems.join(" ");
        (shown(&bench).0["preview"]["backdrop"].clone(), problems)
    };
    let place = Place::World("round_hill".to_owned());
    bench.app.choose_place(place).await.unwrap();
    let before = with(Value::Null).await.1;
    let (map, problems) = with(good.clone()).await;
    assert_eq!(problems, before);
    assert_eq!(map["dark_path"], json!(folder.join("map-dark.webp")));
    assert_eq!(map["light_path"], json!(folder.join("map-light.webp")));
    assert_eq!(
        (&map["dark_paper"], &map["light_paper"]),
        (&json!("#23272b"), &json!("#f1efe9"))
    );
    // In the scale of the line, which goes from 0 to 1: 300 m.
    near(&map["west"], -0.2);
    near(&map["east"], 1.2);
    near(&map["south"], -0.7);
    near(&map["north"], 1.2);

    for (field, wrong, told) in [
        ("dark", json!("no.webp"), "no.webp"),
        ("light", json!("../climb/route.json"), "route.json"),
        ("east", json!(-300), "map"),
        ("north", json!("up"), "map"),
        (
            "paper",
            json!({"dark": "#23272", "light": "#f1efe9"}),
            "map",
        ),
    ] {
        let mut map = good.clone();
        map[field] = wrong;
        let (map, problems) = with(map).await;
        assert_eq!(map, Value::Null, "{field}");
        let new = problems.replace(&before, "");
        assert!(
            new.contains("The Round Hill") && new.contains(told),
            "{field}: {problems}"
        );
        // The world is there all the same.
        assert_eq!(shown(&bench).0["title"], "The Round Hill");
    }
    // A map that does not hold the road is told, and shown.
    let mut small = good.clone();
    small["east"] = json!(100);
    let (map, problems) = with(small).await;
    assert!(
        map.is_object() && problems.contains("does not hold all of its road"),
        "{problems}"
    );
    // A world that is not there any more.
    std::fs::remove_dir_all(&folder).unwrap();
    bench.app.reload_worlds().await.unwrap();
    assert_eq!(shown(&bench).0, Value::Null);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_places_named_in_a_file_are_named_along_its_road() {
    let bench = ready().await;
    // North for 2.2 km, and the same way back.
    let gpx = r#"<gpx version="1.1">
        <wpt lat="50.8100" lon="3.6002"><name>The top &amp; chapel</name></wpt>
        <wpt lat="50.8000" lon="3.6000"><name>Start</name></wpt>
        <wpt lat="50.8150" lon="3.6030"><name>Bakery</name></wpt>
        <wpt lat="50.8120" lon="3.6000"></wpt>
        <wpt lat="north" lon="3.6000"><name>Nonsense</name></wpt>
        <trk><name>There and back</name><trkseg>
        <trkpt lat="50.80" lon="3.60"><ele>20</ele></trkpt>
        <trkpt lat="50.82" lon="3.60"><ele>90</ele></trkpt>
        <trkpt lat="50.80" lon="3.60"><ele>20</ele></trkpt></trkseg></trk></gpx>"#;
    let answer = bench.app.import("there.gpx", gpx.into()).await.unwrap();
    let left_out = serde_json::to_value(&answer).unwrap()["course"]["left_out"].to_string();
    assert!(
        left_out.contains("Bakery") && left_out.contains("211 m from the road"),
        "{left_out}"
    );
    assert!(left_out.contains("Nonsense"), "{left_out}");
    let id = bench.app.library().latest().courses[0].id;
    let course = coach_app_core::CourseChoice::Library(id);
    bench.app.choose_place(Place::Course(course)).await.unwrap();
    let (shown, _) = shown(&bench);
    let landmarks = shown["preview"]["landmarks"].as_array().unwrap();
    let seen: Vec<_> = landmarks
        .iter()
        .map(|one| (&one["name"], &one["at_text"]))
        .collect();
    // On the way there, and not on the way back; the start is not the end.
    let expected = [("Start", "0 m"), ("The top & chapel", "1.1 km")];
    let expected = expected.map(|(name, at)| (json!(name), json!(at)));
    assert_eq!(
        seen,
        expected
            .iter()
            .map(|(name, at)| (name, at))
            .collect::<Vec<_>>()
    );
    near(&landmarks[1]["position"], 0.25);
    near(&landmarks[1]["y"], 0.5);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn every_ride_says_which_page_it_has_before_it() {
    let bench = ready().await;
    let workout = r#"<workout_file><name>Short</name><workout>
        <SteadyState Duration="60" Power="0.9"/></workout></workout_file>"#;
    bench.app.import("short.zwo", workout.into()).await.unwrap();
    let workout = bench.app.library().latest().workouts[0].id;
    let session = coach_core::model::PlannedSession::new(TODAY, "Out for an hour");
    let session = bench
        .app
        .store()
        .write(|writer| writer.insert(coach_core::model::Source::App, session))
        .unwrap();
    let road = json!({"made_up": [[1000.0, 5.0]]});
    for (ride, page) in [
        (json!("free"), "free"),
        (json!({"slope": 4.0}), "free"),
        (json!({"level": 30.0}), "free"),
        (json!({"course": road}), "free"),
        // One without a workout is ridden as he likes.
        (json!({"session": session.id}), "free"),
        (json!({"workout": workout}), "workout"),
        (json!({"ftp_test": "ramp"}), "ftp_test"),
    ] {
        send(&bench, &json!({"choose": {"ride": ride}}))
            .await
            .unwrap();
        let preparation = serde_json::to_value(bench.app.preparation().latest()).unwrap();
        assert_eq!(preparation["ride"]["page"], page, "{ride}");
    }
    bench.app.close().await;
}
