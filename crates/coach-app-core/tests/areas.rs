//! Each area by itself: its commands, and what its state shows afterwards.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use coach_app_core::calendar::CardStatus;
use coach_app_core::devices::{Connection, DeviceUse, DevicesState, LiveValue};
use coach_app_core::ftp_test::FtpProtocol;
use coach_app_core::library::{FileImport, LibraryFilter};
use coach_app_core::prepare::{Place, PowerSource, RideChoice, RideKind};
use coach_app_core::review::{Annotation, PlanVerdict, Publication, ReviewState, Transfer};
use coach_app_core::ride::{RideAction, RideStage, TrainerEnd};
use coach_app_core::settings::Zoom;
use coach_app_core::{App, AppError, CourseChoice, DataDir, DeviceSource, Options};
use coach_core::model::settings::{COACH_FREEDOM, SettingValue, ZOOM};
use coach_core::model::{
    Bike, Change, DeviceRole, Draft, Id, LogEntry, PlannedSession, ProfileEntry, ProfileField,
    ProfileValue, ProposalStatus, Ride, Source,
};
use coach_devices::transport::sim::{HEART_RATE, PEDALS, TRAINER};
use common::{Bench, EXAMPLE_PLAN, TODAY, clock, open};
use jiff::civil::date;

/// A bench with the example plan and a rider, without devices.
async fn planned() -> Bench {
    let bench = Bench::new();
    bench.set_rider(190).await;
    bench.app.import_file(EXAMPLE_PLAN).await.unwrap();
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
    assert_eq!(whole_week - less, 3600.0);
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

    app.show_weeks(date(2027, 3, 31), 2).await.unwrap();
    let calendar = app.calendar().latest();
    assert_eq!(calendar.weeks.len(), 2);
    assert_eq!(calendar.weeks[0].monday, date(2027, 3, 29));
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
    assert_eq!(library.workouts.len(), 13);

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
    assert!(error.starts_with("x.json: steps[0].target"), "{error}");
    let error = app.check_workout(wrong).await.unwrap_err().to_string();
    assert!(error.contains("steps[0].target"), "{error}");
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
    } = imported
    else {
        panic!("{imported:?}");
    };
    let again = app.import("bryton.fit", bytes).await.unwrap();
    assert_eq!(
        again,
        FileImport::Ride {
            ride,
            is_known: true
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
    let review = app.ride_review(ride, 50).await.unwrap();
    assert!(review.is_imported && review.series.power_w.len() <= 50);
    assert_eq!(*app.review().latest(), ReviewState::Closed);
    app.close().await;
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
    assert!(matches!(review().publication, Publication::NotAvailable(_)));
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

    // Nothing can be published yet: the setting says so too, and an answer is refused
    // instead of waiting for ever.
    let settings = app.settings().latest();
    let strava = settings
        .items
        .iter()
        .find(|i| i.key == "strava.publish")
        .unwrap();
    assert!(
        strava
            .unavailable
            .as_ref()
            .unwrap()
            .contains("not available yet")
    );
    assert_eq!(
        settings
            .items
            .iter()
            .filter(|i| i.unavailable.is_some())
            .count(),
        1
    );
    for answer in [true, false] {
        let refused = app.answer_publication(ride, answer).await.unwrap_err();
        assert_eq!(Some(&refused.to_string()), strava.unavailable.as_ref());
    }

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

    app.import_file(EXAMPLE_PLAN).await.unwrap();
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
async fn a_plan_is_looked_at_exported_and_put_aside() {
    let bench = planned().await;
    let app = &bench.app;
    let plan = app.plan().latest().active.clone().unwrap();
    let phases: Vec<_> = plan
        .phases
        .iter()
        .map(|span| (&*span.phase.name, span.first_week, span.last_week))
        .collect();
    assert_eq!(
        phases,
        [
            ("Restart", 0, 3),
            ("Base", 4, 7),
            ("Build", 8, 11),
            ("Specific", 12, 14),
            ("Taper", 15, 16)
        ]
    );
    assert_eq!(plan.weeks[2].label, "21 Dec");
    assert!(plan.highest_load >= plan.weeks[2].totals.planned_load);
    let file = app.export_plan(plan.id).await.unwrap();
    app.archive_plan(plan.id, true).await.unwrap();
    assert!(app.plan().latest().active.is_none());
    assert!(app.plan().latest().plans[0].is_archived);
    let imported = app.import("again.json", file.into()).await.unwrap();
    let FileImport::Plan { plan: copy, .. } = imported else {
        panic!("{imported:?}");
    };
    assert_eq!(app.plan().latest().active.as_ref().unwrap().id, copy);
    app.delete_plan(copy).await.unwrap();
    assert!(app.plan_overview(copy).await.is_err());
    assert!(app.plan_overview(plan.id).await.unwrap().is_some());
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
    app.import_file(EXAMPLE_PLAN).wait().unwrap();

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
    app.search_devices();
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
    let plan = app.plan().latest().active.clone().unwrap();
    assert_eq!(plan.current_week, Some(2));
    assert!(plan.weeks[1].totals.done_load > 100.0);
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
    assert_eq!(app.fitness().latest().power_curve.len(), 18);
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
        "it cannot be taken back: \"Sweet spot 3 × 10\" has been changed since"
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
    let line = || app.calendar().latest().coach_line.clone();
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
    assert_eq!(later.calendar().latest().coach_line, None);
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
    assert!(
        long.unavailable
            .as_ref()
            .unwrap()
            .contains("Ride the ramp test")
    );
    app.choose(RideChoice::FtpTest(FtpProtocol::Ramp))
        .await
        .unwrap();
    assert!(app.preparation().latest().can_start);
    app.choose(RideChoice::FtpTest(FtpProtocol::TwentyMinutes))
        .await
        .unwrap();
    let preparation = app.preparation().latest();
    assert!(!preparation.can_start);
    assert_eq!(Some(&preparation.missing[0]), long.unavailable.as_ref());
    assert!(matches!(app.start_ride().await, Err(AppError::NotReady(_))));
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
    assert!(
        said.contains("before a second of it was recorded"),
        "{said}"
    );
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
    let line = app.calendar().latest().coach_line.clone().unwrap();
    assert_eq!(line.undo, Some(free.id));
    assert_eq!(
        line.text,
        format!("Changed without asking: {}. You can undo it.", text[0])
    );

    // Removed, it still has its name and its day.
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
    assert_eq!(
        card(removed).changes,
        [format!("Sat 26 Dec: {} is removed", next.title)]
    );
    // Taken back, the line goes back to what was changed before.
    app.undo(removed).await.unwrap();
    let line = app.calendar().latest().coach_line.clone().unwrap();
    assert_eq!(line.undo, Some(free.id));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposal_is_previewed_as_it_would_be_carried_out() {
    let bench = planned().await;
    let app = &bench.app;
    let plan = app.plan().latest().active.clone().unwrap().id;
    let next = app.calendar().latest().next.clone().unwrap().id;
    // Skipped, it is not among those that go with their plan.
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
    assert!(preview.sessions.iter().all(|session| session.date != TODAY));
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
        (&*device.role_text, &*device.connection_text),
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
    assert!(!review.can_publish);
    assert!(review.publication_text.contains("not available yet"));
    let calendar = app.calendar().latest();
    let card = &calendar.day(TODAY).unwrap().cards[0];
    assert_eq!(card.status_text, "Done");
    let plan = app.plan().latest().active.clone().unwrap();
    assert_eq!(
        plan.goal_text.as_deref(),
        Some("Sat 3 Apr 2027 · in 102 days")
    );
    assert_eq!(plan.week_text.as_deref(), Some("Week 3 of 17"));
    let system = app.system().latest();
    assert_eq!(system.coach_status, "Not looked at yet.");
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
