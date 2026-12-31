//! The home page: which of its parts leads, what each quick start offers and why, the
//! week, the steps to get going.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::fs;
use std::path::Path;
use std::time::{Duration, Instant};

use coach_app_core::command::Command;
use coach_app_core::home::{HomeLayout, HomeState, QuickKind, QuickStart, StepKind};
use coach_app_core::offer::{Action, Offer};
use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::RideAction;
use coach_app_core::{App, Options};
use coach_core::model::{Id, Plan, PlannedSession, Ride, Source};
use coach_core::units::Instant as Moment;
use coach_core::workout::{Node, Step, Target, Workout};
use coach_devices::transport::sim::{SimTransport, TRAINER};
use coach_record::journal::{Body, Entry, FinishCause, JournalReader, JournalWriter};
use common::{Bench, TODAY, clock, home, make_worlds, options};
use jiff::civil::{Date, date};
use serde_json::{Value, json};

fn with_worlds(day: Date) -> impl FnOnce(&tempfile::TempDir, &mut Options) {
    move |root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
        options.clock = clock(day);
    }
}

/// A rider with his devices and two worlds.
async fn bench() -> Bench {
    let bench = Bench::with(with_worlds(TODAY));
    bench.set_rider(190).await;
    bench.connect().await;
    bench
}

fn tile(state: &HomeState, kind: QuickKind) -> &QuickStart {
    state.quick_starts.iter().find(|s| s.kind == kind).unwrap()
}

fn command(offer: &Offer) -> serde_json::Value {
    serde_json::Value::from(offer.command.clone().unwrap())
}

fn is_advised(state: &HomeState, kind: QuickKind) -> bool {
    tile(state, kind)
        .ride
        .as_ref()
        .is_some_and(|s| s.is_advised)
}

async fn ride(bench: &Bench, choice: RideChoice, place: Place) -> Id<Ride> {
    bench.app.choose_at(choice, Some(place)).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    bench.app.act(RideAction::Save);
    bench.end().await.ride.unwrap()
}

fn intervals() -> Workout {
    let step = Step::new(Duration::from_secs(300), Target::percent(80.0));
    Workout {
        steps: vec![Node::Step(step)],
        ..Workout::new("Tempo test ride")
    }
}

fn world(id: &str) -> Place {
    Place::World(id.to_owned())
}

#[tokio::test(start_paused = true)]
async fn a_first_start_welcomes_and_says_the_steps() {
    let bench = Bench::with(with_worlds(TODAY));
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::FirstStart));
    assert_eq!(state.heading_text, "Welcome to Coach");
    assert_eq!(
        state.line_text.as_deref(),
        Some("Connect a trainer to ride. The rest can wait.")
    );
    let steps: Vec<_> = state
        .steps
        .iter()
        .map(|step| (step.kind, step.is_done, step.is_advised))
        .collect();
    assert_eq!(
        steps,
        [
            (StepKind::Trainer, false, true),
            (StepKind::Rider, false, false),
            (StepKind::FtpTest, false, false),
        ]
    );
    assert_eq!(state.steps[0].state_text, "None connected yet");
    assert!(state.steps[2].offer.is_some());
    assert!(state.week.is_none() && state.today.is_none() && state.ftp.is_none());
    assert!(state.coach.about_text.is_some());
    // No button of a tile leads.
    assert!(
        state
            .quick_starts
            .iter()
            .all(|s| s.ride.as_ref().is_none_or(|offer| !offer.is_advised))
    );
}

#[tokio::test(start_paused = true)]
async fn the_welcome_goes_with_a_trainer_and_the_figures() {
    let bench = Bench::with(with_worlds(TODAY));
    bench.connect().await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::FirstStart));
    assert_eq!(state.steps[0].state_text, TRAINER);
    assert_eq!(
        state.line_text.as_deref(),
        Some("You can ride. Everything else can wait.")
    );
    assert!(state.steps[1].is_advised);
    bench.set_rider(190).await;
    assert_eq!(home(&bench.app).await.layout, Some(HomeLayout::Ride));
}

#[tokio::test(start_paused = true)]
async fn the_welcome_goes_with_the_first_ride() {
    // No weight and no FTP: only the ride can do it.
    let bench = Bench::with(with_worlds(TODAY));
    bench.connect().await;
    assert_eq!(home(&bench.app).await.layout, Some(HomeLayout::FirstStart));
    ride(&bench, RideChoice::Free, Place::Numbers).await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Ride));
    assert!(state.steps.is_empty());
    assert_eq!(state.ftp.as_ref().unwrap().text, "FTP not set");
}

