//! The line of what was ridden over the strip of the workout: where it stands after a skip,
//! a step back, an added minute and a crash. On simulated devices, through the real ride.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::ops::Range;
use std::time::Duration;

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{RideAction, RideCurve};
use coach_core::workout::{Step, Target, Workout};
use coach_session::Resumption;
use common::{Bench, TODAY, clock, open};

/// 10 min at 114 W, 10 at 171 W, 20 at 238 W: 40 min, so a place is 4 s. The last step is
/// the top of the strip.
async fn riding() -> Bench {
    let step = |minutes: u64, percent, cue: &str| {
        Step::new(Duration::from_secs(minutes * 60), Target::percent(percent)).with_cue(cue)
    };
    let workout = Workout::new("Three")
        .step(step(10, 60.0, "Easy"))
        .step(step(10, 90.0, "Hard"))
        .step(step(20, 125.0, "Harder"));
    let bench = Bench::ready().await;
    let ride = RideChoice::Given(Box::new(workout));
    bench.app.choose(ride).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench
}

fn curve(bench: &Bench) -> RideCurve {
    bench.app.ride_curve().latest().ride.clone().unwrap()
}

/// The places with something in them, as stretches.
fn drawn(curve: &RideCurve) -> Vec<Range<usize>> {
    let mut drawn: Vec<Range<usize>> = Vec::new();
    for (place, _) in curve
        .heights
        .iter()
        .enumerate()
        .filter(|(_, h)| h.is_some())
    {
        match drawn.last_mut() {
            Some(last) if last.end == place => last.end = place + 1,
            _ => drawn.push(place..place + 1),
        }
    }
    drawn
}

/// The mean height over these places, all of which have one.
fn mean(curve: &RideCurve, places: Range<usize>) -> f32 {
    let count = places.len() as f32;
    let heights = curve.heights[places].iter();
    heights.map(|height| height.unwrap()).sum::<f32>() / count
}

fn assert_near(found: &[Range<usize>], expected: &[Range<usize>]) {
    let is_near = |(a, b): (&Range<usize>, &Range<usize>)| {
        a.start.abs_diff(b.start) <= 1 && a.end.abs_diff(b.end) <= 2
    };
    let is_so = found.len() == expected.len() && found.iter().zip(expected).all(is_near);
    assert!(is_so, "{found:?} is not {expected:?}");
}

async fn after(bench: &Bench, seconds: u64) {
    let elapsed = bench.live().elapsed.time();
    bench.ride_for(elapsed + Duration::from_secs(seconds)).await;
}

#[tokio::test(start_paused = true)]
async fn the_line_stands_where_it_was_ridden() {
    let bench = riding().await;
    let app = &bench.app;
    bench.ride_for(Duration::from_secs(120)).await;
    let now = curve(&bench);
    assert_eq!(now.heights.len(), 600);
    assert_near(&drawn(&now), &[Range { start: 0, end: 30 }]);
    // 114 of 237.5 W.
    let height = mean(&now, 10..28);
    assert!((height - 0.48).abs() < 0.02, "{height}");
    assert!((now.until - 0.05).abs() < 0.002, "{}", now.until);
    assert!(now.zone_times.iter().map(|zone| zone.time.s).sum::<f64>() > 100.0);

    // With a minute more in this step there are 41 min in 600 places: all of them are a
    // little narrower, and the next step begins later.
    app.ask(RideAction::ExtendStep(60)).await.unwrap();
    assert_near(&drawn(&curve(&bench)), &[Range { start: 0, end: 29 }]);

    // What is skipped is a gap. The next step begins where its block does.
    app.ask(RideAction::SkipStep).await.unwrap();
    after(&bench, 82).await;
    assert_near(&drawn(&curve(&bench)), &[0..29, 161..181]);
    let height = mean(&curve(&bench), 170..179);
    assert!((height - 0.72).abs() < 0.04, "{height}");

    // Back to its beginning, it is ridden anew: nothing stands ahead of the rider.
    app.ask(RideAction::Back).await.unwrap();
    after(&bench, 41).await;
    assert_near(&drawn(&curve(&bench)), &[0..29, 161..171]);

    // Easier: the line keeps its watts, and the strip is lower now: its top is the FTP.
    app.ask(RideAction::Harder(-20)).await.unwrap();
    let height = mean(&curve(&bench), 10..28);
    assert!((height - 0.6).abs() < 0.03, "{height}");
    app.act(RideAction::Discard);
    bench.end().await;
    assert_eq!(app.ride_curve().latest().ride, None);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn it_is_told_when_a_place_is_full_and_not_with_every_reading() {
    let bench = riding().await;
    bench.ride_for(Duration::from_secs(60)).await;
    let revisions = |bench: &Bench| {
        let all = bench.app.changed_since(&Default::default());
        let of = |area| {
            all.iter()
                .find(|s| s.state.area() == area)
                .unwrap()
                .revision
        };
        use coach_app_core::wire::Area;
        (of(Area::RideCurve), of(Area::LiveRide))
    };
    let before = revisions(&bench);
    after(&bench, 40).await;
    let now = revisions(&bench);
    let (curves, lives) = (now.0 - before.0, now.1 - before.1);
    assert!((10..=16).contains(&curves), "{curves}");
    assert!(lives > 100, "{lives}");
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_carried_on_has_the_line_from_before() {
    let bench = riding().await;
    bench.ride_for(Duration::from_secs(120)).await;
    bench.app.ask(RideAction::SkipStep).await.unwrap();
    after(&bench, 60).await;
    bench.app.ask(RideAction::ExtendStep(60)).await.unwrap();
    after(&bench, 60).await;
    let before = curve(&bench);
    let there = bench.crashed();
    bench.app.close().await;

    let app = open(&there, &bench.sim, clock(TODAY));
    let bench = Bench {
        app,
        sim: bench.sim,
        root: there,
    };
    let app = &bench.app;
    let mut launched = app.launched();
    let ready = launched.until(|state| {
        let on = state
            .unfinished
            .first()
            .and_then(|ride| ride.carrying_on.as_ref());
        on.is_some_and(|on| on.missing.is_empty())
    });
    let directory = ready.await.unwrap().unfinished[0].directory.clone();
    app.carry_on(&directory, Resumption::default())
        .await
        .unwrap();
    let mut told = app.ride_curve();
    let first = told.until(|state| state.ride.is_some()).await.unwrap();
    let first = first.ride.clone().unwrap();
    assert_near(&drawn(&first), &drawn(&before));
    let common = before.heights.iter().zip(&first.heights);
    let apart = common.filter_map(|(a, b)| Some((a.as_ref()? - b.as_ref()?).abs()));
    let furthest = apart.fold(0.0, f32::max);
    assert!(furthest < 0.02, "{furthest}");
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}
