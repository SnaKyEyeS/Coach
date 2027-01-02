//! Rides from files and the sessions they were: when the app asks, what an answer does,
//! dragging a ride onto a session, and parting the two again.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
mod examples;

use std::collections::BTreeMap;
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::calendar::{CalendarCard, CardStatus, Moved};
use coach_app_core::command::{Answer, Command};
use coach_app_core::library::FileImport;
use coach_app_core::offer::Offer;
use coach_app_core::prepare::RideChoice;
use coach_app_core::review::Annotation;
use coach_app_core::ride::RideAction;
use coach_app_core::ride_link::{LinkQuestion, RideLink};
use coach_app_core::wire::{Area, Snapshot};
use coach_core::model::{Id, PlannedSession, Ride, SessionStatus, Source};
use common::{Bench, TODAY, clock, open};
use jiff::ToSpan as _;
use jiff::civil::Date;
use serde_json::Value;

const YESTERDAY: Date = jiff::civil::date(2026, 12, 21);
const TOMORROW: Date = jiff::civil::date(2026, 12, 23);

/// A FIT file of a short ride of a day, as any recorder makes one: our own.
async fn fit_of(day: Date) -> Vec<u8> {
    let bench = Bench::with(|_, options| options.clock = clock(day));
    bench.set_rider(190).await;
    bench.connect().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    bench.app.act(RideAction::Save);
    let ride = bench.end().await.ride.unwrap();
    let file = bench.app.fit_file(ride).await.unwrap();
    let bytes = std::fs::read(file).unwrap();
    bench.app.close().await;
    bytes
}

/// What was written to the store is shown by the time a command is answered.
async fn flush(app: &App) {
    app.close_plan().await.unwrap();
}

async fn plan(app: &App, date: Date, title: &str) -> Id<PlannedSession> {
    let session = PlannedSession::new(date, title);
    let id = app
        .store()
        .write(|writer| Ok(writer.insert(Source::User, session.clone())?.id))
        .unwrap();
    flush(app).await;
    id
}

async fn take_in(app: &App, bytes: &[u8]) -> Id<Ride> {
    let FileImport::Ride { ride, .. } = app.import("ride.fit", bytes.to_vec()).await.unwrap()
    else {
        panic!("not a ride");
    };
    ride
}

fn question(app: &App) -> Option<LinkQuestion> {
    app.link_question().latest().question.clone()
}

async fn session(app: &App, id: Id<PlannedSession>) -> PlannedSession {
    app.planned_session(id).await.unwrap().data
}

/// The command of an offer.
fn of(offer: &Offer) -> Command {
    let command = Value::Object(offer.command.clone().unwrap());
    serde_json::from_value(command).unwrap()
}

/// Sends a command, as the interface does that of an offer.
async fn send(app: &App, command: &Command) -> Answer {
    app.dispatch(command.clone()).await.unwrap()
}

async fn moved(app: &App, command: &Command) -> Moved {
    let Answer::Moved(moved) = send(app, command).await else {
        panic!("no links");
    };
    *moved
}

fn card_of(app: &App, date: Date, ride: Id<Ride>) -> CalendarCard {
    let calendar = app.calendar().latest();
    let cards = &calendar.day(date).unwrap().cards;
    cards
        .iter()
        .find(|card| card.ride == Some(ride))
        .unwrap()
        .clone()
}

fn assert_open(session: &PlannedSession, date: Date) {
    assert_eq!(
        (session.status, session.ride, session.date),
        (SessionStatus::Planned, None, date)
    );
}

