//! The part the graph shows, through real rides on simulated devices: it moves in on short
//! steps and on climbs, and the rider is always in it.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::path::Path;
use std::time::Duration;

use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::{GraphReason, GraphShows, LiveRide, RideAction};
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

/// 5 min, 8 x 30/30 and 5 min.
fn short_intervals() -> Workout {
    let step = |seconds: u64, percent: f64, cue: &str| {
        Step::new(Duration::from_secs(seconds), Target::percent(percent)).with_cue(cue)
    };
    let mut workout = Workout::new("30/30").step(step(300, 60.0, "Warm-up"));
    for _ in 0..8 {
        workout = workout
            .step(step(30, 120.0, "Hard"))
            .step(step(30, 50.0, "Easy"));
    }
    workout.step(step(300, 50.0, "Cool-down"))
}

/// Follows the ride until this holds; what was shown for one reason after another.
async fn reasons(bench: &Bench, until: impl Fn(&LiveRide) -> bool) -> Vec<GraphReason> {
    let mut live = bench.app.live_ride();
    let mut reasons = Vec::new();
    loop {
        let state = live.changed().await.unwrap();
        let Some(ride) = &state.ride else { continue };
        let graph = ride.graph.as_ref().unwrap();
        let here = match graph.shows {
            GraphShows::Workout => f64::from(ride.strip_position) * 1080.0,
            GraphShows::Road => ride.distance_m.unwrap_or_default(),
        };
        let is_in = graph.from <= here + 1.0 && here <= graph.to + 1.0;
        assert!(is_in, "{here} is not in {graph:?}");
        if reasons.last() != Some(&graph.reason) {
            reasons.push(graph.reason);
        }
        if until(ride) {
            return reasons;
        }
    }
}

#[tokio::test(start_paused = true)]
async fn it_moves_in_on_short_intervals_and_back() {
    let bench = ready().await;
    let app = &bench.app;
    // In a world as well: the workout is what counts.
    let place = Place::World("high_pasture".to_owned());
    app.choose_place(place).await.unwrap();
    let ride = RideChoice::Given(Box::new(short_intervals()));
    app.choose(ride).await.unwrap();
    app.start_ride().await.unwrap();
    let minutes = |minutes: f64| move |ride: &LiveRide| ride.elapsed.s >= minutes * 60.0;
    use GraphReason::{ShortSteps, Whole};
    assert_eq!(reasons(&bench, minutes(2.0)).await, [Whole]);
    assert_eq!(reasons(&bench, minutes(6.0)).await, [Whole, ShortSteps]);
    let graph = bench.live().graph.unwrap();
    assert_eq!((graph.shows, graph.is_whole), (GraphShows::Workout, false));
    assert_eq!((graph.from, graph.to), (240.0, 840.0));
    assert_eq!(graph.low_m, None);
    assert_eq!(reasons(&bench, minutes(14.0)).await, [ShortSteps, Whole]);
    app.act(RideAction::Discard);
    bench.end().await;

    // Skipped into them, it is there at once.
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(10)).await;
    app.ask(RideAction::SkipStep).await.unwrap();
    let graph = bench.live().graph.unwrap();
    assert_eq!((graph.from, graph.to), (240.0, 840.0));
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn it_moves_in_on_a_climb_and_back() {
    let bench = ready().await;
    let app = &bench.app;
    let place = Place::World("holloway".to_owned());
    app.choose_place(place).await.unwrap();
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    let after = |metres: f64| move |ride: &LiveRide| ride.distance_m.unwrap_or_default() > metres;
    use GraphReason::{Climb, Whole};
    // Its first climb is from 1.05 to 1.84 km: announced 790 m before.
    assert_eq!(reasons(&bench, after(200.0)).await, [Whole]);
    let whole = bench.live().graph.unwrap();
    assert!(whole.is_whole && whole.left_text.is_none());
    assert_eq!(reasons(&bench, after(1500.0)).await, [Whole, Climb]);
    let live = bench.live();
    let (graph, climb) = (live.graph.unwrap(), live.road.unwrap().climb.unwrap());
    assert!(
        (graph.from - 262.0).abs() < 5.0 && (graph.to - 2042.0).abs() < 5.0,
        "{graph:?}"
    );
    assert!(graph.high_m.unwrap() - graph.low_m.unwrap() >= 80.0);
    assert_eq!(graph.left_text, Some(climb.text));
    assert_eq!(graph.right_text, Some(climb.facts_text));
    // The next one would be announced soon after this one: straight on to it.
    assert_eq!(reasons(&bench, after(2300.0)).await, [Climb]);
    let next = bench.live().graph.unwrap();
    assert!((next.from - 2152.0).abs() < 5.0, "{next:?}");
    assert_eq!(reasons(&bench, after(5200.0)).await, [Climb, Whole]);
    app.act(RideAction::Discard);
    bench.end().await;

    // Without a workout and without a road there is nothing to show a part of.
    app.choose_place(Place::Numbers).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(10)).await;
    assert_eq!(bench.live().graph, None);
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}
