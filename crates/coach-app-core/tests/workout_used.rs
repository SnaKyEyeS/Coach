//! Saving a workout that sessions ride: when it asks, what it counts, what each answer
//! changes, and that what was ridden stays as it was.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_app_core::ride::RideAction;
use coach_core::model::{
    Id, LibraryWorkout, Plan, PlanSession, PlannedSession, Record, Ride, SessionStatus, Source,
};
use common::Bench;
use jiff::civil::{Date, date};
use serde_json::{Value, json};

/// The bench's today is Tuesday 22 December; this is its Monday.
const THIS_MONDAY: Date = date(2026, 12, 21);
const TOMORROW: Date = date(2026, 12, 23);

async fn send(bench: &Bench, command: Value) -> Result<Answer, String> {
    let command: Command = serde_json::from_value(command).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map_err(|error| error.to_string())
}

async fn done(bench: &Bench, command: Value) -> Answer {
    send(bench, command).await.unwrap()
}

fn editor(bench: &Bench) -> Value {
    let area = serde_json::from_value(json!("workout_editor")).unwrap();
    let snapshot = serde_json::to_value(bench.app.snapshot(area)).unwrap();
    snapshot["state"]["workout_editor"]["editor"].clone()
}

fn question(bench: &Bench) -> Value {
    editor(bench)["question"].clone()
}

/// The question's heading; none is asked if this is null.
fn asked(bench: &Bench) -> Value {
    question(bench)["title_text"].clone()
}

async fn change(bench: &Bench, change: Value) {
    done(bench, json!({"change_workout_draft": {"change": change}})).await;
}

/// Opens a workout, makes its first step a minute longer and presses Save.
async fn alter_and_save(bench: &Bench, workout: Id<LibraryWorkout>) {
    done(
        bench,
        json!({"open_workout_editor": {"of": {"edit": workout}}}),
    )
    .await;
    let step = editor(bench)["rows"][0]["id"].clone();
    change(
        bench,
        json!({"step": {"id": step, "change": {"minutes": 61}}}),
    )
    .await;
    done(bench, json!("save_workout_draft")).await;
}

/// Answers with the button of this name.
async fn answer(bench: &Bench, button: &str) -> Result<Answer, String> {
    let command = question(bench)[button]["command"].clone();
    send(bench, command).await
}

