//! What a rider does with the app, from one screen to the next, on simulated
//! devices and in simulated time.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::AppError;
use coach_app_core::calendar::CardStatus;
use coach_app_core::command::CarryOnFrom;
use coach_app_core::devices::Connection;
use coach_app_core::devices::DeviceUse;
use coach_app_core::library::FileImport;
use coach_app_core::prepare::{Place, RideChoice, RideKind};
use coach_app_core::ride::{Progress, RideAction, RideStage};
use coach_app_core::{App, CourseChoice};
use coach_core::model::{Change, Draft, ProfileField, ProfileValue, ProposalStatus};
use coach_core::units::Watts;
use coach_devices::transport::sim::{HEART_RATE, SimTransport, TRAINER};
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, open};

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

#[tokio::test(start_paused = true)]
async fn from_the_first_launch_to_a_session_done() {
    let bench = Bench::new();
    let app = &bench.app;
    assert!(app.calendar().latest().next.is_none());
    assert!(app.plan().latest().plans.is_empty());

    // The plan.
    let imported = app.import_file(EXAMPLE_PLAN).await.unwrap();
    let FileImport::Plan {
        plan: id,
        sessions: 81,
        ..
    } = imported
    else {
        panic!("{imported:?}");
    };
    // It is not on the calendar until it is followed.
    assert!(app.calendar().latest().next.is_none());
    common::follow_since_start(app, id);
    app.close_plan().await.unwrap();
    let next = app.calendar().latest().next.clone().unwrap();
    assert_eq!((next.date, &*next.title), (TODAY, "Sweet spot 3 × 10"));
    let plans = app.plan().latest();
    let progress = plans.plans[0].progress.clone().unwrap();
    assert_eq!((progress.week, progress.of_weeks), (3, 17));
    assert_eq!(plans.goals[0].days_to_goal, 102);

    // Without a rider and devices nothing starts, and the app says why.
    app.choose(RideChoice::Session(next.id)).await.unwrap();
    let preparation = app.preparation().latest();
    let missing = preparation.missing.join(" ");
    assert!(missing.contains("FTP is not set"), "{missing}");
    assert!(missing.contains("No trainer is remembered"), "{missing}");
    assert!(matches!(
        app.start_ride().await,
        Err(AppError::NotReady(why)) if why.len() == 2
    ));
    assert_eq!(*app.ride().latest(), RideStage::Idle);

    bench.set_rider(190).await;
    // Below what the simulated heart does at 170 W.
    let maximum = ProfileValue::MaxHeartRate(125);
    app.set_figure(maximum, None).await.unwrap();
    let preview = app.preparation().latest().ride.clone().unwrap();
    let preview = preview.workout.clone().unwrap();
    assert_eq!(preview.lines[1].target, "165–175 W");
    assert_eq!(preview.lines[1].length, "3 × 10 min");

    bench.connect().await;
    let uses: Vec<_> = app
        .devices()
        .latest()
        .remembered
        .iter()
        .map(|card| card.used_as)
        .collect();
    assert_eq!(
        uses,
        [DeviceUse::Trainer, DeviceUse::Power, DeviceUse::HeartRate]
    );
    let mut preparation = app.preparation();
    let ready = preparation.until(|state| state.can_start).await.unwrap();
    assert_eq!(ready.devices.len(), 3);

    // The ride.
    app.start_ride().await.unwrap();
    // In the middle of the first effort, after 12 min of warm-up.
    bench.ride_for(minutes(17)).await;
    let (live, setup) = (bench.live(), app.ride_setup().latest());
    let setup = setup.ride.as_ref().unwrap();
    assert_eq!(setup.title, "Sweet spot 3 × 10");
    assert_eq!((setup.strip.len(), setup.zone_bar.len()), (8, 7));
    assert_eq!(setup.steps[1], "Sweet spot 1 of 3");
    assert_eq!(live.target_w, Some(170));
    assert_eq!(live.step_target.as_deref(), Some("170 W · 89 % FTP"));
    assert_eq!(live.next_target.as_deref(), Some("5 min · 105 W"));
    assert_eq!(live.step_left.as_ref().unwrap().text, "5:00");
    assert_eq!((live.target_zone, live.power_zone), (Some(3), Some(3)));
    assert!((live.strip_position - 17.0 / 65.0).abs() < 0.01);
    let shares: f32 = live.zone_times.iter().map(|zone| zone.share).sum();
    assert!((shares - 1.0).abs() < 1e-3, "{shares}");
    assert!(live.zone_times[2].share > 0.15, "{:?}", live.zone_times);
    let trace = app.ride_trace().await.unwrap();
    assert!((600..=601).contains(&trace.power_w.len()));
    assert_eq!(trace.power_w.len(), trace.heart_rate.len());
    // Nothing else can start meanwhile, and the trainer cannot be forgotten.
    assert!(matches!(app.start_ride().await, Err(AppError::NotNow(_))));
    let trainer = app.devices().latest().remembered[0].clone();
    assert!(trainer.is_in_use);
    assert!(app.forget_device(trainer.address).await.is_err());

    let end = bench.end().await;
    assert_eq!(end.problems, [""; 0]);
    bench.assert_trainer_is_free();

    // The summary.
    let review = app.review().latest().ride().cloned().unwrap();
    assert_eq!(Some(review.id), end.ride);
    let against = review.planned.clone().unwrap();
    assert_eq!(against.verdict_text, "done as planned");
    let line = serde_json::to_value(&against).unwrap()["text"].clone();
    let load = against.planned.load.unwrap().round();
    let share = (review.figures.on_target.unwrap() * 100.0).round();
    let expected =
        format!("Planned 1 h 05, load {load} · {share} % of the efforts' time on target");
    assert_eq!(line, expected.as_str());
    assert_eq!(against.session, next.id);
    assert_eq!(against.planned.duration.unwrap().text, "1 h 05");
    assert_eq!(review.figures.duration.text, "1:05:00");
    let (done, planned) = (review.figures.load.unwrap(), against.planned.load.unwrap());
    assert!((done - planned).abs() < 3.0, "{done} {planned}");
    let efforts: Vec<_> = review
        .efforts
        .iter()
        .map(|effort| (&*effort.name, effort.is_completed))
        .collect();
    assert_eq!(
        efforts,
        [
            ("Sweet spot 1", true),
            ("Sweet spot 2", true),
            ("Sweet spot 3", true)
        ]
    );
    assert_eq!(review.efforts[0].target_w, Some((165.0, 175.0)));
    assert!(review.figures.on_target.unwrap() > 0.9);
    // 3900 s, a value for every 7.
    assert_eq!(
        (review.series.step_s, review.series.power_w.len()),
        (7, 558)
    );
    assert_eq!(review.series.target_w[150], Some(170.0));

    // What it says about the rider waits for him.
    assert_eq!(review.proposals.len(), 1);
    let proposals = app.proposals().latest();
    let proposal = &proposals.pending[0];
    assert_eq!(proposal.id, review.proposals[0]);
    assert!(
        proposal.changes[0].starts_with("Maximum heart rate 125 → 1"),
        "{:?}",
        proposal.changes
    );
    assert!(proposal.evidence[0].contains("clean signal"));
    let known = || bench.rider_value(ProfileField::MaxHeartRate);
    assert_eq!(known(), Some(ProfileValue::MaxHeartRate(125)));
    app.accept(proposal.id).await.unwrap();
    assert!(matches!(
        known(),
        Some(ProfileValue::MaxHeartRate(131..=145))
    ));
    let recent = app.proposals().latest().recent.clone();
    assert_eq!(recent[0].status, ProposalStatus::Accepted);

    // The calendar.
    let calendar = app.calendar().latest();
    let card = &calendar.day(TODAY).unwrap().cards[0];
    assert_eq!((card.status, card.ride), (CardStatus::Done, end.ride));
    assert_eq!(card.blocks.len(), 8);
    assert_eq!(card.numbers.duration.as_ref().unwrap().s, 3900.0);
    let home = common::home(app).await;
    let today = home.today.as_ref().unwrap();
    assert_eq!(today.sessions[0].status_text, "Done");
    assert_ne!(calendar.next.as_ref().map(|next| next.id), Some(next.id));
    let fitness = app.fitness().latest();
    assert_eq!(fitness.days.last().map(|day| day.load), review.figures.load);
    assert_eq!(fitness.power_curve.len(), 16);

    // Another run of the app shows the same.
    let shown = |app: &App| {
        (
            app.calendar().latest(),
            app.rider().latest(),
            app.fitness().latest(),
            app.plan().latest(),
            app.library().latest(),
        )
    };
    let before = shown(app);
    app.close().await;
    let again = open(&bench.root, &bench.sim, clock(TODAY));
    let mut launched = again.launched();
    launched.until(|state| state.is_ready).await.unwrap();
    assert_eq!(shown(&again), before);
    assert_eq!(again.devices().latest().remembered.len(), 3);
    again.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_interrupted_ride_is_carried_on_and_ends_as_one() {
    let bench = Bench::ready().await;
    common::follow_example(&bench.app).await;
    let session = bench.app.calendar().latest().next.clone().unwrap();
    bench
        .app
        .choose(RideChoice::Session(session.id))
        .await
        .unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(minutes(28)).await;

    // The app dies: the journal is copied as it is on the disk, and the trainer
    // keeps what it was told.
    let after = bench.crashed();
    let ghost = SimTransport::new(3);
    let held = {
        // Another trainer that some process has left at a power.
        let hub = coach_devices::hub::DeviceHub::new(
            std::sync::Arc::new(ghost.clone()),
            coach_devices::hub::HubOptions::default(),
        );
        let mut scan = hub.scan().await.unwrap();
        let found = coach_devices::hub::found(&scan.recv().await.unwrap());
        let source = hub.remember(found);
        tokio::time::sleep(Duration::from_millis(100)).await;
        let lease = hub.lease(source).await.unwrap();
        lease.control().set_target_power(Watts(170)).await.unwrap();
        ghost.load()
    };
    assert!(held.is_some());
    bench.app.close().await;

    let app = open(&after, &ghost, {
        let base = clock(TODAY);
        std::sync::Arc::new(move || base() + jiff::ToSpan::minutes(60))
    });
    let bench = Bench {
        app,
        sim: ghost,
        root: after,
    };
    let app = &bench.app;
    let unfinished = app.launched().latest().unfinished.clone();
    assert_eq!(unfinished.len(), 1);
    let ride = &unfinished[0];
    assert_eq!(ride.title, "Sweet spot 3 × 10");
    assert_eq!(ride.cannot_carry_on, None);
    assert_eq!(ride.ridden.time().as_secs() / 60, 28);
    assert_eq!(ride.planned.as_ref().unwrap().text, "1 h 05");
    assert_eq!((ride.efforts_done, ride.efforts_planned), (1, 3));
    assert!(
        (ride.reached - 28.0 / 65.0).abs() < 0.01,
        "{}",
        ride.reached
    );

    // What the screen says about carrying on.
    assert_eq!(
        ride.efforts_text.as_deref(),
        Some("1 of 3, the second not finished")
    );
    assert_eq!(
        ride.discard_question,
        "Discard 28 minutes of riding? This cannot be undone."
    );
    let on = ride.carrying_on.as_ref().unwrap();
    let from: Vec<CarryOnFrom> = on.places.iter().map(|place| place.from).collect();
    assert_eq!(from, [CarryOnFrom::SameSecond, CarryOnFrom::StepStart]);
    assert!(on.places[0].label.starts_with("At 28:"), "{on:?}");
    assert!(
        on.places[1]
            .text
            .starts_with("\"Sweet spot\" is ridden again"),
        "{on:?}"
    );
    // Not before the trainer is there, which the state follows.
    assert_eq!(on.missing.len(), 1, "{on:?}");
    assert!(on.missing[0].contains("is not connected yet"), "{on:?}");
    let mut launched = app.launched();
    let ready = launched.until(|state| {
        let on = state.unfinished[0].carrying_on.as_ref().unwrap();
        on.missing.is_empty()
            && on
                .devices
                .iter()
                .all(|device| device.connection == Some(Connection::Connected))
    });
    let ready = tokio::time::timeout(Duration::from_secs(60), ready).await;
    assert!(ready.is_ok());

    // Without being asked, the app frees the trainer.
    tokio::time::sleep(Duration::from_secs(5)).await;
    bench.assert_trainer_is_free();
    assert_eq!(app.notices().latest().notices.len(), 0);

    // As an interface does it: with what the first offer has ready.
    let offers = app.launched().latest().unfinished[0].offers.clone();
    assert!(offers.iter().all(|offer| offer.refused_text.is_none()));
    assert_eq!(offers.len(), 4);
    let command = offers[0].command.clone().unwrap();
    let command = serde_json::from_value(command.into()).unwrap();
    app.dispatch(command).await.unwrap();
    assert!(app.launched().latest().unfinished.is_empty());
    tokio::time::sleep(Duration::from_secs(5)).await;
    // Pedalling is enough.
    assert_eq!(bench.live().progress, Progress::Riding);
    bench.ride_for(minutes(30)).await;
    let end = bench.end().await;
    assert_eq!(end.problems, [""; 0]);

    let review = app.review().latest().ride().cloned().unwrap();
    assert_eq!(review.figures.duration.text, "1:05:00");
    let elapsed = &review.figures.elapsed;
    assert!(elapsed.time() > minutes(70), "{elapsed:?}");
    assert_eq!(review.efforts.iter().filter(|e| e.is_completed).count(), 3);
    let calendar = app.calendar().latest();
    let cards = &calendar.day(TODAY).unwrap().cards;
    assert_eq!(cards.len(), 1);
    assert_eq!(
        (cards[0].status, cards[0].ride),
        (CardStatus::Done, end.ride)
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_interrupted_ride_is_saved_or_discarded() {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(minutes(3)).await;
    let copies = [(); 2].map(|()| bench.crashed());
    bench.app.close().await;

    let app = open(&copies[0], &SimTransport::new(3), clock(TODAY));
    let ride = app.launched().latest().unfinished[0].clone();
    assert_eq!((&*ride.title, ride.efforts_planned), ("Free ride", 0));
    assert_eq!(ride.efforts_text, None);
    // There is no step to begin again.
    assert_eq!(ride.carrying_on.as_ref().unwrap().places.len(), 1);
    // The same as offers, ready to be sent: without devices it cannot go on yet.
    let told: Vec<_> = ride.offers.iter().map(|offer| &*offer.label).collect();
    assert_eq!(
        told,
        ["Carry on where it stopped", "Save ride", "Discard ride"]
    );
    let carry_on = &ride.offers[0];
    let missing = ride.carrying_on.as_ref().unwrap().missing.join(" ");
    assert_eq!(carry_on.refused_text.as_ref(), Some(&missing));
    assert!(carry_on.is_advised && !missing.is_empty());
    let question = ride.offers[2].confirm_text.as_ref();
    assert_eq!(question, Some(&ride.discard_question));
    let id = app.save_unfinished(&ride.directory).await.unwrap();
    assert!(app.launched().latest().unfinished.is_empty());
    let calendar = app.calendar().latest();
    let card = &calendar.day(TODAY).unwrap().cards[0];
    assert_eq!((card.status, card.ride), (CardStatus::Unplanned, Some(id)));
    // Decided on.
    assert!(app.discard_unfinished(&ride.directory).await.is_err());
    app.close().await;

    let app = open(&copies[1], &SimTransport::new(3), clock(TODAY));
    app.discard_unfinished(&ride.directory).await.unwrap();
    assert!(app.launched().latest().unfinished.is_empty());
    let rides = app.store().data_dir().rides();
    assert_eq!(std::fs::read_dir(rides).unwrap().count(), 0);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_free_ride_is_changed_as_it_goes() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(1)).await;
    app.act(RideAction::Harder(20));
    tokio::time::sleep(Duration::from_secs(10)).await;
    let live = bench.live();
    assert!(live.remaining.is_none() && live.adherence.is_none());
    assert!(live.needle.is_some() && live.target_mark.is_none());
    assert_eq!(live.resistance.as_deref(), Some("2.0 %"));
    app.act(RideAction::Save);
    let end = bench.end().await;
    let review = app.review().latest().ride().cloned().unwrap();
    assert_eq!(Some(review.id), end.ride);
    assert!(review.planned.is_none() && review.efforts.is_empty());
    assert!(review.figures.distance_m.unwrap() > 400.0);
    bench.assert_trainer_is_free();
    app.leave_ride();
    assert_eq!(*app.ride().latest(), RideStage::Idle);

    // One that the rider does not want to keep leaves nothing.
    let rides = || {
        std::fs::read_dir(app.store().data_dir().rides())
            .unwrap()
            .count()
    };
    assert_eq!(rides(), 1);
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(1)).await;
    app.act(RideAction::Discard);
    assert_eq!(bench.end().await.ride, None);
    assert_eq!(rides(), 1);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_course_is_ridden_with_and_without_a_workout() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let hill = CourseChoice::MadeUp(vec![(300.0, 0.0), (1500.0, 6.0), (4000.0, 0.0)]);
    app.choose(RideChoice::Course(hill.clone())).await.unwrap();
    let preparation = app.preparation().latest();
    assert_eq!(preparation.ride.as_ref().unwrap().kind, RideKind::Course);
    assert!((preparation.course.as_ref().unwrap().ascent_m - 89.8).abs() < 0.5);
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(2)).await;
    let live = bench.live();
    assert!((0.05..0.5).contains(&live.course_position.unwrap()));
    assert_eq!(live.ahead[0].gradient_percent.round(), 6.0);
    assert_eq!(live.gradient_percent.map(f32::round), Some(6.0));
    let setup = app.ride_setup().latest();
    assert_eq!(
        setup
            .ride
            .as_ref()
            .unwrap()
            .course
            .as_ref()
            .unwrap()
            .slices
            .len(),
        200
    );
    assert!(bench.sim.load().is_some());
    app.act(RideAction::Save);
    bench.end().await;
    let review = app.review().latest().ride().cloned().unwrap();
    assert!(review.figures.ascent_m.unwrap() > 5.0);
    assert!(review.series.altitude_m.iter().flatten().count() > 100);

    // Along it a workout keeps its targets.
    common::follow_example(app).await;
    let workout = app.library().latest();
    let easy = workout
        .workouts
        .iter()
        .find(|w| w.code.as_deref() == Some("SS1"));
    app.choose(RideChoice::Workout(easy.unwrap().id))
        .await
        .unwrap();
    app.choose_place(Place::Course(hill)).await.unwrap();
    app.choose_intensity(110).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(12)).await;
    let live = bench.live();
    assert_eq!(live.target_w, Some(187));
    assert!(live.course_position.is_some());
    app.act(RideAction::Save);
    bench.end().await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_power_matching_test_is_taken_in_chosen_and_started() {
    const TEST: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/plans/power-matching-test.json"
    );
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.import_file(TEST).await.unwrap();
    let library = app.library().latest();
    // On its own: it makes no plan beside the rider's.
    let found = library.workouts.iter().find(|w| w.plan.is_none());
    let found = found.unwrap();
    assert_eq!(found.name, "Power matching test");
    app.choose(RideChoice::Workout(found.id)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(6)).await;
    // In the second step, whatever the FTP.
    assert_eq!(bench.live().target_w, Some(150));
    app.act(RideAction::Save);
    bench.end().await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_start_that_fails_leaves_everything_as_it_was() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Free).await.unwrap();
    // Everything looks ready, but no file can be made.
    let rides = app.store().data_dir().rides();
    std::fs::create_dir_all(rides.parent().unwrap()).unwrap();
    std::fs::write(&rides, "in the way").unwrap();
    assert!(matches!(app.start_ride().await, Err(AppError::Start(_))));
    assert_eq!(*app.ride().latest(), RideStage::Idle);
    assert!(app.preparation().latest().failure.is_some());
    tokio::time::sleep(Duration::from_secs(1)).await;
    bench.assert_trainer_is_free();
    for name in [TRAINER, HEART_RATE] {
        assert!(bench.sim.is_connected(name));
    }
    std::fs::remove_file(rides).unwrap();
    app.start_ride().await.unwrap();
    assert!(app.preparation().latest().failure.is_none());
    bench.ride_for(minutes(1)).await;
    // Closing the app in the middle saves the ride.
    app.close().await;
    assert_eq!(bench.sim.load(), None);
    let store = coach_store::Store::open(app.store().data_dir().clone()).unwrap();
    let rides = store.read(|reader| reader.all::<coach_core::model::Ride>());
    assert_eq!(rides.unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn an_ftp_test_ends_when_the_legs_do_and_proposes_its_result() {
    use coach_app_core::ftp_test::FtpProtocol;
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::FtpTest(FtpProtocol::Ramp))
        .await
        .unwrap();
    let ride = app.preparation().latest().ride.clone().unwrap();
    assert_eq!(ride.kind, RideKind::FtpTest(FtpProtocol::Ramp));
    app.start_ride().await.unwrap();
    // 5 min of warm-up and 15 steps: the last is 46 + 15 × 6 = 136 % of 190 W.
    bench.ride_for(minutes(20)).await;
    bench.sim.set_cadence(0.0);
    tokio::time::sleep(Duration::from_secs(10)).await;
    let live = bench.live();
    assert_eq!(live.step_name.as_deref(), Some("Cool-down"));
    assert_eq!(live.progress, Progress::PausedNotPedalling);
    let why = live.standstill.clone().unwrap();
    assert_eq!(
        (live.is_paused, &*why.title, &*why.explanation),
        (true, "Paused", "You stopped pedalling. Pedal to carry on.")
    );
    // Who stands still is not told that he is under his target.
    assert!(live.target_w.is_some() && live.adherence_text.is_none());
    assert_eq!(live.power_source_text, "Pedals");
    bench.sim.set_cadence(85.0);
    let end = bench.end().await;
    assert!(end.ride.is_some());
    assert_eq!((&*end.title, &end.trainer_warning), ("Test saved", &None));
    let review = app.review().latest().ride().cloned().unwrap();
    let test = review.test.clone().unwrap();
    // 75 % of 258 W is 194 W; the first seconds of a step lag behind.
    assert!((188..=196).contains(&test.ftp_w), "{test:?}");
    let proposals = app.proposals().latest();
    let proposal = &proposals.pending[0];
    assert_eq!(proposal.changes, [format!("FTP 190 → {} W", test.ftp_w)]);
    assert_eq!(proposal.examples[2].now_w, 190);
    assert_eq!(proposal.examples[2].then_w, test.ftp_w);
    app.decline(proposal.id, "Bad legs").await.unwrap();
    assert_eq!(
        bench.rider_value(ProfileField::Ftp),
        Some(ProfileValue::Ftp(190))
    );
    assert_eq!(app.proposals().latest().recent[0].answer, "Bad legs");

    // It is among the rider's tests, with what he said to it.
    let known = app.rider().latest().past_tests.clone();
    assert_eq!(known.len(), 1);
    let past = &known[0];
    assert_eq!(
        (Some(past.ride), past.protocol),
        (end.ride, FtpProtocol::Ramp)
    );
    assert_eq!((&*past.day, &*past.name), ("Tue 22 Dec 2026", "Ramp test"));
    assert_eq!(past.result.as_ref(), Some(&test));
    assert_eq!(past.proposed.as_ref(), proposal.changes.first());
    let told = format!("{}, declined", proposal.changes[0]);
    assert_eq!(past.ftp_text.as_ref(), Some(&told));
    assert_eq!(
        (&*past.outcome, &*past.answer),
        ("Declined. Nothing changed.", "Bad legs")
    );

    // One that was given up in the warm-up says nothing, and is known all the same.
    app.choose(RideChoice::FtpTest(FtpProtocol::Ramp))
        .await
        .unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(2)).await;
    app.act(RideAction::Save);
    let short = bench.end().await.ride.unwrap();
    // An ordinary ride is none.
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(1)).await;
    app.act(RideAction::Save);
    bench.end().await;
    let both = app.rider().latest().past_tests.clone();
    assert_eq!(both.len(), 2);
    assert_eq!((both[0].ride, &both[0].result), (short, &None));
    assert_eq!(both[0].outcome, "Not ridden far enough to say anything.");
    assert_eq!(both[0].ftp_text, None);
    assert_eq!(both[1], known[0]);

    // Another run of the app finds them again; a ride that is deleted is gone.
    app.close().await;
    let app = open(&bench.root, &bench.sim, clock(TODAY));
    let mut rider = app.rider();
    let found = rider.until(|state| state.past_tests.len() == 2);
    let found = tokio::time::timeout(Duration::from_secs(60), found).await;
    assert_eq!(found.unwrap().unwrap().past_tests, both);
    app.delete_ride(short).await.unwrap();
    assert_eq!(app.rider().latest().past_tests, known);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_test_that_is_planned_is_ridden_by_the_protocol_he_chooses() {
    use coach_app_core::ftp_test::FtpProtocol;
    use coach_app_core::review::PlanVerdict;
    use coach_core::model::settings::{FTP_TEST, SettingValue};
    use coach_core::model::{PlannedSession, PlannedTest};
    let bench = Bench::ready().await;
    let app = &bench.app;
    let session = PlannedSession {
        test: Some(PlannedTest::Ftp),
        ..PlannedSession::new(TODAY, "FTP test")
    };
    let draft = Draft {
        changes: vec![Change::CreateSession(session)],
        reason: "Four weeks have gone by.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let made = app.propose_as_coach(draft).await.unwrap().id;
    app.accept(made).await.unwrap();
    let card = || {
        let calendar = app.calendar().latest();
        let cards = &calendar.day(TODAY).unwrap().cards;
        let card = cards.iter().find(|card| card.title == "FTP test");
        card.unwrap().clone()
    };
    let length = || card().numbers.duration.unwrap().time().as_secs() / 60;
    let choose = |protocol: &str| {
        let value = SettingValue::Text(protocol.to_owned());
        app.set_setting(FTP_TEST.spec.key, value)
    };
    let id = card().session.unwrap();
    assert_eq!(app.rider().latest().next_test.as_ref().unwrap().session, id);

    // The ramp unless he says otherwise. The other one is 71 min long.
    assert_eq!(length(), 35);
    choose("twenty_minutes").await.unwrap();
    assert_eq!(length(), 71);
    app.choose(RideChoice::Session(id)).await.unwrap();
    let preparation = app.preparation().latest();
    let ride = preparation.ride.as_ref().unwrap();
    assert_eq!(ride.kind, RideKind::FtpTest(FtpProtocol::TwentyMinutes));
    assert!(preparation.can_start, "{:?}", preparation.missing);
    choose("ramp").await.unwrap();
    let preparation = app.preparation().latest();
    assert!(preparation.can_start, "{:?}", preparation.missing);
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(20)).await;
    bench.sim.set_cadence(0.0);
    tokio::time::sleep(Duration::from_secs(10)).await;
    bench.sim.set_cadence(85.0);
    let ride = bench.end().await.ride.unwrap();

    // It fulfils the session, though it ended long before all its steps were ridden.
    let review = app.review().latest().ride().cloned().unwrap();
    assert!(review.test.is_some());
    let planned = review.planned.as_ref().unwrap();
    assert_eq!(
        (planned.session, planned.verdict),
        (id, PlanVerdict::AsPlanned)
    );
    // What was ridden stays what it was, whatever he chooses for the next one.
    choose("twenty_minutes").await.unwrap();
    let card = card();
    assert_eq!(card.ride, Some(ride));
    let was = card.planned.unwrap().duration.unwrap();
    assert_eq!(was.time().as_secs() / 60, 35);
    app.close().await;
}

