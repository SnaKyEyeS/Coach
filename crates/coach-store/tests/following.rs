//! What following, stopping and changing a plan do to the calendar.
//!
//! The clock stands on Thursday 24 December 2026, so the week began on the 21st.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::time::Duration;

use coach_core::model::{
    Change, Draft, Follow, GoalEvent, Id, LibraryWorkout, Plan, PlanDay, PlanFile, PlanSession,
    PlanWorkout, PlannedSession, PlannedWorkout, Record, SessionStatus, Source, Standing,
    WorkoutOrigin,
};
use coach_store::{Error, Store};
use common::{Bench, library, plan_file, workout};
use jiff::civil::{Date, date};

use PlanDay::{Friday, Monday, Saturday, Sunday, Thursday, Tuesday, Wednesday};

/// The Monday of this week.
const THIS_WEEK: Date = date(2026, 12, 21);

/// A plan of three weeks: Tuesday and Saturday of each, named after week and day.
fn three_weeks(store: &Store, name: &str) -> Id<Plan> {
    let mut sessions = Vec::new();
    for week in 1..=3 {
        sessions.push((
            week,
            Tuesday,
            ["tue 1", "tue 2", "tue 3"][usize::from(week) - 1],
        ));
        sessions.push((
            week,
            Saturday,
            ["sat 1", "sat 2", "sat 3"][usize::from(week) - 1],
        ));
    }
    import(store, name, &sessions)
}

fn import(store: &Store, name: &str, sessions: &[(u16, PlanDay, &str)]) -> Id<Plan> {
    let file = plan_file(name, sessions);
    let imported = store.write(|w| w.import_plan(Source::Import, &file));
    imported.unwrap().plan
}

/// The entries of the calendar, by day: day of December or January, title and status.
fn calendar(store: &Store) -> Vec<(i8, String, SessionStatus)> {
    let mut rows = store.read(|r| r.all::<PlannedSession>()).unwrap();
    rows.sort_by_key(|row| (row.data.date, row.data.title.clone()));
    rows.into_iter()
        .map(|row| (row.data.date.day(), row.data.title, row.data.status))
        .collect()
}

fn titles(store: &Store) -> Vec<(i8, String)> {
    let rows = calendar(store);
    rows.into_iter()
        .map(|(day, title, _)| (day, title))
        .collect()
}

fn expected(entries: &[(i8, &str)]) -> Vec<(i8, String)> {
    let owned = entries
        .iter()
        .map(|(day, title)| (*day, (*title).to_owned()));
    owned.collect()
}

fn row(store: &Store, title: &str) -> Record<PlannedSession> {
    let rows = store.read(|r| r.all::<PlannedSession>()).unwrap();
    let mut found = rows.into_iter().filter(|row| row.data.title == title);
    let first = found.next().unwrap_or_else(|| panic!("no {title}"));
    assert!(found.next().is_none(), "two {title}");
    first
}

fn slot(store: &Store, plan: Id<Plan>, title: &str) -> Record<PlanSession> {
    let slots = store.read(|r| r.plan_sessions_of(plan)).unwrap();
    slots.into_iter().find(|s| s.data.title == title).unwrap()
}

fn standing(store: &Store, plan: Id<Plan>) -> Standing {
    store.read(|r| r.get(plan)).unwrap().data.standing
}

fn follow(store: &Store, plan: Id<Plan>, starts: Date, from_week: u16) {
    store.write(|w| w.follow(plan, starts, from_week)).unwrap();
}

fn stop(store: &Store, plan: Id<Plan>) -> Standing {
    store.write(|w| w.stop(plan)).unwrap().data.standing
}

/// Marks an entry done, as a ride would.
fn done(store: &Store, title: &str) {
    let id = row(store, title).id;
    store
        .write(|w| w.edit(id, |session| session.status = SessionStatus::Done))
        .unwrap();
}

/// Changes a session of a plan.
fn change(store: &Store, plan: Id<Plan>, title: &str, change: impl FnOnce(&mut PlanSession)) {
    let record = slot(store, plan, title);
    let mut session = record.data;
    change(&mut session);
    store
        .write(|w| w.change_plan_session(record.id, session, Some(record.revision)))
        .unwrap();
}

