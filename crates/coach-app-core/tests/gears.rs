//! Virtual gears as the interface sees them: the tile, the keys and the settings.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::time::Duration;

use coach_app_core::command::{Answer, Command, Failure, FailureKind};
use coach_app_core::devices::{Connection::Connected, DeviceCard};
use coach_app_core::gearing::{GearingPart, GearingState};
use coach_app_core::offer::{Action, Offer};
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

/// Sends what an offer says, as an interface does.
async fn press(bench: &Bench, offer: &Offer) {
    assert_eq!(offer.refused_text, None, "{offer:?}");
    let command = serde_json::Value::from(offer.command.clone().unwrap());
    let command: Command = serde_json::from_value(command).unwrap();
    bench.app.dispatch(command).await.unwrap();
}

/// What can be done with the gears: each label, and why not.
fn offered(bench: &Bench) -> Vec<(String, Option<String>)> {
    let offers = gears(bench).offers.into_iter();
    offers.map(|o| (o.label, o.refused_text)).collect()
}

fn offer(bench: &Bench, label: &str) -> Offer {
    let mut offers = gears(bench).offers.into_iter();
    offers.find(|offer| offer.label == label).unwrap()
}

fn gearing(bench: &Bench) -> Arc<GearingState> {
    bench.app.gearing().latest()
}

fn chosen(part: &GearingPart) -> Vec<(String, String)> {
    let groups = part.presets.iter();
    let presets = groups.flat_map(|group| group.offers.iter().map(|o| (group.name.clone(), o)));
    presets
        .filter(|(_, offer)| offer.is_chosen)
        .map(|(group, offer)| (group, offer.label.clone()))
        .collect()
}