#[tokio::test(start_paused = true)]
async fn without_history_the_tiles_offer_the_flattest_world_and_the_library() {
    let bench = bench().await;
    let state = home(&bench.app).await;
    let kinds: Vec<_> = state.quick_starts.iter().map(|s| s.kind).collect();
    assert_eq!(
        kinds,
        [QuickKind::Free, QuickKind::Race, QuickKind::Workout]
    );
    let free = tile(&state, QuickKind::Free);
    assert_eq!(free.title, "The Round Hill");
    assert_eq!(free.note_text.as_deref(), Some("A flat one to start"));
    assert_eq!(free.facts_text, free.preview.as_ref().unwrap().facts_text);
    let race = tile(&state, QuickKind::Race);
    assert_eq!(race.title, "The Round Hill");
    assert_eq!(
        command(race.ride.as_ref().unwrap())["choose"]["place"],
        command(free.ride.as_ref().unwrap())["choose"]["place"]
    );
    assert_eq!(race.facts_text, "1.9 km · 2 laps · 11 riders");
    assert_eq!(race.note_text, None);
    let workout = tile(&state, QuickKind::Workout);
    assert_eq!(workout.title, "No workout yet");
    assert_eq!(workout.ride, None);
    assert_eq!(workout.choose.action, Action::ChooseWorkout);
    assert!(workout.blocks.is_empty());
    assert_eq!(state.no_plan_text.as_deref(), Some("No plan followed."));
    assert!(is_advised(&state, QuickKind::Free));
    assert_eq!(
        command(free.ride.as_ref().unwrap()),
        serde_json::json!({"choose": {"ride": "free", "place": {"world": "round_hill"}}})
    );
    assert_eq!(free.choose.action, Action::ChangePlace);
    assert_eq!(race.choose.action, Action::NewRace);
}

#[tokio::test(start_paused = true)]
async fn the_library_s_first_workout_is_offered_the_rider_s_own_first() {
    let bench = bench().await;
    let imported = intervals().to_json();
    bench
        .app
        .import("mine.json", imported.into_bytes())
        .await
        .unwrap();
    let state = home(&bench.app).await;
    let workout = tile(&state, QuickKind::Workout);
    assert_eq!(workout.title, "Tempo test ride");
    assert!(
        workout.facts_text.starts_with("5 min · load"),
        "{}",
        workout.facts_text
    );
    assert!(!workout.blocks.is_empty());
    assert!(command(workout.ride.as_ref().unwrap())["choose"]["ride"]["workout"].is_string());
}

#[tokio::test(start_paused = true)]
async fn each_tile_offers_what_was_ridden_last_and_the_last_kind_leads() {
    let bench = bench().await;
    ride(&bench, RideChoice::Race, world("round_hill")).await;
    ride(&bench, RideChoice::Free, world("climb")).await;
    let workout = ride(
        &bench,
        RideChoice::Given(Box::new(intervals())),
        Place::Numbers,
    )
    .await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Ride));
    let free = tile(&state, QuickKind::Free);
    assert_eq!(free.title, "The Climb");
    assert_eq!(free.note_text.as_deref(), Some("Last ridden Tue 22 Dec"));
    assert_eq!(tile(&state, QuickKind::Race).title, "The Round Hill");
    let tempo = tile(&state, QuickKind::Workout);
    assert_eq!(tempo.title, "Tempo test ride");
    assert!(is_advised(&state, QuickKind::Workout));
    assert!(!is_advised(&state, QuickKind::Free) && !is_advised(&state, QuickKind::Race));
    // The workout is replayed as it was, not looked up by its name.
    assert_eq!(
        command(tempo.ride.as_ref().unwrap())["choose"]["ride"]["given"]["name"],
        "Tempo test ride"
    );
    assert_eq!(state.last_ride.as_ref().unwrap().id, workout);
    assert_eq!(state.last_ride.as_ref().unwrap().title, "Tempo test ride");

    // A ride that is deleted stops counting.
    bench.app.delete_ride(workout).await.unwrap();
    let state = home(&bench.app).await;
    assert_eq!(tile(&state, QuickKind::Workout).title, "No workout yet");
    assert!(is_advised(&state, QuickKind::Free));
    assert_eq!(
        state.last_ride.as_ref().unwrap().title,
        "Free ride, The Climb"
    );
}

