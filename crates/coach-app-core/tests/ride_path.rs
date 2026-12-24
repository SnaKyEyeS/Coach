//! What must hold when something breaks on the way of a ride: no recording is lost,
//! no trainer is left loaded, and the rider is told.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::calendar::CardStatus;
use coach_app_core::command::{Answer, Command};
use coach_app_core::devices::{Connection, DeviceCard, DeviceUse};
use coach_app_core::launch::LaunchState;
use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::{RideAction, RideStage, TrainerEnd};
use coach_core::codec::ftms::ResultCode;
use coach_core::gatt::characteristic as ch;
use coach_core::units::Watts;
use coach_devices::control::Load;
use coach_devices::hub::{DeviceHub, HubOptions, found};
use coach_devices::transport::sim::{PEDALS, SimTransport, TRAINER, TRAINER_ADDRESS};
use coach_session::{Resumption, SleepMeter};
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, open};
use tempfile::TempDir;

async fn seconds(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

impl Bench {
    /// Starts a free ride and rides for so long.
    async fn free_ride(&self, length_s: u64) {
        self.app.choose(RideChoice::Free).await.unwrap();
        self.app.start_ride().await.unwrap();
        self.ride_for(Duration::from_secs(length_s)).await;
    }

    async fn free_ride_in(&self, place: Place) {
        self.app.choose_place(place).await.unwrap();
        self.free_ride(10).await;
    }

    /// The directory of the only ride.
    fn ride_directory(&self) -> PathBuf {
        only_ride(&self.app)
    }

    fn card(&self, name: &str) -> DeviceCard {
        let devices = self.app.devices().latest();
        let mut cards = devices.remembered.iter();
        cards.find(|card| card.name == name).cloned().unwrap()
    }
}

fn only_ride(app: &App) -> PathBuf {
    let rides = fs::read_dir(app.store().data_dir().rides()).unwrap();
    let rides: Vec<PathBuf> = rides.map(|ride| ride.unwrap().path()).collect();
    assert_eq!(rides.len(), 1, "{rides:?}");
    rides[0].clone()
}

async fn looked_through(app: &App) -> Arc<LaunchState> {
    let mut launched = app.launched();
    launched.until(|state| state.is_ready).await.unwrap()
}

fn rides_today(app: &App) -> usize {
    let calendar = app.calendar().latest();
    let day = calendar.day(TODAY).unwrap();
    day.cards.iter().filter(|card| card.ride.is_some()).count()
}

// ---- The end of a ride -----------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_ride_is_in_the_calendar_also_without_its_fit_file() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    bench.free_ride(60).await;
    // The FIT file cannot take the place of a directory.
    let fit = bench.ride_directory().join("ride.fit");
    fs::create_dir(&fit).unwrap();
    app.act(RideAction::Save);
    let end = bench.end().await;
    assert_eq!(end.title, "Ride saved, without its FIT file");
    assert!(
        end.problems[0].starts_with("Ride saved; its FIT file could not be made: "),
        "{:?}",
        end.problems
    );
    assert_eq!(rides_today(app), 1);
    let ride = end.ride.unwrap();
    assert!(app.make_fit_file(ride).await.is_err());

    // It is made as soon as it can be: by a command, or when the app starts again.
    fs::remove_dir(&fit).unwrap();
    let again = bench.crashed();
    let made = app.dispatch(Command::MakeFitFile { id: ride }).await;
    assert_eq!(made.unwrap(), Answer::Path(fit.display().to_string()));
    assert!(fit.is_file());
    app.close().await;
    let app = open(&again, &SimTransport::new(3), clock(TODAY));
    let state = looked_through(&app).await;
    assert!(state.unfinished.is_empty());
    assert!(only_ride(&app).join("ride.fit").is_file());
    assert!(app.fit_file(ride).await.is_ok());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_recording_without_its_start_is_offered_and_saved() {
    let bench = Bench::ready().await;
    bench.free_ride(200).await;
    let root = bench.crashed();
    bench.app.close().await;
    let journal = {
        let rides = fs::read_dir(root.path().join("data/rides")).unwrap();
        rides.last().unwrap().unwrap().path().join("journal.jsonl")
    };
    let text = fs::read_to_string(&journal).unwrap();
    let holed = text.replacen("\"k\":\"start\"", "\"k\":\"st", 1);
    assert_ne!(text, holed);
    fs::write(&journal, holed).unwrap();

    let app = open(&root, &SimTransport::new(3), clock(TODAY));
    assert!(journal.is_file(), "deleted without a word");
    let ride = app.launched().latest().unfinished[0].clone();
    assert_eq!(ride.ridden.time().as_secs() / 60, 3);
    assert_eq!(
        ride.cannot_carry_on.as_deref(),
        Some("The beginning of its recording is missing.")
    );
    app.save_unfinished(&ride.directory).await.unwrap();
    assert_eq!(rides_today(&app), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_that_was_over_is_not_offered_but_finished() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.import_file(EXAMPLE_PLAN).await.unwrap();
    let session = app.calendar().latest().next.clone().unwrap();
    app.choose(RideChoice::Session(session.id)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(180)).await;
    // The app dies right after the last line of the ride, or a moment later.
    let roots = [bench.crashed(), bench.crashed()];
    app.close().await;
    let whole = fs::read(bench.ride_directory().join("journal.jsonl")).unwrap();
    for (root, is_closed) in roots.iter().zip([false, true]) {
        let rides = root.path().join("data/rides");
        let ride = fs::read_dir(rides).unwrap().last().unwrap().unwrap().path();
        fs::write(ride.join("journal.jsonl"), &whole).unwrap();
        if is_closed {
            fs::write(ride.join("state.json"), "{\"finished\": true}").unwrap();
        }
        let app = open(root, &SimTransport::new(3), clock(TODAY));
        let state = looked_through(&app).await;
        assert_eq!(state.unfinished.len(), 0);
        // Behind what was queued at the start.
        app.show_this_week().await.unwrap();
        assert_eq!(rides_today(&app), 1);
        let calendar = app.calendar().latest();
        let card = &calendar.day(TODAY).unwrap().cards[0];
        assert_eq!(card.status, CardStatus::Done, "closed: {is_closed}");
        assert!(ride.join("ride.fit").is_file());
        assert!(app.notices().latest().notices.is_empty());
        app.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_ride_that_cannot_be_closed_is_offered_at_once() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    bench.free_ride(60).await;
    // What is done with the ride cannot be written down.
    let state = bench.ride_directory().join("state.json");
    fs::remove_file(&state).unwrap();
    fs::create_dir(&state).unwrap();
    app.act(RideAction::Save);
    let end = bench.end().await;
    assert_eq!((&*end.title, end.ride), ("Ride not saved yet", None));
    assert!(end.problems[0].contains("Its recording is safe"));
    let offered = app.launched().latest().unfinished[0].clone();
    assert_eq!(
        offered.cannot_carry_on.as_deref(),
        Some("It had come to its end.")
    );
    fs::remove_dir(&state).unwrap();
    app.save_unfinished(&offered.directory).await.unwrap();
    assert!(app.launched().latest().unfinished.is_empty());
    assert_eq!(rides_today(app), 1);
    app.close().await;
}

/// Dies when it is told to, and takes the session with it.
#[derive(Default)]
struct Defect(AtomicBool);

impl SleepMeter for Defect {
    fn slept(&self) -> Duration {
        assert!(
            !self.0.swap(false, Ordering::Relaxed),
            "asked for by a test"
        );
        Duration::ZERO
    }
}

#[tokio::test(start_paused = true)]
async fn a_session_that_dies_leaves_a_ride_to_carry_on() {
    let defect = Arc::new(Defect::default());
    let meter = Arc::clone(&defect);
    let bench = Bench::with(|_, options| options.sleep = meter);
    bench.set_rider(190).await;
    bench.connect().await;
    let app = &bench.app;
    bench.free_ride(60).await;
    defect.0.store(true, Ordering::Relaxed);
    let end = bench.end().await;
    assert_eq!((&*end.title, end.ride), ("Ride not saved yet", None));
    bench.assert_trainer_is_free();
    let offered = app.launched().latest().unfinished[0].clone();
    assert_eq!(offered.cannot_carry_on, None);
    app.leave_ride();
    app.carry_on(&offered.directory, Resumption::default())
        .await
        .unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    app.act(RideAction::Save);
    assert_eq!(bench.end().await.title, "Ride saved");
    assert_eq!(rides_today(app), 1);
    app.close().await;
}

// ---- The trainer -----------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_trainer_whose_control_fails_first_becomes_the_trainer_all_the_same() {
    let bench = Bench::new();
    bench.set_rider(190).await;
    bench
        .sim
        .fail_subscriptions(TRAINER, ch::FITNESS_MACHINE_CONTROL_POINT, 3);
    // It is there before the pedals.
    bench.sim.fail_connects(PEDALS, 3);
    let app = &bench.app;
    app.search_devices();
    let mut devices = app.devices();
    let around = devices.until(|state| state.nearby.len() == 3).await;
    for device in around.unwrap().nearby.iter() {
        app.remember_device(&*device.address).await.unwrap();
    }
    seconds(1).await;
    let trainer = bench.card(TRAINER);
    assert_eq!(trainer.connection, Connection::Searching);
    assert_eq!(trainer.used_as, DeviceUse::Nothing);
    let problem = trainer.problem.unwrap();
    assert!(
        problem.contains("its resistance cannot be controlled yet"),
        "{problem}"
    );
    seconds(30).await;
    assert_eq!(bench.card(TRAINER).used_as, DeviceUse::Trainer);
    assert_eq!(bench.card(PEDALS).used_as, DeviceUse::Power);
    bench.free_ride(10).await;
    app.close().await;
}

/// The next run of the app on the same trainer.
fn next_run(bench: Bench, root: TempDir) -> Bench {
    Bench {
        app: open(&root, &bench.sim, clock(TODAY)),
        sim: bench.sim,
        root,
    }
}

/// A ride has ended while the trainer was out of reach, and then the app.
async fn left_loaded() -> Bench {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Slope(3.0)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    bench.sim.fail_connects(TRAINER, u32::MAX);
    bench.sim.drop_link(TRAINER);
    app.act(RideAction::Save);
    assert_eq!(bench.end().await.trainer, TrainerEnd::NotReleased);
    app.close().await;
    assert!(bench.sim.load().is_some());
    // No ride is unfinished: only the debt tells.
    let root = bench.crashed();
    next_run(bench, root)
}

#[tokio::test(start_paused = true)]
async fn a_trainer_left_loaded_is_freed_by_the_next_run() {
    let bench = left_loaded().await;
    assert!(bench.app.launched().latest().unfinished.is_empty());
    seconds(60).await;
    assert!(bench.sim.load().is_some());
    bench.sim.fail_connects(TRAINER, 0);
    seconds(60).await;
    bench.assert_trainer_is_free();
    assert!(bench.app.hub().debts().all().is_empty());
    assert!(bench.app.notices().latest().notices.is_empty());
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_cannot_be_freed_at_launch_is_told() {
    let bench = left_loaded().await;
    let app = &bench.app;
    for op_code in [0x01, 0x05, 0x08, 0x11] {
        let refused = ResultCode::OperationFailed;
        bench.sim.always_answer(TRAINER, op_code, refused);
    }
    bench.sim.fail_connects(TRAINER, 0);
    seconds(90).await;
    let notices = app.notices().latest();
    let notice = &notices.notices[0];
    assert!(notice.is_urgent);
    assert!(
        notice.text.contains("may still hold") && notice.text.contains("Unplug it"),
        "{}",
        notice.text
    );
    // Still owed, and the rider can ask for it.
    let offer = bench.card(TRAINER).release.unwrap();
    assert!(offer.is_advised);
    let refused = app.release_trainer(TRAINER_ADDRESS).await.unwrap_err();
    assert!(refused.to_string().contains("Unplug it"), "{refused}");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_rider_can_release_the_trainer_himself() {
    let bench = Bench::ready().await;
    // Another program loads it and goes; this one owes it nothing.
    bench.sim.fail_connects(TRAINER, 0);
    let sim = SimTransport::new(3);
    {
        let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
        let source = hub.remember(found(&hub.scan().await.unwrap().recv().await.unwrap()));
        seconds(1).await;
        let lease = hub.lease(source).await.unwrap();
        let load = Load::Power(Watts(200));
        lease.control().hold(load).await.unwrap();
        sim.fail_connects(TRAINER, u32::MAX);
        sim.drop_link(TRAINER);
        drop(lease);
        hub.close().await;
        sim.fail_connects(TRAINER, 0);
    }
    let root = bench.crashed();
    bench.app.close().await;
    let bench = next_run(Bench { sim, ..bench }, root);
    let app = &bench.app;
    let mut devices = app.devices();
    let offered = devices.until(|state| state.remembered.iter().any(|card| card.release.is_some()));
    offered.await.unwrap();
    seconds(30).await;
    assert!(bench.sim.load().is_some());
    let offer = bench.card(TRAINER).release.unwrap();
    assert_eq!(
        (&*offer.label, offer.is_advised),
        ("Release the trainer", false)
    );
    assert_eq!(bench.card(PEDALS).release, None);

    let address = TRAINER_ADDRESS.to_owned();
    let command = Command::ReleaseTrainer { address };
    let answer = app.dispatch(command.clone()).await.unwrap();
    let Answer::TrainerReleased(said) = answer else {
        panic!("{answer:?}");
    };
    assert!(said.contains("is released"), "{said}");
    bench.assert_trainer_is_free();
    // Also if it was free already; not in a ride, and not what is no trainer.
    assert!(app.dispatch(command.clone()).await.is_ok());
    let pedals = bench.card(PEDALS).address;
    assert!(app.release_trainer(pedals).await.is_err());
    bench.free_ride(30).await;
    assert_eq!(bench.card(TRAINER).release, None);
    let refused = app.dispatch(command).await.unwrap_err();
    assert!(refused.to_string().contains("The ride has the trainer"));
    assert!(matches!(*app.ride().latest(), RideStage::Riding));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn another_app_on_the_trainer_is_told_on_the_live_ride() {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Slope(3.0)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(30)).await;
    // The other app keeps it until it lets go.
    bench.sim.refuse_control(TRAINER, u32::MAX);
    bench.sim.revoke_control(TRAINER);
    seconds(1).await;
    let alerts = bench.live().alerts;
    assert_eq!(alerts[0].title, "Another app has taken the trainer");
    assert!(alerts[0].explanation.contains("on your phone"));
    bench.sim.refuse_control(TRAINER, 0);
    seconds(8).await;
    assert_eq!(bench.live().alerts[0].title, "Coach has the trainer again");
    bench.app.close().await;
}

// ---- What the rider asks for -------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn an_action_that_does_nothing_says_so() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let act = async |action| {
        let answer = app.dispatch(Command::Act { action }).await;
        answer.map_err(|error| error.to_string())
    };
    let nothing = act(RideAction::SkipStep).await.unwrap_err();
    assert_eq!(nothing, "There is no ride now.");
    app.import_file(EXAMPLE_PLAN).await.unwrap();
    let session = app.calendar().latest().next.clone().unwrap();
    app.choose(RideChoice::Session(session.id)).await.unwrap();
    app.start_ride().await.unwrap();
    let mut live = app.live_ride();
    let begun = live.until(|state| state.ride.as_ref().is_some_and(|r| r.elapsed.s > 0.0));
    begun.await.unwrap();
    let early = act(RideAction::SkipStep).await.unwrap_err();
    assert!(early.contains("after its first second"), "{early}");
    seconds(4).await;
    // Who has the answer sees the effect.
    assert_eq!(act(RideAction::SkipStep).await, Ok(Answer::Done));
    assert_eq!(bench.live().step, Some(1));
    assert_eq!(act(RideAction::Back).await, Ok(Answer::Done));
    assert_eq!(bench.live().step, Some(0));
    let left = bench.live().step_left.unwrap().s;
    assert_eq!(act(RideAction::ExtendStep(60)).await, Ok(Answer::Done));
    assert!((bench.live().step_left.unwrap().s - left - 60.0).abs() < 2.0);
    let source = bench.live().power_source_kind;
    assert_eq!(act(RideAction::SwitchPowerSource).await, Ok(Answer::Done));
    assert_ne!(bench.live().power_source_kind, source);
    assert_eq!(act(RideAction::Save).await, Ok(Answer::Done));
    bench.end().await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_short_loop_is_told_in_metres() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        common::make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.set_rider(190).await;
    bench.connect().await;
    let app = &bench.app;
    app.choose(RideChoice::Free).await.unwrap();
    let world = Place::World("round_hill".to_owned());
    app.choose_place(world).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    let ride = bench.live();
    let line = ride.place_line.unwrap();
    assert!(line.starts_with("The Round Hill · lap 1 · "), "{line}");
    let metres = (ride.lap_distance_m.unwrap() / 10.0).round() * 10.0;
    assert!(line.contains(&format!(" · {metres:.0} m · ")), "{line}");
    assert!(
        line.contains(" km/h · ") && line.ends_with(" m climbed"),
        "{line}"
    );
    app.act(RideAction::Discard);
    bench.end().await;
    // Nowhere in particular.
    bench.free_ride_in(Place::Numbers).await;
    assert_eq!(bench.live().place_line, None);
    app.close().await;
}

// ---- Without an FTP ----------------------------------------------------------------

/// A state or a part of it as the interface gets it.
fn wire(value: impl serde::Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_rider_without_an_ftp_can_ride_all_but_a_workout() {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        common::make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.connect().await;
    let app = &bench.app;
    let hill = coach_app_core::CourseChoice::MadeUp(vec![(500.0, 0.0), (800.0, 6.0)]);
    let world = Place::World("round_hill".to_owned());
    for (ride, place) in [
        (RideChoice::Free, Place::Numbers),
        (RideChoice::Slope(3.0), Place::Numbers),
        (RideChoice::Level(20.0), Place::Numbers),
        (RideChoice::Course(hill), Place::Numbers),
        (RideChoice::Free, world),
    ] {
        app.choose(ride.clone()).await.unwrap();
        app.choose_place(place.clone()).await.unwrap();
        let preparation = app.preparation().latest();
        assert!(preparation.can_start, "{ride:?}: {:?}", preparation.missing);
        let mut remarks = preparation.remarks.iter();
        assert!(
            remarks.any(|text| text.contains("no power zones and no load")),
            "{:?}",
            preparation.remarks
        );
        app.start_ride().await.unwrap();
        bench.ride_for(Duration::from_secs(60)).await;

        // Nothing of an FTP is there, and it is said why.
        let setup = wire(app.ride_setup().latest());
        assert!(setup["ride"]["ftp_w"].is_null(), "{setup}");
        assert_eq!(setup["ride"]["zone_bar"], serde_json::json!([]));
        let why = setup["ride"]["no_ftp_text"].as_str().unwrap().to_owned();
        assert!(why.contains("Your FTP is not set"), "{why}");
        let live = wire(bench.live());
        assert!(live["power_3s_w"].as_i64().unwrap() > 50);
        for field in ["power_zone", "target_zone", "needle", "target_mark"] {
            assert!(live[field].is_null(), "{field}: {live}");
        }
        assert_eq!(live["zone_times"], serde_json::json!([]));

        app.act(RideAction::Save);
        assert_eq!(bench.end().await.title, "Ride saved");
        let review = wire(app.review().latest().ride().unwrap());
        assert_eq!(review["power_zones"], serde_json::json!([]));
        let figures = &review["figures"];
        assert!(figures["average_power_w"].as_f64().unwrap() > 50.0);
        for field in ["ftp_w", "load", "intensity", "intensity_text"] {
            assert!(figures[field].is_null(), "{field}: {figures}");
        }
        let why = figures["no_ftp_text"].as_str().unwrap();
        assert!(why.contains("no zones, no intensity and no load"), "{why}");
        app.leave_ride();
    }
    let calendar = app.calendar().latest();
    let cards = &calendar.day(TODAY).unwrap().cards;
    assert_eq!(cards.len(), 5);
    assert!(cards.iter().all(|card| card.numbers.load.is_none()));
    let why = |card: &coach_app_core::calendar::CalendarCard| card.numbers.no_ftp_text.clone();
    assert!(
        cards
            .iter()
            .all(|card| why(card).unwrap().contains("no load"))
    );
    assert_eq!(app.fitness().latest().rides_without_load, 5);

    // Set later, it changes no ride that is over, even if they are all read again.
    bench.set_rider(190).await;
    app.reindex_rides().await.unwrap();
    assert_eq!(app.fitness().latest().rides_without_load, 5);
    let review = wire(app.review().latest().ride().unwrap());
    assert!(review["figures"]["load"].is_null() && review["figures"]["ftp_w"].is_null());
    // The next one has everything.
    bench.free_ride_in(Place::Numbers).await;
    let setup = wire(app.ride_setup().latest());
    assert_eq!(setup["ride"]["ftp_w"], 190);
    assert!(setup["ride"]["no_ftp_text"].is_null());
    assert!(wire(bench.live())["power_zone"].is_number());
    app.close().await;
}

/// Two rides on simulated devices are never quite the same: how many seconds pass between a
/// command and the ride hangs on the threads of the store. What is worked out from one
/// recording is the same every time, to the last digit.
#[tokio::test(start_paused = true)]
async fn the_same_recording_gives_the_same_numbers_every_time() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    bench.free_ride(300).await;
    app.act(RideAction::Save);
    bench.end().await;
    let numbers = || {
        app.calendar().latest().day(TODAY).unwrap().cards[0]
            .numbers
            .clone()
    };
    let before = numbers();
    assert!(before.load.unwrap() > 1.0 && before.no_ftp_text.is_none());
    for _ in 0..5 {
        app.reindex_rides().await.unwrap();
        assert_eq!(numbers(), before);
    }
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_without_an_ftp_is_carried_on_without_one() {
    let bench = Bench::new();
    bench.connect().await;
    bench.free_ride(60).await;
    let root = bench.crashed();
    bench.app.close().await;
    let app = open(&root, &SimTransport::new(3), clock(TODAY));
    let bench = Bench { app, ..bench };
    let app = &bench.app;
    // He has set one meanwhile: this ride began without.
    bench.set_rider(190).await;
    let mut launched = app.launched();
    let ready = launched.until(|state| {
        let on = state.unfinished[0].carrying_on.as_ref();
        on.is_some_and(|on| on.missing.is_empty())
    });
    let directory = ready.await.unwrap().unfinished[0].directory.clone();
    app.carry_on(&directory, Resumption::default())
        .await
        .unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    let setup = wire(app.ride_setup().latest());
    assert!(setup["ride"]["ftp_w"].is_null(), "{setup}");
    app.act(RideAction::Save);
    assert_eq!(bench.end().await.title, "Ride saved");
    app.close().await;
}