#[tokio::test(start_paused = true)]
async fn one_ride_and_one_session_are_asked_about_and_link_and_undo_do_as_said() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let long = plan(app, TODAY, "Long ride, Zone 2").await;
    assert_eq!(question(app), None);
    let ride = take_in(app, &bytes).await;
    flush(app).await;
    let asked = question(app).unwrap();
    assert_eq!(
        asked.caption_text.as_deref(),
        Some("Imported ride · Tue 22 Dec · 40 s")
    );
    assert_eq!(asked.title_text, "Was this Long ride, Zone 2?");
    assert!(asked.rows.is_empty());
    assert_eq!(asked.link.label, "Link");
    assert_eq!(asked.refuse.as_ref().unwrap().label, "No");

    let made = moved(app, &of(&asked.link)).await;
    assert_eq!(made.text, "Linked to Long ride, Zone 2");
    assert_eq!(made.id, long.to_string());
    flush(app).await;
    assert_eq!(question(app), None);
    let done = session(app, long).await;
    assert_eq!(
        (done.status, done.ride, done.date, done.moved_from),
        (SessionStatus::Done, Some(ride), TODAY, None)
    );
    // One card, by the session's name; the file's own name is told in the pop-up.
    let cards = app.calendar().latest().day(TODAY).unwrap().cards.clone();
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].title, "Long ride, Zone 2");
    assert!(cards[0].link_targets.is_empty());
    let review = app.ride_review(ride, 10).await.unwrap();
    assert_eq!(review.title, "Long ride, Zone 2");
    assert_eq!(review.file_title_text.as_deref(), Some("Indoor ride"));
    assert_eq!(review.unlink.unwrap().label, "Unlink");

    send(app, &of(&made.undo)).await;
    flush(app).await;
    assert_open(&session(app, long).await, TODAY);
    assert_eq!(question(app).unwrap().title_text, asked.title_text);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_name_the_rider_gave_stays_on_the_card() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let long = plan(app, TODAY, "Long ride").await;
    let ride = take_in(app, &bytes).await;
    app.fulfil_session(long, ride).await.unwrap();
    app.annotate_ride(ride, Annotation::Title(Some("With the club".to_owned())))
        .await
        .unwrap();
    assert_eq!(card_of(app, TODAY, ride).title, "With the club");
    let review = app.ride_review(ride, 10).await.unwrap();
    assert_eq!(review.title, "With the club");
    assert_eq!(review.file_title_text.as_deref(), Some("Indoor ride"));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_day_that_leaves_doubt_is_not_asked_about() {
    let today = fit_of(TODAY).await;
    let yesterday = fit_of(YESTERDAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    // No session.
    let ride = take_in(app, &today).await;
    flush(app).await;
    assert_eq!(question(app), None);
    // Two sessions.
    let one = plan(app, TODAY, "One").await;
    assert!(question(app).is_some());
    let two = plan(app, TODAY, "Two").await;
    assert_eq!(question(app), None);
    // One of them skipped: one is left to do.
    app.skip_session(two).await.unwrap();
    assert_eq!(question(app).unwrap().title_text, "Was this One?");
    // Skipped, or done: none.
    app.skip_session(one).await.unwrap();
    assert_eq!(question(app), None);
    app.restore_session(one).await.unwrap();
    app.store()
        .write(|writer| writer.edit(one, |one| one.status = SessionStatus::Done))
        .unwrap();
    flush(app).await;
    assert_eq!(question(app), None);
    app.restore_session(one).await.unwrap();
    // A ride that is linked already.
    app.fulfil_session(one, ride).await.unwrap();
    plan(app, TODAY, "Three").await;
    assert_eq!(question(app), None);
    app.delete_ride(ride).await.unwrap();
    // Two rides of a day with one session.
    plan(app, YESTERDAY, "Yesterday").await;
    take_in(app, &yesterday).await;
    flush(app).await;
    assert!(question(app).is_some());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn two_rides_of_one_day_are_not_asked_about_and_one_the_app_recorded_is_not() {
    let first = fit_of(TODAY).await;
    let second = {
        // Another hour of the same day: another ride.
        let bench = Bench::with(|_, options| {
            let inner = clock(TODAY);
            options.clock = std::sync::Arc::new(move || inner().checked_sub(3.hours()).unwrap());
        });
        bench.set_rider(190).await;
        bench.connect().await;
        bench.app.choose(RideChoice::Free).await.unwrap();
        bench.app.start_ride().await.unwrap();
        bench.ride_for(Duration::from_secs(40)).await;
        bench.app.act(RideAction::Save);
        let ride = bench.end().await.ride.unwrap();
        std::fs::read(bench.app.fit_file(ride).await.unwrap()).unwrap()
    };
    let bench = Bench::ready().await;
    let app = &bench.app;
    plan(app, TODAY, "One").await;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    app.act(RideAction::Save);
    bench.end().await;
    flush(app).await;
    assert_eq!(question(app), None, "the app's own ride");
    let bench = Bench::new();
    let app = &bench.app;
    plan(app, TODAY, "One").await;
    let ride = take_in(app, &first).await;
    let other = take_in(app, &second).await;
    assert_ne!(ride, other);
    flush(app).await;
    assert_eq!(question(app), None, "two rides");
    app.delete_ride(other).await.unwrap();
    assert!(question(app).is_some());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn no_is_kept_and_closing_lasts_until_the_app_is_started_again() {
    let today = fit_of(TODAY).await;
    let yesterday = fit_of(YESTERDAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    plan(app, TODAY, "Today").await;
    let refused = take_in(app, &today).await;
    flush(app).await;
    let asked = question(app).unwrap();
    let no = of(&asked.refuse.unwrap());
    assert_eq!(send(app, &no).await, Answer::Done);
    flush(app).await;
    assert_eq!(question(app), None);
    plan(app, YESTERDAY, "Yesterday").await;
    take_in(app, &yesterday).await;
    flush(app).await;
    let close = of(&question(app).unwrap().put_off);
    send(app, &close).await;
    assert_eq!(question(app), None);
    let root = bench.root;
    app.close().await;
    let app = open(&root, &bench.sim, clock(TODAY));
    flush(&app).await;
    let asked = question(&app).unwrap();
    assert_eq!(asked.title_text, "Was this Yesterday?");
    assert!(card_of(&app, TODAY, refused).link_targets.len() == 2);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn several_are_asked_at_once_and_an_unticked_one_is_refused() {
    let days = [YESTERDAY, TODAY, TOMORROW];
    let mut files = Vec::new();
    for day in days {
        files.push(fit_of(day).await);
    }
    let bench = Bench::new();
    let app = &bench.app;
    let mut sessions = Vec::new();
    let mut rides = Vec::new();
    for (day, file) in days.into_iter().zip(&files) {
        sessions.push(plan(app, day, &format!("Of the {}th", day.day())).await);
        rides.push(take_in(app, file).await);
    }
    flush(app).await;
    let asked = question(app).unwrap();
    assert_eq!(asked.title_text, "Were these your planned sessions?");
    assert_eq!(asked.caption_text, None);
    assert_eq!(asked.refuse, None);
    assert_eq!(asked.link.label, "Link 3");
    let texts: Vec<_> = asked
        .rows
        .iter()
        .map(|row| (&*row.ride_text, &*row.session_text, row.is_ticked))
        .collect();
    assert_eq!(
        texts,
        [
            ("Mon 21 Dec · 40 s", "Of the 21th", true),
            ("Tue 22 Dec · 40 s", "Of the 22th", true),
            ("Wed 23 Dec · 40 s", "Of the 23th", true),
        ]
    );
    send(app, &of(&asked.rows[1].tick)).await;
    let asked = question(app).unwrap();
    assert!(!asked.rows[1].is_ticked);
    assert_eq!(asked.link.label, "Link 2");
    for row in [0, 2] {
        send(app, &of(&asked.rows[row].tick)).await;
    }
    assert_eq!(question(app).unwrap().link.label, "None of them");
    for row in [0, 2] {
        let tick = of(&question(app).unwrap().rows[row].tick);
        send(app, &tick).await;
    }
    let link = of(&question(app).unwrap().link);
    let made = moved(app, &link).await;
    assert_eq!(made.text, "Linked 2 rides");
    flush(app).await;
    assert_eq!(question(app), None);
    assert_eq!(session(app, sessions[0]).await.ride, Some(rides[0]));
    assert_eq!(session(app, sessions[2]).await.ride, Some(rides[2]));
    assert_open(&session(app, sessions[1]).await, TODAY);
    // Undo takes back the refusal with the links.
    send(app, &of(&made.undo)).await;
    flush(app).await;
    assert_eq!(question(app).unwrap().rows.len(), 3);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_is_dragged_onto_a_session_of_another_day_and_parted_again() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TOMORROW, "Sweet spot").await;
    let same = plan(app, TODAY, "Endurance").await;
    let skipped = plan(app, TOMORROW, "Skipped").await;
    app.skip_session(skipped).await.unwrap();
    let ride = take_in(app, &bytes).await;
    flush(app).await;
    let targets = card_of(app, TODAY, ride).link_targets;
    let mut said: Vec<_> = targets
        .iter()
        .map(|target| (target.session, target.offer.label.clone()))
        .collect();
    said.sort_by_key(|(_, label)| label.clone());
    assert_eq!(
        said,
        [
            (same, "Link to Endurance".to_owned()),
            (spot, "Link to Sweet spot · moves it to Tue 22".to_owned()),
        ]
    );
    // Dragging is possible whatever was answered to the question.
    let no = of(&question(app).unwrap().refuse.unwrap());
    send(app, &no).await;
    let drop = targets
        .into_iter()
        .find(|target| target.session == spot)
        .unwrap();
    let made = moved(app, &of(&drop.offer)).await;
    assert_eq!(made.text, "Linked to Sweet spot · moved to Tue 22");
    let done = session(app, spot).await;
    assert_eq!(
        (
            done.status,
            done.date,
            done.moved_from,
            done.day_before_ride
        ),
        (SessionStatus::Done, TODAY, Some(TOMORROW), Some(TOMORROW))
    );

    send(app, &of(&made.undo)).await;
    assert_open(&session(app, spot).await, TOMORROW);
    assert_eq!(session(app, spot).await.moved_from, None);

    moved(app, &of(&drop.offer)).await;
    let unlink = app.ride_review(ride, 10).await.unwrap().unlink.unwrap();
    send(app, &of(&unlink)).await;
    flush(app).await;
    let parted = session(app, spot).await;
    assert_open(&parted, TOMORROW);
    assert_eq!((parted.moved_from, parted.day_before_ride), (None, None));
    assert_eq!(card_of(app, TODAY, ride).status, CardStatus::Unplanned);
    assert_eq!(question(app), None, "he has said that it was not");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_session_moved_by_hand_before_goes_back_to_where_it_was_and_a_deleted_ride_frees_it() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, YESTERDAY, "Sweet spot").await;
    app.move_session(spot, TOMORROW).await.unwrap();
    let ride = take_in(app, &bytes).await;
    let link = Command::LinkRides {
        links: vec![RideLink {
            ride,
            session: spot,
        }],
        refused: Vec::new(),
    };
    moved(app, &link).await;
    app.delete_ride(ride).await.unwrap();
    let freed = session(app, spot).await;
    assert_open(&freed, TOMORROW);
    assert_eq!(freed.moved_from, Some(YESTERDAY));
    // What is not waiting for a ride takes none.
    app.skip_session(spot).await.unwrap();
    let ride = take_in(app, &bytes).await;
    let link = Command::LinkRides {
        links: vec![RideLink {
            ride,
            session: spot,
        }],
        refused: Vec::new(),
    };
    assert!(app.dispatch(link).await.is_err());
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_question_follows_a_session_that_is_moved_or_deleted() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let long = plan(app, TODAY, "Long ride").await;
    take_in(app, &bytes).await;
    flush(app).await;
    assert!(question(app).is_some());
    app.move_session(long, TOMORROW).await.unwrap();
    assert_eq!(question(app), None);
    app.move_session(long, TODAY).await.unwrap();
    assert!(question(app).is_some());
    app.delete_session(long).await.unwrap();
    assert_eq!(question(app), None);
    app.close().await;
}

/// The calendar, the question and a linked ride of the demo, whole, for the pictures
/// and the tests of the interface: `tests/golden/link.json`. Rides of the demo are
/// deleted and taken in again from their own files, so each stands beside the session
/// it was.
#[tokio::test(start_paused = true)]
async fn the_states_the_interface_draws_are_those_of_the_core() {
    let bench = Bench::new();
    let app = &bench.app;
    app.fill_with_demo().await.unwrap();
    let weeks = app
        .weeks_between(jiff::civil::date(2026, 12, 1), YESTERDAY)
        .await
        .unwrap();
    let done: Vec<_> = weeks
        .iter()
        .flat_map(|week| &week.days)
        .flat_map(|day| &day.cards)
        .filter(|card| card.session.is_some() && card.ride.is_some())
        .map(|card| (card.title.clone(), card.ride.unwrap()))
        .collect();
    let long = done
        .iter()
        .rposition(|(title, _)| title.starts_with("Long"));
    let mut done = done;
    let long = done.remove(long.unwrap()).1;
    let others: Vec<_> = done.iter().rev().take(2).map(|(_, ride)| *ride).collect();

    let mut states: BTreeMap<String, serde_json::Value> = BTreeMap::new();
    let mut take = |area: Area, example: &str| {
        let mut json = examples::round_trip(&app.snapshot(area));
        json["revision"] = 1.into();
        states.insert(example.to_owned(), json);
    };
    let from_file = async |ride: Id<Ride>| {
        let bytes = std::fs::read(app.fit_file(ride).await.unwrap()).unwrap();
        app.delete_ride(ride).await.unwrap();
        take_in(app, &bytes).await
    };

    let ride = from_file(long).await;
    flush(app).await;
    take(Area::Calendar, "calendar, one");
    take(Area::LinkQuestion, "link_question, one");
    let made = moved(app, &of(&question(app).unwrap().link)).await;
    app.open_ride(ride).await.unwrap();
    flush(app).await;
    take(Area::Calendar, "calendar, one linked");
    take(Area::Review, "review, linked");
    send(app, &of(&made.undo)).await;

    for other in others {
        from_file(other).await;
    }
    flush(app).await;
    take(Area::Calendar, "calendar, several");
    take(Area::LinkQuestion, "link_question, several");
    let middle = question(app).unwrap().rows[1].ride;
    app.tick_link(middle, false).await.unwrap();
    take(Area::LinkQuestion, "link_question, unticked");
    examples::golden_files("ride_link", &[("link.json", &states)], &[bench.root.path()]);
    examples::check_golden::<Snapshot>("link.json", &states);
}