#[tokio::test(start_paused = true)]
async fn a_world_that_is_gone_gives_way_to_the_ride_before() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, world("round_hill")).await;
    ride(&bench, RideChoice::Free, world("climb")).await;
    assert_eq!(
        tile(&*home(&bench.app).await, QuickKind::Free).title,
        "The Climb"
    );
    std::fs::remove_dir_all(bench.root.path().join("worlds/climb")).unwrap();
    bench.app.reload_worlds().await.unwrap();
    let state = home(&bench.app).await;
    assert_eq!(tile(&state, QuickKind::Free).title, "The Round Hill");
}

#[tokio::test(start_paused = true)]
async fn an_ftp_test_says_nothing_of_the_workout_tile() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, Place::Numbers).await;
    ride(
        &bench,
        RideChoice::FtpTest(coach_app_core::ftp_test::FtpProtocol::Ramp),
        Place::Numbers,
    )
    .await;
    let state = home(&bench.app).await;
    assert_eq!(tile(&state, QuickKind::Workout).title, "No workout yet");
    assert!(is_advised(&state, QuickKind::Free));
    assert_eq!(tile(&state, QuickKind::Free).title, "Flat road");
}

/// A race that was interrupted before the journal said anything of a place: it has no
/// result, and must not pass for a free ride.
#[tokio::test(start_paused = true)]
async fn a_race_without_a_result_is_no_free_ride() {
    let bench = bench().await;
    // On the flat road, which is not what is offered without a history.
    bench
        .app
        .choose_at(RideChoice::Race, Some(Place::Numbers))
        .await
        .unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(90)).await;
    let root = bench.crashed();
    bench.app.act(RideAction::Discard);
    bench.end().await;
    // Every word of a place is taken out, as if the ride had ended before the first.
    let rides = std::fs::read_dir(root.path().join("data/rides")).unwrap();
    for dir in rides.map(|entry| entry.unwrap().path()) {
        let path = dir.join("journal.jsonl");
        let journal = std::fs::read_to_string(&path).unwrap();
        let kept: String = journal
            .lines()
            .filter(|line| !line.contains("race_place"))
            .map(|line| format!("{line}\n"))
            .collect();
        std::fs::write(&path, kept).unwrap();
    }
    let sim = SimTransport::new(3);
    let mut options = options(&root, &sim, clock(TODAY));
    options.worlds = Some(root.path().join("worlds"));
    let again = App::attach(options).unwrap();
    let launched = again
        .launched()
        .until(|state| state.is_ready)
        .await
        .unwrap();
    let directory = launched.unfinished[0].directory.clone();
    let saved = again.save_unfinished(&directory).await.unwrap();
    let ridden = again.store().read(|reader| reader.get(saved)).unwrap();
    assert_eq!(ridden.data.facts.race, None, "the doubt does not arise");
    let state = home(&again).await;
    let free = tile(&state, QuickKind::Free);
    assert_eq!(free.title, "The Round Hill");
    assert_eq!(free.note_text.as_deref(), Some("A flat one to start"));
    again.close().await;
}

#[tokio::test(start_paused = true)]
async fn imported_rides_show_and_say_nothing_of_the_last_choices() {
    let source = bench().await;
    ride(&source, RideChoice::Free, world("climb")).await;
    let rides = std::fs::read_dir(source.root.path().join("data/rides")).unwrap();
    let fit = rides
        .map(|entry| entry.unwrap().path().join("ride.fit"))
        .next();
    let bytes = std::fs::read(fit.unwrap()).unwrap();

    let bench = Bench::with(with_worlds(TODAY));
    bench.app.import("elsewhere.fit", bytes).await.unwrap();
    let state = home(&bench.app).await;
    // Not a first start, though there is no trainer and no rider.
    assert_eq!(state.layout, Some(HomeLayout::Ride));
    assert!(state.last_ride.is_some());
    let free = tile(&state, QuickKind::Free);
    assert_eq!(free.title, "The Round Hill");
    assert_eq!(free.note_text.as_deref(), Some("A flat one to start"));
}