fn workout(bench: &Bench, name: &str) -> Id<LibraryWorkout> {
    let steps = json!([{"duration_s": 3600,
        "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}}]);
    let data = serde_json::from_value(json!({"workout": {"name": name, "steps": steps}})).unwrap();
    let record = bench
        .app
        .store()
        .write(|writer| writer.insert(Source::User, data))
        .unwrap();
    record.id
}

fn library(bench: &Bench) -> Vec<Record<LibraryWorkout>> {
    bench
        .app
        .store()
        .read(|reader| reader.all::<LibraryWorkout>())
        .unwrap()
}

fn entries(bench: &Bench) -> Vec<Record<PlannedSession>> {
    let mut entries = bench
        .app
        .store()
        .read(|reader| reader.all::<PlannedSession>())
        .unwrap();
    entries.sort_by_key(|entry| entry.data.date);
    entries
}

fn entry(bench: &Bench, day: Date) -> Record<PlannedSession> {
    let mut of_day = entries(bench).into_iter().filter(|e| e.data.date == day);
    of_day.next().unwrap()
}

/// The sessions of a plan, by week and day.
fn sessions(bench: &Bench, plan: Id<Plan>) -> Vec<Record<PlanSession>> {
    let mut sessions = bench
        .app
        .store()
        .read(|reader| reader.plan_sessions_of(plan))
        .unwrap();
    sessions.sort_by_key(|s| (s.data.week, s.data.day));
    sessions
}

/// Seconds of the workout a session holds.
fn seconds(workout: Option<&coach_core::model::PlannedWorkout>) -> u64 {
    workout.unwrap().workout.duration().as_secs()
}

fn entry_seconds(bench: &Bench, day: Date) -> u64 {
    seconds(entry(bench, day).data.workout.as_ref())
}

fn plan_seconds(bench: &Bench, plan: Id<Plan>) -> Vec<u64> {
    let sessions = sessions(bench, plan).into_iter();
    sessions.map(|s| seconds(s.data.workout.as_ref())).collect()
}

const OLD: u64 = 3600;
const NEW: u64 = 3660;

/// A plan of three weeks with the workout on these days.
async fn plan(
    bench: &Bench,
    name: &str,
    workout: Id<LibraryWorkout>,
    days: &[(u16, &str)],
) -> Id<Plan> {
    let command = json!({"create_plan": {"name": name, "weeks": 3, "goal": "", "goal_date": ""}});
    let Answer::MadePlan(plan) = done(bench, command).await else {
        panic!("no plan");
    };
    for (week, weekday) in days {
        let add = json!({"add": {"week": week, "weekday": weekday,
            "session": {"workout": workout}}});
        done(bench, json!({"edit_plan": {"id": plan, "change": add}})).await;
    }
    plan
}

/// Follows it from this week, its Monday on the calendar too.
fn follow(bench: &Bench, plan: Id<Plan>) {
    bench
        .app
        .store()
        .write(|writer| writer.follow_from(plan, THIS_MONDAY, 1, THIS_MONDAY))
        .unwrap();
}

fn mark_done(bench: &Bench, id: Id<PlannedSession>) {
    bench
        .app
        .store()
        .write(|writer| writer.edit(id, |session| session.status = SessionStatus::Done))
        .unwrap();
}

/// Monday (past, missed), Tuesday (today), Wednesday (ridden early), Thursday, and a
/// Monday next week, of a followed plan.
async fn spring(bench: &Bench, workout: Id<LibraryWorkout>) -> Id<Plan> {
    let days = [
        (1, "monday"),
        (1, "tuesday"),
        (1, "wednesday"),
        (1, "thursday"),
        (2, "monday"),
    ];
    let plan = plan(bench, "Spring", workout, &days).await;
    follow(bench, plan);
    mark_done(bench, entry(bench, TOMORROW).id);
    plan
}

#[tokio::test(start_paused = true)]
async fn saving_asks_first_and_writes_nothing() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let spring = spring(&bench, tempo).await;
    let before = (library(&bench), sessions(&bench, spring), entries(&bench));
    alter_and_save(&bench, tempo).await;
    let question = question(&bench);
    assert_eq!(question["title_text"], "Used by 3 sessions of Spring");
    assert_eq!(
        question["text"],
        "Change it in the sessions still to come too, or keep them as they are and save \
         this as a new workout. Sessions already ridden do not change."
    );
    assert_eq!(question["copy"]["label"], "Save as a copy");
    assert_eq!(question["change"]["label"], "Change them too");
    assert_eq!(
        (library(&bench), sessions(&bench, spring), entries(&bench)),
        before
    );
}

#[tokio::test(start_paused = true)]
async fn change_them_too_leaves_what_is_past_or_ridden() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let spring = spring(&bench, tempo).await;
    let past = entry(&bench, THIS_MONDAY);
    let ridden = entry(&bench, TOMORROW);
    let was = sessions(&bench, spring);
    alter_and_save(&bench, tempo).await;
    answer(&bench, "change").await.unwrap();

    assert_eq!(editor(&bench), Value::Null);
    let [saved] = &library(&bench)[..] else {
        panic!("one workout");
    };
    assert_eq!(seconds(Some(&saved.into())), NEW);
    // Monday of this week is past, Wednesday ridden.
    assert_eq!(plan_seconds(&bench, spring), [OLD, NEW, OLD, NEW, NEW]);
    assert_eq!(sessions(&bench, spring)[0], was[0]);
    assert_eq!(sessions(&bench, spring)[2], was[2]);
    assert_eq!(entry(&bench, THIS_MONDAY), past);
    assert_eq!(entry(&bench, TOMORROW), ridden);
    let calendar: Vec<u64> = entries(&bench)
        .iter()
        .map(|e| seconds(e.data.workout.as_ref()))
        .collect();
    assert_eq!(calendar, [OLD, NEW, OLD, NEW, NEW]);
    let origin = entry(&bench, date(2026, 12, 28)).data.workout.unwrap();
    assert_eq!(origin.origin.unwrap().revision, saved.revision);
}

#[tokio::test(start_paused = true)]
async fn a_copy_leaves_every_session_as_it_is() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let spring = spring(&bench, tempo).await;
    let before = (sessions(&bench, spring), entries(&bench));
    let original = library(&bench)[0].clone();
    alter_and_save(&bench, tempo).await;
    answer(&bench, "copy").await.unwrap();

    assert_eq!(editor(&bench), Value::Null);
    assert_eq!((sessions(&bench, spring), entries(&bench)), before);
    let all = library(&bench);
    assert_eq!(all.len(), 2);
    assert!(all.contains(&original));
    let copy = all.iter().find(|w| w.id != tempo).unwrap();
    assert_eq!(copy.data.workout.name, "Tempo (copy)");
    assert_eq!(seconds(Some(&copy.into())), NEW);
}

