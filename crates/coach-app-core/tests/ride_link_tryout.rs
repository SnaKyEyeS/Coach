//! A try-out of the question whether a ride from a file was a planned session, by someone
//! who did not build it: the rider's data, undo and unlink, several at once, proposals and
//! a ride that is on.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::App;
use coach_app_core::calendar::Moved;
use coach_app_core::command::{Answer, Command};
use coach_app_core::library::FileImport;
use coach_app_core::offer::Offer;
use coach_app_core::prepare::RideChoice;
use coach_app_core::review::Annotation;
use coach_app_core::ride::RideAction;
use coach_app_core::ride_link::{LinkQuestion, RideLink};
use coach_core::model::{
    Change, Draft, Id, PlannedSession, Proposal, ProposalStatus, Ride, SessionStatus, Source,
};
use common::{Bench, TODAY, clock, follow_example, home, open};
use jiff::civil::Date;
use serde_json::Value;

const YESTERDAY: Date = jiff::civil::date(2026, 12, 21);
const TOMORROW: Date = jiff::civil::date(2026, 12, 23);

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
    flush(app).await;
    ride
}

fn question(app: &App) -> Option<LinkQuestion> {
    app.link_question().latest().question.clone()
}

async fn session(app: &App, id: Id<PlannedSession>) -> PlannedSession {
    app.planned_session(id).await.unwrap().data
}

fn of(offer: &Offer) -> Command {
    let command = Value::Object(offer.command.clone().unwrap());
    serde_json::from_value(command).unwrap()
}

async fn moved(app: &App, command: &Command) -> Moved {
    let answer = app.dispatch(command.clone()).await.unwrap();
    let Answer::Moved(moved) = answer else {
        panic!("no links: {answer:?}");
    };
    flush(app).await;
    *moved
}

async fn send(app: &App, offer: &Offer) {
    app.dispatch(of(offer)).await.unwrap();
    flush(app).await;
}

fn link(links: &[(Id<Ride>, Id<PlannedSession>)]) -> Command {
    Command::LinkRides {
        links: links
            .iter()
            .map(|&(ride, session)| RideLink { ride, session })
            .collect(),
        refused: Vec::new(),
    }
}

type Stored = (Vec<(String, PlannedSession)>, Vec<(String, Ride)>);

/// Everything about sessions and rides that is stored, without revisions and times.
fn stored(app: &App) -> Stored {
    app.store()
        .read(|reader| {
            let mut sessions: Vec<_> = reader
                .all::<PlannedSession>()?
                .into_iter()
                .map(|record| (record.id.to_string(), record.data))
                .collect();
            sessions.sort_by(|a, b| a.0.cmp(&b.0));
            let mut rides: Vec<_> = reader
                .all::<Ride>()?
                .into_iter()
                .map(|record| (record.id.to_string(), record.data))
                .collect();
            rides.sort_by(|a, b| a.0.cmp(&b.0));
            Ok((sessions, rides))
        })
        .unwrap()
}

/// What the calendar says of every card of the weeks around today.
async fn cards(app: &App) -> Value {
    let weeks = app.weeks_between(YESTERDAY, TOMORROW).await.unwrap();
    let mut json = serde_json::to_value(weeks).unwrap();
    // The number an Undo has is no part of what a card says.
    strip_ids(&mut json);
    json
}

fn strip_ids(value: &mut Value) {
    match value {
        Value::Object(map) => {
            map.remove("revision");
            map.values_mut().for_each(strip_ids);
        }
        Value::Array(list) => list.iter_mut().for_each(strip_ids),
        _ => {}
    }
}

