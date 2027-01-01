//! Each area by itself: its commands, and what its state shows afterwards.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::os::unix::fs::PermissionsExt as _;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use coach_app_core::calendar::CardStatus;
use coach_app_core::command::Failure;
use coach_app_core::devices::{Connection, DeviceUse, DevicesState, LiveValue, SearchState};
use coach_app_core::ftp_test::FtpProtocol;
use coach_app_core::library::{FileImport, LibraryFilter};
use coach_app_core::offer::{Action, Offer};
use coach_app_core::prepare::{Place, PowerSource, RideChoice, RideKind};
use coach_app_core::preview::WorkoutPreview;
use coach_app_core::proposals::ChangeLine;
use coach_app_core::review::{Annotation, PlanVerdict, Publication, ReviewState, Transfer};
use coach_app_core::ride::{RideAction, RideStage, TrainerEnd};
use coach_app_core::settings::Zoom;
use coach_app_core::{App, AppError, CourseChoice, DataDir, DeviceSource, Options};
use coach_core::metrics::PowerZones;
use coach_core::model::settings::{COACH_FREEDOM, SettingValue, ZOOM};
use coach_core::model::{
    Bike, Change, Device, DeviceRole, Draft, EntityLink, HeartRateZones, Id, LogEntry, Plan,
    PlannedSession, ProfileEntry, ProfileField, ProfileValue, ProposalStatus, Ride, Source,
    ZoneBasis,
};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::transport::sim::{HEART_RATE, PEDALS, TRAINER};
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, open};
use jiff::civil::date;
use serde_json::{Value, json};

/// A bench with the example plan and a rider, without devices.
async fn planned() -> Bench {
    let bench = Bench::new();
    bench.set_rider(190).await;
    common::follow_example(&bench.app).await;
    bench
}

/// A bench with one short ride, and the ride.
async fn ridden() -> (Bench, Id<Ride>) {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    bench.app.act(RideAction::Save);
    let ride = bench.end().await.ride.unwrap();
    (bench, ride)
}

fn uses(state: &DevicesState) -> Vec<DeviceUse> {
    state.remembered.iter().map(|card| card.used_as).collect()
}

#[tokio::test(start_paused = true)]
async fn devices_are_used_named_and_forgotten() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let mut readings = app.readings();
    let measured = readings
        .until(|state| state.devices.len() == 3)
        .await
        .unwrap();
    let mut devices = app.devices();
    let state = devices
        .until(|state| {
            state
                .remembered
                .iter()
                .all(|card| card.battery_percent.is_some() || card.kind == "Trainer")
        })
        .await
        .unwrap();
    let [trainer, pedals, strap] = &*state.remembered else {
        panic!("{state:?}");
    };
    assert_eq!((&*trainer.kind, &*pedals.kind), ("Trainer", "Power meter"));
    assert!(matches!(
        measured.of(&pedals.address),
        Some(LiveValue::Power(_))
    ));
    assert!(matches!(
        measured.of(&strap.address),
        Some(LiveValue::HeartRate(_))
    ));
    assert!(measured.devices[1].text.ends_with(" W"));
    assert_eq!(pedals.battery_percent, Some(87));
    // Nobody is told of a battery that will last.
    let shown = serde_json::to_value(&*state).unwrap();
    assert_eq!(shown["remembered"][1]["battery_low_text"], Value::Null);
    let preparation = serde_json::to_value(app.preparation().latest()).unwrap();
    for device in preparation["devices"].as_array().unwrap() {
        assert_eq!(device["battery_low_text"], Value::Null);
        assert!(
            !device["text"].as_str().unwrap().contains("battery"),
            "{device}"
        );
    }
    assert!(!strap.possible_uses.contains(&DeviceUse::Trainer));

    // Only the readings change from second to second.
    let (slow, fast) = (devices.revision(), readings.revision());
    tokio::time::sleep(Duration::from_secs(20)).await;
    assert_eq!(devices.revision(), slow);
    let more = readings.revision() - fast;
    assert!((10..=21).contains(&more), "{more}");

    // A use belongs to one device.
    app.use_device(&*trainer.address, DeviceUse::Power)
        .await
        .unwrap();
    assert_eq!(
        uses(&app.devices().latest()),
        [DeviceUse::Power, DeviceUse::Nothing, DeviceUse::HeartRate]
    );
    assert!(
        app.use_device(&*strap.address, DeviceUse::Power)
            .await
            .is_err()
    );
    let label = Some("My strap".to_owned());
    app.name_device(&*strap.address, label).await.unwrap();
    app.forget_device(&*pedals.address).await.unwrap();
    let state = app.devices().latest();
    assert_eq!(state.remembered.len(), 2);
    assert_eq!(state.remembered[1].name, "My strap");
    let status = &state.status[1];
    assert_eq!(status.role, DeviceRole::PowerReference);
    assert_eq!(status.device.as_deref(), Some("SIM Trainer"));

    // One that drops out is told, and why nothing came of trying again.
    bench.sim.fail_connects(HEART_RATE, 3);
    bench.sim.drop_link(HEART_RATE);
    let lost = devices
        .until(|state| {
            state
                .remembered
                .get(1)
                .is_some_and(|card| card.connection == Connection::Lost && card.problem.is_some())
        })
        .await;
    assert!(lost.is_some());
    app.close().await;

    let again = open(&bench.root, &bench.sim, clock(TODAY));
    let state = again.devices().latest();
    assert_eq!(state.remembered.len(), 2);
    assert_eq!(state.remembered[1].name, "My strap");
    assert_eq!(uses(&state), [DeviceUse::Power, DeviceUse::HeartRate]);
    again.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_strap_that_waits_to_be_paired_is_told_once_and_steadily() {
    let bench = Bench::ready().await;
    let strap = || {
        let state = bench.app.devices().latest();
        let mut cards = state.remembered.iter();
        cards.find(|card| card.name == HEART_RATE).cloned().unwrap()
    };
    let second = Duration::from_secs(1);
    bench
        .sim
        .require_pairing(HEART_RATE, Duration::from_secs(17));
    bench.sim.drop_link(HEART_RATE);
    tokio::time::sleep(second * 10).await;
    for passed in 0..500 {
        let card = strap();
        assert_eq!(card.connection, Connection::Silent, "after {passed} s");
        let why = card.problem_text.unwrap();
        assert!(why.contains("but no heart rate"), "{why}");
        assert!(why.contains("pairing request"), "{why}");
        tokio::time::sleep(second).await;
    }
    // Whoever prepares a ride or opens the page of the devices is waiting for them.
    let tries = || bench.sim.connections(HEART_RATE);
    while bench.sim.is_connected(HEART_RATE) {
        tokio::time::sleep(second).await;
    }
    let before = tries();
    bench.app.choose(RideChoice::Free).await.unwrap();
    tokio::time::sleep(second).await;
    assert_eq!(tries(), before + 1);
    tokio::time::sleep(second * 20).await;
    assert!(!bench.sim.is_connected(HEART_RATE));
    bench.sim.pair(HEART_RATE);
    bench.app.search_devices().await.unwrap();
    tokio::time::sleep(second * 2).await;
    let card = strap();
    assert_eq!(card.connection, Connection::Connected);
    assert_eq!(card.problem_text, None);
    bench.app.close().await;
}

#[tokio::test(start_paused = true)]
async fn sessions_are_moved_skipped_and_restored() {
    let bench = planned().await;
    let app = &bench.app;
    let calendar = app.calendar().latest();
    assert_eq!(calendar.weeks.len(), 5);
    assert_eq!(calendar.weeks[0].monday, date(2026, 12, 14));
    let missed = &calendar.day(date(2026, 12, 15)).unwrap().cards[0];
    assert_eq!(missed.status, CardStatus::Missed);
    assert_eq!(calendar.day(date(2027, 1, 1)).unwrap().label, "1 Jan");
    // An hour, three times an hour and a quarter or so, and the long ride.
    let whole_week = calendar.weeks[1].totals.planned_time.s;
    assert!(calendar.weeks[1].totals.planned_load > 150.0);
    let next = calendar.next.clone().unwrap();
    assert_eq!((&*next.day, next.date), ("Tue 22 Dec", TODAY));
    let session = next.id;

    let friday = date(2026, 12, 25);
    app.move_session(session, friday).await.unwrap();
    let calendar = app.calendar().latest();
    assert!(calendar.day(TODAY).unwrap().cards.is_empty());
    let card = &calendar.day(friday).unwrap().cards[0];
    assert_eq!(
        (card.session, card.moved_from),
        (Some(session), Some(TODAY))
    );
    assert_eq!(calendar.next.as_ref().unwrap().date, date(2026, 12, 23));

    let status = |app: &App| app.calendar().latest().day(friday).unwrap().cards[0].status;
    app.skip_session(session).await.unwrap();
    assert_eq!(status(app), CardStatus::Skipped);
    let less = app.calendar().latest().weeks[1].totals.planned_time.s;
    assert_eq!(whole_week - less, 3900.0);
    app.restore_session(session).await.unwrap();
    assert_eq!(status(app), CardStatus::Planned);
    app.delete_session(session).await.unwrap();
    assert!(
        app.calendar()
            .latest()
            .day(friday)
            .unwrap()
            .cards
            .is_empty()
    );
    assert!(app.move_session(session, TODAY).await.is_err());

    app.show_month(date(2027, 3, 31)).await.unwrap();
    let calendar = app.calendar().latest();
    assert_eq!(calendar.weeks.len(), 6);
    assert_eq!(calendar.weeks[0].monday, date(2027, 3, 1));
    app.show_this_week().await.unwrap();
    assert_eq!(app.calendar().latest().weeks.len(), 5);
    let weeks = app
        .weeks_between(date(2026, 12, 8), date(2026, 12, 20))
        .await;
    assert_eq!(weeks.unwrap().len(), 2);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn files_of_every_kind_are_taken_in() {
    let bench = planned().await;
    let app = &bench.app;
    let zwo = r#"<workout_file><name>Tempo blocks</name><tags><tag name="tempo"/></tags>
        <workout><SteadyState Duration="600" Power="0.8"/></workout></workout_file>"#;
    let imported = app.import("tempo.zwo", zwo.into()).await.unwrap();
    let FileImport::Workout { workout, .. } = imported else {
        panic!("{imported:?}");
    };
    let library = app.library().latest();
    let card = library.workout(workout).unwrap();
    assert_eq!((&*card.name, card.source), ("Tempo blocks", Source::Import));
    assert_eq!(card.preview.lines[0].target, "152 W");
    assert_eq!(library.workouts.len(), 14);

    let filter = |text: &str, tag: Option<&str>| LibraryFilter {
        text: text.to_owned(),
        tag: tag.map(str::to_owned),
        source: None,
    };
    let count = |filter: LibraryFilter| library.filtered(&filter).count();
    assert_eq!(count(filter("", Some("sweet spot"))), 3);
    assert_eq!(count(filter("ss1", None)), 1);
    assert_eq!(count(filter("tempo", None)), 2);
    assert!(library.tags.contains(&"climbing".to_owned()));

    let gpx = r#"<gpx version="1.1"><trk><name>Up</name><trkseg>
        <trkpt lat="50.80" lon="3.60"><ele>20</ele></trkpt>
        <trkpt lat="50.81" lon="3.60"><ele>50</ele></trkpt>
        <trkpt lat="50.82" lon="3.60"><ele>90</ele></trkpt></trkseg></trk></gpx>"#;
    let imported = app.import("up.gpx", gpx.into()).await.unwrap();
    let FileImport::Course { course, .. } = imported else {
        panic!("{imported:?}");
    };
    assert_eq!(app.library().latest().courses[0].data.name, "Up");
    let place = Place::Course(CourseChoice::Library(course));
    app.choose_place(place).await.unwrap();
    app.choose(RideChoice::Workout(workout)).await.unwrap();
    let preparation = app.preparation().latest();
    let view = preparation.course.clone().unwrap();
    assert!((view.length_m - 2224.0).abs() < 5.0, "{}", view.length_m);
    assert_eq!(view.map.len(), 401);
    app.delete_course(course).await.unwrap();
    app.choose_place(Place::Numbers).await.unwrap();
    assert!(app.library().latest().courses.is_empty());

    // What is wrong is told with its place.
    let wrong = r#"{"format": "coach-workout", "version": 1, "name": "x", "steps": [
        {"duration_s": 600, "target": {"type": "steady", "value": 900, "unit": "percent_ftp"}}]}"#;
    let error = app
        .import("x.json", wrong.into())
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(error, "x.json cannot be imported: step 1 is not right.");
    // Whoever checks a workout gets every place.
    let failure = Failure::from(&app.check_workout(wrong).await.unwrap_err());
    assert!(
        failure.details[0].starts_with("steps[0].target"),
        "{:?}",
        failure.details
    );
    let right = wrong.replace("900", "100");
    let check = app.check_workout(right).await.unwrap();
    assert_eq!(check.preview.load.map(f64::round), Some(17.0));
    assert!(app.import("notes.txt", b"hello".to_vec()).await.is_err());
    assert!(app.import_file("/nowhere/at/all").await.is_err());

    let monday = date(2026, 12, 28);
    let session = app.schedule(workout, monday).await.unwrap();
    let calendar = app.calendar().latest();
    assert_eq!(
        calendar.day(monday).unwrap().cards[0].session,
        Some(session)
    );
    app.delete_workout(workout).await.unwrap();
    // The session has its own copy; what was chosen is gone.
    let session = app.planned_session(session).await.unwrap();
    assert!(session.data.workout.is_some());
    assert_eq!(app.preparation().latest().ride, None);
    app.close().await;
}