#[test]
fn an_imported_plan_is_not_on_the_calendar_until_it_is_followed() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    assert_eq!(standing(store, plan), Standing::NotFollowed);
    assert!(calendar(store).is_empty());

    follow(store, plan, date(2026, 12, 28), 1);
    assert_eq!(
        standing(store, plan),
        Standing::Followed {
            starts: date(2026, 12, 28),
            from_week: 1
        }
    );
    assert_eq!(
        titles(store),
        expected(&[
            (29, "tue 1"),
            (2, "sat 1"),
            (5, "tue 2"),
            (9, "sat 2"),
            (12, "tue 3"),
            (16, "sat 3")
        ])
        .into_iter()
        .collect::<Vec<_>>()
    );
    // Each entry names its plan and its slot, and says what the slot does.
    let entry = row(store, "tue 1");
    assert_eq!(entry.data.plan, Some(plan));
    assert_eq!(entry.data.slot, Some(slot(store, plan, "tue 1").id));
    assert_eq!(entry.data.duration_s, Some(3600));
    assert_eq!(entry.source, Source::Import);
}

#[test]
fn days_before_today_get_no_entry() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(
        store,
        "P",
        &[
            (1, Tuesday, "tue"),
            (1, Thursday, "thu"),
            (1, Friday, "fri"),
        ],
    );
    follow(store, plan, THIS_WEEK, 1);
    assert_eq!(titles(store), expected(&[(24, "thu"), (25, "fri")]));
}

#[test]
fn what_cannot_be_followed_or_stopped_is_told() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    let refused = |result: Result<Record<Plan>, Error>| result.unwrap_err().to_string();
    let try_follow = |starts, week| store.write(|w| w.follow(plan, starts, week));
    assert_eq!(
        refused(try_follow(date(2026, 12, 22), 1)),
        "plan is not valid: standing.starts: must be a Monday"
    );
    assert_eq!(
        refused(try_follow(THIS_WEEK, 4)),
        "plan is not valid: from_week: there is no week 4: the plan has 3"
    );
    assert_eq!(
        refused(store.write(|w| w.stop(plan))),
        "plan is not valid: standing: is not followed"
    );
    assert!(calendar(store).is_empty());
    follow(store, plan, THIS_WEEK, 1);
    assert_eq!(
        refused(try_follow(THIS_WEEK, 1)),
        "plan is not valid: standing: is followed already"
    );
}

#[test]
fn following_again_goes_on_from_where_it_stopped() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    let first = date(2026, 12, 7);
    store
        .write(|w| w.follow_from(plan, first, 1, first))
        .unwrap();
    done(store, "tue 1");
    done(store, "sat 1");
    done(store, "tue 2");
    // Weeks 1 and 2 had sessions ridden; the missed "sat 2" goes, and week 3.
    assert_eq!(stop(store, plan), Standing::Stopped { after_week: 2 });
    assert_eq!(
        titles(store),
        expected(&[(8, "tue 1"), (12, "sat 1"), (15, "tue 2")])
    );

    // From week 3 in two weeks' time; stopped before anything of it is ridden, what
    // was ridden last says where it stopped.
    follow(store, plan, date(2027, 1, 4), 3);
    assert_eq!(titles(store)[3..], expected(&[(5, "tue 3"), (9, "sat 3")]));
    assert_eq!(stop(store, plan), Standing::Stopped { after_week: 2 });
    assert_eq!(calendar(store).len(), 3);
}

#[test]
fn stopped_without_a_ride_it_is_not_followed() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    follow(store, plan, date(2026, 12, 28), 1);
    let id = row(store, "tue 1").id;
    store
        .write(|w| w.edit(id, |session| session.status = SessionStatus::Skipped))
        .unwrap();
    assert_eq!(stop(store, plan), Standing::NotFollowed);
    // The skipped one goes too.
    assert!(calendar(store).is_empty());
}