#[tokio::test(start_paused = true)]
async fn a_plan_makes_today_lead() {
    let bench = bench().await;
    common::follow_example(&bench.app).await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Today));
    assert_eq!(state.heading_text, "Tuesday 22 December");
    assert_eq!(
        state.line_text.as_deref(),
        Some("Week 3 of 17 · 102 days to We Ride Flanders 160 km")
    );
    let today = state.today.as_ref().unwrap();
    let [session] = &today.sessions[..] else {
        panic!("{today:?}");
    };
    assert_eq!(
        session.plan_name.as_deref(),
        Some("Ronde van Vlaanderen 160 km")
    );
    assert!(session.facts_text.contains("estimated load"), "{session:?}");
    let offer = session.offer.as_ref().unwrap();
    assert!(offer.is_advised);
    assert_eq!(
        command(offer)["choose"]["ride"]["session"],
        session.id.to_string()
    );
    assert!(today.sessions_text.is_none() && state.tomorrow.is_none());
    assert!(state.no_plan_text.is_none() && state.ftp.is_none());
    assert!(!is_advised(&state, QuickKind::Free));
    // The goals are those the plans page gives.
    assert_eq!(state.goals, bench.app.plan().latest().goals);
    assert_eq!(state.goals_title_text, "Goal");
    let week = state.week.as_ref().unwrap();
    let labels: Vec<&str> = week.days.iter().map(|day| day.label.as_str()).collect();
    assert_eq!(
        labels,
        [
            "Mon 21",
            "Tue 22 · Today",
            "Wed 23",
            "Thu 24",
            "Fri 25",
            "Sat 26",
            "Sun 27"
        ]
    );
    assert_eq!(
        week.days[0].calendar_day.empty_text.as_deref(),
        Some("Rest")
    );
    assert_eq!(
        week.days[1].title_text.as_deref(),
        Some(session.title.as_str())
    );
    assert!(
        week.days[1]
            .facts_text
            .as_deref()
            .unwrap()
            .contains(" · est. ")
    );
    let totals = week.totals_text.as_deref().unwrap();
    assert!(totals.ends_with("planned"), "{totals}");
}

#[tokio::test(start_paused = true)]
async fn a_rest_day_is_a_layout_of_its_own_and_tells_tomorrow_in_a_line() {
    let bench = Bench::with(with_worlds(date(2026, 12, 21)));
    bench.set_rider(190).await;
    common::follow_example(&bench.app).await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Rest));
    assert_eq!(state.heading_text, "Monday 21 December");
    let today = state.today.as_ref().unwrap();
    assert!(today.sessions.is_empty());
    assert_eq!(today.head_text.as_deref(), Some("Nothing planned today"));
    assert_eq!(today.empty_text.as_deref(), Some("Rest day"));
    let tomorrow = state.tomorrow.as_ref().unwrap();
    let session = &state.week.as_ref().unwrap().days[1];
    let title = session.title_text.as_deref().unwrap();
    assert!(
        tomorrow
            .line_text
            .starts_with(&format!("Tomorrow: {title} · ")),
        "{}",
        tomorrow.line_text
    );
    assert!(!tomorrow.blocks.is_empty());
    // One goal: the line of the plan says it already.
    assert_eq!(state.goals_line_text, None);
    // No button of a quick start is filled, and the week is that of a plan.
    assert!(
        state
            .quick_starts
            .iter()
            .all(|s| s.ride.as_ref().is_none_or(|offer| !offer.is_advised))
    );
    assert!(state.no_plan_text.is_none() && state.ftp.is_none());
    let week = state.week.as_ref().unwrap();
    assert_eq!(week.days[0].label, "Mon 21 · Today");
    assert_eq!(week.days[0].heading_text, "Monday 21 December");
    assert_eq!(
        week.days[0].calendar_day.empty_text.as_deref(),
        Some("Rest")
    );
}

#[tokio::test(start_paused = true)]
async fn a_rest_day_with_two_goals_says_both_in_a_line() {
    let bench = Bench::with(with_worlds(date(2026, 12, 21)));
    bench.set_rider(190).await;
    second_plan(&bench).await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Rest));
    assert_eq!(
        state.goals_line_text.as_deref(),
        Some("Week 3 of 17 · Spring Gran Fondo in 97 days · We Ride Flanders 160 km in 103 days")
    );
}