#[tokio::test(start_paused = true)]
async fn a_title_that_was_the_name_follows_it() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let days = [(1, "thursday"), (1, "friday")];
    let spring = plan(&bench, "Spring", tempo, &days).await;
    follow(&bench, spring);
    let friday = entry(&bench, date(2026, 12, 25)).id;
    bench
        .app
        .store()
        .write(|writer| writer.edit(friday, |session| session.title = "Long one".to_owned()))
        .unwrap();
    done(
        &bench,
        json!({"open_workout_editor": {"of": {"edit": tempo}}}),
    )
    .await;
    change(&bench, json!({"name": "Steady hour"})).await;
    done(&bench, json!("save_workout_draft")).await;
    answer(&bench, "change").await.unwrap();

    let titles: Vec<String> = entries(&bench).into_iter().map(|e| e.data.title).collect();
    assert_eq!(titles, ["Steady hour", "Long one"]);
    let plan_titles = sessions(&bench, spring).into_iter().map(|s| s.data.title);
    assert_eq!(plan_titles.collect::<Vec<_>>(), ["Steady hour"; 2]);
}

#[tokio::test(start_paused = true)]
async fn the_heading_counts_plans_and_sessions_put_in_by_hand() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    // One session put in the calendar by hand.
    done(
        &bench,
        json!({"schedule": {"workout": tempo, "date": TOMORROW}}),
    )
    .await;
    alter_and_save(&bench, tempo).await;
    assert_eq!(asked(&bench), "Used by 1 session");
    assert_eq!(question(&bench)["change"]["label"], "Change it too");
    assert!(
        question(&bench)["text"]
            .as_str()
            .unwrap()
            .starts_with("Change it in the session still to come too")
    );
    change(&bench, json!("keep_editing")).await;

    // A plan that is followed, and the hand's beside it.
    let spring = plan(&bench, "Spring", tempo, &[(1, "thursday")]).await;
    follow(&bench, spring);
    done(&bench, json!("save_workout_draft")).await;
    assert_eq!(asked(&bench), "Used by 2 sessions");
    change(&bench, json!("keep_editing")).await;

    // Two plans and no other: the second is not followed, and its weeks count.
    done(
        &bench,
        json!({"delete_session": {"id": entry(&bench, TOMORROW).id}}),
    )
    .await;
    plan(&bench, "Autumn", tempo, &[(1, "monday"), (2, "monday")]).await;
    done(&bench, json!("save_workout_draft")).await;
    assert_eq!(asked(&bench), "Used by 3 sessions of 2 plans");
}