#[test]
fn a_session_ridden_already_gets_no_second_entry() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri"), (1, Sunday, "sun")]);
    follow(store, plan, THIS_WEEK, 1);
    done(store, "fri");
    stop(store, plan);
    follow(store, plan, THIS_WEEK, 1);
    assert_eq!(titles(store), expected(&[(25, "fri"), (27, "sun")]));
    assert_eq!(row(store, "fri").data.status, SessionStatus::Done);
    // Ridden in a week before the new start: that was another time.
    stop(store, plan);
    follow(store, plan, date(2026, 12, 28), 1);
    assert_eq!(
        titles(store),
        expected(&[(25, "fri"), (1, "fri"), (3, "sun")])
    );
}

#[test]
fn several_plans_are_followed_and_stopping_one_leaves_the_others() {
    let bench = Bench::new();
    let store = &bench.store;
    let legs = import(store, "Legs", &[(1, Friday, "legs"), (2, Friday, "legs 2")]);
    let back = import(store, "Back", &[(1, Friday, "back")]);
    follow(store, legs, THIS_WEEK, 1);
    follow(store, back, THIS_WEEK, 1);
    // Both on Friday, and nothing taken off.
    assert_eq!(
        titles(store),
        expected(&[(25, "back"), (25, "legs"), (1, "legs 2")])
    );
    assert!(matches!(standing(store, legs), Standing::Followed { .. }));
    stop(store, legs);
    assert_eq!(titles(store), expected(&[(25, "back")]));
    assert!(matches!(standing(store, back), Standing::Followed { .. }));
}

#[test]
fn a_changed_session_of_a_followed_plan_changes_its_entry() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri"), (1, Saturday, "sat")]);
    follow(store, plan, THIS_WEEK, 1);
    change(store, plan, "fri", |s| s.title = "fri, better".to_owned());
    assert_eq!(titles(store), expected(&[(25, "fri, better"), (26, "sat")]));
}

#[test]
fn a_ridden_session_is_not_moved_changed_or_taken_out() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri"), (1, Saturday, "sat")]);
    follow(store, plan, THIS_WEEK, 1);
    done(store, "sat");
    let ridden = slot(store, plan, "sat");
    let attempt = |change: fn(&mut PlanSession)| {
        let mut session = ridden.data.clone();
        change(&mut session);
        store.write(|w| w.change_plan_session(ridden.id, session, None))
    };
    let moved = attempt(|s| s.day = Sunday);
    let changed = attempt(|s| s.notes = "Harder.".to_owned());
    let removed = store.write(|w| w.remove_plan_session(ridden.id));
    for refused in [moved.map(drop), changed.map(drop), removed] {
        assert!(matches!(refused, Err(Error::Ridden)), "{refused:?}");
    }
    assert_eq!(slot(store, plan, "sat"), ridden);
    assert_eq!(titles(store), expected(&[(25, "fri"), (26, "sat")]));
    // To say what it is already changes nothing, and the other one is free.
    assert!(attempt(|_| {}).is_ok());
    let free = slot(store, plan, "fri").id;
    store.write(|w| w.remove_plan_session(free)).unwrap();
    // Once the plan is no longer followed it is written as one likes: what was ridden is
    // history.
    stop(store, plan);
    store.write(|w| w.remove_plan_session(ridden.id)).unwrap();
    assert_eq!(titles(store), expected(&[(26, "sat")]));
}

#[test]
fn what_was_ridden_in_an_earlier_following_does_not_hold_a_session() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri")]);
    follow(store, plan, THIS_WEEK, 1);
    done(store, "fri");
    stop(store, plan);
    follow(store, plan, date(2026, 12, 28), 1);
    change(store, plan, "fri", |s| s.day = Sunday);
    assert_eq!(titles(store), expected(&[(25, "fri"), (3, "fri")]));
}

#[test]
fn a_move_on_the_calendar_outlasts_a_change_of_workout() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(2, Monday, "mon")]);
    follow(store, plan, THIS_WEEK, 1);
    let id = row(store, "mon").id;
    store
        .write(|w| w.move_session(id, date(2026, 12, 30)))
        .unwrap();
    let hard = PlannedWorkout::from(workout("Hard"));
    change(store, plan, "mon", |s| {
        s.workout = Some(hard.clone());
        s.duration_s = None;
    });
    let entry = row(store, "mon").data;
    assert_eq!(
        (entry.date, entry.moved_from, entry.workout),
        (date(2026, 12, 30), Some(date(2026, 12, 28)), Some(hard))
    );
    // Another day in the plan: the entry goes where the plan says.
    change(store, plan, "mon", |s| s.day = Tuesday);
    let entry = row(store, "mon").data;
    assert_eq!((entry.date, entry.moved_from), (date(2026, 12, 29), None));
    assert_eq!(row(store, "mon").id, id);
}

