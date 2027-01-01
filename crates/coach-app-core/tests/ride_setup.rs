//! What the ride screen draws beside the numbers: the workout as it is ridden, with what
//! the rider changes about it, and what he can do. On simulated devices, through the real
//! ride.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::App;
use coach_app_core::offer::{Action, Offer};
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{RideAction, RideSetup};
use coach_app_core::wire::{Area, Revisions};
use coach_core::workout::{Node, Repeat, Step, Target, Workout};
use coach_session::Resumption;
use common::{Bench, TODAY, clock, open};

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

fn step(length: u64, percent: f64, cue: &str) -> Step {
    Step::new(minutes(length), Target::percent(percent)).with_cue(cue)
}

/// 10 min, twice 5 and 5, 10 min.
fn workout() -> Workout {
    Workout::new("Twice five")
        .step(step(10, 60.0, "Warm-up"))
        .repeat(2, &[step(5, 90.0, "Hard"), step(5, 50.0, "Easy")])
        .step(step(10, 50.0, "Cool-down"))
}

async fn riding(workout: Workout) -> Bench {
    let bench = Bench::ready().await;
    let ride = RideChoice::Given(Box::new(workout));
    bench.app.choose(ride).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    bench
}

fn setup(bench: &Bench) -> RideSetup {
    bench.app.ride_setup().latest().ride.clone().unwrap()
}

#[tokio::test(start_paused = true)]
async fn the_strip_follows_what_the_rider_changes() {
    let bench = riding(workout()).await;
    let app = &bench.app;
    let before = setup(&bench);
    assert_eq!(before.planned.as_ref().unwrap().s, 2400.0);
    assert_eq!(before.planned_of_text.as_deref(), Some("of 40 min"));
    assert_eq!(before.strip[0].right, 0.25);
    // A minute more of the first step moves everything behind it.
    app.ask(RideAction::ExtendStep(60)).await.unwrap();
    let longer = setup(&bench);
    assert_eq!(longer.planned.as_ref().unwrap().s, 2460.0);
    assert_eq!(longer.planned_of_text.as_deref(), Some("of 41 min"));
    assert!((longer.strip[0].right - 660.0 / 2460.0).abs() < 1e-6);
    // Easier, the blocks are lower against the FTP.
    assert!((longer.strip[1].left_height - 0.9).abs() < 0.01);
    app.ask(RideAction::Harder(-10)).await.unwrap();
    assert!((setup(&bench).strip[1].left_height - 0.81).abs() < 0.01);
    // In the added minute the place on the strip goes on.
    bench.ride_for(minutes(10) + Duration::from_secs(30)).await;
    let live = bench.live();
    assert!(
        (live.strip_position - 630.0 / 2460.0).abs() < 0.001,
        "{}",
        live.strip_position
    );
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}

/// The offer for this action, if there is one.
fn offer(setup: &RideSetup, action: Action) -> Option<&Offer> {
    setup.offers.iter().find(|offer| offer.action == action)
}

