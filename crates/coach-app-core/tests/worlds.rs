//! Worlds as places to ride: the catalogue, and rides whose speed follows the hills.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::prepare::{Place, RideChoice, RideKind};
use coach_app_core::ride::RideAction;
use coach_app_core::worlds::WorldsFrom;
use coach_core::model::settings::{GRADIENT_FELT, SettingValue, WORLDS_DIRECTORY};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::control::Load;
use coach_session::Resumption;
use common::{Bench, TODAY, clock, make_worlds, open, options};

/// A bench with the two worlds, a rider and devices.
async fn ready() -> Bench {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    bench
}

fn world(id: &str) -> Place {
    Place::World(id.to_owned())
}

#[tokio::test(start_paused = true)]
async fn the_catalogue_says_what_there_is_and_what_is_wrong() {
    let bench = ready().await;
    let app = &bench.app;
    let state = app.worlds().latest();
    let [climb, hill] = &state.worlds[..] else {
        panic!("{state:?}");
    };
    assert_eq!((&*climb.name, climb.is_loop), ("The Climb", false));
    assert_eq!(
        (&*hill.id, &*hill.description),
        ("round_hill", "Up and down")
    );
    assert!(hill.is_loop && hill.route.ends_with("round_hill/route.json"));
    assert!((hill.length_m - 942.0).abs() < 4.0, "{}", hill.length_m);
    assert!((22.0..24.0).contains(&hill.climb_m), "{}", hill.climb_m);
    let problems = state.problems.join("\n");
    assert_eq!(state.problems.len(), 3, "{problems}");
    for expected in [
        "broken: world.json",
        "not the name of a file",
        "it is 5000 m long",
    ] {
        assert!(problems.contains(expected), "{expected}: {problems}");
    }

    // Another directory, by the setting; and one that is not there.
    let other = bench.root.path().join("other");
    make_worlds(&other);
    std::fs::remove_dir_all(other.join("climb")).unwrap();
    let set = |path: String| app.set_setting(WORLDS_DIRECTORY.spec.key, SettingValue::Text(path));
    set(other.display().to_string()).await.unwrap();
    assert_eq!(app.worlds().latest().worlds.len(), 1);
    make_worlds(&other);
    app.reload_worlds().await.unwrap();
    assert_eq!(app.worlds().latest().worlds.len(), 2);
    set("/no/worlds/here".to_owned()).await.unwrap();
    let state = app.worlds().latest();
    assert!(state.worlds.is_empty() && state.problems.len() == 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn in_a_free_ride_the_hills_are_felt_and_the_loop_goes_on() {
    let bench = ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Free).await.unwrap();
    app.choose_place(world("round_hill")).await.unwrap();
    let preparation = app.preparation().latest();
    assert_eq!(preparation.ride.as_ref().unwrap().kind, RideKind::Course);
    let course = preparation.course.clone().unwrap();
    assert!(course.is_loop && course.is_repeating && course.map.len() > 100);
    assert!(preparation.remarks.is_empty(), "{:?}", preparation.remarks);
    let felt = SettingValue::Integer(50);
    app.set_setting(GRADIENT_FELT.spec.key, felt).await.unwrap();
    app.start_ride().await.unwrap();
    let setup = app.ride_setup().latest().ride.clone();
    assert!(setup.is_none_or(|setup| setup.world.as_deref() == Some("round_hill")));

    // Second by second through several laps: nothing jumps.
    let mut live = app.live_ride();
    let mut before: Option<coach_app_core::ride::LiveRide> = None;
    let (mut laps, mut felt_up) = (0, 0.0_f32);
    let length = course.length_m;
    while laps < 3 {
        let state = live.changed().await.unwrap();
        let Some(ride) = &state.ride else { continue };
        let (lap, along) = (ride.lap.unwrap(), ride.lap_distance_m.unwrap());
        let distance = ride.distance_m.unwrap();
        assert!((f64::from(lap) * length + along - distance).abs() < 1e-3);
        assert!((ride.speed_mps.unwrap() * 3.6 - ride.speed_kmh.unwrap()).abs() < 1e-3);
        if let Some(before) = &before {
            assert!(distance - before.distance_m.unwrap() < 20.0);
            let rise = ride.altitude_m.unwrap() - before.altitude_m.unwrap();
            assert!(rise.abs() < 2.5, "{rise} at {along}");
        }
        assert_eq!(ride.ahead.len(), 5);
        if let Some(Load::Road(road)) = bench.sim.load() {
            felt_up = felt_up.max(road.grade.0);
        }
        laps = lap;
        before = Some(ride.clone());
    }
    // The hill is 8 % at its steepest, and half of that is felt.
    assert!((3.0..4.5).contains(&felt_up), "{felt_up}");
    app.act(RideAction::Save);
    bench.end().await;
    let review = app.review().latest().ride().cloned().unwrap();
    let climbed = review.figures.ascent_m.unwrap();
    assert!((66.0..80.0).contains(&climbed), "{climbed}");
    assert_eq!(review.annotations.world.as_deref(), Some("round_hill"));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_workout_keeps_its_targets_and_the_hills_change_the_speed() {
    let bench = ready().await;
    let app = &bench.app;
    let steady =
        Workout::new("Steady").step(Step::new(Duration::from_secs(1200), Target::percent(80.0)));
    let ride = RideChoice::Given(Box::new(steady));
    app.choose(ride).await.unwrap();
    // By its name, as well.
    app.choose_place(world("The Climb")).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(120)).await;
    let uphill = bench.live();
    assert_eq!(uphill.target_w, Some(152));
    assert!((7.0..9.0).contains(&uphill.gradient_percent.unwrap()));
    assert!(uphill.speed_kmh.unwrap() < 15.0, "{:?}", uphill.speed_kmh);
    assert!(matches!(bench.sim.load(), Some(Load::Power(_))));
    // It begins again at the bottom, which is no descent.
    let mut live = app.live_ride();
    let second = live
        .until(|state| state.ride.as_ref().is_some_and(|ride| ride.lap == Some(1)))
        .await
        .unwrap();
    let second = second.ride.clone().unwrap();
    assert!(second.altitude_m.unwrap() < 3.0);
    // The renderer's smoothing makes the first metres flatter than the 8 % above:
    // 2.6 % at the very start. A jump down to the bottom would be far below zero.
    assert!(
        (2.0..9.0).contains(&second.gradient_percent.unwrap()),
        "{second:?}"
    );
    app.act(RideAction::Save);
    bench.end().await;

    // A world that nobody knows keeps no ride from starting.
    app.choose_place(world("Atlantis")).await.unwrap();
    let preparation = app.preparation().latest();
    assert!(preparation.can_start && preparation.course.is_none());
    assert!(preparation.remarks[0].contains("its hills do not count"));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_in_a_world_is_carried_on_where_it_was() {
    let bench = ready().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.choose_place(world("round_hill")).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(400)).await;
    let before = bench.live();
    assert!(before.lap.unwrap() >= 1);
    let after = bench.crashed();
    bench.app.close().await;

    let mut options = options(&after, &bench.sim, clock(TODAY));
    options.worlds = Some(after.path().join("worlds"));
    let app = coach_app_core::App::attach(options).unwrap();
    let bench = Bench {
        app,
        sim: bench.sim,
        root: after,
    };
    let app = &bench.app;
    // What was recorded counts, which may be some seconds less than what was shown.
    let recorded = app.launched().latest().unfinished[0].clone();
    assert!(recorded.ridden.s > 380.0, "{recorded:?}");
    let mut devices = app.devices();
    let is_there = |state: &coach_app_core::devices::DevicesState| {
        let connected = coach_app_core::devices::Connection::Connected;
        state
            .remembered
            .iter()
            .all(|card| card.connection == connected)
    };
    devices.until(is_there).await.unwrap();
    app.carry_on(&recorded.directory, Resumption::default())
        .await
        .unwrap();
    bench
        .ride_for(recorded.ridden.time() - Duration::from_secs(2))
        .await;
    let on = bench.live();
    let moved = on.distance_m.unwrap() - recorded.distance_m.unwrap();
    assert!(moved.abs() < 20.0, "{moved}");
    let length = app.worlds().latest().worlds[1].length_m;
    assert_eq!(
        f64::from(on.lap.unwrap()),
        (on.distance_m.unwrap() / length).floor()
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn it_is_said_which_folder_is_used_and_why() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        options.worlds_from = WorldsFrom::App;
    });
    let app = &bench.app;
    let in_use = || {
        let settings = app.settings().latest();
        let item = settings
            .items
            .iter()
            .find(|i| i.key == WORLDS_DIRECTORY.spec.key);
        item.unwrap().in_use.clone()
    };
    let worlds = app.worlds().latest();
    assert_eq!(worlds.directory_from, Some(WorldsFrom::App));
    assert_eq!(worlds.directory_text, "The app's own, installed with it.");
    let directory = worlds.directory.clone().unwrap();
    assert_eq!(
        in_use(),
        Some(format!("{directory}. The app's own, installed with it."))
    );

    let chosen = SettingValue::Text(directory);
    app.set_setting(WORLDS_DIRECTORY.spec.key, chosen)
        .await
        .unwrap();
    let worlds = app.worlds().latest();
    assert_eq!(worlds.directory_from, Some(WorldsFrom::Settings));
    assert_eq!(worlds.directory_text, "Chosen in the settings.");
    // The field itself has it.
    assert_eq!(in_use(), None);

    assert_eq!(worlds.quality, "full");
    let lighter = SettingValue::Text("igpu".to_owned());
    app.set_setting("worlds.quality", lighter).await.unwrap();
    assert_eq!(app.worlds().latest().quality, "igpu");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_chosen_folder_without_worlds_is_said_under_it() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    let app = &bench.app;
    let said = || {
        let settings = app.settings().latest();
        let item = settings
            .items
            .iter()
            .find(|i| i.key == WORLDS_DIRECTORY.spec.key);
        item.unwrap().problem_text.clone()
    };
    let none = Some("No worlds found in this folder.".to_owned());
    let set = |path: &std::path::Path| {
        let value = SettingValue::Text(path.display().to_string());
        app.set_setting(WORLDS_DIRECTORY.spec.key, value)
    };
    assert_eq!(said(), None);

    let empty = bench.root.path().join("empty");
    std::fs::create_dir(&empty).unwrap();
    set(&empty).await.unwrap();
    assert_eq!(said(), none);
    // Looked at again once there are some.
    make_worlds(&empty);
    app.reload_worlds().await.unwrap();
    assert_eq!(said(), None);

    set(&bench.root.path().join("not there")).await.unwrap();
    assert_eq!(said(), none);
    app.set_setting(WORLDS_DIRECTORY.spec.key, SettingValue::Text(String::new()))
        .await
        .unwrap();
    assert_eq!(said(), None);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn without_a_place_for_worlds_there_are_none() {
    let bench = Bench::new();
    let state = bench.app.worlds().latest();
    assert_eq!((&state.directory, state.directory_from), (&None, None));
    assert!(state.directory_text.starts_with("No folder of worlds"));
    assert!(state.worlds.is_empty() && state.problems.is_empty());
    bench.app.close().await;
    let again = open(&bench.root, &bench.sim, clock(TODAY));
    again.close().await;
}
