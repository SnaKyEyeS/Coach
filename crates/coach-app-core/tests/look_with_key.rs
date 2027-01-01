//! Whether a ride is looked at by itself: with a coach that the rider's key pays, only if
//! he turned it on for that provider.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_core::model::settings::{COACH_LOOKS_AT_RIDES, RIDER_ALONE, SettingValue};
use coach_core::model::{Change, Draft, Id, Ride, SettingChange};
use common::Bench;

async fn ride_and_save(bench: &Bench) -> Id<Ride> {
    bench.app.choose(RideChoice::Slope(1.0)).await.unwrap();
    let mut preparation = bench.app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(360)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
}

fn is_noted(bench: &Bench, ride: Id<Ride>) -> bool {
    let record = bench.app.store().read(|reader| reader.get(ride)).unwrap();
    record.data.look.is_some()
}

#[tokio::test(start_paused = true)]
async fn the_look_is_off_with_a_key_until_it_is_turned_on_for_that_key() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    // A subscription: the rider's switch, on at first.
    assert!(app.coach_looks_by_itself().await.unwrap());
    app.choose_coach_provider("api-anthropic").await.unwrap();
    assert!(!app.coach_looks_by_itself().await.unwrap());
    let ride = ride_and_save(&bench).await;
    assert!(!is_noted(&bench, ride));

    app.set_coach_looks_with_key("api-anthropic", true)
        .await
        .unwrap();
    assert!(app.coach_looks_by_itself().await.unwrap());
    // For that provider, not for another key.
    app.choose_coach_provider("api-other").await.unwrap();
    assert!(!app.coach_looks_by_itself().await.unwrap());
    app.choose_coach_provider("api-anthropic").await.unwrap();
    assert!(app.coach_looks_by_itself().await.unwrap());
    app.set_coach_looks_with_key("api-anthropic", false)
        .await
        .unwrap();
    assert!(!app.coach_looks_by_itself().await.unwrap());

    // The subscription's switch says nothing of a key, and a key's nothing of it.
    app.choose_coach_provider("claude").await.unwrap();
    assert!(app.coach_looks_by_itself().await.unwrap());
    let off = SettingValue::Bool(false);
    app.set_setting(COACH_LOOKS_AT_RIDES.spec.key, off)
        .await
        .unwrap();
    assert!(!app.coach_looks_by_itself().await.unwrap());
    let listed = app.settings().latest();
    assert!(
        listed
            .items
            .iter()
            .all(|item| item.key != "coach.looks_with_keys")
    );
}

#[tokio::test(start_paused = true)]
async fn looks_that_wait_are_dropped_when_a_key_s_provider_is_chosen() {
    let bench = Bench::ready().await;
    let ride = ride_and_save(&bench).await;
    assert!(is_noted(&bench, ride));
    bench.app.choose_coach_provider("claude").await.unwrap();
    assert!(is_noted(&bench, ride));
    bench
        .app
        .choose_coach_provider("api-anthropic")
        .await
        .unwrap();
    assert!(!is_noted(&bench, ride));
}

#[tokio::test(start_paused = true)]
async fn the_coach_cannot_propose_who_it_is_or_what_it_costs() {
    let bench = Bench::ready().await;
    let propose = |key: &str, value: &str| {
        bench.app.propose_as_coach(Draft {
            reason: "r".to_owned(),
            changes: vec![Change::SetSetting(SettingChange {
                key: key.to_owned(),
                value: SettingValue::Text(value.to_owned()),
            })],
            about: None,
            evidence: Vec::new(),
            expires_at: None,
        })
    };
    for key in RIDER_ALONE {
        let refused = propose(key, "x").await.unwrap_err().to_string();
        assert!(refused.contains("Only you can change"), "{key}: {refused}");
    }
    assert!(propose("ride.power_source", "trainer").await.is_ok());
}
