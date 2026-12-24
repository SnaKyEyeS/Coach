//! Virtual gears as the interface sees them: the tile, the keys and the settings.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_app_core::devices::{Connection::Connected, DeviceCard};
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{LiveGears, RideAction, ShiftingWord};
use coach_app_core::{DeviceSource, Options};
use coach_core::model::settings::{SHIFTING_MODE, SettingValue, VIRTUAL_GEARS};
use coach_core::model::{Bike, Gearing};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::SimTransport;
use common::{Bench, TODAY, clock, open};
use rusqlite::Connection;

/// A rider on a trainer with one real gear.
async fn ready() -> Bench {
    let sim = SimTransport::new(3).with_one_gear();
    let mut bench = Bench::with(|_, options: &mut Options| {
        options.devices = DeviceSource::Other(Arc::new(sim.clone()));
    });
    bench.sim = sim;
    bench.set_rider(190).await;
    bench.connect().await;
    bench
}

async fn act(bench: &Bench, action: RideAction) -> Result<Answer, String> {
    let answer = bench.app.dispatch(Command::Act { action }).await;
    answer.map_err(|error| error.to_string())
}

fn gears(bench: &Bench) -> LiveGears {
    bench.live().gears.unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_rider_shifts_through_one_sequence() {
    let bench = ready().await;
    bench.app.choose(RideChoice::Slope(3.0)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    // The simulated rider is stronger than expected.
    act(&bench, RideAction::Shift { by: 4 }).await.unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    let before = gears(&bench);
    assert_eq!(
        (before.mode, &*before.mode_text),
        (ShiftingWord::Synchro, "Synchro")
    );
    assert_eq!(before.text, format!("{} × {}", before.front, before.rear));
    assert_eq!(bench.live().held_text.as_deref(), Some("3.0 %"));
    let cadence = bench.live().cadence_rpm.unwrap();

    assert_eq!(
        act(&bench, RideAction::Shift { by: 1 }).await,
        Ok(Answer::Done)
    );
    let after = gears(&bench);
    assert_eq!(after.index, before.index.map(|index| index + 1));
    bench.ride_for(Duration::from_secs(150)).await;
    let slower = bench.live().cadence_rpm.unwrap();
    assert!(slower < cadence * 0.96, "{cadence} {slower}");

    let refused = act(&bench, RideAction::ShiftFront { by: 1 }).await;
    assert!(refused.unwrap_err().contains("manual shifting"));
    for _ in 0..20 {
        let _ = act(&bench, RideAction::Shift { by: -1 }).await;
    }
    let easiest = gears(&bench);
    assert_eq!((&*easiest.text, easiest.can_shift_down), ("34 × 34", false));
    let refused = act(&bench, RideAction::Shift { by: -1 }).await;
    assert_eq!(refused.unwrap_err(), "There is no further gear that way.");

    let mode = ShiftingWord::Manual;
    act(&bench, RideAction::SetShifting { mode }).await.unwrap();
    act(&bench, RideAction::ShiftFront { by: 1 }).await.unwrap();
    let by_hand = gears(&bench);
    assert_eq!(
        (&*by_hand.text, by_hand.index, by_hand.count),
        ("50 × 34", None, None)
    );
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_settings_and_the_bicycle_decide() {
    let bench = ready().await;
    let app = &bench.app;
    let set = |key: &'static str, value| app.set_setting(key, value);
    let mode = SettingValue::Text("manual".to_owned());
    set(SHIFTING_MODE.spec.key, mode).await.unwrap();
    let bike = Bike {
        gearing: Some(Gearing {
            chainrings: vec![40],
            sprockets: vec![11, 14, 18, 24, 36],
        }),
        is_default: true,
        ..Bike::road("Gravel")
    };
    app.dispatch(Command::SetBike { bike }).await.unwrap();
    app.choose(RideChoice::Slope(2.0)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    let shown = gears(&bench);
    assert_eq!((shown.front, shown.count), (40, Some(5)));
    assert_eq!(shown.mode, ShiftingWord::Manual);
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    app.leave_ride();

    set(VIRTUAL_GEARS.spec.key, SettingValue::Bool(false))
        .await
        .unwrap();
    app.choose(RideChoice::Slope(2.0)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    assert_eq!(bench.live().gears, None);
    let refused = act(&bench, RideAction::Shift { by: 1 }).await;
    assert!(refused.unwrap_err().starts_with("There are no gears here."));
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_step_with_a_target_has_no_gears() {
    let bench = ready().await;
    let steady =
        Workout::new("Steady").step(Step::new(Duration::from_secs(600), Target::percent(80.0)));
    let ride = RideChoice::Given(Box::new(steady));
    bench.app.choose(ride).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    assert_eq!(bench.live().gears, None);
    assert!(act(&bench, RideAction::Shift { by: 1 }).await.is_err());
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    bench.app.close().await;
}

/// Automatic shifting was there for a day. Whoever had chosen it rides in synchro.
#[tokio::test(start_paused = true)]
async fn an_app_that_was_set_to_automatic_starts_and_rides_in_synchro() {
    let bench = ready().await;
    bench.app.close().await;
    let database = Connection::open(bench.root.path().join("data/coach.db")).unwrap();
    for (key, value) in [
        ("ride.shifting_mode", "\"automatic\""),
        ("ride.preferred_cadence", "90"),
        ("ride.shifting_eagerness", "\"eager\""),
    ] {
        let sql = "INSERT INTO setting (key, value, source, updated_ms) VALUES (?1, ?2, ?3, ?4)";
        let written = database.execute(sql, (key, value, "user", 0));
        assert_eq!(written.unwrap(), 1, "{key}");
    }
    drop(database);

    let app = open(&bench.root, &bench.sim, clock(TODAY));
    let bench = Bench { app, ..bench };
    let mut devices = bench.app.devices();
    let is_there = |card: &DeviceCard| card.connection == Connected;
    let connected =
        devices.until(|state| state.remembered.len() == 3 && state.remembered.iter().all(is_there));
    connected.await.unwrap();
    bench.app.choose(RideChoice::Slope(2.0)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    assert_eq!(gears(&bench).mode, ShiftingWord::Synchro);
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    bench.app.close().await;

    let wish = r#"{"act":{"action":{"set_shifting":{"mode":"automatic"}}}}"#;
    assert!(serde_json::from_str::<Command>(wish).is_err());
}