#[tokio::test(start_paused = true)]
async fn the_weeks_of_a_plan_count_though_it_is_not_followed() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let autumn = plan(&bench, "Autumn", tempo, &[(1, "monday"), (2, "monday")]).await;
    alter_and_save(&bench, tempo).await;
    assert_eq!(asked(&bench), "Used by 2 sessions of Autumn");
    answer(&bench, "change").await.unwrap();
    assert_eq!(plan_seconds(&bench, autumn), [NEW, NEW]);
    assert!(entries(&bench).is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_stopped_plan_keeps_the_session_it_shows_as_ridden() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let autumn = plan(&bench, "Autumn", tempo, &[(1, "tuesday"), (2, "monday")]).await;
    follow(&bench, autumn);
    mark_done(&bench, entry(&bench, date(2026, 12, 22)).id);
    done(&bench, json!({"stop_plan": {"id": autumn}})).await;
    let ridden = entries(&bench);
    alter_and_save(&bench, tempo).await;
    assert_eq!(asked(&bench), "Used by 1 session of Autumn");
    answer(&bench, "change").await.unwrap();
    assert_eq!(plan_seconds(&bench, autumn), [OLD, NEW]);
    assert_eq!(entries(&bench), ridden);
}

/// What the calendar holds is what will be ridden. An entry that was given another
/// workout for itself takes its session out; one that was given this one is a use.
#[tokio::test(start_paused = true)]
async fn a_calendar_entry_changed_for_itself_takes_its_session_out() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let other = workout(&bench, "Other");
    let spring = plan(&bench, "Spring", tempo, &[(1, "thursday")]).await;
    let autumn = plan(&bench, "Autumn", other, &[(1, "friday")]).await;
    follow(&bench, spring);
    follow(&bench, autumn);
    // On the calendar alone, each got the other's workout.
    let swap = |day: Date, workout: Id<LibraryWorkout>| {
        let id = entry(&bench, day).id;
        bench
            .app
            .store()
            .write(|writer| {
                let planned = (&writer.get(workout)?).into();
                writer.edit(id, |session| session.workout = Some(planned))
            })
            .unwrap();
    };
    let (thursday, friday) = (date(2026, 12, 24), date(2026, 12, 25));
    swap(thursday, other);
    swap(friday, tempo);
    let kept = (entry(&bench, thursday), sessions(&bench, spring));
    alter_and_save(&bench, tempo).await;
    assert_eq!(asked(&bench), "Used by 1 session of Autumn");
    answer(&bench, "change").await.unwrap();

    assert_eq!((entry(&bench, thursday), sessions(&bench, spring)), kept);
    assert_eq!(entry_seconds(&bench, friday), NEW);
    assert_eq!(plan_seconds(&bench, autumn), [OLD]);
}

/// Another workout chosen for one session, in the plan's grid: it is that one now.
#[tokio::test(start_paused = true)]
async fn another_workout_chosen_for_a_session_is_the_one_it_says() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    let other = workout(&bench, "Other");
    let spring = plan(&bench, "Spring", tempo, &[(1, "thursday"), (1, "friday")]).await;
    let friday = sessions(&bench, spring)[1].id;
    let change = json!({"set_workout": {"session": friday, "workout": other}});
    done(
        &bench,
        json!({"edit_plan": {"id": spring, "change": change}}),
    )
    .await;
    let origin = |at: usize| {
        let session = sessions(&bench, spring)[at].clone();
        session.data.workout.unwrap().origin.unwrap().id
    };
    assert_eq!((origin(0), origin(1)), (tempo, other));
    alter_and_save(&bench, tempo).await;
    assert_eq!(asked(&bench), "Used by 1 session of Spring");
}

