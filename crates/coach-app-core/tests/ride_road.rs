//! The road of a ride with its climbs, and where on it the ride is: through the real ride,
//! along the worlds the app comes with.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::RideAction;
use coach_app_core::ride::{ClimbStage, LiveRoad, RideRoad};
use coach_core::workout::{Step, Target, Workout};
use common::Bench;

async fn ready() -> Bench {
    let bench = Bench::with(|_, options| {
        let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        options.worlds = Some(repository.join("spikes/world-godot/worlds"));
    });
    bench.set_rider(250).await;
    bench.connect().await;
    bench
}

async fn start(bench: &Bench, ride: RideChoice, world: &str) -> Arc<RideRoad> {
    let app = &bench.app;
    app.choose(ride).await.unwrap();
    app.choose_place(Place::World(world.to_owned()))
        .await
        .unwrap();
    app.start_ride().await.unwrap();
    app.ride_road().latest().road.clone().unwrap()
}

fn live(bench: &Bench) -> LiveRoad {
    bench.live().road.unwrap()
}

/// What the climbs of the worlds are by the owner's rule: foot, top and gain in metres, and
/// the average in percent. Who changes the rule, or a world, sees here what comes of it.
#[tokio::test(start_paused = true)]
async fn the_climbs_of_the_worlds() {
    let bench = ready().await;
    let mut told = String::new();
    for world in bench.app.worlds().latest().worlds.clone() {
        let road = start(&bench, RideChoice::Free, &world.id).await;
        assert_eq!(road.world_id.as_ref(), Some(&world.id));
        assert!(!road.landmarks.is_empty(), "{}", world.name);
        told += &format!("{} {:.0}\n", world.name, road.length_m);
        for climb in &road.climbs {
            told += &format!(
                "  {:.0} to {:.0}, {:.0} m, {:.1} %\n",
                climb.start_m, climb.end_m, climb.gain_m, climb.average_percent
            );
            let pieces = &climb.stretches;
            assert!(!pieces.is_empty() && pieces.len() <= 13);
            assert_eq!(pieces[0].from_m, climb.start_m);
            assert_eq!(pieces[pieces.len() - 1].to_m, climb.end_m);
        }
        bench.app.act(RideAction::Discard);
        bench.end().await;
        assert_eq!(bench.app.ride_road().latest().road, None);
    }
    assert_eq!(told, include_str!("climbs_of_the_worlds.txt"));
    // Each has a picture and names on its plan, and says nothing of itself that is not so.
    let state = bench.app.worlds().latest();
    assert_eq!(state.problems, [""; 0]);
    assert!(state.worlds.iter().all(|world| world.picture.is_some()));
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_climb_goes_on_through_the_seam_of_the_lap() {
    let bench = ready().await;
    let road = start(&bench, RideChoice::Free, "balcony_road").await;
    // Its last climb begins in one lap and ends in the next.
    let (last, climb) = road.climbs.iter().enumerate().next_back().unwrap();
    assert!(climb.start_m < road.length_m && climb.end_m > road.length_m + 1000.0);

    let mut told = bench.app.live_ride();
    let mut stages = Vec::new();
    let mut to_top = f64::MAX;
    let mut before = 0.0;
    loop {
        let state = told.changed().await.unwrap();
        let Some(ride) = &state.ride else { continue };
        let now = ride.road.clone().unwrap();
        // The same as the older fields say.
        assert_eq!(Some(now.lap_distance_m), ride.lap_distance_m);
        assert_eq!(Some(now.altitude_m), ride.altitude_m);
        assert_eq!(Some(&now.line_text), ride.place_line.as_ref());
        assert!((now.lap_distance_m + now.to_go_m - road.length_m).abs() < 1e-6);
        // The profile, read where the ride is, has its altitude.
        let place = now.lap_distance_m / road.profile.spacing_m;
        let (index, share) = (place.floor() as usize, place.fract() as f32);
        if let Some(pair) = road.profile.altitudes_m.get(index..index + 2) {
            let drawn = f64::from(pair[0] + (pair[1] - pair[0]) * share);
            assert!((drawn - now.altitude_m).abs() < 0.5, "at {place}");
        }
        if let Some(climb) = &now.climb {
            let stage = (climb.index, climb.stage);
            if stages.last() != Some(&stage) {
                stages.push(stage);
                to_top = f64::MAX;
            }
            // Nearer all the time, also over the seam, and never by a jump.
            assert!(climb.to_top_m <= to_top + 1e-6);
            assert!(to_top == f64::MAX || to_top - climb.to_top_m < 20.0);
            to_top = climb.to_top_m;
        }
        let distance = ride.distance_m.unwrap();
        assert!(distance >= before);
        before = distance;
        if now.lap == Some(1) && stages.last() == Some(&(last, ClimbStage::Over)) {
            break;
        }
        assert!(distance < road.length_m * 1.5, "{stages:?}");
    }
    use ClimbStage::{Announced, Climbing, Over};
    // It begins in the middle of that climb.
    assert_eq!(stages[..2], [(last, Climbing), (last, Over)], "{stages:?}");
    let end = &stages[stages.len() - 3..];
    assert_eq!(end, [(last, Announced), (last, Climbing), (last, Over)]);
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn in_a_workout_the_climb_is_told_as_well_and_the_road_only_once() {
    let bench = ready().await;
    let steady = Step::new(Duration::from_secs(3600), Target::percent(80.0));
    let ride = RideChoice::Given(Box::new(Workout::new("Steady").step(steady)));
    let road = start(&bench, ride, "high_pasture").await;
    assert_eq!(road.length_text, "10 km");
    let mut told = bench.app.ride_road();
    let climb = &road.climbs[0];
    let mut live_ride = bench.app.live_ride();
    let on_it = live_ride.until(|state| {
        let road = state.ride.as_ref().and_then(|ride| ride.road.as_ref());
        road.is_some_and(|road| road.lap_distance_m > climb.start_m + 500.0)
    });
    on_it.await.unwrap();
    let now = live(&bench).climb.unwrap();
    assert_eq!((now.index, now.stage), (0, ClimbStage::Climbing));
    assert!(now.text.ends_with(" into the climb"), "{}", now.text);
    assert!(
        now.facts_text.ends_with(" m to the top"),
        "{}",
        now.facts_text
    );
    // Nothing of the road was told again since the start.
    let again = tokio::time::timeout(Duration::from_millis(1), told.changed());
    assert!(again.await.is_err());
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}