// --- The rider's data --------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_deleted_session_or_ride_leaves_the_other_whole() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TOMORROW, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    let before = stored(app).1;
    moved(app, &link(&[(ride, spot)])).await;
    app.delete_session(spot).await.unwrap();
    flush(app).await;
    assert_eq!(stored(app).1, before, "the ride is as it was imported");
    assert_eq!(
        app.ride_review(ride, 10).await.unwrap().title,
        "Indoor ride"
    );
    assert!(app.fit_file(ride).await.unwrap().exists());
    assert_eq!(question(app), None);

    let spot = plan(app, TOMORROW, "Again").await;
    let before = stored(app).0;
    moved(app, &link(&[(ride, spot)])).await;
    app.delete_ride(ride).await.unwrap();
    flush(app).await;
    assert_eq!(stored(app).0, before, "the session is as it was");
    let ride = take_in(app, &bytes).await;
    assert_eq!(question(app), None, "on another day than the session");
    moved(app, &link(&[(ride, spot)])).await;
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_done_session_cannot_be_dragged_away_from_its_ride() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TODAY, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    moved(app, &link(&[(ride, spot)])).await;
    let before = stored(app);
    assert!(app.move_session(spot, TOMORROW).await.is_err());
    assert_eq!(stored(app), before);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_has_one_session_and_a_session_one_ride() {
    let today = fit_of(TODAY).await;
    let yesterday = fit_of(YESTERDAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let one = plan(app, TODAY, "One").await;
    let two = plan(app, TOMORROW, "Two").await;
    let ride = take_in(app, &today).await;
    let other = take_in(app, &yesterday).await;
    let before = stored(app);
    // In one command, all or nothing.
    for links in [[(ride, one), (ride, two)], [(ride, one), (other, one)]] {
        assert!(app.dispatch(link(&links)).await.is_err(), "{links:?}");
        assert_eq!(stored(app), before);
    }
    moved(app, &link(&[(ride, one)])).await;
    let before = stored(app);
    assert!(app.dispatch(link(&[(ride, two)])).await.is_err());
    assert!(app.dispatch(link(&[(other, one)])).await.is_err());
    assert!(app.fulfil_session(two, ride).await.is_err());
    assert_eq!(stored(app), before);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_same_file_again_is_the_same_ride_and_no_stays() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    plan(app, TODAY, "One").await;
    let ride = take_in(app, &bytes).await;
    assert_eq!(take_in(app, &bytes).await, ride);
    assert!(question(app).unwrap().rows.is_empty(), "one ride");
    let no = question(app).unwrap().refuse.unwrap();
    send(app, &no).await;
    assert_eq!(take_in(app, &bytes).await, ride);
    assert_eq!(question(app), None);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_day_whose_session_the_app_rode_is_not_asked_about_nor_offered() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::ready().await;
    let app = &bench.app;
    let one = plan(app, TODAY, "One").await;
    app.choose(RideChoice::Free).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    app.act(RideAction::Save);
    let own = bench.end().await.ride.unwrap();
    app.fulfil_session(one, own).await.unwrap();
    // Another recorder of the same day, an hour apart from the app's.
    let ride = take_in(app, &bytes).await;
    assert_eq!(question(app), None);
    let calendar = app.calendar().latest();
    for card in &calendar.day(TODAY).unwrap().cards {
        assert!(card.link_targets.is_empty(), "{card:?}");
    }
    assert!(app.dispatch(link(&[(ride, one)])).await.is_err());
    assert_eq!(session(app, one).await.ride, Some(own));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_session_being_ridden_is_neither_asked_about_nor_linked() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::ready().await;
    let app = &bench.app;
    plan(app, TODAY, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    assert!(question(app).is_some());
    let session_of_ride = session_with_workout(app).await;
    app.choose(RideChoice::Session(session_of_ride.0))
        .await
        .unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    flush(app).await;
    let asked = question(app);
    let refused = app
        .dispatch(link(&[(ride, session_of_ride.0)]))
        .await
        .is_err();
    assert!(refused, "linked to the session that is ridden");
    assert!(
        asked.is_none_or(|asked| !asked.title_text.contains(&session_of_ride.1)),
        "asked about the session that is ridden"
    );
    app.act(RideAction::Discard);
    bench.end().await;
    flush(app).await;
    assert_eq!(
        session(app, session_of_ride.0).await.status,
        SessionStatus::Planned
    );
    assert!(
        question(app).is_some(),
        "asked again once nothing is ridden"
    );
    app.close().await;
}

/// Makes a session of today with a workout, the only session there is.
async fn session_with_workout(app: &App) -> (Id<PlannedSession>, String) {
    // Any other session goes, so the day has one.
    let all = app
        .store()
        .read(|reader| reader.all::<PlannedSession>())
        .unwrap();
    for record in all {
        app.delete_session(record.id).await.unwrap();
    }
    let workout = coach_core::workout::Workout::from_json(
        r#"{"name": "Ridden", "steps": [{"duration_s": 600,
            "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]}"#,
    )
    .unwrap();
    let session = PlannedSession::with_workout(TODAY, workout);
    let id = app
        .store()
        .write(|writer| Ok(writer.insert(Source::User, session.clone())?.id))
        .unwrap();
    flush(app).await;
    (id, "Ridden".to_owned())
}

#[tokio::test(start_paused = true)]
async fn a_session_of_a_stopped_or_deleted_plan_stays_with_its_ride() {
    let bytes = fit_of(TODAY).await;
    for delete in [false, true] {
        let bench = Bench::new();
        let app = &bench.app;
        let plan_id = follow_example(app).await;
        let later = app
            .store()
            .read(|reader| reader.all::<PlannedSession>())
            .unwrap()
            .into_iter()
            .filter(|record| record.data.date > TODAY)
            .min_by_key(|record| record.data.date)
            .unwrap();
        let ride = take_in(app, &bytes).await;
        moved(app, &link(&[(ride, later.id)])).await;
        match delete {
            true => app.delete_plan(plan_id).await.unwrap(),
            false => app.stop_plan(plan_id).await.unwrap(),
        };
        flush(app).await;
        let kept = session(app, later.id).await;
        assert_eq!((kept.status, kept.ride), (SessionStatus::Done, Some(ride)));
        // It goes with its ride, so nothing is said to be done again.
        app.open_ride(ride).await.unwrap();
        let review = app.review().latest().ride().cloned().unwrap();
        let asked = review
            .offers
            .iter()
            .find_map(|one| one.confirm_text.clone());
        assert!(asked.as_ref().unwrap().ends_with("for good?"), "{asked:?}");
        app.close().await;
    }
}

/// `fulfil_session` on a session that has a ride of another day already: the command has
/// no check of its own, the done session's day holds it.
#[tokio::test(start_paused = true)]
async fn a_session_with_a_ride_takes_no_other_by_fulfil() {
    let today = fit_of(TODAY).await;
    let yesterday = fit_of(YESTERDAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TOMORROW, "Sweet spot").await;
    let ride = take_in(app, &today).await;
    let other = take_in(app, &yesterday).await;
    app.fulfil_session(spot, ride).await.unwrap();
    let answer = app.fulfil_session(spot, other).await;
    flush(app).await;
    let after = session(app, spot).await;
    assert!(
        answer.is_err(),
        "now ride {:?}, to go back to {:?}",
        after.ride,
        after.day_before_ride
    );
    app.close().await;
}

// --- Undo and unlink ---------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn undo_and_unlink_put_everything_back() {
    let bytes = fit_of(TODAY).await;
    // Missed, moved before, moved onto the ride's day and back, a session of a plan.
    for case in ["missed", "moved", "moved from the ride's day", "plan"] {
        let bench = Bench::new();
        let app = &bench.app;
        let spot = match case {
            "missed" => plan(app, YESTERDAY, "Missed").await,
            "moved" => {
                let id = plan(app, YESTERDAY, "Moved").await;
                app.move_session(id, TOMORROW).await.unwrap();
                id
            }
            "moved from the ride's day" => {
                let id = plan(app, TODAY, "Moved").await;
                app.move_session(id, TOMORROW).await.unwrap();
                id
            }
            _ => {
                follow_example(app).await;
                app.store()
                    .read(|reader| reader.all::<PlannedSession>())
                    .unwrap()
                    .into_iter()
                    .filter(|record| record.data.date > TODAY)
                    .min_by_key(|record| record.data.date)
                    .unwrap()
                    .id
            }
        };
        let ride = take_in(app, &bytes).await;
        let before = stored(app);
        let shown = cards(app).await;
        let asked = question(app);

        let made = moved(app, &link(&[(ride, spot)])).await;
        send(app, &made.undo).await;
        assert_eq!(stored(app), before, "{case}: undo");
        assert_eq!(cards(app).await, shown, "{case}: undo, as shown");
        assert_eq!(question(app), asked, "{case}: undo, asked");

        moved(app, &link(&[(ride, spot)])).await;
        app.unlink_ride(ride).await.unwrap();
        flush(app).await;
        let (sessions, mut rides) = stored(app);
        assert_eq!(sessions, before.0, "{case}: unlink");
        for (_, ride) in &mut rides {
            assert!(ride.link_refused, "{case}");
            ride.link_refused = false;
        }
        assert_eq!(rides, before.1, "{case}: unlink");
        app.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_name_the_rider_gives_after_linking_stays_through_undo_and_unlink() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TODAY, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    let name = |title: &str| Annotation::Title(Some(title.to_owned()));
    let made = moved(app, &link(&[(ride, spot)])).await;
    app.annotate_ride(ride, name("Club run")).await.unwrap();
    send(app, &made.undo).await;
    assert_eq!(app.ride_review(ride, 10).await.unwrap().title, "Club run");
    moved(app, &link(&[(ride, spot)])).await;
    app.unlink_ride(ride).await.unwrap();
    assert_eq!(app.ride_review(ride, 10).await.unwrap().title, "Club run");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn no_then_a_drag_then_a_restart_never_asks_again_and_undo_keeps_the_no() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TODAY, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    let no = question(app).unwrap().refuse.unwrap();
    send(app, &no).await;
    let made = moved(app, &link(&[(ride, spot)])).await;
    send(app, &made.undo).await;
    assert_eq!(question(app), None);
    let root = bench.root;
    app.close().await;
    let app = open(&root, &bench.sim, clock(TODAY));
    flush(&app).await;
    assert_eq!(question(&app), None);
    app.close().await;
}

// --- Several at once ---------------------------------------------------------------------

/// Three days with a session each, the rides of the first two taken in.
async fn three(app: &App, files: &[Vec<u8>; 3]) -> ([Id<PlannedSession>; 3], [Id<Ride>; 2]) {
    let sessions = [
        plan(app, YESTERDAY, "First").await,
        plan(app, TODAY, "Second").await,
        plan(app, TOMORROW, "Third").await,
    ];
    let rides = [take_in(app, &files[0]).await, take_in(app, &files[1]).await];
    (sessions, rides)
}

async fn files() -> [Vec<u8>; 3] {
    [
        fit_of(YESTERDAY).await,
        fit_of(TODAY).await,
        fit_of(TOMORROW).await,
    ]
}

#[tokio::test(start_paused = true)]
async fn ticks_are_kept_as_more_rides_come_in_and_link_n_does_just_the_ticked() {
    let files = files().await;
    let bench = Bench::new();
    let app = &bench.app;
    let (sessions, rides) = three(app, &files).await;
    let tick = question(app).unwrap().rows[0].tick.clone();
    send(app, &tick).await;
    let third = take_in(app, &files[2]).await;
    let asked = question(app).unwrap();
    let ticks: Vec<_> = asked.rows.iter().map(|row| row.is_ticked).collect();
    assert_eq!(ticks, [false, true, true]);
    assert_eq!(asked.link.label, "Link 2");
    let made = moved(app, &of(&asked.link)).await;
    assert_eq!(made.text, "Linked 2 rides");
    assert_eq!(session(app, sessions[0]).await.ride, None);
    assert_eq!(session(app, sessions[1]).await.ride, Some(rides[1]));
    assert_eq!(session(app, sessions[2]).await.ride, Some(third));
    app.close().await;
}

/// The Undo of "Link 2" with one row unticked, after the rider has said how the unticked
/// ride felt: it is no part of what was linked.
#[tokio::test(start_paused = true)]
async fn undo_of_several_still_works_after_a_note_on_the_unticked_ride() {
    let files = files().await;
    let bench = Bench::new();
    let app = &bench.app;
    let (sessions, rides) = three(app, &files).await;
    take_in(app, &files[2]).await;
    let tick = question(app).unwrap().rows[0].tick.clone();
    send(app, &tick).await;
    let link = question(app).unwrap().link;
    let made = moved(app, &of(&link)).await;
    app.annotate_ride(rides[0], Annotation::Note("Windy".to_owned()))
        .await
        .unwrap();
    app.dispatch(of(&made.undo)).await.unwrap();
    flush(app).await;
    assert_eq!(session(app, sessions[1]).await.ride, None);
    app.close().await;
}

/// "Link N" as it was shown, when one of the N has become impossible before it is pressed.
async fn link_n_after(spoil: &str) {
    let files = files().await;
    let bench = Bench::new();
    let app = &bench.app;
    let (sessions, rides) = three(app, &files).await;
    let shown = question(app).unwrap().link;
    match spoil {
        "deleted session" => app.delete_session(sessions[0]).await.unwrap(),
        "deleted ride" => app.delete_ride(rides[0]).await.unwrap(),
        _ => app.fulfil_session(sessions[2], rides[0]).await.unwrap(),
    }
    flush(app).await;
    let answer = app.dispatch(of(&shown)).await;
    flush(app).await;
    assert_eq!(
        session(app, sessions[1]).await.ride,
        Some(rides[1]),
        "{spoil}: the other one is not linked; told: {:?}",
        answer.map_err(|error| error.to_string())
    );
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn what_was_not_linked_is_named_with_its_reason() {
    let files = files().await;
    let bench = Bench::new();
    let app = &bench.app;
    let (sessions, rides) = three(app, &files).await;
    let shown = question(app).unwrap().link;
    app.delete_ride(rides[0]).await.unwrap();
    flush(app).await;
    let first = session(app, sessions[0]).await.title;
    let second = session(app, sessions[1]).await.title;
    let made = moved(app, &of(&shown)).await;
    assert_eq!(
        made.text,
        format!("Linked 1 ride. Not linked: {first}, the ride has been deleted.")
    );
    // Nothing of it can be done: that is said, and nothing changes.
    let again = app.dispatch(of(&shown)).await.unwrap_err().to_string();
    assert_eq!(
        again,
        format!(
            "Not linked: {first}, the ride has been deleted; {second}, \
             the session is not waiting for a ride any more."
        )
    );
    app.close().await;
}

/// A ride and its session parted after the plan has let the session go leave what would be
/// there had they never been linked: no session to do, and the ride unless it was that
/// which went.
async fn parted_after(let_go: &str, how: &str) {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    bench.set_rider(190).await;
    follow_example(app).await;
    flush(app).await;
    let sessions = stored(app).0;
    let (id, one) = sessions
        .iter()
        .find(|(_, session)| session.date > TODAY && session.slot.is_some())
        .unwrap();
    let id: Id<PlannedSession> = id.parse().unwrap();
    let plan = one.plan.unwrap();
    let ride = take_in(app, &bytes).await;
    let made = moved(app, &link(&[(ride, id)])).await;
    match let_go {
        "stopped" => app.stop_plan(plan).await.unwrap(),
        _ => app.delete_plan(plan).await.unwrap(),
    }
    flush(app).await;
    assert_eq!(session(app, id).await.ride, Some(ride), "{let_go}");
    match how {
        "unlinked" => app.unlink_ride(ride).await.unwrap(),
        "deleted" => app.delete_ride(ride).await.unwrap(),
        _ => {
            app.dispatch(of(&made.undo)).await.unwrap();
        }
    }
    flush(app).await;
    let (sessions, rides) = stored(app);
    let left: Vec<_> = sessions
        .iter()
        .filter(|(of, session)| *of == id.to_string() || session.ride.is_some())
        .collect();
    assert!(left.is_empty(), "{let_go}: {left:?}");
    let to_do: Vec<_> = sessions
        .iter()
        .filter(|(_, session)| session.plan == Some(plan) || session.date > TODAY)
        .collect();
    assert!(to_do.is_empty(), "{let_go}: {to_do:?}");
    let kept = usize::from(how != "deleted");
    assert_eq!(rides.len(), kept, "{let_go} {how}");
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn unlinking_after_the_plan_was_stopped_leaves_nothing_to_do() {
    parted_after("stopped", "unlinked").await;
}

#[tokio::test(start_paused = true)]
async fn unlinking_after_the_plan_was_deleted_leaves_nothing_to_do() {
    parted_after("deleted", "unlinked").await;
}

#[tokio::test(start_paused = true)]
async fn deleting_the_ride_after_the_plan_was_stopped_leaves_nothing_to_do() {
    parted_after("stopped", "deleted").await;
}

#[tokio::test(start_paused = true)]
async fn deleting_the_ride_after_the_plan_was_deleted_leaves_nothing_to_do() {
    parted_after("deleted", "deleted").await;
}

/// Deleting the plan changes the entry, so that the link is no longer undone there.
#[tokio::test(start_paused = true)]
async fn undoing_the_link_after_the_plan_was_stopped_leaves_nothing_to_do() {
    parted_after("stopped", "undone").await;
}

#[tokio::test(start_paused = true)]
async fn a_deleted_session_does_not_stop_the_others_of_link_n() {
    link_n_after("deleted session").await;
}

#[tokio::test(start_paused = true)]
async fn a_deleted_ride_does_not_stop_the_others_of_link_n() {
    link_n_after("deleted ride").await;
}

#[tokio::test(start_paused = true)]
async fn a_ride_linked_by_drag_does_not_stop_the_others_of_link_n() {
    link_n_after("dragged").await;
}

// --- Names -------------------------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn home_calls_a_linked_ride_by_the_sessions_name() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TODAY, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    moved(app, &link(&[(ride, spot)])).await;
    let week = home(app).await.week.clone().unwrap();
    let today = week.days.iter().find(|day| day.is_today).unwrap();
    assert_eq!(today.title_text.as_deref(), Some("Sweet spot"));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn the_list_of_rides_calls_a_linked_ride_by_the_sessions_name() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TODAY, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    moved(app, &link(&[(ride, spot)])).await;
    let rides = app.rides_between(TODAY, TODAY).await.unwrap();
    assert_eq!(rides[0].title, "Sweet spot");
    app.close().await;
}

// --- The coach's proposal ----------------------------------------------------------------

fn propose(app: &App, ride: Id<Ride>, session: Id<PlannedSession>) -> Id<Proposal> {
    let draft = Draft {
        changes: vec![Change::LinkRide {
            id: session,
            revision: None,
            ride,
        }],
        reason: "It was that session.".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    app.store()
        .write(|writer| writer.propose(Source::Coach, draft))
        .unwrap()
        .id
}

fn status_of(app: &App, id: Id<Proposal>) -> ProposalStatus {
    app.store()
        .read(|reader| reader.get(id))
        .unwrap()
        .data
        .status
}

#[tokio::test(start_paused = true)]
async fn a_proposed_link_across_days_is_accepted_once_and_taken_back_whole() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::new();
    let app = &bench.app;
    let spot = plan(app, TOMORROW, "Sweet spot").await;
    let ride = take_in(app, &bytes).await;
    let before = stored(app);
    let id = propose(app, ride, spot);
    app.accept(id).await.unwrap();
    assert!(app.accept(id).await.is_err(), "twice");
    let done = session(app, spot).await;
    assert_eq!(
        (done.status, done.date, done.day_before_ride),
        (SessionStatus::Done, TODAY, Some(TOMORROW))
    );
    app.undo(id).await.unwrap();
    assert_eq!(stored(app), before);
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn a_proposed_link_of_what_is_gone_or_taken_changes_nothing() {
    let today = fit_of(TODAY).await;
    let yesterday = fit_of(YESTERDAY).await;
    for case in ["ride gone", "session gone", "ride taken", "session taken"] {
        let bench = Bench::new();
        let app = &bench.app;
        let one = plan(app, TODAY, "One").await;
        let two = plan(app, TOMORROW, "Two").await;
        let ride = take_in(app, &today).await;
        let other = take_in(app, &yesterday).await;
        let id = propose(app, ride, one);
        match case {
            "ride gone" => app.delete_ride(ride).await.unwrap(),
            "session gone" => app.delete_session(one).await.unwrap(),
            "ride taken" => app.fulfil_session(two, ride).await.unwrap(),
            _ => app.fulfil_session(one, other).await.unwrap(),
        }
        flush(app).await;
        let before = stored(app);
        assert!(app.accept(id).await.is_err(), "{case}");
        assert_eq!(stored(app), before, "{case}");
        assert_ne!(status_of(app, id), ProposalStatus::Accepted, "{case}");
        app.close().await;
    }
}

#[tokio::test(start_paused = true)]
async fn a_proposed_link_to_the_session_being_ridden_is_held() {
    let bytes = fit_of(TODAY).await;
    let bench = Bench::ready().await;
    let app = &bench.app;
    let ride = take_in(app, &bytes).await;
    let (spot, _) = session_with_workout(app).await;
    let id = propose(app, ride, spot);
    app.choose(RideChoice::Session(spot)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(20)).await;
    assert!(app.accept(id).await.is_err());
    assert_eq!(session(app, spot).await.ride, None);
    app.act(RideAction::Save);
    let own = bench.end().await.ride.unwrap();
    assert_eq!(session(app, spot).await.ride, Some(own));
    app.close().await;
}

// --- Locks -------------------------------------------------------------------------------

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn link_tick_undo_close_and_imports_at_once_do_not_hang() {
    let files = files().await;
    let bench = Bench::new();
    let app = &bench.app;
    let (sessions, rides) = three(app, &files).await;
    for round in 0..40 {
        let third = take_in(app, &files[2]).await;
        let ticked = tokio::spawn(app.tick_link(rides[0], round % 2 == 0));
        let linked = tokio::spawn(app.link_rides(
            vec![RideLink {
                ride: rides[1],
                session: sessions[1],
            }],
            Vec::new(),
        ));
        let imported = tokio::spawn(app.import("ride.fit", files[1].clone()));
        let closed = tokio::spawn(app.put_off_link(Vec::new()));
        let chosen = tokio::spawn(app.choose(RideChoice::Free));
        let all = async {
            ticked.await.unwrap().unwrap();
            let made = linked.await.unwrap().unwrap().unwrap();
            imported.await.unwrap().unwrap();
            closed.await.unwrap().unwrap();
            chosen.await.unwrap().unwrap();
            let Command::UndoMove { id } = of(&made.undo) else {
                panic!("no undo");
            };
            let undone = tokio::spawn(app.undo_move(id));
            let gone = tokio::spawn(app.delete_ride(third));
            undone.await.unwrap().unwrap();
            gone.await.unwrap().unwrap();
        };
        tokio::time::timeout(Duration::from_secs(30), all)
            .await
            .unwrap_or_else(|_| panic!("hangs in round {round}"));
    }
    assert_eq!(session(app, sessions[1]).await.ride, None);
    app.close().await;
}

/// A ride the app recorded by riding a session: nothing about it is as a link is.
#[tokio::test(start_paused = true)]
async fn a_session_ridden_in_the_app_is_not_unlinked_and_keeps_the_day_it_was_ridden() {
    let bench = Bench::ready().await;
    let app = &bench.app;
    let (spot, _) = session_with_workout(app).await;
    app.move_session(spot, TOMORROW).await.unwrap();
    app.choose(RideChoice::Session(spot)).await.unwrap();
    app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(40)).await;
    app.act(RideAction::Save);
    let own = bench.end().await.ride.unwrap();
    let done = session(app, spot).await;
    assert_eq!(
        (done.date, done.day_before_ride, done.ride),
        (TODAY, None, Some(own))
    );
    assert_eq!(app.ride_review(own, 10).await.unwrap().unlink, None);
    app.unlink_ride(own).await.unwrap();
    assert_eq!(session(app, spot).await, done);
    app.delete_ride(own).await.unwrap();
    flush(app).await;
    let freed = session(app, spot).await;
    assert_eq!(
        (freed.date, freed.status, freed.ride),
        (TODAY, SessionStatus::Planned, None)
    );
    app.close().await;
}