/// The strip says of a skipped session what the calendar says, and today that had only it
/// holds nothing to ride.
#[tokio::test(start_paused = true)]
async fn a_skipped_session_says_so_in_the_strip() {
    let bench = bench().await;
    common::follow_example(&bench.app).await;
    let before = home(&bench.app).await;
    let day = &before.week.as_ref().unwrap().days[1];
    assert_eq!(day.status_text, None);
    assert!(day.calendar_day.cards[0].drag.is_some());
    let session = day.calendar_day.cards[0].session.unwrap();

    bench.app.skip_session(session).await.unwrap();
    let state = home(&bench.app).await;
    let day = &state.week.as_ref().unwrap().days[1];
    let card = &day.calendar_day.cards[0];
    assert_eq!(day.status_text.as_deref(), Some("Skipped"));
    assert_eq!(day.status_text.as_deref(), Some(&*card.status_text));
    let facts = day.facts_text.as_deref().unwrap();
    assert!(!facts.contains("est."), "{facts}");
    assert_eq!(card.drag, None);
    assert_eq!(state.layout, Some(HomeLayout::Rest));
    assert_eq!(
        state.today.as_ref().unwrap().empty_text.as_deref(),
        Some("Session skipped")
    );
}

#[tokio::test(start_paused = true)]
async fn of_two_sessions_the_skipped_one_is_counted_and_not_added() {
    let bench = bench().await;
    second_plan(&bench).await;
    let state = home(&bench.app).await;
    let session = state.today.as_ref().unwrap().sessions[0].id;
    let before = state.week.as_ref().unwrap().days[1].facts_text.clone();
    bench.app.skip_session(session).await.unwrap();
    let state = home(&bench.app).await;
    let day = &state.week.as_ref().unwrap().days[1];
    assert_eq!(day.status_text.as_deref(), Some("1 skipped"));
    assert_ne!(day.facts_text, before);
}

/// Puts a second session on today, of a copy of the example plan with a nearer goal.
async fn second_plan(bench: &Bench) -> Id<Plan> {
    let first = common::follow_example(&bench.app).await;
    let copy = bench
        .app
        .duplicate_plan(first, Some("Spring".to_owned()))
        .await
        .unwrap();
    bench
        .app
        .store()
        .write(|writer| {
            writer.edit(copy, |plan| {
                let goal = plan.goal.as_mut().unwrap();
                goal.name = "Spring Gran Fondo".to_owned();
                goal.date = Some(date(2027, 3, 28));
            })
        })
        .unwrap();
    common::follow_since_start(&bench.app, copy);
    bench.app.show_this_week().await.unwrap();
    copy
}

#[tokio::test(start_paused = true)]
async fn two_sessions_lead_with_the_nearest_goal_and_a_done_one_comes_last() {
    let bench = bench().await;
    second_plan(&bench).await;
    let state = home(&bench.app).await;
    let today = state.today.as_ref().unwrap();
    let plans: Vec<_> = today
        .sessions
        .iter()
        .map(|s| s.plan_name.as_deref().unwrap())
        .collect();
    assert_eq!(plans, ["Spring", "Ronde van Vlaanderen 160 km"]);
    assert!(
        today
            .sessions_text
            .as_deref()
            .unwrap()
            .starts_with("2 sessions · ")
    );
    assert_eq!(state.goals_title_text, "Goals");
    assert_eq!(
        state.line_text.as_deref(),
        Some("Week 3 of 17 · 96 days to Spring Gran Fondo")
    );
    // The top bar's Ride means the same one.
    let next = bench.app.calendar().latest().next.clone().unwrap();
    assert_eq!(next.id, today.sessions[0].id);
    assert_eq!(
        state.week.as_ref().unwrap().days[1].title_text.as_deref(),
        Some("2 sessions")
    );

    // Ridden: it stays, marked, and the other leads.
    let first = today.sessions[0].id;
    ride(&bench, RideChoice::Session(first), Place::Numbers).await;
    let state = home(&bench.app).await;
    let today = state.today.as_ref().unwrap();
    let done: Vec<_> = today
        .sessions
        .iter()
        .map(|s| {
            let offer = s.offer.as_ref().unwrap();
            (
                s.id == first,
                s.status_text == "Done",
                offer.action,
                offer.is_advised,
            )
        })
        .collect();
    assert_eq!(
        done,
        [
            (false, false, Action::Ride, true),
            (true, true, Action::Open, false),
        ]
    );
    assert_eq!(state.layout, Some(HomeLayout::Today));
}