#[test]
fn an_entry_removed_from_the_calendar_comes_back_only_when_its_day_changes() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri")]);
    follow(store, plan, THIS_WEEK, 1);
    let id = row(store, "fri").id;
    store.write(|w| w.delete(id)).unwrap();
    change(store, plan, "fri", |s| s.title = "fri, better".to_owned());
    assert!(calendar(store).is_empty());
    change(store, plan, "fri, better", |s| s.day = Saturday);
    assert_eq!(titles(store), expected(&[(26, "fri, better")]));
}

#[test]
fn a_session_moved_into_the_weeks_left_out_leaves_the_calendar() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(2, Friday, "fri"), (2, Saturday, "sat")]);
    follow(store, plan, THIS_WEEK, 2);
    change(store, plan, "fri", |s| s.week = 1);
    assert_eq!(titles(store), expected(&[(26, "sat")]));
    change(store, plan, "fri", |s| s.week = 2);
    assert_eq!(titles(store), expected(&[(25, "fri"), (26, "sat")]));
}

#[test]
fn a_session_added_or_removed_shows_on_the_calendar_of_a_followed_plan() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri"), (2, Friday, "fri 2")]);
    let add = |title: &str, day| {
        let session = PlanSession {
            day,
            title: title.to_owned(),
            ..slot(store, plan, "fri").data
        };
        store
            .write(|w| w.add_plan_session(Source::User, session))
            .unwrap();
    };
    // Not followed: the plan only.
    add("sat", Saturday);
    assert!(calendar(store).is_empty());
    follow(store, plan, THIS_WEEK, 1);
    add("sun", Sunday);
    // A day that is past gets no entry.
    add("tue", Tuesday);
    assert_eq!(
        titles(store),
        expected(&[(25, "fri"), (26, "sat"), (27, "sun"), (1, "fri 2")])
    );
    let remove = |title: &str| {
        let id = slot(store, plan, title).id;
        store.write(|w| w.remove_plan_session(id)).unwrap();
    };
    remove("fri");
    assert_eq!(
        titles(store),
        expected(&[(26, "sat"), (27, "sun"), (1, "fri 2")])
    );
    // What was done stays, of the plan and of no slot, also once the session is taken out
    // of a plan that is no longer followed.
    done(store, "sat");
    stop(store, plan);
    remove("sat");
    let sat = row(store, "sat").data;
    assert_eq!((sat.plan, sat.slot), (Some(plan), None));
}

#[test]
fn a_plan_is_renamed_without_touching_the_calendar_and_its_standing_is_not_written() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    follow(store, plan, THIS_WEEK, 1);
    let before = store.read(|r| r.all::<PlannedSession>()).unwrap();
    bench.wait(Duration::from_secs(1));
    store
        .write(|w| {
            w.edit(plan, |p| {
                p.name = "Renamed".to_owned();
                p.notes = "Notes.".to_owned();
            })
        })
        .unwrap();
    assert_eq!(store.read(|r| r.all::<PlannedSession>()).unwrap(), before);

    let written = store.write(|w| w.edit(plan, |p| p.standing = Standing::NotFollowed));
    assert_eq!(
        written.unwrap_err().to_string(),
        "plan is not valid: standing: is changed by following and stopping"
    );
    let new = Plan {
        name: "New".to_owned(),
        standing: Standing::Stopped { after_week: 1 },
        ..Plan::default()
    };
    assert!(store.write(|w| w.insert(Source::User, new)).is_err());
    // Nor is a slot written by hand.
    let taken = row(store, "tue 2").data.slot;
    let own = PlannedSession {
        plan: Some(plan),
        slot: taken,
        ..PlannedSession::new(date(2026, 12, 30), "Own")
    };
    assert!(store.write(|w| w.insert(Source::User, own)).is_err());
}