const RIDDEN: &str = "That would take away, move or change the session that is being ridden: \
                      finish or discard the ride first.";

fn one_change(change: Change) -> Draft {
    Draft {
        changes: vec![change],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

/// While one of its sessions is being ridden a plan is not stopped, rewritten or removed,
/// by the rider or by what the coach proposed: the ride keeps its session. Another plan is
/// nobody's business.
#[tokio::test(start_paused = true)]
async fn a_plan_is_left_on_the_calendar_while_its_session_is_ridden() {
    let bench = Bench::new();
    let app = &bench.app;
    let plan = common::follow_example(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    let other = app.duplicate_plan(plan, None).await.unwrap();
    app.store()
        .write(|writer| writer.follow_from(other, common::EXAMPLE_START, 1, common::EXAMPLE_START))
        .unwrap();
    let stop = Change::StopPlan {
        id: plan,
        revision: None,
    };
    let proposal = app.propose_as_coach(one_change(stop)).await.unwrap().id;
    bench.set_rider(190).await;
    bench.connect().await;
    app.choose(RideChoice::Session(next.id)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(2)).await;

    for refused in [
        app.stop_plan(plan).await,
        app.delete_plan(plan).await,
        app.accept(proposal).await,
    ] {
        assert_eq!(refused.unwrap_err().to_string(), RIDDEN);
    }
    let card = app.proposals().latest().find(proposal).unwrap().clone();
    assert_eq!(card.status, ProposalStatus::Pending);
    assert!(card.warnings.iter().any(|text| text == RIDDEN), "{card:?}");
    assert_eq!(card.offers[0].refused_text.as_deref(), Some(RIDDEN));
    app.stop_plan(other).await.unwrap();

    let end = bench.end().await;
    let ride = end.ride.unwrap();
    let entries = app.store().read(|r| r.sessions_of(plan)).unwrap();
    assert!(
        entries.iter().any(|entry| entry.data.ride == Some(ride)),
        "the ride lost its session: {entries:?}"
    );
    // The ride is over: nothing stands in the way, though the proposal is now an old one.
    let mut proposals = app.proposals();
    let free = proposals.until(|state| {
        let card = state.find(proposal);
        card.is_some_and(|card| card.offers[0].refused_text.is_none())
    });
    free.await.unwrap();
    app.stop_plan(plan).await.unwrap();
    app.close().await;
}

/// So it is after a crash, while the ride can be carried on; discarded, it is out of the way.
#[tokio::test(start_paused = true)]
async fn a_plan_waits_for_an_interrupted_ride_of_its_session() {
    let bench = Bench::new();
    let app = &bench.app;
    let plan = common::follow_example(app).await;
    let next = app.calendar().latest().next.clone().unwrap();
    bench.set_rider(190).await;
    bench.connect().await;
    app.choose(RideChoice::Session(next.id)).await.unwrap();
    let mut preparation = app.preparation();
    preparation.until(|state| state.can_start).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(minutes(2)).await;
    let after = bench.crashed();

    let app = open(&after, &SimTransport::new(3), clock(TODAY));
    let ride = app.launched().latest().unfinished[0].clone();
    assert_eq!(ride.cannot_carry_on, None);
    let refused = app.stop_plan(plan).await.unwrap_err();
    assert_eq!(refused.to_string(), RIDDEN);
    app.discard_unfinished(&ride.directory).await.unwrap();
    app.stop_plan(plan).await.unwrap();
    app.close().await;
}
