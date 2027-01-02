//! What a trainer is told when the rider asks for much at awkward moments: many commands at
//! once, a pause into a pause, a shift while the trainer is away, all of it before the ride is
//! there. The orders are those of before a ride's commands went straight to it (issue 172):
//! who passes a command on decides nothing of what a trainer is told, nor when.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fmt::Write;
use std::sync::Arc;
use std::time::Duration;

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction::{self, *};
use coach_app_core::{DeviceSource, Options};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::{PEDALS, SimTransport, TRAINER};
use common::Bench;

/// Something that happens, so many milliseconds after the start was asked for. Never in the very
/// instant of a reading or a tick, which come at quarters of a second: which of the two is
/// first then is a matter of microseconds on a real clock, and moves an order to the next tick or to
/// the one before.
enum Event {
    /// Asked for one after the other, without waiting for any answer.
    Ask(Vec<RideAction>),
    Legs(f64),
    Effort(f64),
    LoseTrainer,
    LosePedals,
}
use Event::*;

async fn told_in(ride: RideChoice, has_one_gear: bool, script: Vec<(u64, Event)>) -> String {
    let mut sim = SimTransport::new(3);
    if has_one_gear {
        sim = sim.with_one_gear();
    }
    let mut bench = Bench::with(|_, options: &mut Options| {
        options.devices = DeviceSource::Other(Arc::new(sim.clone()));
    });
    bench.sim = sim;
    bench.set_rider(190).await;
    bench.connect().await;
    let (app, sim) = (&bench.app, &bench.sim);
    app.choose(ride).await.unwrap();
    let begun = tokio::time::Instant::now();
    let started = app.start_ride();
    let mut started = Some(started);
    for (at, event) in script {
        if at > 0
            && let Some(started) = started.take()
        {
            started.await.unwrap();
        }
        tokio::time::sleep_until(begun + Duration::from_millis(at)).await;
        match event {
            Ask(actions) => actions.into_iter().for_each(|action| app.act(action)),
            Legs(rpm) => sim.set_cadence(rpm),
            Effort(watts) => sim.set_effort(watts),
            LoseTrainer => sim.drop_link(TRAINER),
            LosePedals => sim.drop_link(PEDALS),
        }
    }
    let mut told = String::new();
    for held in sim.loads() {
        let at = held.at.duration_since(begun).as_millis();
        writeln!(told, "{at} {:?}", held.load).unwrap();
    }
    app.act(Save);
    bench.end().await;
    app.close().await;
    told
}

#[tokio::test(start_paused = true)]
async fn many_commands_at_awkward_moments_give_the_orders_they_gave() {
    let steps = || {
        let steps = [40.0, 95.0, 55.0, 110.0, 60.0];
        let workout = steps
            .into_iter()
            .fold(Workout::new("Steps"), |all, percent| {
                all.step(Step::new(Duration::from_secs(25), Target::percent(percent)))
            });
        RideChoice::Given(Box::new(workout))
    };
    let many = |action: RideAction, times: usize| Ask(vec![action; times]);
    let mut told = String::new();
    for (name, ride, has_one_gear, script) in [
        (
            "A slope with one gear",
            RideChoice::Slope(2.0),
            true,
            vec![
                (0, Ask(vec![Harder(10), Shift { by: 3 }, Pause, Resume])),
                (12_130, many(Harder(5), 12)),
                (15_100, many(Shift { by: 1 }, 10)),
                (21_300, Effort(420.0)),
                (26_050, Ask(vec![Pause])),
                (26_150, Ask(vec![Resume])),
                (26_250, Ask(vec![TogglePause, TogglePause, TogglePause])),
                (
                    29_130,
                    Ask(vec![Harder(40), Shift { by: 2 }, Resume, Harder(20)]),
                ),
                (36_130, Legs(0.0)),
                (39_130, Ask(vec![Shift { by: 4 }, Harder(30)])),
                (42_130, Legs(88.0)),
                (50_130, LoseTrainer),
                (50_300, Ask(vec![Harder(30), Shift { by: -2 }, Harder(30)])),
                (62_130, LosePedals),
                (62_100, many(Shift { by: 1 }, 4)),
                (75_130, Ask(vec![])),
            ],
        ),
        (
            "A slope with real gears",
            RideChoice::Slope(3.0),
            false,
            vec![
                (0, Ask(vec![Harder(20)])),
                (20, Ask(vec![Start])),
                (10_130, many(Harder(3), 15)),
                (18_130, Ask(vec![Pause, Harder(50), Resume])),
                (25_130, Ask(vec![Harder(-60), Harder(80), Harder(-10)])),
                (33_130, Legs(0.0)),
                (38_130, Ask(vec![Harder(30)])),
                (40_130, Legs(95.0)),
                (52_130, Ask(vec![])),
            ],
        ),
        (
            "A workout",
            steps(),
            false,
            vec![
                (0, Ask(vec![Harder(10), SkipStep])),
                (9_130, Ask(vec![SkipStep, SkipStep, Harder(10)])),
                (20_130, Ask(vec![Back, Back, ExtendStep(10)])),
                (30_130, Ask(vec![SkipStep, Pause])),
                (30_100, Ask(vec![Resume])),
                (
                    38_130,
                    Ask(vec![ToggleMatching, SwitchPowerSource, SkipStep]),
                ),
                (47_130, LoseTrainer),
                (47_200, Ask(vec![SkipStep, Harder(15)])),
                (70_130, Ask(vec![])),
            ],
        ),
    ] {
        writeln!(
            told,
            "{name}\n{}",
            told_in(ride, has_one_gear, script).await
        )
        .unwrap();
    }
    let path = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/tests/golden/orders_by_hand.txt"
    );
    // As for `first_orders.rs`: only if a trainer is to be told something else.
    if std::env::var_os("COACH_WRITE_FIRST_ORDERS").is_some() {
        std::fs::write(path, &told).unwrap();
    }
    assert_eq!(
        told,
        std::fs::read_to_string(path).unwrap(),
        "a trainer is told something else; only if it is meant to be: \
         `COACH_WRITE_FIRST_ORDERS=1 cargo test -p coach-app-core --test orders_by_hand`"
    );
}