#[test]
fn a_plan_is_not_made_shorter_than_its_sessions() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    let shorter = store.write(|w| w.edit(plan, |p| p.weeks = 2));
    assert_eq!(
        shorter.unwrap_err().to_string(),
        "plan is not valid: weeks: must reach week 3, which has a session"
    );
    let later = PlanSession {
        week: 4,
        ..slot(store, plan, "tue 1").data
    };
    let added = store.write(|w| w.add_plan_session(Source::User, later));
    assert_eq!(
        added.unwrap_err().to_string(),
        "plan session is not valid: week: is after the plan's 3 weeks"
    );
    store.write(|w| w.edit(plan, |p| p.weeks = 4)).unwrap();
}

#[test]
fn deleting_a_plan_leaves_what_was_done() {
    let bench = Bench::new();
    let store = &bench.store;
    let other = three_weeks(store, "Other");
    let plan = three_weeks(store, "P");
    follow(store, other, date(2026, 12, 28), 1);
    follow(store, plan, date(2027, 2, 1), 1);
    let ridden = store.read(|r| r.sessions_of(plan)).unwrap().remove(0);
    store
        .write(|w| {
            w.edit(ridden.id, |session| session.status = SessionStatus::Done)?;
            w.delete(plan)
        })
        .unwrap();
    let kept = store.read(|r| r.get(ridden.id)).unwrap().data;
    assert_eq!(
        (kept.plan, kept.slot, kept.status),
        (None, None, SessionStatus::Done)
    );
    assert_eq!(calendar(store).len(), 7);
    let slots = store.read(|r| r.all::<PlanSession>()).unwrap();
    assert!(slots.iter().all(|slot| slot.data.plan == other));
    assert_eq!(slots.len(), 6);
}