#[tokio::test(start_paused = true)]
async fn a_one_off_session_done_today_still_leads_and_a_finished_plan_does_not() {
    let bench = bench().await;
    let session = bench
        .app
        .store()
        .write(|writer| {
            let session = PlannedSession::new(TODAY, "Long ride outdoors");
            Ok(writer.insert(Source::User, session)?.id)
        })
        .unwrap();
    bench.app.show_this_week().await.unwrap();
    assert_eq!(home(&bench.app).await.layout, Some(HomeLayout::Today));
    ride(&bench, RideChoice::Session(session), Place::Numbers).await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Today));
    assert_eq!(
        state.today.as_ref().unwrap().sessions[0].status_text,
        "Done"
    );
    // One name everywhere: the session's.
    let last = state.last_ride.as_ref().unwrap();
    assert_eq!(last.title, "Long ride outdoors");
    let lines = bench.app.rides_between(TODAY, TODAY).await.unwrap();
    assert_eq!(lines[0].title, "Long ride outdoors");

    // Long after the plan's last week.
    let bench = Bench::with(with_worlds(date(2027, 6, 1)));
    bench.set_rider(190).await;
    common::follow_example(&bench.app).await;
    let state = home(&bench.app).await;
    assert_eq!(state.layout, Some(HomeLayout::Ride));
    assert_eq!(
        state.no_plan_text.as_deref(),
        Some("Ronde van Vlaanderen 160 km is finished.")
    );
}

#[tokio::test(start_paused = true)]
async fn the_week_without_a_plan_counts_rides() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, world("climb")).await;
    let state = home(&bench.app).await;
    let week = state.week.as_ref().unwrap();
    let totals = week.totals_text.as_deref().unwrap();
    assert!(totals.starts_with("1 ride · 1 min 30 s · "), "{totals}");
    assert_eq!(week.days[1].title_text.as_deref(), Some("The Climb"));
    assert_eq!(week.days[0].calendar_day.empty_text, None);
    assert_eq!(week.days[1].label, "Tue 22");
    assert!(week.days[1].is_today);
}

/// Sends a command as the interface does.
async fn send(app: &App, command: Value) {
    let command: Command = serde_json::from_value(command).unwrap();
    app.dispatch(command).await.unwrap();
}

/// What is shown before a ride, and what the ride then is: every part of it that decides
/// what a trainer is told.
async fn prepared(commands: &[Value]) -> Vec<String> {
    let bench = bench().await;
    let app = &bench.app;
    // Something else was looked at before, with choices of its own.
    send(app, json!({"choose": {"ride": {"level": 30.0}}})).await;
    send(app, json!({"choose_power_source": {"source": "trainer"}})).await;
    send(app, json!({"choose_intensity": {"percent": 90}})).await;
    for command in commands {
        send(app, command.clone()).await;
    }
    // Every field of these, as their debug form writes them.
    let mut seen = vec![
        format!("{:?}", app.preparation().latest()),
        format!("{:?}", app.chosen_route().latest()),
        format!("{:?}", app.race_setup().latest()),
    ];
    send(app, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(20)).await;
    seen.push(format!("{:?}", app.ride_setup().latest()));
    let rides = std::fs::read_dir(bench.root.path().join("data/rides")).unwrap();
    let dir = rides.map(|entry| entry.unwrap().path()).next().unwrap();
    let started = std::fs::read_to_string(dir.join("started-as.json")).unwrap();
    seen.push(started);
    let journal = std::fs::read_to_string(dir.join("journal.jsonl")).unwrap();
    // Without when it started: that is the paused clock's, which may have moved a second
    // further in one of the two runs while the store was at work on another thread.
    let mut header: Value = serde_json::from_str(journal.lines().next().unwrap()).unwrap();
    for when in ["started_at", "origin_ms"] {
        assert!(header.as_object_mut().unwrap().remove(when).is_some());
    }
    seen.push(header.to_string());
    app.act(RideAction::Discard);
    bench.end().await;
    // Each run has its own directory, and says so in the paths of the pictures.
    let root = bench.root.path().to_str().unwrap().to_owned();
    seen.iter()
        .map(|part| part.replace(&root, "ROOT"))
        .collect()
}

/// Holds two such to each other, and says where they part.
fn assert_same(one: &[String], other: &[String], what: &Value) {
    assert_eq!(one.len(), other.len());
    for (part, (one, other)) in one.iter().zip(other).enumerate() {
        let parts = one
            .bytes()
            .zip(other.bytes())
            .position(|(a, b)| a != b)
            .or((one.len() != other.len()).then_some(one.len().min(other.len())));
        if let Some(at) = parts {
            let from = one.floor_char_boundary(at.saturating_sub(150));
            let near = |text: &str| text[from..].chars().take(300).collect::<String>();
            panic!("{what}, part {part}:\n{}\n{}", near(one), near(other));
        }
    }
}