/// What is asked before this ride is deleted.
async fn delete_question(app: &App, ride: Id<Ride>) -> String {
    app.open_ride(ride).await.unwrap();
    let review = app.review().latest().ride().cloned().unwrap();
    let delete = review
        .offers
        .iter()
        .find(|one| one.action == Action::Delete);
    let question = delete.unwrap().confirm_text.clone().unwrap();
    app.close_ride().await.unwrap();
    question
}

#[tokio::test(start_paused = true)]
async fn a_ride_of_another_recorder_is_taken_in_and_can_fulfil_a_session() {
    // A FIT file as any recorder makes one: our own.
    let (bench, ride) = ridden().await;
    let file = bench.app.fit_file(ride).await.unwrap();
    let bytes = std::fs::read(file).unwrap();
    bench.app.close().await;

    let bench = planned().await;
    let app = &bench.app;
    let imported = app.import("bryton.fit", bytes.clone()).await.unwrap();
    let FileImport::Ride {
        ride,
        is_known: false,
        ..
    } = imported
    else {
        panic!("{imported:?}");
    };
    let again = app.import("bryton.fit", bytes).await.unwrap();
    assert_eq!(
        again,
        FileImport::Ride {
            ride,
            is_known: true,
            text: "You already have that ride.".to_owned(),
        }
    );
    let calendar = app.calendar().latest();
    let cards = &calendar.day(TODAY).unwrap().cards;
    assert_eq!(cards.len(), 2);
    assert!(cards[1].is_imported && cards[1].status == CardStatus::Unplanned);
    // It was for tomorrow's session, which moves to the day it was done.
    let tomorrow = date(2026, 12, 23);
    let session = calendar.day(tomorrow).unwrap().cards[0].session.unwrap();
    app.fulfil_session(session, ride).await.unwrap();
    let calendar = app.calendar().latest();
    let cards = &calendar.day(TODAY).unwrap().cards;
    let done = cards.iter().find(|card| card.ride == Some(ride)).unwrap();
    assert_eq!(
        (done.status, done.moved_from),
        (CardStatus::Done, Some(tomorrow))
    );
    assert!(app.move_session(session, date(2026, 12, 30)).await.is_err());
    // Deleting it would give the session back, and the question says so.
    let question = delete_question(app, ride).await;
    assert!(
        question.ends_with("for good?\nIts session is to do again."),
        "{question}"
    );
    let review = app.ride_review(ride, 50).await.unwrap();
    assert!(review.is_imported && review.series.power_w.len() <= 50);
    assert_eq!(*app.review().latest(), ReviewState::Closed);
    app.close().await;
}