/// A file's sessions name a workout of the file by its code, and are that workout; one
/// that writes its own is none of them, though it began as a copy. A copy of the plan
/// keeps both as they are.
#[tokio::test(start_paused = true)]
async fn what_a_file_writes_for_one_session_is_its_own() {
    let bench = Bench::new();
    let step = json!({"duration_s": 3600,
        "target": {"type": "steady", "value": 60, "unit": "percent_ftp"}});
    let file = json!({
        "name": "Filed", "weeks": 1,
        "workouts": [{"code": "E", "workout": {"name": "Easy", "steps": [step]}}],
        "sessions": [
            {"week": 1, "day": "thursday", "workout": "E"},
            {"week": 1, "day": "friday", "workout": {"name": "Easy", "steps": [step]}}
        ]
    });
    let path = bench.root.path().join("plan.json");
    let mut file = file;
    file["format"] = "coach-plan".into();
    file["version"] = 2.into();
    std::fs::write(&path, file.to_string()).unwrap();
    let imported = bench.app.import_file(path).await.unwrap();
    let coach_app_core::library::FileImport::Plan { plan, .. } = imported else {
        panic!("{imported:?}");
    };
    let copy = bench
        .app
        .store()
        .write(|writer| writer.duplicate_plan(Source::User, plan, None))
        .unwrap();
    let origins = |plan| -> Vec<Option<Id<LibraryWorkout>>> {
        let sessions = sessions(&bench, plan).into_iter();
        sessions
            .map(|s| s.data.workout.unwrap().origin.map(|origin| origin.id))
            .collect()
    };
    let [Some(mine), None] = origins(plan)[..] else {
        panic!("{:?}", origins(plan));
    };
    let [Some(theirs), None] = origins(copy)[..] else {
        panic!("{:?}", origins(copy));
    };
    assert_ne!(mine, theirs);
    alter_and_save(&bench, mine).await;
    assert_eq!(asked(&bench), "Used by 1 session of Filed");
    answer(&bench, "change").await.unwrap();
    assert_eq!(plan_seconds(&bench, plan), [NEW, OLD]);
    assert_eq!(plan_seconds(&bench, copy), [OLD, OLD]);
}

#[tokio::test(start_paused = true)]
async fn what_nothing_to_come_rides_is_saved_at_once() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    // Past and ridden only.
    let spring = plan(&bench, "Spring", tempo, &[(1, "monday"), (1, "wednesday")]).await;
    follow(&bench, spring);
    mark_done(&bench, entry(&bench, TOMORROW).id);
    let before = (sessions(&bench, spring), entries(&bench));
    alter_and_save(&bench, tempo).await;
    assert_eq!(editor(&bench), Value::Null);
    assert_eq!((sessions(&bench, spring), entries(&bench)), before);
    assert_eq!(library(&bench)[0].revision, 2);

    // Not used at all.
    let other = workout(&bench, "Other");
    alter_and_save(&bench, other).await;
    assert_eq!(editor(&bench), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn a_new_workout_a_duplicate_and_one_not_changed_do_not_ask() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    plan(&bench, "Spring", tempo, &[(1, "thursday")]).await;
    done(
        &bench,
        json!({"open_workout_editor": {"of": {"duplicate": tempo}}}),
    )
    .await;
    done(&bench, json!("save_workout_draft")).await;
    assert_eq!(editor(&bench), Value::Null);
    done(&bench, json!({"open_workout_editor": {"of": "new"}})).await;
    change(&bench, json!({"name": "New one"})).await;
    change(&bench, json!({"add": "steady"})).await;
    done(&bench, json!("save_workout_draft")).await;
    assert_eq!(editor(&bench), Value::Null);
    done(
        &bench,
        json!({"open_workout_editor": {"of": {"edit": tempo}}}),
    )
    .await;
    done(&bench, json!("save_workout_draft")).await;
    assert_eq!(editor(&bench), Value::Null);
}

#[tokio::test(start_paused = true)]
async fn an_edit_or_a_dismissal_takes_the_question_away_and_saves_nothing() {
    let bench = Bench::new();
    let tempo = workout(&bench, "Tempo");
    plan(&bench, "Spring", tempo, &[(1, "thursday")]).await;
    let before = library(&bench);
    alter_and_save(&bench, tempo).await;
    let step = editor(&bench)["rows"][0]["id"].clone();
    // Looking at a step is no edit.
    change(&bench, json!({"choose": step})).await;
    assert!(asked(&bench).is_string());
    change(&bench, json!({"description": "Easy does it."})).await;
    assert_eq!(question(&bench), Value::Null);
    done(&bench, json!("save_workout_draft")).await;
    assert!(asked(&bench).is_string());
    let dismiss = question(&bench)["dismiss"]["command"].clone();
    done(&bench, dismiss).await;
    assert_eq!(question(&bench), Value::Null);
    done(&bench, json!("close_workout_editor")).await;
    assert_eq!(library(&bench), before);
}