/// The home page chooses a ride and where it goes in one command. It must come to what the
/// two commands of the page before a ride come to, to the last field.
#[tokio::test(start_paused = true)]
async fn a_ride_chosen_with_its_place_is_that_of_the_two_commands() {
    let workout = serde_json::to_value(RideChoice::Given(Box::new(intervals()))).unwrap();
    for ride in [json!("free"), json!("race"), workout] {
        let place = json!({"world": "round_hill"});
        let apart = prepared(&[
            json!({"choose": {"ride": ride}}),
            json!({"choose_place": {"place": place}}),
        ])
        .await;
        let together = prepared(&[json!({"choose": {"ride": ride, "place": place}})]).await;
        assert_same(&apart, &together, &ride);
        // Without a place the one chosen before is kept.
        let kept = prepared(&[
            json!({"choose_place": {"place": place}}),
            json!({"choose": {"ride": ride}}),
        ])
        .await;
        assert_same(&apart, &kept, &ride);
    }
}

/// A command that names no place is written as it was before there was one to name.
#[test]
fn choosing_without_a_place_reads_as_before() {
    let command = Command::Choose {
        ride: RideChoice::Free,
        place: None,
    };
    let written = serde_json::to_value(&command).unwrap();
    assert_eq!(written, json!({"choose": {"ride": "free"}}));
}

/// The command of "Ride it again" on the last ride.
async fn again(app: &App) -> Option<(Action, Value)> {
    let state = home(app).await;
    let offer = state.last_ride.as_ref().unwrap().again.clone()?;
    assert_eq!(offer.label, "Ride it again");
    Some((offer.action, command(&offer)))
}

#[tokio::test(start_paused = true)]
async fn the_last_ride_has_a_small_chart_of_what_was_measured() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, world("climb")).await;
    let state = home(&bench.app).await;
    let trace = state.last_ride.as_ref().unwrap().trace.clone().unwrap();
    assert!(!trace.points.is_empty() && trace.points.len() <= 120);
    let mut heights = trace
        .points
        .iter()
        .flat_map(|point| [point.power, point.heart_rate])
        .flatten();
    assert!(heights.all(|height| (0.0..=1.0).contains(&height)));
    let power = trace.points.iter().filter_map(|point| point.power);
    assert_eq!(power.fold(0.0, f32::max), 1.0);
    assert!(trace.points.iter().any(|point| point.zone.is_some()));
    // Read once: the same again while the ride is the last one.
    assert_eq!(
        home(&bench.app).await.last_ride.as_ref().unwrap().trace,
        Some(trace)
    );
}

#[tokio::test(start_paused = true)]
async fn a_long_ride_is_told_in_few_points() {
    let bench = bench().await;
    bench
        .app
        .choose_at(RideChoice::Free, Some(Place::Numbers))
        .await
        .unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(Duration::from_secs(600)).await;
    bench.app.act(RideAction::Save);
    bench.end().await;
    let state = home(&bench.app).await;
    let trace = state.last_ride.as_ref().unwrap().trace.as_ref().unwrap();
    assert!(
        (100..=120).contains(&trace.points.len()),
        "{}",
        trace.points.len()
    );
}

#[tokio::test(start_paused = true)]
async fn the_last_ride_can_be_ridden_again_as_what_it_was() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, world("climb")).await;
    assert_eq!(
        again(&bench.app).await,
        Some((
            Action::RideFree,
            json!({"choose": {"ride": "free", "place": {"world": "climb"}}})
        ))
    );

    ride(&bench, RideChoice::Race, world("round_hill")).await;
    assert_eq!(
        again(&bench.app).await,
        Some((
            Action::RideRace,
            json!({"choose": {"ride": "race", "place": {"world": "round_hill"}}})
        ))
    );

    // A workout while the library holds it.
    bench
        .app
        .import("mine.json", intervals().to_json().into_bytes())
        .await
        .unwrap();
    let kept = bench.app.library().latest().workouts[0].id;
    ride(&bench, RideChoice::Workout(kept), Place::Numbers).await;
    assert_eq!(
        again(&bench.app).await,
        Some((
            Action::Ride,
            json!({"choose": {"ride": {"workout": kept}, "place": "numbers"}})
        ))
    );
    bench.app.delete_workout(kept).await.unwrap();
    assert_eq!(again(&bench.app).await, None);
}