#[test]
fn a_copy_of_a_plan_has_its_workouts_and_sessions_and_is_not_followed() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    let copy = store
        .write(|w| {
            let known = LibraryWorkout {
                plan: Some(plan),
                ..library("SS1", "Sweet spot")
            };
            let known = w.insert(Source::User, known)?;
            let id = w.plan_sessions_of(plan)?[0].id;
            let mut session = w.get(id)?.data;
            session.duration_s = None;
            session.workout = Some(PlannedWorkout::from(&known));
            w.change_plan_session(id, session, None)?;
            w.follow(plan, THIS_WEEK, 1)?;
            w.duplicate_plan(Source::Coach, plan, None)
        })
        .unwrap();
    assert_eq!(store.read(|r| r.get(copy)).unwrap().data.name, "P (copy)");
    assert_eq!(standing(store, copy), Standing::NotFollowed);
    assert!(store.read(|r| r.sessions_of(copy)).unwrap().is_empty());

    let (mine, theirs, workouts) = store
        .read(|r| {
            Ok((
                r.plan_sessions_of(plan)?,
                r.plan_sessions_of(copy)?,
                r.workouts_of(copy)?,
            ))
        })
        .unwrap();
    let shape = |slots: &[Record<PlanSession>]| {
        slots
            .iter()
            .map(|s| (s.data.week, s.data.day, s.data.title.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(shape(&mine), shape(&theirs));
    let [workout] = &workouts[..] else {
        panic!("{workouts:?}");
    };
    let origin = theirs[0].data.workout.as_ref().unwrap().origin;
    assert_eq!(
        origin,
        Some(WorkoutOrigin {
            id: workout.id,
            revision: 1
        })
    );
}

/// As the coach proposes it: the plan and its following in one.
#[test]
fn a_proposed_plan_is_followed_as_it_says() {
    let bench = Bench::new();
    let store = &bench.store;
    let mut file = plan_file("P", &[(1, Saturday, "one"), (2, Wednesday, "two")]);
    file.goal = Some(coach_core::model::GoalEvent {
        name: "Ride".to_owned(),
        date: Some(date(2027, 1, 16)),
        notes: String::new(),
    });
    let draft = |follow| Draft {
        changes: vec![Change::CreatePlan {
            plan: file.clone(),
            follow: Some(follow),
        }],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let on_goal = Follow {
        ends_on_goal: true,
        ..Follow::default()
    };
    store
        .write(|w| {
            let proposal = w.propose(Source::Coach, draft(on_goal))?;
            assert!(w.all::<Plan>()?.is_empty(), "rehearsed only");
            w.accept(proposal.id, "")
        })
        .unwrap();
    assert_eq!(titles(store), expected(&[(9, "one"), (13, "two")]));
}

/// The content that is to take a plan's place: two weeks, with a workout.
fn second_thoughts(sessions: &[(u16, PlanDay, &str)]) -> PlanFile {
    let mut file = plan_file("Rewritten", sessions);
    file.workouts = vec![PlanWorkout {
        code: "W1".to_owned(),
        workout: workout("Spin"),
    }];
    file
}

fn rewrite(store: &Store, plan: Id<Plan>, file: &PlanFile) -> Result<(), Error> {
    let written = store.write(|w| w.rewrite_plan(Source::Coach, plan, file));
    written.map(drop)
}

#[test]
fn a_followed_plan_that_is_rewritten_stays_followed() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(
        store,
        "P",
        &[(1, Friday, "fri"), (1, Sunday, "sun"), (2, Monday, "mon")],
    );
    follow(store, plan, THIS_WEEK, 1);
    done(store, "fri");
    let before = standing(store, plan);
    let ridden_entry = row(store, "fri");
    let ridden = slot(store, plan, "fri");

    // Monday of week 1 is past: it is written, not placed.
    let file = second_thoughts(&[
        (1, Monday, "past"),
        (1, Friday, "instead of fri"),
        (1, Saturday, "sat"),
        (2, Tuesday, "tue"),
    ]);
    rewrite(store, plan, &file).unwrap();

    assert_eq!(standing(store, plan), before);
    assert_eq!(store.read(|r| r.get(plan)).unwrap().data.name, "Rewritten");
    assert_eq!(
        titles(store),
        expected(&[(25, "fri"), (26, "sat"), (29, "tue")])
    );
    // The entry that was ridden is as it was and still names its session.
    assert_eq!(row(store, "fri"), ridden_entry);
    assert_eq!(slot(store, plan, "fri"), ridden);
    let mut written: Vec<String> = store
        .read(|r| r.plan_sessions_of(plan))
        .unwrap()
        .into_iter()
        .map(|session| session.data.title)
        .collect();
    written.sort();
    assert_eq!(written, ["fri", "past", "sat", "tue"]);
    let workouts = store.read(|r| r.workouts_of(plan)).unwrap();
    assert_eq!(workouts.len(), 1);
}

/// Two sessions on a day: the one that was ridden stands for its namesake, not for the
/// other.
#[test]
fn a_rewriting_leaves_out_the_namesake_of_what_was_ridden() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "evening")]);
    follow(store, plan, THIS_WEEK, 1);
    done(store, "evening");
    let file = second_thoughts(&[(1, Friday, "morning"), (1, Friday, "evening")]);
    rewrite(store, plan, &file).unwrap();
    let mut all: Vec<String> = titles(store).into_iter().map(|(_, title)| title).collect();
    all.sort();
    assert_eq!(all, ["evening", "morning"]);
    assert_eq!(row(store, "evening").data.status, SessionStatus::Done);
}

#[test]
fn a_rewriting_that_is_too_short_for_what_was_ridden_changes_nothing() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    follow(store, plan, date(2026, 12, 14), 1);
    // Week 2 began on Monday the 21st; its Saturday is ridden.
    done(store, "sat 2");
    let before = (titles(store), standing(store, plan));
    let short = second_thoughts(&[(1, Friday, "only")]);
    let refused = rewrite(store, plan, &short).unwrap_err().to_string();
    assert!(refused.contains("must reach week 2"), "{refused}");
    assert_eq!((titles(store), standing(store, plan)), before);

    let later = three_weeks(store, "Q");
    follow(store, later, THIS_WEEK, 3);
    let refused = rewrite(store, later, &short).unwrap_err().to_string();
    assert!(refused.contains("followed from week 3"), "{refused}");
}

#[test]
fn a_plan_that_is_not_followed_is_rewritten_and_stays_so() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri")]);
    rewrite(store, plan, &second_thoughts(&[(1, Saturday, "sat")])).unwrap();
    assert_eq!(standing(store, plan), Standing::NotFollowed);
    assert!(titles(store).is_empty());
    let sessions = store.read(|r| r.plan_sessions_of(plan)).unwrap();
    assert_eq!(sessions.len(), 1);
    assert_eq!(sessions[0].data.title, "sat");
}