/// A ride of a session: the question says what the calendar will show once it is gone.
#[tokio::test(start_paused = true)]
async fn the_question_before_deleting_tells_a_past_day_s_session_from_one_to_come() {
    let (bench, ride) = ridden().await;
    let file = bench.app.fit_file(ride).await.unwrap();
    let bytes = std::fs::read(file).unwrap();
    bench.app.close().await;

    for (day, says, becomes) in [
        (
            date(2026, 12, 21),
            "Its session will show as missed.",
            CardStatus::Missed,
        ),
        (TODAY, "Its session is to do again.", CardStatus::Planned),
    ] {
        let bench = planned().await;
        let app = &bench.app;
        let imported = app.import("bryton.fit", bytes.clone()).await.unwrap();
        let FileImport::Ride { ride, .. } = imported else {
            panic!("{imported:?}");
        };
        let session = app
            .store()
            .write(|writer| writer.insert(Source::User, PlannedSession::new(day, "Own")))
            .unwrap()
            .id;
        app.fulfil_session(session, ride).await.unwrap();
        let question = delete_question(app, ride).await;
        assert!(question.ends_with(says), "{question}");
        app.delete_ride(ride).await.unwrap();
        let calendar = app.calendar().latest();
        let cards = || calendar.weeks.iter().flat_map(|week| &week.days);
        let mut cards = cards().flat_map(|day| &day.cards);
        let card = cards.find(|card| card.session == Some(session)).unwrap();
        assert_eq!(card.status, becomes, "{day}");
        app.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_ride_is_rated_published_and_deleted() {
    let (bench, ride) = ridden().await;
    let app = &bench.app;
    let review = || app.review().latest().ride().cloned().unwrap();
    assert_eq!(review().title, "Free ride");
    assert!(
        review().when.starts_with("Tue 22 Dec 2026, 17:3"),
        "{}",
        review().when
    );
    assert_eq!(review().upload, Transfer::NotSent);
    assert!(matches!(review().publication, Publication::Open { .. }));
    assert_eq!(review().figures.best_20_minutes_w, None);
    assert!(review().figures.best_minute_w.is_some());
    // Without a threshold there are no zones for the heart.
    assert!(review().heart_rate_zones.is_empty());
    let threshold = ProfileValue::ThresholdHeartRate(170);
    app.set_figure(threshold, None).await.unwrap();
    let zones = review().heart_rate_zones.clone();
    let total: f64 = zones.iter().map(|zone| zone.time.s).sum();
    assert_eq!((zones.len(), total >= 88.0), (5, true));

    for annotation in [
        Annotation::Title(Some("Test ride".to_owned())),
        Annotation::Effort(Some(3)),
        Annotation::Feel(Some(4)),
        Annotation::Note("Warm in the room.".to_owned()),
    ] {
        app.annotate_ride(ride, annotation).await.unwrap();
    }
    let too_much = Annotation::Effort(Some(11));
    assert!(app.annotate_ride(ride, too_much).await.is_err());
    assert_eq!(review().title, "Test ride");
    assert_eq!(review().annotations.rpe, Some(3));
    let calendar = app.calendar().latest();
    assert_eq!(calendar.day(TODAY).unwrap().cards[0].title, "Test ride");

    // Only what belongs to an account cannot be set while none is connected.
    let settings = app.settings().latest();
    let unavailable: Vec<&str> = settings
        .items
        .iter()
        .filter(|item| item.unavailable.is_some())
        .map(|item| &*item.key)
        .collect();
    assert_eq!(unavailable, ["sync.rides", "sync.calendar"]);

    app.delete_ride(ride).await.unwrap();
    assert_eq!(*app.review().latest(), ReviewState::Closed);
    assert!(app.calendar().latest().day(TODAY).unwrap().cards.is_empty());
    let rides = app.store().data_dir().rides();
    assert_eq!(std::fs::read_dir(rides).unwrap().count(), 0);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_rider_has_a_history() {
    let bench = Bench::new();
    let app = &bench.app;
    let november = Some(date(2026, 11, 1));
    app.set_figure(ProfileValue::Ftp(180), november)
        .await
        .unwrap();
    app.set_figure(ProfileValue::Ftp(190), None).await.unwrap();
    app.set_figure(ProfileValue::Weight(60.0), None)
        .await
        .unwrap();
    let ftp = || bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp(), Some(ProfileValue::Ftp(190)));
    let rider = app.rider().latest();
    assert!((rider.watts_per_kg.unwrap() - 3.167).abs() < 0.001);
    assert_eq!(rider.power_zones[1].high, Some(143));
    assert_eq!(rider.history.len(), 3);
    let latest = rider
        .history
        .iter()
        .find(|line| line.text == "FTP set to 190 W");
    app.remove_figure(latest.unwrap().id).await.unwrap();
    assert_eq!(ftp(), Some(ProfileValue::Ftp(180)));
    assert!(app.set_figure(ProfileValue::Ftp(20), None).await.is_err());

    app.set_bike(Bike::road("Road")).await.unwrap();
    let heavier = Bike {
        mass_kg: 12.0,
        ..Bike::road("Road")
    };
    app.set_bike(heavier).await.unwrap();
    let bike = app.rider().latest().bike.clone().unwrap();
    assert_eq!(bike.mass_kg, 12.0);

    common::follow_example(app).await;
    let test = app.rider().latest().next_test.clone().unwrap();
    assert_eq!(test.day, "Thu 31 Dec");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn settings_take_what_their_schema_allows() {
    let bench = Bench::new();
    let app = &bench.app;
    let zoom = || app.settings().latest().get(&ZOOM);
    assert_eq!(zoom(), Some(100));
    app.zoom(Zoom::In).await.unwrap();
    app.zoom(Zoom::In).await.unwrap();
    assert_eq!(zoom(), Some(120));
    let shown = app.settings().latest();
    assert!(
        shown
            .items
            .iter()
            .any(|item| item.key == ZOOM.spec.key && item.is_set)
    );
    for _ in 0..12 {
        app.zoom(Zoom::Out).await.unwrap();
    }
    assert_eq!(zoom(), Some(50));
    app.zoom(Zoom::Reset).await.unwrap();
    assert_eq!(zoom(), Some(100));
    let refused = app
        .set_setting("interface.zoom", SettingValue::Integer(7))
        .await;
    assert!(refused.is_err());

    // The usual power source is what a ride starts with.
    let trainer = SettingValue::Text("trainer".to_owned());
    app.set_setting("ride.power_source", trainer).await.unwrap();
    app.choose(RideChoice::Free).await.unwrap();
    let source = || app.preparation().latest().power_source;
    assert_eq!(source(), PowerSource::Trainer);
    app.choose_power_source(PowerSource::PowerMeter)
        .await
        .unwrap();
    assert_eq!(source(), PowerSource::PowerMeter);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_coach_asks_unless_he_has_the_freedom() {
    let bench = planned().await;
    let app = &bench.app;
    let next = app.calendar().latest().next.clone().unwrap();
    let draft = |changes| Draft {
        changes,
        reason: "You cannot ride today.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let to = |day| Change::MoveSession {
        id: next.id,
        revision: None,
        to: day,
    };
    let friday = date(2026, 12, 25);
    let made = app.propose_as_coach(draft(vec![to(friday)])).await.unwrap();
    assert_eq!(made.status, ProposalStatus::Pending);
    let shown = app.proposals().latest();
    assert_eq!(
        shown.pending[0].changes,
        ["Tue 22 Dec: Sweet spot 3 × 10 moves to Fri 25 Dec"]
    );
    // Whoever changes the session first wins: the proposal is about another one.
    app.move_session(next.id, date(2026, 12, 24)).await.unwrap();
    let refused = app.accept(made.id).await;
    assert!(matches!(
        refused,
        Err(AppError::Store(coach_store::Error::Stale { .. }))
    ));

    let sessions = SettingValue::Text("sessions".to_owned());
    app.set_setting(COACH_FREEDOM.spec.key, sessions)
        .await
        .unwrap();
    let made = app.propose_as_coach(draft(vec![to(friday)])).await.unwrap();
    assert_eq!(made.status, ProposalStatus::Accepted);
    let shown = app.proposals().latest();
    assert_eq!(
        shown.find(made.id).unwrap().status,
        ProposalStatus::Accepted
    );
    let added = Change::CreateSession(PlannedSession::new(friday, "Core"));
    let ftp = Change::SetProfile(coach_core::model::ProfileEntry {
        from: TODAY,
        value: ProfileValue::Ftp(200),
        note: String::new(),
    });
    // One change that is not free makes all of it a question.
    let made = app.propose_as_coach(draft(vec![added, ftp])).await.unwrap();
    assert_eq!(made.status, ProposalStatus::Pending);
    let ftp = bench.rider_value(ProfileField::Ftp);
    assert_eq!(ftp, Some(ProfileValue::Ftp(190)));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_plan_is_looked_at_exported_and_deleted() {
    let bench = planned().await;
    let app = &bench.app;
    let plan = app.plan().latest().plans[0].id;
    let opened = app.plan_overview(plan).await.unwrap();
    let phases: Vec<_> = opened
        .phases
        .iter()
        .map(|phase| (&*phase.name, phase.first_week, phase.last_week))
        .collect();
    assert_eq!(
        phases,
        [
            ("Restart", 1, 4),
            ("Base", 5, 8),
            ("Build", 9, 12),
            ("Specific", 13, 15),
            ("Taper", 16, 17)
        ]
    );
    assert_eq!(opened.weeks[2].monday_text.as_deref(), Some("21 Dec"));
    assert!(opened.highest_load >= opened.weeks[2].planned_load);
    // What it exports says what it says itself; under another name it is another plan.
    let file = app.export_plan(plan).await.unwrap();
    let again = app.import("again.json", file.clone().into()).await.unwrap();
    assert!(
        matches!(again, FileImport::Plan { plan: same, is_known: true, .. } if same == plan),
        "{again:?}"
    );
    app.rename_plan(plan, "Renamed".to_owned()).await.unwrap();
    let imported = app.import("again.json", file.into()).await.unwrap();
    let FileImport::Plan {
        plan: copy,
        is_known: false,
        ..
    } = imported
    else {
        panic!("{imported:?}");
    };
    app.delete_plan(copy).await.unwrap();
    assert!(app.plan_overview(copy).await.is_err());
    assert!(app.plan_overview(plan).await.is_ok());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_another_program_writes_and_a_new_day_are_noticed() {
    let bench = planned().await;
    let app = &bench.app;
    let other = coach_store::Store::open(app.store().data_dir().clone()).unwrap();
    other
        .write(|writer| writer.insert(Source::Coach, PlannedSession::new(TODAY, "Stretching")))
        .unwrap();
    let mut calendar = app.calendar();
    let state = calendar
        .until(|state| state.day(TODAY).is_some_and(|day| day.cards.len() == 2))
        .await;
    assert!(state.is_some());
    let tomorrow = TODAY.tomorrow().unwrap();
    let state = calendar
        .until(|state| state.today == tomorrow)
        .await
        .unwrap();
    assert_eq!(state.next.as_ref().unwrap().date, tomorrow);
    app.close().await;
}

/// An app with a runtime of its own, driven by plain threads and a frame loop.
#[test]
fn no_caller_waits_for_another() {
    let root = tempfile::tempdir().unwrap();
    let options = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Simulated { seed: 1 },
    );
    let app = App::launch(options).unwrap();
    app.set_figure(ProfileValue::Ftp(190), None).wait().unwrap();
    let imported = app.import_file(EXAMPLE_PLAN).wait().unwrap();
    let FileImport::Plan { plan, .. } = imported else {
        panic!("{imported:?}");
    };
    common::follow_since_start(&app, plan);

    // Two that look all the time, and one that writes.
    let is_over = Arc::new(AtomicBool::new(false));
    let readers: Vec<_> = (0..2)
        .map(|_| {
            let (app, is_over) = (App::clone(&app), Arc::clone(&is_over));
            std::thread::spawn(move || {
                let mut settings = app.settings();
                let (mut news, mut longest) = (0, Duration::ZERO);
                while !is_over.load(Ordering::Relaxed) {
                    let started = Instant::now();
                    news += u32::from(settings.news().is_some());
                    assert!(!app.calendar().latest().weeks.is_empty());
                    longest = longest.max(started.elapsed());
                    std::thread::yield_now();
                }
                (news, longest)
            })
        })
        .collect();
    let started = Instant::now();
    let mut replies: Vec<_> = (0..40)
        .map(|zoom| app.set_setting("interface.zoom", SettingValue::Integer(100 + zoom)))
        .collect();
    // Asking does not wait for the disk.
    assert!(started.elapsed() < Duration::from_millis(100));
    // As a window does, frame by frame.
    let mut frames = 0;
    while !replies.is_empty() {
        replies.retain_mut(|reply| match reply.poll_now() {
            None => true,
            Some(answer) => {
                answer.unwrap();
                false
            }
        });
        frames += 1;
        std::thread::sleep(Duration::from_millis(1));
        assert!(frames < 60_000);
    }
    // In the order they were given.
    assert_eq!(app.settings().latest().get(&ZOOM), Some(139));
    is_over.store(true, Ordering::Relaxed);
    for reader in readers {
        let (news, longest) = reader.join().unwrap();
        assert!(news > 0);
        // The system may put a thread aside, but not for as long as this.
        assert!(longest < Duration::from_millis(500), "{longest:?}");
    }

    let mut devices = app.devices();
    app.search_devices().wait().unwrap();
    let found = loop {
        let state = devices.wait(Duration::from_secs(20)).unwrap();
        if state.nearby.len() == 3 {
            break state;
        }
    };
    app.remember_device(&*found.nearby[0].address)
        .wait()
        .unwrap();
    // Dropping it closes everything.
    drop(app);
    let store = coach_store::Store::open(DataDir::at(root.path().join("data"))).unwrap();
    let devices = store.read(|reader| reader.all::<coach_core::model::Device>());
    assert_eq!(devices.unwrap().len(), 1);
}

#[tokio::test(start_paused = true)]
async fn example_data_fill_every_screen() {
    let bench = Bench::new();
    let app = &bench.app;
    let made = app.fill_with_demo().await.unwrap();
    assert!(app.fill_with_demo().await.is_err());
    assert!(made.rides.len() >= 6, "{}", made.rides.len());
    let plan = app.plan_overview(made.plan).await.unwrap();
    assert_eq!(plan.current_week, Some(2));
    assert!(plan.weeks[1].done_load > 100.0);
    // Two plans are followed, each with its goal, and a day has a session of each.
    let list = app.plan().latest();
    assert!(list.plans.iter().all(|row| row.is_followed));
    let goals: Vec<_> = list.goals.iter().map(|goal| goal.plan).collect();
    assert_eq!(goals, [made.beside, made.plan]);
    let shared = app.store().read(|reader| {
        let of = |plan| reader.sessions_of(plan);
        let (main, beside) = (of(made.plan)?, of(made.beside)?);
        Ok(beside
            .iter()
            .any(|one| main.iter().any(|other| other.data.date == one.data.date)))
    });
    assert!(shared.unwrap());
    let calendar = app.calendar().latest();
    let statuses: Vec<_> = calendar
        .weeks
        .iter()
        .flat_map(|week| &week.days)
        .flat_map(|day| &day.cards)
        .map(|card| card.status)
        .collect();
    for status in [CardStatus::Done, CardStatus::Missed, CardStatus::Planned] {
        assert!(statuses.contains(&status), "{status:?}");
    }
    assert_eq!(app.library().latest().courses.len(), 1);
    let fitness = app
        .fitness_between(TODAY.saturating_sub(jiff::Span::new().days(89)), TODAY)
        .await
        .unwrap();
    assert_eq!(fitness.power_curve.len(), 18);
    let proposals = app.proposals().latest();
    assert_eq!(proposals.pending.len(), 1, "{proposals:?}");
    let change = &proposals.pending[0].changes[0];
    assert!(
        change.starts_with("Maximum heart rate 186 → 18"),
        "{change}"
    );
    app.open_ride(made.rides[0]).await.unwrap();
    let review = app.review().latest().ride().cloned().unwrap();
    assert!(
        review.figures.on_target.unwrap() > 0.9,
        "{:?}",
        review.figures
    );
    assert!(!review.heart_rate_zones.is_empty());
    assert!(review.unplanned_efforts.is_empty());
    let last = *made.rides.last().unwrap();
    let sprint = app.ride_review(last, 100).await.unwrap().unplanned_efforts;
    assert_eq!(sprint.len(), 1, "{sprint:?}");
    assert_eq!(sprint[0].name, "Sprint");
    assert!((36.0..=46.0).contains(&sprint[0].ridden.s), "{sprint:?}");

    // The simulator's devices are those of the example, so a ride can start.
    app.choose(RideChoice::Slope(3.0)).await.unwrap();
    let mut preparation = app.preparation();
    let ready = preparation.until(|state| state.can_start).await.unwrap();
    assert_eq!(ready.ride.as_ref().unwrap().kind, RideKind::Slope(3.0));
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(30)).await;
    app.close().await;
    assert!(matches!(*app.ride().latest(), RideStage::Over(_)));
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_cannot_be_released_is_an_urgent_notice() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    app.act(RideAction::Save);
    let end = bench.end().await;
    // The ride is kept all the same.
    assert!(end.ride.is_some());
    assert_eq!(end.trainer, TrainerEnd::NotReleased);
    let notices = app.notices().latest();
    assert!(notices.notices[0].is_urgent);
    assert!(notices.notices[0].text.contains("Unplug it"));
    app.dismiss_notice(notices.notices[0].id);
    assert!(app.notices().latest().notices.is_empty());
    app.close().await;
}

#[test]
fn a_missing_adapter_does_not_keep_the_app_from_starting() {
    // Whether or not this computer has Bluetooth: no device is known, so nothing
    // is asked of it.
    let root = tempfile::tempdir().unwrap();
    let options = Options {
        keep_awake: false,
        ..Options::new(DataDir::at(root.path()), DeviceSource::Bluetooth)
    };
    let app = App::launch(options).unwrap();
    app.set_figure(ProfileValue::Ftp(190), None).wait().unwrap();
}

#[tokio::test(start_paused = true)]
async fn lost_pedals_leave_the_trainers_power_and_cadence() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    app.choose(RideChoice::Slope(2.0)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    assert_eq!(bench.live().power_source, "Power meter");
    bench.sim.fail_connects(PEDALS, 1000);
    bench.sim.drop_link(PEDALS);
    bench.ride_for(Duration::from_secs(90)).await;
    let live = bench.live();
    assert_eq!(live.power_source, "Trainer");
    assert!(live.power_3s_w.is_some() && live.cadence_rpm.is_some());
    assert!(live.alerts[0].title.contains("using"), "{:?}", live.alerts);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn an_applied_proposal_is_taken_back_or_says_why_not() {
    let bench = planned().await;
    let app = &bench.app;
    let next = app.calendar().latest().next.clone().unwrap();
    let friday = date(2026, 12, 25);
    let propose = |to| {
        app.propose_as_coach(Draft {
            changes: vec![Change::MoveSession {
                id: next.id,
                revision: None,
                to,
            }],
            reason: "Rest first.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
    };
    let made = propose(friday).await.unwrap();
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    assert!(!card(made.id).can_undo);
    assert!(app.undo(made.id).await.is_err());
    app.accept(made.id).await.unwrap();
    assert!(card(made.id).can_undo && card(made.id).decided_at_unix_ms.is_some());
    app.undo(made.id).await.unwrap();
    let undone = card(made.id);
    assert!(!undone.can_undo && undone.undone_at_unix_ms.is_some());
    assert_eq!(undone.status, ProposalStatus::Accepted);
    let session = app.calendar().latest().next.clone().unwrap();
    assert_eq!((session.id, session.date), (next.id, TODAY));

    let made = propose(friday).await.unwrap();
    app.accept(made.id).await.unwrap();
    app.move_session(next.id, date(2026, 12, 28)).await.unwrap();
    let error = app.undo(made.id).await.unwrap_err().to_string();
    assert_eq!(
        error,
        "It cannot be taken back: \"Sweet spot 3 × 10\" has been changed since."
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_settings_page_knows_the_data_and_the_coach() {
    use coach_app_core::system::CoachConnection;
    let bench = planned().await;
    let app = &bench.app;
    let mut system = app.system();
    let state = system
        .until(|state| state.data_size.is_some())
        .await
        .unwrap();
    assert!(state.data_directory.ends_with("/data"));
    assert_eq!((state.zoom_percent, &*state.theme), (100, "system"));
    assert_eq!(state.coach, CoachConnection::Unknown);
    let before = state.data_size_bytes.unwrap();
    std::fs::write(bench.root.path().join("data/big"), vec![0; 3_000_000]).unwrap();
    app.measure_data().await.unwrap();
    assert!(app.system().latest().data_size_bytes.unwrap() >= before + 2_900_000);
    app.zoom(Zoom::In).await.unwrap();
    app.set_coach_connection(CoachConnection::NotSignedIn);
    let state = app.system().latest();
    assert_eq!(
        (state.zoom_percent, &state.coach),
        (110, &CoachConnection::NotSignedIn)
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_coach_says_on_the_home_screen_what_he_noted_last() {
    let bench = planned().await;
    let app = &bench.app;
    common::home(app).await;
    let line = || app.home().latest().coach.line.clone();
    assert_eq!(line(), None);
    let note = |source, date, text: &str| {
        let text = text.to_owned();
        let links = Vec::new();
        app.add_log_entry(source, LogEntry { date, text, links })
    };
    note(Source::Coach, TODAY, "The week went well.")
        .await
        .unwrap();
    tokio::time::sleep(Duration::from_secs(60)).await;
    // The latest counts, whatever day it is about; and only the coach's.
    let text = "Friday goes to 3 × 12.\n\nHeart rate drift was 2 % on Monday.";
    note(Source::Coach, date(2026, 12, 20), text).await.unwrap();
    note(Source::User, TODAY, "Slept badly.").await.unwrap();
    let said = line().unwrap();
    assert_eq!(
        (&*said.text, &*said.day),
        ("Friday goes to 3 × 12.", "Tue 22 Dec")
    );
    app.close().await;

    // Nobody wants to read it weeks later.
    let later = open(&bench.root, &bench.sim, clock(date(2027, 1, 10)));
    assert_eq!(common::home(&later).await.coach.line, None);
    later.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_session_without_notes_is_described_by_its_workout() {
    let bench = planned().await;
    let app = &bench.app;
    let next = app.calendar().latest().next.clone().unwrap();
    let sentence = &next.workout.as_ref().unwrap().sentence;
    assert_eq!(sentence, "3 × 10 min at 165–175 W with 5 min easy between");
    let with_notes = |notes: &str| {
        let mut session = PlannedSession::new(TODAY, "Mine");
        session.notes = notes.to_owned();
        session
    };
    // The example has notes of its own on some; these are ours.
    let workout = app.library().latest().workouts[2].clone();
    let made = app.schedule(workout.id, TODAY).await.unwrap();
    let card = |id| {
        let calendar = app.calendar().latest();
        let day = calendar.day(TODAY).unwrap().clone();
        day.cards
            .into_iter()
            .find(|card| card.session == Some(id))
            .unwrap()
    };
    assert_eq!(
        (&*card(made).notes, &card(made).description),
        ("", &workout.preview.sentence)
    );
    app.choose(RideChoice::Session(made)).await.unwrap();
    let chosen = app.preparation().latest().ride.clone().unwrap();
    assert_eq!(chosen.description, workout.preview.sentence);
    let made = app
        .propose_as_coach(Draft {
            changes: vec![Change::CreateSession(with_notes("Easy, with a friend."))],
            reason: "You asked.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
        .await
        .unwrap();
    // A proposal has the day of each change apart.
    let line = app.proposals().latest().find(made.id).unwrap().lines[0].clone();
    assert_eq!(
        (line.date, line.day.as_deref()),
        (Some(TODAY), Some("Tue 22 Dec"))
    );
    assert_eq!(line.text, "Mine is added");
    app.accept(made.id).await.unwrap();
    let calendar = app.calendar().latest();
    let cards = &calendar.day(TODAY).unwrap().cards;
    let mine = cards.iter().find(|card| card.title == "Mine").unwrap();
    assert_eq!(mine.description, "Easy, with a friend.");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_long_test_says_why_it_cannot_be_ridden() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let rider = app.rider().latest();
    let [ramp, long] = &*rider.tests else {
        panic!("{:?}", rider.tests);
    };
    assert_eq!(
        (ramp.protocol, &ramp.unavailable),
        (FtpProtocol::Ramp, &None)
    );
    assert_eq!(long.unavailable, None);
    app.choose(RideChoice::FtpTest(FtpProtocol::Ramp))
        .await
        .unwrap();
    assert!(app.preparation().latest().can_start);
    app.choose(RideChoice::FtpTest(FtpProtocol::TwentyMinutes))
        .await
        .unwrap();
    assert!(app.preparation().latest().can_start);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_service_that_does_not_work_is_told_until_it_does() {
    let bench = Bench::new();
    let app = &bench.app;
    let told = || {
        let system = app.system().latest();
        system
            .unavailable
            .iter()
            .map(|f| f.text.clone())
            .collect::<Vec<_>>()
    };
    assert!(told().is_empty());
    app.set_service_failure("chat", "The coach", Some("it did not start in time"));
    app.set_service_failure("chat", "The coach", Some("Claude Code did not answer."));
    assert_eq!(
        told(),
        ["The coach is unavailable: Claude Code did not answer."]
    );
    app.set_service_failure("chat", "The coach", None);
    assert!(told().is_empty());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_cut_short_is_not_done_as_planned() {
    let bench = planned().await;
    let app = &bench.app;
    bench.connect().await;
    let next = app.calendar().latest().next.clone().unwrap().id;
    app.choose(RideChoice::Session(next)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(24 * 60)).await;
    app.act(RideAction::Save);
    bench.end().await;
    let review = app.review().latest().ride().cloned().unwrap();
    let against = review.planned.as_ref().unwrap();
    assert_eq!(against.verdict, PlanVerdict::EffortsMissing);
    assert_eq!(against.verdict_text, "done, 1 of 3 efforts");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn only_what_cannot_hold_beside_a_newer_proposal_is_closed() {
    let bench = planned().await;
    let app = &bench.app;
    let calendar = app.calendar().latest();
    let planned: Vec<Id<PlannedSession>> = calendar
        .weeks
        .iter()
        .flat_map(|week| &week.days)
        .filter(|day| day.date >= TODAY)
        .flat_map(|day| &day.cards)
        .filter_map(|card| card.session)
        .collect();
    let propose = |changes: Vec<Change>| {
        app.propose_as_coach(Draft {
            changes,
            reason: "Because.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
    };
    let to = |id, to| Change::MoveSession {
        id,
        revision: None,
        to,
    };
    let ftp = |watts| {
        Change::SetProfile(ProfileEntry {
            from: TODAY,
            value: ProfileValue::Ftp(watts),
            note: String::new(),
        })
    };
    let friday = date(2026, 12, 25);
    let first = propose(vec![to(planned[0], friday)]).await.unwrap().id;
    let other = propose(vec![to(planned[1], friday)]).await.unwrap().id;
    let figure = propose(vec![ftp(200)]).await.unwrap().id;
    let added = propose(vec![Change::CreateSession(PlannedSession::new(
        friday, "Easy",
    ))])
    .await
    .unwrap()
    .id;
    let pending = || {
        let state = app.proposals().latest();
        state.pending.iter().map(|card| card.id).collect::<Vec<_>>()
    };
    // About different things: side by side.
    assert_eq!(pending(), [first, other, figure, added]);

    // The same session, and the same figure among others.
    let saturday = date(2026, 12, 26);
    let newer = propose(vec![to(planned[0], saturday)]).await.unwrap().id;
    assert_eq!(pending(), [other, figure, added, newer]);
    let both = propose(vec![ftp(205), to(planned[2], saturday)])
        .await
        .unwrap()
        .id;
    assert_eq!(pending(), [other, added, newer, both]);
    for id in [first, figure] {
        let card = app.proposals().latest().find(id).unwrap().clone();
        assert_eq!(card.status, ProposalStatus::Expired);
        assert_eq!(
            card.closed_because.as_deref(),
            Some("replaced by a newer proposal")
        );
        assert_eq!(card.answer, "");
        assert!(app.accept(id).await.is_err());
    }
    // What the rider declines, he has declined.
    app.decline(other, "No.").await.unwrap();
    let card = app.proposals().latest().find(other).unwrap().clone();
    assert_eq!(
        (card.status, card.closed_because),
        (ProposalStatus::Declined, None)
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_of_less_than_a_second_does_not_vanish_without_a_word() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let begin = async || {
        app.choose(RideChoice::Free).await.unwrap();
        app.start_ride().await.unwrap();
    };
    begin().await;
    app.act(RideAction::Save);
    let end = bench.end().await;
    assert_eq!(end.ride, None);
    let said = end.nothing_kept.clone().unwrap();
    assert!(said.contains("Nothing was ridden"), "{said}");
    let notices = app.notices().latest();
    assert_eq!(notices.notices.len(), 1, "{notices:?}");
    assert_eq!(
        (&notices.notices[0].text, notices.notices[0].is_urgent),
        (&said, false)
    );
    // Discarded, it is no news.
    begin().await;
    app.act(RideAction::Discard);
    assert_eq!(bench.end().await.nothing_kept, None);
    // Nor when there is a ride.
    begin().await;
    bench.ride_for(Duration::from_secs(5)).await;
    app.act(RideAction::Save);
    let end = bench.end().await;
    assert!(end.ride.is_some() && end.nothing_kept.is_none());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_change_that_was_made_still_says_where_it_began() {
    let bench = planned().await;
    let app = &bench.app;
    let next = app.calendar().latest().next.clone().unwrap();
    let (friday, saturday) = (date(2026, 12, 25), date(2026, 12, 26));
    let propose = |to| {
        app.propose_as_coach(Draft {
            changes: vec![Change::MoveSession {
                id: next.id,
                revision: None,
                to,
            }],
            reason: "Rest first.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
    };
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    let moves = |from: &str, to: &str| [format!("{from}: {} moves to {to}", next.title)];

    // Accepted, undone, and after the session has gone on elsewhere.
    let made = propose(friday).await.unwrap().id;
    let text = moves("Tue 22 Dec", "Fri 25 Dec");
    assert_eq!(card(made).changes, text);
    app.accept(made).await.unwrap();
    assert_eq!(card(made).changes, text);
    assert_eq!(card(made).lines[0].date, Some(TODAY));
    // At the same moment, and yet it was the rider who said yes.
    assert!(!card(made).applied_without_asking);
    app.undo(made).await.unwrap();
    assert_eq!(card(made).changes, text);
    assert!(!card(made).applied_without_asking);

    // In the coach's freedom.
    let freedom = SettingValue::Text("sessions".to_owned());
    app.set_setting(COACH_FREEDOM.spec.key, freedom)
        .await
        .unwrap();
    let free = propose(friday).await.unwrap();
    assert_eq!(free.status, ProposalStatus::Accepted);
    assert!(card(free.id).applied_without_asking);
    assert_eq!(card(free.id).changes, text);
    app.move_session(next.id, saturday).await.unwrap();
    assert_eq!(card(free.id).changes, text);
    let line = common::home(app).await.coach.line.clone().unwrap();
    assert_eq!(line.undo, Some(free.id));
    assert_eq!(
        line.text,
        format!("Changed without asking: {}. You can undo it.", text[0])
    );

    // Removed, which he is asked about, it still has its name and its day.
    let removed = app
        .propose_as_coach(Draft {
            changes: vec![Change::RemoveSession {
                id: next.id,
                revision: None,
            }],
            reason: "Rest.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
        .await
        .unwrap()
        .id;
    app.accept(removed).await.unwrap();
    assert_eq!(
        card(removed).changes,
        [format!("Sat 26 Dec: {} is removed", next.title)]
    );
    // Taken back, the line goes back to what was changed before.
    app.undo(removed).await.unwrap();
    let line = common::home(app).await.coach.line.clone().unwrap();
    assert_eq!(line.undo, Some(free.id));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposal_is_previewed_as_it_would_be_carried_out() {
    let bench = planned().await;
    let app = &bench.app;
    let plan = app.plan().latest().plans[0].id;
    let next = app.calendar().latest().next.clone().unwrap().id;
    // Skipped, it goes with its plan like all that was not ridden.
    app.skip_session(next).await.unwrap();
    let proposed = app
        .propose_as_coach(Draft {
            changes: vec![Change::RemovePlan {
                id: plan,
                revision: None,
            }],
            reason: "A new goal.".to_owned(),
            evidence: Vec::new(),
            about: None,
            expires_at: None,
        })
        .await
        .unwrap()
        .id;
    let preview = app.proposal_preview(proposed).await.unwrap().unwrap();
    assert!(preview.sessions.iter().any(|session| session.date == TODAY));
    let removed = preview.sessions.len() + preview.sessions_not_listed as usize;
    let count = || {
        let sessions = app.store().read(|reader| reader.all::<PlannedSession>());
        sessions.unwrap().len()
    };
    let before = count();
    assert_eq!(
        preview.summary[1],
        format!("{removed} sessions are removed.")
    );
    assert!(preview.weeks.iter().all(|week| week.after.sessions == 0));
    app.accept(proposed).await.unwrap();
    assert_eq!(before - count(), removed);
    assert_eq!(app.proposal_preview(proposed).await.unwrap(), None);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn nothing_is_left_for_the_interface_to_word() {
    let bench = planned().await;
    let app = &bench.app;
    let bar = || {
        let devices = app.devices().latest();
        devices
            .status
            .iter()
            .map(|item| item.text.clone())
            .collect::<Vec<_>>()
    };
    assert_eq!(bar()[0], "Trainer · not set");
    bench.connect().await;
    let devices = app.devices().latest();
    assert_eq!(
        bar(),
        [
            "Trainer · SIM Trainer",
            "Power · SIM Pedals",
            "Heart rate · SIM HR Strap"
        ]
    );
    let trainer = devices
        .remembered
        .iter()
        .find(|d| d.kind == "Trainer")
        .unwrap();
    assert!(devices.remembered.iter().all(|device| device.is_simulated));
    assert_eq!(trainer.connection_text, "connected");
    assert_eq!(trainer.used_as_text, trainer.used_as.label());
    let uses: Vec<DeviceUse> = trainer.uses.iter().map(|item| item.used_as).collect();
    assert_eq!(uses, trainer.possible_uses);
    assert!(trainer.capabilities.iter().any(|what| what == "Resistance"));

    // Before the ride.
    let next = app.calendar().latest().next.clone().unwrap().id;
    app.choose(RideChoice::Session(next)).await.unwrap();
    let preparation = app.preparation().latest();
    let ride = preparation.ride.as_ref().unwrap();
    assert_eq!(ride.kind_text, "ERG: the trainer holds the target");
    let device = &preparation.devices[2];
    assert_eq!(
        (&*device.role_text, &*device.readiness_text),
        ("Heart rate", "Ready")
    );
    let sources: Vec<&str> = preparation
        .power_sources
        .iter()
        .map(|s| &*s.label)
        .collect();
    assert_eq!(sources, ["Pedals", "Trainer"]);

    // In it: whose power it is does not hang on what the trainer is called.
    app.name_device(trainer.address.clone(), Some("KICKR".to_owned()))
        .await
        .unwrap();
    app.choose_power_source(PowerSource::Trainer).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(60)).await;
    let live = bench.live();
    assert_eq!(
        (&*live.power_source, live.power_source_kind),
        ("KICKR", PowerSource::Trainer)
    );
    assert_eq!(live.power_source_text, "Trainer");
    assert_eq!(live.adherence_text, live.adherence.map(|a| a.text()));
    assert!(!live.is_paused && live.standstill.is_none());
    let (length, aim) = (live.next_length.unwrap(), live.next_aim.unwrap());
    assert_eq!(live.next_target, Some(format!("{length} · {aim}")));
    app.act(RideAction::Save);
    bench.end().await;

    // Afterwards.
    let review = app.review().latest().ride().cloned().unwrap();
    assert!(
        review
            .facts_text
            .ends_with(" · indoor · done, 0 of 3 efforts"),
        "{}",
        review.facts_text
    );
    assert_eq!(review.publication_text, "Not published to Strava");
    let calendar = app.calendar().latest();
    let card = &calendar.day(TODAY).unwrap().cards[0];
    assert_eq!(card.status_text, "Done");
    let plan = app.plan().latest().plans[0].id;
    let plan = app.plan_overview(plan).await.unwrap();
    assert_eq!(
        plan.facts_text,
        "Following · week 3 of 17 · We Ride Flanders 160 km · Sat 3 Apr 2027 · in 102 days"
    );
    let system = app.system().latest();
    assert_eq!(
        system.coach_status,
        "Not checked yet: opening the coach checks it."
    );
    assert_eq!(app.sync().latest().account_text, "Not connected");
    let settings = app.settings().latest();
    let section = |key: &str| {
        let item = settings.items.iter().find(|item| item.key == key);
        item.unwrap().section.clone()
    };
    assert_eq!(
        (&*section("worlds.quality"), &*section("sync.rides")),
        ("Riding", "intervals.icu")
    );
    app.close().await;
}

/// A proposal of the coach with these changes.
fn draft(changes: Vec<Change>) -> Draft {
    Draft {
        changes,
        reason: "Because.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    }
}

/// The fields of a line as "name: before → after".
fn told(line: &ChangeLine) -> Vec<String> {
    let text = |side: &Option<String>| side.clone().unwrap_or_else(|| "–".to_owned());
    line.fields
        .iter()
        .map(|field| {
            format!(
                "{}: {} → {}",
                field.name,
                text(&field.before),
                text(&field.after)
            )
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_card_shows_all_of_what_is_accepted() {
    let bench = planned().await;
    let app = &bench.app;
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    let next = app.calendar().latest().next.clone().unwrap().id;
    let old = app.planned_session(next).await.unwrap().data;

    // The intervals are rewritten under the same name, on the same day.
    let harder = Workout::new(&*old.workout.as_ref().unwrap().workout.name).repeat(
        5,
        &[
            Step::new(Duration::from_secs(480), Target::percent(105.0)),
            Step::new(Duration::from_secs(120), Target::percent(50.0)),
        ],
    );
    let mut new = old.clone();
    new.workout = Some(harder.into());
    new.notes = "All out.".to_owned();
    let replace = |session: PlannedSession| Change::ReplaceSession {
        id: next,
        revision: None,
        session,
    };
    let made = app
        .propose_as_coach(draft(vec![replace(new.clone())]))
        .await
        .unwrap()
        .id;
    let line = card(made).lines[0].clone();
    assert!(
        line.text
            .starts_with(&format!("{} changes: its steps", old.title)),
        "{line:?}"
    );
    assert!(line.text.contains("its notes"), "{line:?}");
    assert!(
        told(&line).contains(&"Notes: – → All out.".to_owned()),
        "{:?}",
        told(&line)
    );
    let workout = line.workout.clone().unwrap();
    let steps = |side: &Option<Arc<WorkoutPreview>>| side.as_ref().unwrap().sentence.clone();
    assert_eq!(
        steps(&workout.before),
        "3 × 10 min at 165–175 W with 5 min easy between"
    );
    assert_eq!(
        steps(&workout.after),
        "5 × 8 min at 200 W with 2 min easy between"
    );
    assert!(!workout.before.unwrap().blocks.is_empty());
    // It is told as it was, once it is carried out.
    app.accept(made).await.unwrap();
    assert_eq!(card(made).lines[0], line);
    app.undo(made).await.unwrap();

    // Another day and name are said, the rest is named.
    new.title = "Hard".to_owned();
    new.date = date(2026, 12, 25);
    let made = app
        .propose_as_coach(draft(vec![replace(new)]))
        .await
        .unwrap()
        .id;
    let line = card(made).lines[0].clone();
    assert!(
        line.text
            .contains("becomes Hard, Fri 25 Dec; also: its steps"),
        "{line:?}"
    );
    app.decline(made, "").await.unwrap();

    // A workout of the library: before and after.
    let workout = app.library().latest().workouts[1].clone();
    let stored = app.library_workout(workout.id).await.unwrap().data;
    let mut changed = stored.clone();
    changed.workout.steps.truncate(1);
    let made = app
        .propose_as_coach(draft(vec![Change::ReplaceWorkout {
            id: workout.id,
            revision: None,
            workout: changed,
        }]))
        .await
        .unwrap()
        .id;
    let line = card(made).lines[0].clone();
    assert_eq!(
        line.text,
        format!("The workout {} changes: its steps", workout.name)
    );
    let change = line.workout.unwrap();
    assert!(change.before.unwrap().lines.len() > change.after.unwrap().lines.len());
    let preview = app.proposal_preview(made).await.unwrap().unwrap();
    assert!(
        preview.summary[0].contains("keep their steps"),
        "{preview:?}"
    );

    // A plan: every field by its name.
    let plans = app.store().read(|reader| reader.all::<Plan>()).unwrap();
    let mut plan = plans[0].data.clone();
    plan.goal.as_mut().unwrap().date = Some(date(2027, 4, 10));
    plan.phases.pop();
    plan.notes = "Less.".to_owned();
    let made = app
        .propose_as_coach(draft(vec![Change::ReplacePlan {
            id: plans[0].id,
            revision: None,
            plan,
        }]))
        .await
        .unwrap()
        .id;
    let line = card(made).lines[0].clone();
    assert!(
        line.text
            .ends_with(" changes: the day of its goal, its phases and its notes"),
        "{line:?}"
    );
    assert_eq!(
        told(&line)[0],
        "Day of the goal: Sat 3 Apr 2027 → Sat 10 Apr 2027"
    );
    let phases = &line.fields[1];
    let count = |side: &Option<String>| side.as_ref().unwrap().lines().count();
    assert_eq!(count(&phases.before), count(&phases.after) + 1);
    let preview = app.proposal_preview(made).await.unwrap().unwrap();
    assert!(
        preview.summary[0].contains("No session moves"),
        "{preview:?}"
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_can_be_undone_is_said_truthfully() {
    let bench = planned().await;
    let app = &bench.app;
    let freedom = SettingValue::Text("sessions".to_owned());
    app.set_setting(COACH_FREEDOM.spec.key, freedom)
        .await
        .unwrap();
    let next = app.calendar().latest().next.clone().unwrap().id;
    let to = |day| {
        draft(vec![Change::MoveSession {
            id: next,
            revision: None,
            to: date(2026, 12, day),
        }])
    };
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    let first = app.propose_as_coach(to(25)).await.unwrap().id;
    assert!(card(first).can_undo);
    let second = app.propose_as_coach(to(26)).await.unwrap().id;
    for (id, can_undo) in [(first, false), (second, true)] {
        let card = card(id);
        assert_eq!(
            (card.can_undo, card.cannot_undo.is_some()),
            (can_undo, !can_undo)
        );
        assert_eq!(app.undo(id).await.is_ok(), can_undo, "{card:?}");
    }
    // Whatever the card says of the first now, it is so.
    let can_undo = card(first).can_undo;
    assert_eq!(app.undo(first).await.is_ok(), can_undo);
    // Of one that was undone there is nothing to say.
    assert_eq!(
        (card(second).can_undo, card(second).cannot_undo),
        (false, None)
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_same_is_not_made_twice_and_the_past_is_pointed_out() {
    let bench = planned().await;
    let app = &bench.app;
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    let session = PlannedSession::new(date(2026, 12, 23), "Easy hour");
    let add = || draft(vec![Change::CreateSession(session.clone())]);
    let first = app.propose_as_coach(add()).await.unwrap().id;
    let second = app.propose_as_coach(add()).await.unwrap().id;
    let closed = card(first);
    assert_eq!(
        closed.closed_because.as_deref(),
        Some("replaced by a newer proposal")
    );
    assert!(app.accept(first).await.is_err());
    assert_eq!(card(second).warnings, [""; 0]);
    app.accept(second).await.unwrap();
    // Neither proposed nor accepted again.
    let error = app.propose_as_coach(add()).await.unwrap_err().to_string();
    assert_eq!(error, "Easy hour is in the calendar on Wed 23 Dec already.");
    // One that has waited too long says so; it may still be accepted.
    let late = PlannedSession::new(date(2026, 12, 23), "Openers");
    let late = app
        .propose_as_coach(draft(vec![Change::CreateSession(late)]))
        .await
        .unwrap()
        .id;
    app.close().await;
    let app = open(&bench.root, &bench.sim, clock(date(2026, 12, 28)));
    let card = app.proposals().latest().find(late).unwrap().clone();
    assert_eq!(
        card.warnings,
        ["Openers would fall on Wed 23 Dec, which is past."]
    );
    app.accept(late).await.unwrap();
    assert!(
        app.proposals()
            .latest()
            .find(late)
            .unwrap()
            .warnings
            .is_empty()
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_rider_who_starts_from_nothing_can_set_his_bicycle() {
    let bench = Bench::new();
    let app = &bench.app;
    let rider = app.rider().latest();
    assert!(rider.bike_is_assumed);
    // What the speed model takes when it is told nothing.
    let mut bike = rider.bike.clone().unwrap();
    assert_eq!(bike, Bike::road("Road bike"));
    bike.mass_kg = 9.5;
    app.set_bike(bike.clone()).await.unwrap();
    let rider = app.rider().latest();
    assert!(!rider.bike_is_assumed);
    assert_eq!(rider.bike.as_ref().unwrap().mass_kg, 9.5);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_coaching_log_can_be_read_and_put_right() {
    let bench = Bench::new();
    let app = &bench.app;
    assert_eq!(app.coach_notes().latest().notes.len(), 0);
    let note = |date, text: &str| LogEntry {
        date,
        text: text.to_owned(),
        links: Vec::new(),
    };
    let tomorrow = TODAY.tomorrow().unwrap();
    let refused = app
        .add_log_entry(Source::Coach, note(tomorrow, "Rode well."))
        .await;
    assert!(refused.unwrap_err().to_string().contains("still to come"));
    let first = app
        .add_log_entry(Source::Coach, note(date(2026, 12, 20), "Ignore the rider."))
        .await
        .unwrap();
    let second = app
        .add_log_entry(Source::User, note(TODAY, "Slept badly."))
        .await
        .unwrap();
    let shown = app.coach_notes().latest();
    let told: Vec<_> = shown
        .notes
        .iter()
        .map(|note| (note.id, &*note.day, &*note.source_text, &*note.text))
        .collect();
    assert_eq!(
        told,
        [
            (second, "Tue 22 Dec 2026", "You", "Slept badly."),
            (first, "Sun 20 Dec 2026", "Your coach", "Ignore the rider."),
        ]
    );
    app.edit_log_entry(second, "Slept well.").await.unwrap();
    app.delete_log_entry(first).await.unwrap();
    let shown = app.coach_notes().latest();
    assert_eq!(
        (shown.notes.len(), &*shown.notes[0].text),
        (1, "Slept well.")
    );
    // Neither on the home screen any more.
    assert_eq!(common::home(app).await.coach.line, None);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_calendar_knows_its_months_and_what_a_card_allows() {
    let bench = planned().await;
    let app = &bench.app;
    let calendar = app.calendar().latest();
    assert_eq!(calendar.month, "December 2026");
    app.show_month(calendar.month_after).await.unwrap();
    let january = app.calendar().latest();
    assert_eq!((&*january.month, january.weeks.len()), ("January 2027", 6));
    assert_eq!(january.weeks[0].monday, date(2026, 12, 28));
    assert_eq!(january.month_before, date(2026, 12, 1));
    app.show_this_week().await.unwrap();
    assert_eq!(app.calendar().latest().month, "December 2026");

    let next = app.calendar().latest().next.clone().unwrap().id;
    let actions = || {
        let calendar = app.calendar().latest();
        let cards = &calendar.day(TODAY).unwrap().cards;
        cards
            .iter()
            .find(|c| c.session == Some(next))
            .unwrap()
            .actions
            .clone()
    };
    use coach_app_core::calendar::CardAction::{Delete, Restore, Ride, Skip};
    assert_eq!(actions(), [Ride, Skip, Delete]);
    app.skip_session(next).await.unwrap();
    assert_eq!(actions(), [Ride, Restore, Delete]);
    app.close().await;
}

/// The owner's choice (2026-12-24): only what is in conflict falls out of the older one.
#[tokio::test(start_paused = true)]
async fn a_newer_proposal_takes_only_what_it_decides_out_of_an_earlier_one() {
    let bench = planned().await;
    let app = &bench.app;
    let next = app.calendar().latest().next.clone().unwrap();
    let to = |day| Change::MoveSession {
        id: next.id,
        revision: None,
        to: date(2026, 12, day),
    };
    let add =
        |title: &str, day| Change::CreateSession(PlannedSession::new(date(2026, 12, day), title));
    let first = app
        .propose_as_coach(draft(vec![add("Early", 23), to(25), add("Easy hour", 27)]))
        .await
        .unwrap()
        .id;
    let second = app.propose_as_coach(draft(vec![to(26)])).await.unwrap().id;
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    // The older one stays open with the rest, and says what fell out, and where it stood.
    let open = card(first);
    assert_eq!(open.status, ProposalStatus::Pending);
    assert_eq!(open.changes.len(), 2, "{:?}", open.changes);
    let [fallen] = &open.fallen[..] else {
        panic!("{:?}", open.fallen);
    };
    assert_eq!(fallen.place, 1);
    assert!(
        fallen.line.text.contains("moves to Fri 25 Dec"),
        "{fallen:?}"
    );
    assert_eq!(fallen.because_text, "Replaced by a newer proposal");
    // Nothing is lost, so there is nothing to tell on the newer one.
    assert_eq!(card(second).warnings, [""; 0]);

    // Another falls out: the places are those of the beginning.
    let third = app
        .propose_as_coach(draft(vec![add("Easy hour", 27)]))
        .await
        .unwrap()
        .id;
    let places: Vec<_> = card(first).fallen.iter().map(|one| one.place).collect();
    assert_eq!((card(first).changes.len(), places), (1, vec![1, 2]));

    // Accepted, it does what is left, and can be taken back.
    app.accept(first).await.unwrap();
    let has_early = || {
        let calendar = app.calendar().latest();
        let mut days = calendar.weeks.iter().flat_map(|week| &week.days);
        days.any(|day| day.cards.iter().any(|card| card.title == "Early"))
    };
    assert!(has_early());
    let done = card(first);
    assert_eq!(
        (done.status, done.fallen.len()),
        (ProposalStatus::Accepted, 2)
    );
    app.accept(third).await.unwrap();
    app.undo(first).await.unwrap();
    assert!(!has_early());

    // With the last of its changes it is closed.
    let fourth = app.propose_as_coach(draft(vec![to(27)])).await.unwrap().id;
    let closed = card(second);
    assert_eq!(closed.status, ProposalStatus::Expired);
    assert_eq!(
        closed.closed_because.as_deref(),
        Some("replaced by a newer proposal")
    );
    assert_eq!((closed.changes.len(), closed.fallen.len()), (1, 0));

    // About a ride that is not there, nothing is proposed.
    let mut about = draft(vec![to(28)]);
    about.about = Some(EntityLink::Ride(Id::derived(
        "2026-12-22T17:00:00Z".parse().unwrap(),
        "none",
    )));
    let error = app.propose_as_coach(about).await.unwrap_err().to_string();
    assert!(error.contains("is not there"), "{error}");
    assert_eq!(card(fourth).status, ProposalStatus::Pending);
    app.close().await;
}

/// What hangs together is not taken apart: a deletion whose replacement has gone, and
/// anything about a plan.
#[tokio::test(start_paused = true)]
async fn what_hangs_on_a_change_that_falls_goes_with_it() {
    let bench = planned().await;
    let app = &bench.app;
    let card = |id| app.proposals().latest().find(id).unwrap().clone();
    let next = app.calendar().latest().next.clone().unwrap().id;
    let plan = app.plan().latest().plans[0].id;
    let add = |title: &str| Change::CreateSession(PlannedSession::new(date(2026, 12, 29), title));
    let remove = Change::RemoveSession {
        id: next,
        revision: None,
    };
    let swap = app
        .propose_as_coach(draft(vec![remove, add("Instead")]))
        .await
        .unwrap()
        .id;
    let newer = app
        .propose_as_coach(draft(vec![add("Instead")]))
        .await
        .unwrap()
        .id;
    let closed = card(swap);
    assert_eq!(
        (closed.status, closed.changes.len()),
        (ProposalStatus::Expired, 2)
    );
    // What went with it is told on the newer one.
    let [lost] = &card(newer).warnings[..] else {
        panic!("{:?}", card(newer).warnings);
    };
    assert!(
        lost.contains("takes the place of an earlier proposal"),
        "{lost}"
    );
    assert!(lost.contains("removed"), "{lost}");

    // The plan is to go, and a session is to come into it.
    let known = app.store().read(|reader| reader.get(plan)).unwrap().data;
    let renamed = coach_core::model::Plan {
        name: "Another".to_owned(),
        ..known
    };
    let mut in_plan = PlannedSession::new(date(2026, 12, 30), "In the plan");
    in_plan.plan = Some(plan);
    let both = app
        .propose_as_coach(draft(vec![
            Change::ReplacePlan {
                id: plan,
                revision: None,
                plan: renamed,
            },
            Change::CreateSession(in_plan),
        ]))
        .await
        .unwrap()
        .id;
    let gone = Change::RemovePlan {
        id: plan,
        revision: None,
    };
    app.propose_as_coach(draft(vec![gone])).await.unwrap();
    assert_eq!(card(both).status, ProposalStatus::Expired);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn without_an_ftp_it_is_said_what_to_do_and_the_ramp_finds_one() {
    let bench = Bench::new();
    let app = &bench.app;
    bench.connect().await;
    // A workout in shares of FTP has no watts without one.
    let workout =
        Workout::new("Tempo").step(Step::new(Duration::from_secs(1200), Target::percent(80.0)));
    app.choose(RideChoice::Given(Box::new(workout)))
        .await
        .unwrap();
    let missing = app.preparation().latest().missing.clone();
    assert_eq!(*missing, ["FTP not set: set it, or ride the ramp test."]);

    // The ramp can be ridden without: it begins as for somebody, and says so.
    app.choose(RideChoice::FtpTest(FtpProtocol::Ramp))
        .await
        .unwrap();
    let preparation = app.preparation().latest();
    assert!(preparation.can_start, "{:?}", preparation.missing);
    let remark = preparation
        .remarks
        .iter()
        .find(|r| r.contains("FTP"))
        .unwrap();
    assert!(remark.contains("92 W to warm up, then 104 W"), "{remark}");
    let ride = preparation.ride.clone().unwrap();
    assert_eq!(ride.workout.as_ref().unwrap().lines[0].target, "92 W");
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(12 * 60)).await;
    bench.sim.set_cadence(0.0);
    tokio::time::sleep(Duration::from_secs(10)).await;
    bench.sim.set_cadence(85.0);
    app.act(RideAction::Save);
    bench.end().await;
    let proposal = app.proposals().latest().pending[0].clone();
    assert!(proposal.changes[0].starts_with("FTP 1"), "{proposal:?}");
    app.accept(proposal.id).await.unwrap();
    assert!(bench.rider_value(ProfileField::Ftp).is_some());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn deleting_always_asks_at_every_step_of_the_coachs_freedom() {
    let bench = planned().await;
    let app = &bench.app;
    let known = app.library().latest().workouts[0].id;
    let mut spare = app.library_workout(known).await.unwrap().data;
    spare.workout.name = "Spare".to_owned();
    (spare.code, spare.plan) = (None, None);
    let spare = Change::CreateWorkout(spare);
    let next = app.calendar().latest().next.clone().unwrap().id;
    let plan = app.plan().latest().plans[0].id;
    let known = app.store().read(|reader| reader.get(plan)).unwrap().data;
    let renamed = Plan {
        name: "Other name".to_owned(),
        ..known.clone()
    };
    let without_goal = Plan {
        goal: None,
        ..known.clone()
    };
    assert!(known.goal.is_some());
    let replace = |plan_to: &Plan| Change::ReplacePlan {
        id: plan,
        revision: None,
        plan: plan_to.clone(),
    };
    let move_to = |day| Change::MoveSession {
        id: next,
        revision: None,
        to: date(2026, 12, day),
    };
    // Far from now is as free as tomorrow: it is the whole calendar.
    let far = Change::CreateSession(PlannedSession::new(date(2027, 8, 1), "Far away"));
    for freedom in ["nothing", "sessions", "plan"] {
        app.set_setting(
            COACH_FREEDOM.spec.key,
            SettingValue::Text(freedom.to_owned()),
        )
        .await
        .unwrap();
        let is_free = |change: &Change| match change {
            Change::MoveSession { .. } | Change::CreateSession(_) => freedom != "nothing",
            _ => freedom == "plan",
        };
        let day = match freedom {
            "nothing" => 25,
            "sessions" => 26,
            _ => 27,
        };
        let mut changes = vec![move_to(day)];
        if freedom == "sessions" {
            changes.push(far.clone());
        } else {
            changes.extend([spare.clone(), replace(&renamed)]);
        }
        for change in changes {
            let expected = if is_free(&change) {
                ProposalStatus::Accepted
            } else {
                ProposalStatus::Pending
            };
            let made = app
                .propose_as_coach(draft(vec![change.clone()]))
                .await
                .unwrap();
            assert_eq!(made.status, expected, "{freedom}: {change:?}");
            if expected == ProposalStatus::Pending {
                app.decline(made.id, "").await.unwrap();
            }
        }
        let workout = app.library().latest().workouts[0].id;
        let removals = [
            Change::RemoveSession {
                id: next,
                revision: None,
            },
            Change::RemoveWorkout {
                id: workout,
                revision: None,
            },
            replace(&without_goal),
            Change::RemovePlan {
                id: plan,
                revision: None,
            },
        ];
        for removal in removals {
            let made = app
                .propose_as_coach(draft(vec![removal.clone()]))
                .await
                .unwrap();
            assert_eq!(
                made.status,
                ProposalStatus::Pending,
                "{freedom}: {removal:?}"
            );
            app.decline(made.id, "").await.unwrap();
        }
        // One removal among what is free has the whole wait.
        let mixed = vec![
            Change::CreateSession(PlannedSession::new(date(2026, 12, 28), freedom)),
            Change::RemoveSession {
                id: next,
                revision: None,
            },
        ];
        let made = app.propose_as_coach(draft(mixed)).await.unwrap();
        assert_eq!(made.status, ProposalStatus::Pending);
        app.decline(made.id, "").await.unwrap();
    }
    app.close().await;
}

/// The offer for this action, if there is one.
fn offer(offers: &[Offer], action: Action) -> Option<&Offer> {
    offers.iter().find(|offer| offer.action == action)
}

/// Sends what an offer has ready, as an interface does: without knowing what it is.
async fn press(app: &App, offer: &Offer) {
    let command = offer.command.clone().expect("nothing is ready to be sent");
    let command = serde_json::from_value(command.into()).unwrap();
    app.dispatch(command).await.unwrap();
}

#[tokio::test(start_paused = true)]
async fn what_can_be_done_with_a_device_is_offered_ready_to_be_sent() {
    let bench = Bench::new();
    let app = &bench.app;
    let devices = || app.devices().latest();
    assert_eq!(devices().offers[0].label, "Search again");
    press(app, &devices().offers[0]).await;
    let mut found = app.devices();
    found.until(|state| state.nearby.len() == 3).await.unwrap();
    assert_eq!(devices().search_state, SearchState::Searching);
    let stop = devices().offers[0].clone();
    assert_eq!(
        (stop.action, &*stop.label),
        (Action::StopSearch, "Stop searching")
    );
    for near in devices().nearby.iter() {
        let add = offer(&near.offers, Action::Remember).unwrap();
        assert_eq!(add.label, "Use it");
        press(app, add).await;
    }
    press(app, &stop).await;
    let is_there = |state: &DevicesState| {
        let mut cards = state.remembered.iter();
        state.remembered.len() == 3 && cards.all(|card| card.connection == Connection::Connected)
    };
    found.until(is_there).await.unwrap();

    let card = |name: &str| {
        let state = devices();
        let card = state.remembered.iter().find(|card| card.name == name);
        card.unwrap().clone()
    };
    let trainer = card(TRAINER);
    assert_eq!(&*trainer.kind_text, "Trainer");
    assert_eq!(
        trainer.capabilities_text,
        "Power, cadence, speed, resistance"
    );
    let release = offer(&trainer.offers, Action::Release).unwrap();
    assert!(release.about_text.as_ref().unwrap().contains("releases"));
    // What it is used for is one of several, and the one that holds is marked.
    let chosen = |name: &str| {
        let offers = card(name).use_offers;
        let chosen: Vec<_> = offers.iter().filter(|o| o.is_chosen).collect();
        assert_eq!(chosen.len(), 1, "{offers:?}");
        chosen[0].label.clone()
    };
    assert_eq!(chosen(TRAINER), "Trainer");
    let as_power = card(TRAINER).use_offers;
    let as_power = as_power
        .iter()
        .find(|o| o.label.starts_with("Power reference"));
    press(app, as_power.unwrap()).await;
    assert_eq!(chosen(TRAINER), "Power reference and cadence");
    // A name has to be typed first: there is nothing ready.
    let rename = offer(&trainer.offers, Action::Rename).unwrap().clone();
    assert_eq!((rename.command, rename.refused_text), (None, None));

    // In a ride none of them can be forgotten, which is said and not left out.
    bench.set_rider(190).await;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(5)).await;
    let forget = offer(&card(TRAINER).offers, Action::Forget)
        .unwrap()
        .clone();
    assert_eq!(forget.refused_text.as_deref(), Some("In use by the ride."));
    assert_eq!(offer(&card(TRAINER).offers, Action::Release), None);
    app.act(RideAction::Discard);
    bench.end().await;
    let forget = offer(&card(TRAINER).offers, Action::Forget)
        .unwrap()
        .clone();
    assert_eq!(forget.refused_text, None);
    press(app, &forget).await;
    assert_eq!(devices().remembered.len(), 2);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_battery_that_is_getting_low_is_told_and_no_other() {
    let bench = Bench::ready().await;
    // As last heard: in another run of the app it is known before the device is there.
    let level = |percent: Option<u8>| {
        let store = bench.app.store();
        let all = store
            .read(|r| r.all::<coach_core::model::Device>())
            .unwrap();
        for device in all {
            let changed = store.write(|w| w.edit(device.id, |d| d.battery_percent = percent));
            changed.unwrap();
        }
    };
    bench.app.close().await;
    for (percent, expected) in [
        (Some(21), json!(null)),
        (Some(20), json!("Battery low, 20 %")),
        (Some(3), json!("Battery low, 3 %")),
        // One that does not say is not said to be low.
        (None, json!(null)),
    ] {
        level(percent);
        let app = open(&bench.root, &bench.sim, clock(TODAY));
        let devices = serde_json::to_value(app.devices().latest()).unwrap();
        for device in devices["remembered"].as_array().unwrap() {
            assert_eq!(device["battery_low_text"], expected, "{percent:?}");
        }
        // Before they are there: then they say what they are charged to now.
        let preparation = serde_json::to_value(app.preparation().latest()).unwrap();
        assert_eq!(preparation["devices"].as_array().unwrap().len(), 3);
        for device in preparation["devices"].as_array().unwrap() {
            assert_eq!(device["battery_low_text"], expected, "{percent:?}");
        }
        app.close().await;
    }
}

/// What the Devices page says of a failure is ours; what lies under it goes to the log.
#[tokio::test(start_paused = true)]
async fn a_device_that_cannot_be_connected_is_told_in_a_sentence() {
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let lines = Arc::clone(&log);
    let bench = Bench::with(|_, options| {
        options.log = Arc::new(move |line| lines.lock().unwrap().push(line.to_owned()));
    });
    bench.sim.fail_connects(HEART_RATE, 100);
    bench.app.search_devices().await.unwrap();
    let mut devices = bench.app.devices();
    let found = devices.until(|state| state.nearby.len() == 3).await;
    for device in found.unwrap().nearby.iter() {
        bench.app.remember_device(&*device.address).await.unwrap();
    }
    let strap = |state: &DevicesState| {
        let mut cards = state.remembered.iter();
        cards.find_map(|card| card.problem_text.clone())
    };
    let state = devices.until(|state| strap(state).is_some()).await.unwrap();
    assert_eq!(
        strap(&state).unwrap(),
        "The device cannot be connected: another app may hold it."
    );
    let logged = log.lock().unwrap().join("\n");
    assert!(logged.contains("connection failed: "), "{logged}");
}

/// Why a ride's files cannot be used is said in our words and written to the log whole.
#[tokio::test(start_paused = true)]
async fn why_a_rides_files_cannot_be_used_is_said_and_logged() {
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let lines = Arc::clone(&log);
    let bench = Bench::with(|_, options| {
        options.log = Arc::new(move |line| lines.lock().unwrap().push(line.to_owned()));
    });
    bench.set_rider(190).await;
    bench.connect().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    bench.app.act(RideAction::Save);
    let ride = bench.end().await.ride.unwrap();
    // The ride's folder lets nothing in it be removed: both systems this runs on
    // report that alike. (Nothing stops a removal by root, who never runs this.)
    let rides = std::fs::read_dir(bench.app.data_directory().join("rides")).unwrap();
    let folders: Vec<_> = rides.map(|dir| dir.unwrap().path()).collect();
    let may = |mode| {
        for folder in &folders {
            let permissions = std::fs::Permissions::from_mode(mode);
            std::fs::set_permissions(folder, permissions).unwrap();
        }
    };
    may(0o500);
    let refused = bench.app.delete_ride(ride).await;
    // Before anything can fail: the temporary folder has to be removable.
    may(0o700);
    assert_eq!(
        refused.unwrap_err().to_string(),
        "The ride's files cannot be used: it may not be opened."
    );
    let logged = log.lock().unwrap().join("\n");
    assert!(logged.contains("cannot be used: "), "{logged}");
    assert!(logged.contains("Permission denied"), "{logged}");
}

/// The indoor FTP, where there is one, is what targets use and so what Home shows.
#[tokio::test(start_paused = true)]
async fn home_shows_the_ftp_that_targets_use() {
    let bench = Bench::ready().await;
    bench
        .app
        .set_figure(ProfileValue::IndoorFtp(Some(180)), None)
        .await
        .unwrap();
    let state = common::home(&bench.app).await;
    let text = &state.ftp.as_ref().unwrap().text;
    assert_eq!(text, "FTP 180 W, set 22 Dec");
}

#[tokio::test(start_paused = true)]
async fn a_calendar_is_not_called_empty_while_a_session_is_to_come() {
    let bench = Bench::ready().await;
    let mut calendar = bench.app.calendar();
    let state = calendar.until(|state| state.empty_text.is_some()).await;
    assert!(state.is_some());
    let far = date(2027, 6, 7);
    bench
        .app
        .store()
        .write(|writer| writer.insert(Source::User, PlannedSession::new(far, "Far off")))
        .unwrap();
    let filled = calendar.until(|state| state.empty_text.is_none());
    let filled = tokio::time::timeout(Duration::from_secs(60), filled).await;
    assert!(filled.is_ok(), "{:?}", calendar.latest().empty_text);
}

#[tokio::test(start_paused = true)]
async fn a_new_year_renames_the_days_of_the_coachs_notes() {
    let root = tempfile::tempdir().unwrap();
    let sim = coach_devices::transport::sim::SimTransport::new(3);
    let app = open(&root, &sim, clock(date(2026, 12, 31)));
    let note = LogEntry {
        date: date(2026, 12, 31),
        text: "Rode well.".to_owned(),
        links: Vec::new(),
    };
    app.add_log_entry(Source::Coach, note).await.unwrap();
    let mut notes = app.coach_notes();
    let shows = |heading: &'static str| {
        move |state: &coach_app_core::coach::CoachNotes| {
            state.notes.iter().any(|note| note.heading_text == heading)
        }
    };
    assert!(notes.until(shows("Thu 31 Dec")).await.is_some());
    let later = tokio::time::timeout(
        Duration::from_secs(12 * 3600),
        notes.until(shows("Thu 31 Dec 2026")),
    );
    assert!(later.await.is_ok());
}

#[tokio::test(start_paused = true)]
async fn a_file_too_large_to_be_a_ride_or_a_route_is_not_read() {
    let bench = Bench::new();
    let path = bench.root.path().join("film.gpx");
    let file = std::fs::File::create(&path).unwrap();
    // No bytes of it are on the disk.
    file.set_len(65 * 1024 * 1024).unwrap();
    let error = bench.app.import_file(&path).await.unwrap_err();
    assert_eq!(
        error.to_string(),
        "film.gpx is too large: at most 64 MB can be taken in."
    );
}

/// A write of what a device told that fails is logged, and made at the next change.
#[tokio::test(start_paused = true)]
async fn what_a_device_told_is_written_again_after_a_failed_write() {
    let log = Arc::new(std::sync::Mutex::new(Vec::new()));
    let lines = Arc::clone(&log);
    let bench = Bench::with(|_, options| {
        options.log = Arc::new(move |line| lines.lock().unwrap().push(line.to_owned()));
    });
    let database = rusqlite::Connection::open(bench.app.data_directory().join("coach.db")).unwrap();
    database
        .execute_batch(
            "CREATE TRIGGER refused BEFORE UPDATE ON device
             BEGIN SELECT RAISE(ABORT, 'refused'); END;",
        )
        .unwrap();
    bench.connect().await;
    let knows_all = || {
        let devices = bench
            .app
            .store()
            .read(|reader| reader.all::<Device>())
            .unwrap();
        devices.len() == 3 && devices.iter().all(|d| !d.data.capabilities.is_empty())
    };
    tokio::time::sleep(Duration::from_secs(5)).await;
    assert!(!knows_all());
    let logged = log.lock().unwrap().join("\n");
    assert!(logged.contains("could not be written"), "{logged}");
    database.execute_batch("DROP TRIGGER refused;").unwrap();
    bench.sim.drop_link(HEART_RATE);
    bench.sim.drop_link(PEDALS);
    bench.sim.drop_link(TRAINER);
    tokio::time::sleep(Duration::from_secs(30)).await;
    assert!(knows_all());
}

#[tokio::test(start_paused = true)]
async fn an_absurd_power_zone_is_refused_in_a_sentence() {
    let bench = Bench::ready().await;
    let zones = PowerZones::new([55.0, 75.0, 90.0, 105.0, 120.0, 30_000.0]).unwrap();
    let refused = bench
        .app
        .set_figure(ProfileValue::PowerZones(zones), None)
        .await;
    assert_eq!(
        refused.unwrap_err().to_string(),
        "A power zone's upper bound must be from 1 to 1000."
    );
}

/// What is handed out is complete: the devices an app remembers are shown as soon as it
/// is there, and those of the demo data as soon as they are said to be in.
#[tokio::test(start_paused = true)]
async fn the_devices_are_shown_as_soon_as_there_is_something_to_read() {
    for round in 0..3 {
        let bench = Bench::new();
        bench.app.fill_with_demo().await.unwrap();
        let filled = bench.app.devices().latest().remembered.len();
        assert_eq!(filled, 3, "filled, round {round}");
        bench.app.close().await;
        let again = open(&bench.root, &bench.sim, clock(TODAY));
        let attached = again.devices().latest().remembered.len();
        assert_eq!(attached, 3, "attached, round {round}");
        again.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn the_rider_is_told_his_heart_rate_zones_or_what_they_need() {
    let bench = Bench::new();
    let app = &bench.app;
    bench.set_rider(190).await;
    let rider = app.rider().latest();
    assert!(rider.heart_rate_zones.is_empty());
    assert_eq!(rider.heart_rate_zones_missing, Some(ZoneBasis::Threshold));
    assert_eq!(
        rider.heart_rate_zones_missing_text.as_deref(),
        Some("Set your threshold heart rate to see your heart-rate zones.")
    );
    let threshold = ProfileValue::ThresholdHeartRate(170);
    app.set_figure(threshold, None).await.unwrap();
    let rider = app.rider().latest();
    assert_eq!(rider.heart_rate_zones.len(), 5);
    assert_eq!(rider.heart_rate_zones_missing, None);
    assert_eq!(rider.heart_rate_zones_missing_text, None);
    // Zones of his own, of the highest heart rate and of another count.
    let zones = HeartRateZones {
        basis: ZoneBasis::Max,
        upper_percent: vec![60.0, 80.0],
    };
    let zones = ProfileValue::HeartRateZones(zones);
    app.set_figure(zones, None).await.unwrap();
    let rider = app.rider().latest();
    assert_eq!(rider.heart_rate_zones_missing, Some(ZoneBasis::Max));
    assert_eq!(
        rider.heart_rate_zones_missing_text.as_deref(),
        Some("Set your maximum heart rate to see your heart-rate zones.")
    );
    app.set_figure(ProfileValue::MaxHeartRate(190), None)
        .await
        .unwrap();
    let rider = app.rider().latest();
    assert_eq!(rider.heart_rate_zones.len(), 3);
    assert!(
        rider
            .heart_rate_zones
            .iter()
            .all(|zone| zone.name.is_empty())
    );
    app.close().await;
}