/// Sends what an offer has ready, as an interface does: without knowing what it is.
async fn press(bench: &Bench, action: Action) {
    let setup = setup(bench);
    let offer = offer(&setup, action).unwrap_or_else(|| panic!("no {action:?}"));
    let command = serde_json::from_value(offer.command.clone().unwrap().into()).unwrap();
    bench.app.dispatch(command).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn each_step_is_told_with_its_length_target_and_place() {
    let bench = riding(workout()).await;
    let told = || setup(&bench).workout.unwrap();
    let now = told();
    assert_eq!((now.length.s, &*now.length.text), (2400.0, "40 min"));
    assert_eq!(now.planned_length, now.length);
    let names: Vec<_> = now.steps.iter().map(|step| &*step.name).collect();
    let expected = [
        "Warm-up",
        "Hard 1 of 2",
        "Easy",
        "Hard 2 of 2",
        "Easy",
        "Cool-down",
    ];
    assert_eq!(names, expected);
    let hard = &now.steps[1];
    assert_eq!(
        (hard.from_w, hard.to_w, hard.zone),
        (Some(171), Some(171), Some(3))
    );
    assert_eq!((&*hard.length.text, &*hard.target_text), ("5 min", "171 W"));
    assert_eq!(hard.share_text.as_deref(), Some("90 % FTP"));
    assert_eq!((hard.left, hard.right), (0.25, 0.375));
    assert_eq!((hard.set, hard.round), (Some(0), Some(1)));
    assert_eq!((now.steps[4].set, now.steps[4].round), (Some(0), Some(2)));
    assert_eq!(now.steps[5].set, None);
    let [set] = &now.sets[..] else {
        panic!("{:?}", now.sets);
    };
    assert_eq!((set.first_step, set.last_step, set.rounds), (1, 4, 2));
    assert_eq!(
        (set.from_s, set.to_s, &*set.text),
        (600.0, 1800.0, "2 × 5 / 5 min")
    );
    assert!(now.steps.iter().all(|step| !step.is_done));

    // The live state says how far into the step it is.
    let live = bench.live();
    assert_eq!(live.step_length.as_ref().unwrap().text, "10 min");
    let elapsed = live.step_elapsed.as_ref().unwrap().s;
    assert!((5.0..7.0).contains(&elapsed), "{elapsed}");
    assert!((f64::from(live.step_progress.unwrap()) - elapsed / 600.0).abs() < 1e-3);

    // A minute more, then on to the next step: the minute stays where it was added.
    press(&bench, Action::Extend).await;
    assert_eq!(bench.live().step_length.unwrap().text, "11 min");
    assert_eq!(
        (&*told().length.text, &*told().planned_length.text),
        ("41 min", "40 min")
    );
    assert_eq!(
        (told().sets[0].from_s, told().sets[0].to_s),
        (660.0, 1860.0)
    );
    let skip = setup(&bench);
    assert_eq!(
        offer(&skip, Action::Skip).unwrap().label,
        "Skip to Hard 1 of 2 · 171 W"
    );
    press(&bench, Action::Skip).await;
    assert_eq!(told().steps[0].length.text, "11 min");
    let done: Vec<bool> = told().steps.iter().map(|step| step.is_done).collect();
    assert_eq!(done, [true, false, false, false, false, false]);
    // Back at once goes to the step before, which is begun as it was planned.
    press(&bench, Action::Back).await;
    assert_eq!(bench.live().step, Some(0));
    assert_eq!(
        (told().steps[0].is_done, &*told().length.text),
        (false, "40 min")
    );

    // Easier by one: all watts follow, and the share of the FTP with them.
    press(&bench, Action::Easier).await;
    let hard = told().steps[1].clone();
    assert_eq!(
        (hard.from_w, hard.share_text.as_deref()),
        (Some(169), Some("89 % FTP"))
    );
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_repeat_in_a_repeat_is_one_set() {
    let under_over = [
        Step::new(Duration::from_secs(120), Target::percent(92.0)).with_cue("Under"),
        Step::new(Duration::from_secs(60), Target::percent(108.0)).with_cue("Over"),
    ];
    let mut inner = Workout::new("Inner").repeat(3, &under_over);
    inner = inner.step(step(5, 55.0, "Easy"));
    let mut workout = Workout::new("Over-unders").step(step(5, 60.0, "Warm-up"));
    workout.steps.push(Node::Repeat(Repeat {
        times: 2,
        steps: inner.steps,
    }));
    // Another set right behind it is another one.
    let range = Step::new(Duration::from_secs(30), Target::percent_range(87.0, 92.0));
    let sprints = [
        range.with_cue("On"),
        Step::new(Duration::from_secs(30), Target::FreeRide),
    ];
    let bench = riding(workout.repeat(4, &sprints)).await;
    let told = setup(&bench).workout.unwrap();
    let sets: Vec<_> = told
        .sets
        .iter()
        .map(|set| (set.first_step, set.last_step, set.rounds, &*set.text))
        .collect();
    assert_eq!(
        sets,
        [(1, 14, 2, "2 × 14 min"), (15, 22, 4, "4 × 30 / 30 s")]
    );
    // The name counts within the inner repeat, the round within the set.
    let step = &told.steps[8];
    assert_eq!(
        (&*step.name, step.set, step.round),
        ("Under 1 of 3", Some(0), Some(2))
    );
    let range = &told.steps[15];
    assert_eq!(
        (&*range.target_text, range.from_w),
        ("165–175 W", Some(170))
    );
    let free = &told.steps[16];
    assert_eq!(
        (&*free.target_text, free.from_w, free.zone),
        ("your choice", None, None)
    );
    assert_eq!(free.share_text, None);
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_can_be_done_follows_the_ride() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let actions = || -> Vec<Action> {
        let setup = setup(&bench);
        setup.offers.iter().map(|offer| offer.action).collect()
    };
    // Before the first stroke the steps are there and cannot be moved in.
    bench.sim.set_cadence(0.0);
    app.choose(RideChoice::Given(Box::new(workout())))
        .await
        .unwrap();
    app.start_ride().await.unwrap();
    let mut told = app.ride_setup();
    told.until(|state| state.ride.is_some()).await.unwrap();
    use Action::*;
    let with_workout = [
        Start,
        Skip,
        Back,
        Extend,
        Easier,
        Harder,
        SwitchPower,
        Match,
        Save,
        Discard,
    ];
    assert_eq!(actions(), with_workout);
    let waiting = setup(&bench);
    for refused in [Skip, Back, Extend, Save] {
        let why = offer(&waiting, refused).unwrap().refused_text.clone();
        assert!(why.unwrap().contains("Pedal to start"), "{refused:?}");
    }
    assert_eq!(offer(&waiting, Discard).unwrap().confirm_text, None);

    bench.sim.set_cadence(85.0);
    bench.ride_for(Duration::from_secs(5)).await;
    assert_eq!(actions()[0], Pause);
    assert!(
        setup(&bench)
            .offers
            .iter()
            .all(|offer| offer.refused_text.is_none())
    );
    press(&bench, Pause).await;
    assert_eq!((actions()[0], bench.live().is_paused), (GoOn, true));
    assert_eq!(offer(&setup(&bench), GoOn).unwrap().label, "Carry on");
    press(&bench, GoOn).await;
    // What it says follows what holds.
    let label = |action| offer(&setup(&bench), action).unwrap().label.clone();
    assert_eq!(label(SwitchPower), "Use the trainer's power");
    assert_eq!(label(Match), "Do not match the trainer to the pedals");
    press(&bench, Match).await;
    assert_eq!(label(Match), "Match the trainer to the pedals");
    press(&bench, SwitchPower).await;
    assert_eq!(label(SwitchPower), "Use the pedals' power");
    // Held to its own power there is nothing to match.
    assert!(!actions().contains(&Match));
    // Whatever is pressed is told in the same breath as its answer; and a set-up is not
    // told again as long as nothing of it changes.
    let revision = |app: &App| app.changed_since(&Revisions::new());
    let of_setup = |app: &App| {
        let all = revision(app);
        let setup = all
            .iter()
            .find(|state| state.state.area() == Area::RideSetup);
        setup.unwrap().revision
    };
    let before = of_setup(app);
    bench.ride_for(Duration::from_secs(60)).await;
    assert_eq!(of_setup(app), before);
    let question = offer(&setup(&bench), Discard).unwrap().confirm_text.clone();
    assert!(question.unwrap().starts_with("Discard this ride?"));
    press(&bench, Save).await;
    assert!(bench.end().await.ride.is_some());

    // Without a workout there are no steps to move in.
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    assert_eq!(setup(&bench).workout, None);
    assert_eq!(
        actions(),
        [Pause, Easier, Harder, SwitchPower, Save, Discard]
    );
    press(&bench, Discard).await;
    bench.end().await;
    app.close().await;
}

/// The screen asks before a skip that ends the ride, because it is told so. The skip itself
/// is the same everywhere.
#[tokio::test(start_paused = true)]
async fn a_skip_that_ends_the_ride_is_told() {
    let bench = riding(workout()).await;
    let app = &bench.app;
    let ends = || app_json(&bench)["skip_ends_ride"].clone();
    for _ in 0..5 {
        assert_eq!(ends(), false);
        bench
            .ride_for(bench.live().elapsed.time() + Duration::from_secs(5))
            .await;
        app.ask(RideAction::SkipStep).await.unwrap();
    }
    assert_eq!(ends(), true);
    let skip = offer(&setup(&bench), Action::Skip).unwrap().clone();
    assert_eq!(skip.label, "Skip to the end");
    // In the first second of a step it is refused, on the last one too.
    assert!(app.ask(RideAction::SkipStep).await.is_err());
    // Back a step, the last one is ahead again.
    app.ask(RideAction::Back).await.unwrap();
    assert_eq!(ends(), false);
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;

    // Without steps there is nothing to skip.
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    assert_eq!(app_json(&bench)["skip_ends_ride"], false);
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;
}

/// As a client has it.
fn app_json(bench: &Bench) -> serde_json::Value {
    serde_json::to_value(setup(bench)).unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_ride_carried_on_has_the_minutes_that_were_added() {
    let bench = riding(workout()).await;
    press(&bench, Action::Extend).await;
    bench.ride_for(Duration::from_secs(30)).await;
    let before = setup(&bench).workout.unwrap();
    let after = bench.crashed();
    bench.app.close().await;
    let app = open(&after, &bench.sim, clock(TODAY));
    let bench = Bench {
        app,
        sim: bench.sim,
        root: after,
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
    // From the first moment, before the clock runs again.
    let mut told = app.ride_setup();
    let first = told.until(|state| state.ride.is_some()).await.unwrap();
    let first = first.ride.as_ref().unwrap().workout.clone().unwrap();
    assert_eq!(first.steps[0].length.text, "11 min");
    bench.ride_for(Duration::from_secs(35)).await;
    assert_eq!(setup(&bench).workout.unwrap(), before);
    app.act(RideAction::Discard);
    bench.end().await;
    app.close().await;
}

/// The ride starts with the zone bar the rider has chosen in Settings.
#[tokio::test(start_paused = true)]
async fn the_setup_carries_the_choice_of_the_zone_bar() {
    for (chosen, by_time) in [("power", false), ("time", true)] {
        let bench = common::Bench::ready().await;
        let value = coach_core::model::settings::SettingValue::Text(chosen.to_owned());
        bench.app.set_setting("ride.zone_bar", value).await.unwrap();
        bench
            .app
            .choose(coach_app_core::prepare::RideChoice::Free)
            .await
            .unwrap();
        bench.app.start_ride().await.unwrap();
        bench.ride_for(std::time::Duration::from_secs(3)).await;
        let setup = bench.app.ride_setup().latest().ride.clone().unwrap();
        assert_eq!(setup.zone_bar_by_time, by_time, "{chosen}");
    }
}