#[test]
fn a_rewriting_can_be_taken_back_unless_it_was_ridden_since() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri"), (1, Sunday, "sun")]);
    follow(store, plan, THIS_WEEK, 1);
    let draft = Draft {
        changes: vec![Change::RewritePlan {
            id: plan,
            revision: None,
            plan: second_thoughts(&[(1, Saturday, "sat")]),
            follow: None,
        }],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let accept = || {
        store.write(|w| {
            let proposal = w.propose(Source::Coach, draft.clone())?;
            w.accept(proposal.id, "")
        })
    };
    let accepted = accept().unwrap();
    assert_eq!(titles(store), expected(&[(26, "sat")]));
    store.write(|w| w.undo(accepted.id)).unwrap();
    assert_eq!(titles(store), expected(&[(25, "fri"), (27, "sun")]));
    assert_eq!(store.read(|r| r.workouts_of(plan)).unwrap().len(), 0);

    let again = accept().unwrap();
    done(store, "sat");
    let refused = store.write(|w| w.undo(again.id)).unwrap_err();
    assert!(matches!(refused, Error::CannotUndo(_)), "{refused}");
    assert_eq!(titles(store), expected(&[(26, "sat")]));
}

/// The change is as the proposal left it, but the session has been ridden in a following
/// that came after: taking the change back would rewrite what was ridden.
#[test]
fn a_change_of_a_session_ridden_since_is_not_taken_back() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = import(store, "P", &[(1, Friday, "fri")]);
    follow(store, plan, THIS_WEEK, 1);
    let old = slot(store, plan, "fri");
    let mut session = old.data.clone();
    session.notes = "Easy.".to_owned();
    let draft = Draft {
        changes: vec![Change::ChangePlanSession {
            id: old.id,
            revision: None,
            session,
        }],
        reason: "r".to_owned(),
        evidence: Vec::new(),
        about: None,
        expires_at: None,
    };
    let accepted = store
        .write(|w| {
            let proposal = w.propose(Source::Coach, draft)?;
            w.accept(proposal.id, "")
        })
        .unwrap();
    stop(store, plan);
    follow(store, plan, date(2026, 12, 28), 1);
    done(store, "fri");
    let refused = store.write(|w| w.undo(accepted.id)).unwrap_err();
    let why = "a session of its plan has been ridden since";
    assert!(refused.to_string().contains(why), "{refused}");
    assert_eq!(slot(store, plan, "fri").data.notes, "Easy.");
}

#[test]
fn a_start_that_is_not_before_the_goal_is_refused() {
    let bench = Bench::new();
    let store = &bench.store;
    let plan = three_weeks(store, "P");
    // A Monday: the goal's day itself is too late a start, and so is any after it.
    let goal = date(2026, 12, 28);
    store
        .write(|w| {
            w.edit(plan, |plan| {
                plan.goal = Some(GoalEvent {
                    name: "G".to_owned(),
                    date: Some(goal),
                    notes: String::new(),
                });
            })
        })
        .unwrap();
    for starts in [goal, date(2027, 1, 4)] {
        let refused = store.write(|w| w.follow(plan, starts, 1)).unwrap_err();
        assert!(
            matches!(refused, Error::GoalNotAfterStart { .. }),
            "{refused}"
        );
    }
    assert_eq!(
        store
            .write(|w| w.follow(plan, goal, 1))
            .unwrap_err()
            .to_string(),
        "The goal's day, Mon 28 Dec 2026, is not after Mon 28 Dec 2026: change the goal first, \
         or begin earlier."
    );
    assert_eq!(standing(store, plan), Standing::NotFollowed);
    assert!(calendar(store).is_empty());
    follow(store, plan, THIS_WEEK, 1);
}

