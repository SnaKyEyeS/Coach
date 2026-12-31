//! What is asked of a ride before it is there: from the press of "Start" until its journal is
//! made and the trainer is its own. It is told to the ride as soon as there is one, in order,
//! and means what it means in a ride that has not begun: there is nothing to pause, and one
//! that is ended then never began.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::AppError;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{RideAction, RideResult, RideStage};
use coach_devices::transport::sim::TRAINER;
use common::Bench;

/// What the directory of the rides holds.
fn left(bench: &Bench) -> usize {
    let rides = bench.app.store().data_dir().rides();
    std::fs::read_dir(rides).map_or(0, Iterator::count)
}

async fn over(bench: &Bench) -> RideResult {
    let mut stage = bench.app.ride();
    let over = stage.until(|stage| matches!(stage, RideStage::Over(_)));
    let RideStage::Over(end) = &*over.await.unwrap() else {
        unreachable!()
    };
    assert_eq!(end.problems, Vec::<String>::new());
    end.result
}

#[tokio::test(start_paused = true)]
async fn a_pause_asked_before_the_ride_is_there_is_refused_and_the_ride_begins() {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Slope(3.0)).await.unwrap();
    // Nothing of the start has run yet when these are asked.
    let started = bench.app.start_ride();
    let paused = bench.app.ask(RideAction::Pause);
    let marked = bench.app.ask(RideAction::Mark("in order".to_owned()));
    let refused = paused.await;
    assert!(matches!(refused, Err(AppError::NotNow(_))), "{refused:?}");
    marked.await.unwrap();
    started.await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    assert!(bench.sim.load().is_some());
    // And one after it has begun is heard as ever.
    bench.app.ask(RideAction::Pause).await.unwrap();
    tokio::time::sleep(Duration::from_millis(200)).await;
    assert_eq!(bench.sim.load(), None);
    bench.app.act(RideAction::Save);
    assert_eq!(over(&bench).await, RideResult::Saved);
    bench.app.close().await;
}

/// The trainer is told nothing at all, nothing is kept, and the next ride starts as any.
#[tokio::test(start_paused = true)]
async fn a_ride_that_is_ended_before_it_is_there_never_began() {
    for (end, result) in [
        (RideAction::Save, RideResult::NotKept),
        (RideAction::Discard, RideResult::Discarded),
    ] {
        let bench = Bench::ready().await;
        bench.app.choose(RideChoice::Slope(3.0)).await.unwrap();
        let started = bench.app.start_ride();
        let ended = bench.app.ask(end);
        ended.await.unwrap();
        started.await.unwrap();
        assert_eq!(over(&bench).await, result);
        assert_eq!(left(&bench), 0);
        assert_eq!(bench.sim.written(TRAINER).len(), 0);
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert_eq!(bench.sim.written(TRAINER).len(), 0);
        assert!(bench.app.hub().debts().all().is_empty());

        bench.app.leave_ride();
        bench.app.start_ride().await.unwrap();
        bench.ride_for(Duration::from_secs(5)).await;
        assert!(bench.sim.load().is_some());
        bench.app.act(RideAction::Save);
        assert_eq!(over(&bench).await, RideResult::Saved);
        assert_eq!(left(&bench), 1);
        bench.app.close().await;
    }
}

/// A start that fails has nobody to tell it to: who asked hears that there is no ride.
#[tokio::test(start_paused = true)]
async fn what_is_asked_of_a_ride_that_does_not_start_is_answered() {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Slope(3.0)).await.unwrap();
    bench.sim.fail_connects(TRAINER, u32::MAX);
    bench.sim.drop_link(TRAINER);
    tokio::time::sleep(Duration::from_secs(2)).await;
    let started = bench.app.start_ride();
    let paused = bench.app.ask(RideAction::Pause);
    assert!(started.await.is_err());
    assert!(matches!(paused.await, Err(AppError::NotNow(_))));
    assert!(!bench.app.ride().latest().is_active());
    bench.app.close().await;
}
