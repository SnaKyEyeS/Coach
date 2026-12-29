//! Which rides the coach is asked to look at by himself: what a reader who did not write
//! it tried. A test marked `#[ignore = "an open fault: ..."]` fails as the code stands.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::App;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_core::model::Ride;
use coach_devices::transport::sim::SimTransport;
use common::{Bench, TODAY, clock, options};
use jiff::ToSpan as _;

/// Ten minutes ridden, the app killed, started again `days` later and the ride saved then.
async fn saved_later(days: i64) -> Ride {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Slope(1.0)).await.unwrap();
    let mut preparation = bench.app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(600)).await;
    let root = bench.crashed();
    bench.app.act(RideAction::Discard);
    bench.end().await;
    let sim = SimTransport::new(3);
    let day = TODAY.checked_add(days.days()).unwrap();
    let again = App::attach(options(&root, &sim, clock(day))).unwrap();
    let launched = again.launched().until(|state| state.is_ready).await;
    let directory = launched.unwrap().unfinished[0].directory.clone();
    let id = again.save_unfinished(&directory).await.unwrap();
    again.store().read(|reader| reader.get(id)).unwrap().data
}

#[tokio::test(start_paused = true)]
async fn an_interrupted_ride_saved_the_same_day_is_to_be_looked_at() {
    assert!(saved_later(0).await.look.is_some());
}

#[tokio::test(start_paused = true)]
#[ignore = "an open fault: a ride cut off days ago and saved now is looked at as one just finished"]
async fn a_ride_saved_ten_days_after_it_ended_is_not_looked_at() {
    let ride = saved_later(10).await;
    assert_eq!(ride.look, None, "an answer would be spent on an old ride");
}

#[tokio::test(start_paused = true)]
async fn a_ride_of_under_five_minutes_is_not_looked_at() {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Slope(1.0)).await.unwrap();
    let mut preparation = bench.app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(4 * 60 + 40)).await;
    bench.app.act(RideAction::Save);
    let end = bench.end().await;
    let ride = bench
        .app
        .store()
        .read(|reader| reader.get(end.ride.unwrap()))
        .unwrap()
        .data;
    assert!(ride.facts.timer_s < 300, "{}", ride.facts.timer_s);
    assert_eq!(ride.look, None);
}