#[tokio::test(start_paused = true)]
async fn what_was_deleted_or_changed_meanwhile_still_offers_its_copy() {
    for deleted in [true, false] {
        // Before Save, and while the question is up.
        for while_asked in [false, true] {
            let bench = Bench::new();
            let tempo = workout(&bench, "Tempo");
            plan(&bench, "Spring", tempo, &[(1, "thursday")]).await;
            let meanwhile = || {
                bench
                    .app
                    .store()
                    .write(|writer| {
                        if deleted {
                            writer.delete(tempo)?;
                        } else {
                            writer.edit(tempo, |data| data.workout.description = "B".into())?;
                        }
                        Ok(())
                    })
                    .unwrap();
            };
            done(
                &bench,
                json!({"open_workout_editor": {"of": {"edit": tempo}}}),
            )
            .await;
            change(&bench, json!({"name": "Mine"})).await;
            if while_asked {
                done(&bench, json!("save_workout_draft")).await;
                meanwhile();
                assert!(answer(&bench, "change").await.is_err());
            } else {
                meanwhile();
                assert!(send(&bench, json!("save_workout_draft")).await.is_err());
            }
            let view = editor(&bench);
            assert_eq!(view["question"], Value::Null);
            assert_eq!(view["save"]["label"], "Save as a copy");
            assert!(view["overtaken_text"].is_string());
            done(&bench, view["save"]["command"].clone()).await;
            assert!(
                library(&bench)
                    .iter()
                    .any(|w| w.data.workout.name == "Mine")
            );
        }
    }
}

#[tokio::test(start_paused = true)]
async fn a_session_that_is_being_ridden_is_not_changed_under_the_rider() {
    let bench = Bench::ready().await;
    let tempo = workout(&bench, "Tempo");
    let spring = plan(&bench, "Spring", tempo, &[(1, "tuesday"), (1, "thursday")]).await;
    follow(&bench, spring);
    let today = entry(&bench, date(2026, 12, 22)).id;
    done(&bench, json!({"choose": {"ride": {"session": today}}})).await;
    done(&bench, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(30)).await;
    let before = (library(&bench), sessions(&bench, spring), entries(&bench));
    alter_and_save(&bench, tempo).await;
    assert_eq!(
        answer(&bench, "change").await.unwrap_err(),
        "Finish or discard the current ride first."
    );
    assert_eq!(
        (library(&bench), sessions(&bench, spring), entries(&bench)),
        before
    );
}

/// What a ride and its session say of what was planned.
fn told(bench: &Bench, ride: Id<Ride>) -> Value {
    let review = bench.app.review().latest();
    let shown = review.ride().unwrap();
    assert_eq!(shown.id, ride);
    serde_json::to_value(&shown.planned).unwrap()
}

#[tokio::test(start_paused = true)]
async fn a_ridden_session_says_the_same_after_its_workout_changed() {
    let bench = Bench::ready().await;
    let tempo = workout(&bench, "Tempo");
    let spring = plan(&bench, "Spring", tempo, &[(1, "tuesday"), (1, "thursday")]).await;
    follow(&bench, spring);
    let today = entry(&bench, date(2026, 12, 22)).id;
    done(&bench, json!({"choose": {"ride": {"session": today}}})).await;
    done(&bench, json!("start_ride")).await;
    bench.ride_for(Duration::from_secs(120)).await;
    bench.app.act(RideAction::Save);
    let ride = bench.end().await.ride.unwrap();
    bench.app.open_ride(ride).await.unwrap();
    let planned = told(&bench, ride);
    assert!(!planned.is_null());
    let session = entry(&bench, date(2026, 12, 22));
    assert_eq!(session.data.status, SessionStatus::Done);

    alter_and_save(&bench, tempo).await;
    assert_eq!(asked(&bench), "Used by 1 session of Spring");
    answer(&bench, "change").await.unwrap();

    assert_eq!(entry(&bench, date(2026, 12, 22)), session);
    assert_eq!(plan_seconds(&bench, spring), [OLD, NEW]);
    bench.app.open_ride(ride).await.unwrap();
    assert_eq!(told(&bench, ride), planned);
}