#[tokio::test(start_paused = true)]
async fn what_cannot_be_ridden_again_offers_nothing() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, world("round_hill")).await;
    ride(&bench, RideChoice::Free, world("climb")).await;
    std::fs::remove_dir_all(bench.root.path().join("worlds/climb")).unwrap();
    bench.app.reload_worlds().await.unwrap();
    assert_eq!(again(&bench.app).await, None);

    // A test is no thing to ride again from here.
    ride(
        &bench,
        RideChoice::FtpTest(coach_app_core::ftp_test::FtpProtocol::Ramp),
        Place::Numbers,
    )
    .await;
    assert_eq!(again(&bench.app).await, None);

    // Nor a ride recorded elsewhere, which still has its chart.
    let rides = std::fs::read_dir(bench.root.path().join("data/rides")).unwrap();
    let fit = rides
        .map(|entry| entry.unwrap().path().join("ride.fit"))
        .find(|path| path.is_file());
    let bytes = std::fs::read(fit.unwrap()).unwrap();
    let elsewhere = Bench::with(with_worlds(TODAY));
    elsewhere.app.import("elsewhere.fit", bytes).await.unwrap();
    assert_eq!(again(&elsewhere.app).await, None);
}

/// Writes the recording of a ride anew as six hours of what its first second of each kind
/// said: power, heart rate, cadence and speed, once a second each.
fn make_long(directory: &Path) {
    let path = directory.join("journal.jsonl");
    let text = fs::read(&path).unwrap();
    let mut journal = JournalReader::new(text.as_slice()).unwrap();
    let header = journal.header().clone();
    let mut samples: Vec<Body> = Vec::new();
    for entry in &mut journal {
        let body = entry.unwrap().body;
        let is_sample = matches!(
            body,
            Body::Power { .. } | Body::HeartRate { .. } | Body::Cadence { .. } | Body::Speed { .. }
        );
        let kind = std::mem::discriminant(&body);
        if is_sample
            && !samples
                .iter()
                .any(|one| std::mem::discriminant(one) == kind)
        {
            samples.push(body);
        }
    }
    let mut long = JournalWriter::create(Vec::new(), &header).unwrap();
    long.append(&Entry::new(Moment(0), Body::Start)).unwrap();
    for second in 0..6 * 3600 {
        for body in &samples {
            long.append(&Entry::new(Moment(second * 1000 + 500), body.clone()))
                .unwrap();
        }
    }
    let end = Body::Finished {
        reason: FinishCause::Stopped,
    };
    long.append(&Entry::new(Moment(6 * 3600 * 1000), end))
        .unwrap();
    fs::write(path, long.into_sink()).unwrap();
}

#[tokio::test(start_paused = true)]
async fn the_page_does_not_wait_for_a_long_recording_to_be_read() {
    let bench = bench().await;
    ride(&bench, RideChoice::Free, Place::Numbers).await;
    let directory = fs::read_dir(bench.root.path().join("data").join("rides"))
        .unwrap()
        .next()
        .unwrap()
        .unwrap()
        .path();
    bench.app.close().await;
    make_long(&directory);

    let app = common::open(&bench.root, &bench.sim, clock(TODAY));
    let mut shown = app.home();
    let started = Instant::now();
    let first = shown
        .until(|state| state.last_ride.is_some())
        .await
        .unwrap();
    let first_after = started.elapsed();
    let last = first.last_ride.as_ref().unwrap();
    assert!(last.trace_is_coming && last.trace.is_none());

    let whole = shown
        .until(|state| state.last_ride.as_ref().is_some_and(|r| !r.trace_is_coming))
        .await
        .unwrap();
    println!(
        "six hours: the page after {first_after:?}, its chart {:?} later",
        started.elapsed() - first_after
    );
    let trace = whole.last_ride.as_ref().unwrap().trace.as_ref().unwrap();
    assert!((100..=120).contains(&trace.points.len()));
    app.close().await;
}

#[tokio::test(start_paused = true)]
async fn each_of_a_day_of_several_has_its_own_line_without_the_day() {
    let bench = bench().await;
    common::follow_example(&bench.app).await;
    let state = home(&bench.app).await;
    let strip = &state.week.as_ref().unwrap().days;
    for day in strip {
        assert_eq!(day.entries.len(), day.calendar_day.cards.len());
        for (entry, card) in day.entries.iter().zip(&day.calendar_day.cards) {
            let duration = &card.numbers.duration.as_ref().unwrap().text;
            assert!(entry.facts_text.starts_with(duration.as_str()), "{entry:?}");
            // One plan is followed: it needs no naming.
            assert_eq!(entry.plan_name, None);
        }
    }
    assert!(strip.iter().any(|day| !day.entries.is_empty()));
}