fn preset(part: &GearingPart, group: &str, label: &str) -> Offer {
    let group = part.presets.iter().find(|one| one.name == group).unwrap();
    let mut offers = group.offers.iter();
    offers.find(|offer| offer.label == label).unwrap().clone()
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

#[tokio::test(start_paused = true)]
async fn the_rider_says_which_gears_his_bicycle_has() {
    let bench = Bench::new();
    let before = gearing(&bench);
    assert_eq!(
        (&*before.text, before.is_assumed),
        ("50/34 with 11-34, 12-speed", true)
    );
    assert_eq!(chosen(&before.chainrings), [("2×".into(), "50/34".into())]);
    assert_eq!(
        chosen(&before.cassette),
        [("12-speed".into(), "11-34".into())]
    );
    assert_eq!(before.gears.len(), 16);
    let hardest = &before.gears[15];
    assert_eq!(
        (
            &*hardest.text,
            &*hardest.ratio_text,
            &*hardest.development_text
        ),
        ("50 × 11", "4.55", "9.7 m")
    );
    assert_eq!(
        before.gears_text,
        "16 gears, from 34 × 34 to 50 × 11. The chainring changes between 34 × 14 and 50 × 19."
    );

    // Presets, as they are offered.
    press(&bench, &preset(&before.chainrings, "1×", "40")).await;
    press(&bench, &preset(&before.cassette, "12-speed", "10-44")).await;
    let single = gearing(&bench);
    assert_eq!(
        (&*single.text, single.is_assumed),
        ("40 with 10-44, 12-speed", false)
    );
    assert_eq!(single.gears.len(), 12);

    // Teeth of his own, in the order in which chainrings are called.
    let own = single.chainrings.own.clone().unwrap();
    assert_eq!(
        (own.action, own.command, own.is_chosen),
        (Action::SetTeeth, None, false)
    );
    let teeth = vec![51, 33];
    let done = bench.app.dispatch(Command::SetChainrings { teeth }).await;
    assert_eq!(done.unwrap(), Answer::Done);
    let own = gearing(&bench);
    assert_eq!(own.chainrings.teeth, [33, 51]);
    assert_eq!(chosen(&own.chainrings), []);
    assert!(own.chainrings.own.as_ref().unwrap().is_chosen);

    // What cannot be is said in a sentence, and changes nothing.
    let teeth = vec![10, 11, 11];
    let refused = bench.app.dispatch(Command::SetCassette { teeth }).await;
    let failure = Failure::from(&refused.unwrap_err());
    assert_eq!(
        (failure.kind, &*failure.message),
        (FailureKind::Invalid, "Two sprockets have 11 teeth.")
    );
    assert_eq!(gearing(&bench), own);
    // The rest of the bicycle is as it was.
    let bike = bench.app.rider().latest().bike.clone().unwrap();
    let plain = Bike::road("Road bike");
    assert_eq!((bike.name, bike.mass_kg), (plain.name, plain.mass_kg));
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_rider_says_which_gear_is_on_the_trainer_and_takes_it_back() {
    let bench = Bench::new();
    assert!(gearing(&bench).on_trainer.is_learned);

    // As it is offered, and the bicycle has it.
    press(&bench, &gearing(&bench).on_trainer.sprockets[0]).await;
    let said = gearing(&bench).on_trainer.clone();
    assert_eq!((said.chainring, said.sprocket), (Some(50), Some(14)));
    assert_eq!(said.text, "50 × 14");
    let bike = bench.app.rider().latest().bike.clone().unwrap();
    assert_eq!(bike.on_trainer.map(|gear| gear.chainring), Some(50));

    // It survives a change of chainrings and of cassette.
    bench.app.set_chainrings(vec![40]).await.unwrap();
    bench.app.set_cassette(vec![10, 18, 36]).await.unwrap();
    let kept = gearing(&bench).on_trainer.clone();
    assert_eq!(kept.text, "50 × 14");
    assert!(kept.own.as_ref().is_some_and(|own| own.is_chosen));

    // What cannot be is said in a sentence, and changes nothing.
    for (chainring, sprocket, sentence) in [
        (5, 14, "A chainring has 20 to 70 teeth, not 5."),
        (50, 300, "A sprocket has 9 to 60 teeth, not 300."),
    ] {
        let command = Command::SetTrainerGear {
            chainring,
            sprocket,
        };
        let refused = bench.app.dispatch(command).await;
        let failure = Failure::from(&refused.unwrap_err());
        assert_eq!(
            (failure.kind, &*failure.message),
            (FailureKind::Invalid, sentence)
        );
        assert_eq!(gearing(&bench).on_trainer, kept);
    }

    press(&bench, kept.learn.as_ref().unwrap()).await;
    assert!(gearing(&bench).on_trainer.is_learned);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_keeps_its_gears_and_the_next_one_has_the_new_ones() {
    let bench = ready().await;
    bench.app.choose(RideChoice::Slope(2.0)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    let before = gears(&bench);
    bench.app.set_chainrings(vec![40]).await.unwrap();
    bench
        .app
        .set_cassette(vec![10, 14, 18, 24, 36])
        .await
        .unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    assert_eq!(gears(&bench), before);
    press(&bench, &offer(&bench, "Harder gear")).await;
    assert_eq!(gears(&bench).count, Some(16));
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    bench.app.leave_ride();

    bench.app.choose(RideChoice::Slope(2.0)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    let after = gears(&bench);
    assert_eq!((after.front, after.count), (40, Some(5)));
    // One chainring: nothing to change there, and one way of shifting.
    let labels: Vec<String> = offered(&bench)
        .into_iter()
        .map(|(label, _)| label)
        .collect();
    assert_eq!(labels, ["Harder gear", "Easier gear"]);
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_can_be_shifted_is_offered() {
    let bench = ready().await;
    bench.app.choose(RideChoice::Slope(2.0)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    let can = |label: &str| (label.to_owned(), None);
    let cannot = |label: &str, why: &str| (label.to_owned(), Some(why.to_owned()));
    assert_eq!(
        offered(&bench),
        ["Harder gear", "Easier gear", "Synchro", "Manual"].map(can)
    );
    assert!(offer(&bench, "Synchro").is_chosen && !offer(&bench, "Manual").is_chosen);
    while offer(&bench, "Harder gear").refused_text.is_none() {
        press(&bench, &offer(&bench, "Harder gear")).await;
    }
    assert_eq!(gears(&bench).text, "50 × 11");
    assert_eq!(
        offered(&bench)[0],
        cannot("Harder gear", "This is the hardest gear.")
    );
    press(&bench, &offer(&bench, "Manual")).await;
    assert_eq!(
        offered(&bench),
        [
            cannot("Harder gear", "This is the smallest sprocket."),
            can("Easier gear"),
            cannot("Larger chainring", "This is the largest chainring."),
            can("Smaller chainring"),
            can("Synchro"),
            can("Manual"),
        ]
    );
    press(&bench, &offer(&bench, "Smaller chainring")).await;
    assert_eq!(gears(&bench).text, "34 × 11");
    act(&bench, RideAction::Save).await.unwrap();
    bench.end().await;
    bench.app.close().await;
}