#[test]
fn an_entry_that_is_done_keeps_its_day() {
    let bench = Bench::new();
    let store = &bench.store;
    let day = date(2026, 12, 25);
    let entry = store
        .write(|w| {
            let session = PlannedSession::with_workout(day, PlannedWorkout::from(workout("W")));
            w.insert(Source::User, session)
        })
        .unwrap();
    store
        .write(|w| w.edit(entry.id, |session| session.status = SessionStatus::Done))
        .unwrap();
    let refused = store
        .write(|w| w.move_session(entry.id, date(2026, 12, 26)))
        .unwrap_err();
    assert!(matches!(refused, Error::DoneStays), "{refused}");
    // By any way of writing it.
    let refused = store
        .write(|w| w.edit(entry.id, |session| session.date = date(2026, 12, 26)))
        .unwrap_err();
    assert!(matches!(refused, Error::DoneStays), "{refused}");
    assert_eq!(store.read(|r| r.get(entry.id)).unwrap().data.date, day);
    // What is taken back to planned can be moved again.
    store
        .write(|w| w.edit(entry.id, |session| session.status = SessionStatus::Planned))
        .unwrap();
    store
        .write(|w| w.move_session(entry.id, date(2026, 12, 26)))
        .unwrap();
}

#[test]
fn a_goal_that_has_passed_stands_in_nobody_s_way() {
    let bench = Bench::new();
    let store = &bench.store;
    let goal_on = |plan, day| {
        store
            .write(|w| {
                w.edit(plan, |plan: &mut Plan| {
                    plan.goal = Some(GoalEvent {
                        name: "G".to_owned(),
                        date: Some(day),
                        notes: String::new(),
                    });
                })
            })
            .unwrap();
    };
    // Yesterday's goal: followed from any Monday.
    let plan = three_weeks(store, "P");
    goal_on(plan, date(2026, 12, 23));
    follow(store, plan, date(2027, 1, 4), 1);
    // Today's is still to come.
    let today = three_weeks(store, "Q");
    goal_on(today, date(2026, 12, 24));
    let refused = store
        .write(|w| w.follow(today, date(2027, 1, 4), 1))
        .unwrap_err();
    assert!(
        matches!(refused, Error::GoalNotAfterStart { .. }),
        "{refused}"
    );
}

/// A stopping and a removal are made for the plan as it then was, with its calendar. After
/// any change of it they are not carried out, and can be proposed anew.
#[test]
fn a_stop_or_a_removal_of_an_older_plan_is_not_carried_out() {
    for of in [
        |id| Change::StopPlan { id, revision: None },
        |id| Change::RemovePlan { id, revision: None },
    ] {
        let bench = Bench::new();
        let store = &bench.store;
        let plan = three_weeks(store, "P");
        follow(store, plan, THIS_WEEK, 1);
        let propose = |change: Change| {
            let draft = Draft {
                changes: vec![change],
                reason: "r".to_owned(),
                evidence: Vec::new(),
                about: None,
                expires_at: None,
            };
            let made = store.write(|w| w.propose(Source::Coach, draft));
            made.unwrap().id
        };
        let changes: [&dyn Fn(); 4] = [
            &|| {
                let entry = row(store, "tue 2").id;
                let to = date(2027, 1, 1);
                store.write(|w| w.move_session(entry, to)).unwrap();
            },
            &|| {
                let entry = row(store, "sat 2").id;
                store.write(|w| w.delete(entry)).unwrap();
            },
            &|| {
                let session = slot(store, plan, "sat 3").id;
                store.write(|w| w.remove_plan_session(session)).unwrap();
            },
            &|| {
                let entry = row(store, "sat 1").id;
                let done = |s: &mut PlannedSession| s.status = SessionStatus::Done;
                store.write(|w| w.edit(entry, done)).unwrap();
            },
        ];
        for change in changes {
            let proposal = propose(of(plan));
            change();
            let before = calendar(store);
            let refused = store.write(|w| w.accept(proposal, "")).unwrap_err();
            assert!(matches!(refused, Error::Stale { .. }), "{refused}");
            assert!(
                refused.to_string().contains("ask for it again"),
                "{refused}"
            );
            assert_eq!(calendar(store), before);
        }
        // Made for how it is now, it is carried out; another plan's changes are no matter.
        let proposal = propose(of(plan));
        let other = three_weeks(store, "Q");
        follow(store, other, THIS_WEEK, 1);
        store.write(|w| w.accept(proposal, "")).unwrap();
    }
}
