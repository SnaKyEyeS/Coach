//! Plans in and out, and what goes with a plan.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_core::model::{
    Document, LibraryWorkout, Plan, PlanFile, PlanSession, PlanWorkout, PlannedSession,
    PlannedTest, SessionStatus, Source, WorkoutRef,
};
use coach_core::workout::{CadenceTarget, Step, Target, Workout};
use coach_store::{Error, files};
use common::{Bench, EXAMPLE_PLAN, example_plan, workout};
use jiff::civil::date;
use proptest::prelude::*;

#[test]
fn the_example_plan_goes_in_and_comes_out_the_same() {
    let bench = Bench::new();
    let store = &bench.store;
    let Document::Plan(file) = files::read(EXAMPLE_PLAN.as_ref()).unwrap() else {
        panic!("not a plan");
    };
    let imported = store
        .write(|w| w.import_plan(Source::Import, &file))
        .unwrap();
    assert_eq!(imported.workouts, file.workouts.len());
    assert_eq!(imported.sessions, file.sessions.len());

    let christmas = store
        .read(|r| r.sessions_between(date(2026, 12, 21), date(2026, 12, 27)))
        .unwrap();
    let week: Vec<_> = christmas
        .iter()
        .map(|s| (s.data.date.day(), s.data.title.as_str()))
        .collect();
    assert_eq!(
        week,
        [
            (22, "Sweet spot 3 × 10"),
            (23, "Endurance"),
            (24, "Endurance with tempo"),
            (26, "Long ride"),
            (27, "Endurance"),
        ]
    );
    let ss1 = store
        .read(|r| r.workout_by_code(Some(imported.plan), "ss1"))
        .unwrap()
        .unwrap();
    let origin = christmas[0].data.workout.as_ref().unwrap().origin.unwrap();
    assert_eq!((origin.id, origin.revision), (ss1.id, 1));
    assert!(
        store
            .read(|r| r.workout_by_code(None, "SS1"))
            .unwrap()
            .is_none()
    );

    let exported = store.read(|r| r.export_plan(imported.plan)).unwrap();
    assert_eq!(exported, *file);
    let path = bench.path("plan.json");
    files::write_plan(&path, &exported).unwrap();
    assert_eq!(files::read(&path).unwrap(), Document::Plan(file));
}

#[test]
fn a_session_that_differs_from_the_library_is_exported_in_full() {
    let bench = Bench::new();
    let store = &bench.store;
    let imported = store
        .write(|w| {
            let imported = w.import_plan(Source::Import, &example_plan())?;
            let id = w.workout_by_code(Some(imported.plan), "SS1")?.unwrap().id;
            w.edit(id, |workout| workout.workout.name = "Changed".to_owned())?;
            Ok(imported)
        })
        .unwrap();
    let exported = store.read(|r| r.export_plan(imported.plan)).unwrap();
    let session = exported
        .sessions
        .iter()
        .find(|s| s.date == date(2026, 12, 22))
        .unwrap();
    assert!(
        matches!(&session.workout, Some(WorkoutRef::Inline(w)) if w.name == "Sweet spot 3 × 10")
    );
}

#[test]
fn a_plan_that_is_wrong_leaves_nothing_behind() {
    let bench = Bench::new();
    let mut file = example_plan();
    file.sessions[40].workout = Some(WorkoutRef::Code("NOPE".to_owned()));
    let error = bench
        .store
        .write(|w| w.import_plan(Source::Coach, &file))
        .unwrap_err();
    assert_eq!(
        error.to_string(),
        "plan is not valid: sessions[40].workout: \"NOPE\" is not the code of a workout of this plan"
    );
    assert!(bench.store.read(|r| r.all::<Plan>()).unwrap().is_empty());
}

#[test]
fn deleting_a_plan_leaves_what_was_done() {
    let bench = Bench::new();
    let store = &bench.store;
    let (other, plan) = store
        .write(|w| {
            let other = w.import_plan(Source::Import, &example_plan())?.plan;
            Ok((other, w.import_plan(Source::Import, &example_plan())?.plan))
        })
        .unwrap();
    let first = store.read(|r| r.sessions_of(plan)).unwrap().remove(0);
    store
        .write(|w| {
            w.edit(first.id, |session| session.status = SessionStatus::Done)?;
            w.delete(plan)
        })
        .unwrap();
    let done = store.read(|r| r.get(first.id)).unwrap();
    assert_eq!(
        (done.data.plan, done.data.status),
        (None, SessionStatus::Done)
    );
    let count = example_plan().sessions.len();
    let (sessions, workouts) = store
        .read(|r| Ok((r.all::<PlannedSession>()?, r.all::<LibraryWorkout>()?)))
        .unwrap();
    assert_eq!(sessions.len(), count + 1);
    assert!(
        workouts
            .iter()
            .all(|workout| workout.data.plan == Some(other))
    );
}

#[test]
fn files_that_are_no_plan_or_workout_are_explained() {
    let bench = Bench::new();
    let path = bench.path("workout.json");
    files::write_workout(&path, &workout("Tempo")).unwrap();
    assert_eq!(
        files::read(&path).unwrap(),
        Document::Workout(workout("Tempo"))
    );
    std::fs::write(&path, r#"{"format": "coach-workout", "name": "x"}"#).unwrap();
    let error = files::read(&path).unwrap_err();
    assert!(matches!(error, Error::Document { .. }));
    assert!(
        error
            .to_string()
            .ends_with("workout.json: steps: is missing"),
        "{error}"
    );
    let error = files::read(&bench.path("none.json")).unwrap_err();
    assert!(matches!(error, Error::Io { .. }));
}

fn some_workout() -> impl Strategy<Value = Workout> {
    let step = (
        1_u64..3600,
        0_u32..=200,
        proptest::option::of(40.0_f32..120.0),
    )
        .prop_map(|(seconds, percent, cadence)| Step {
            cadence: cadence.map(CadenceTarget::exactly),
            ..Step::new(
                std::time::Duration::from_secs(seconds),
                Target::percent(percent.into()),
            )
        });
    (
        "[a-z]{1,8}",
        1_u32..5,
        proptest::collection::vec(step, 1..4),
    )
        .prop_map(|(name, times, steps)| Workout::new(name).repeat(times, &steps))
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(24))]

    #[test]
    fn any_plan_goes_in_and_comes_out_the_same(
        workouts in proptest::collection::vec(some_workout(), 1..4),
        sessions in proptest::collection::vec((0_i32..60, 0_usize..5, ".{0,20}"), 0..15),
    ) {
        // The same workout under two codes comes back under the first.
        prop_assume!((1..workouts.len()).all(|i| !workouts[..i].contains(&workouts[i])));
        let first = date(2027, 1, 4);
        let mut sessions: Vec<PlanSession> = sessions
            .into_iter()
            .map(|(day, which, notes)| {
                let workout = workouts.get(which).map(|_| WorkoutRef::Code(format!("W{which}")));
                let test = (which == 4 && workout.is_none()).then_some(PlannedTest::Ftp);
                PlanSession {
                    date: first.saturating_add(jiff::Span::new().days(day)),
                    title: (workout.is_none() && test.is_none()).then(|| "Ride".to_owned()),
                    duration_s: None,
                    workout,
                    test,
                    notes,
                }
            })
            .collect();
        // The calendar is by day.
        sessions.sort_by_key(|session| session.date);
        let file = PlanFile {
            name: "Plan".to_owned(),
            workouts: workouts
                .into_iter()
                .enumerate()
                .map(|(index, workout)| PlanWorkout { code: format!("W{index}"), workout })
                .collect(),
            sessions,
            ..PlanFile::default()
        };
        let bench = Bench::new();
        let exported = bench.store.write(|w| {
            let plan = w.import_plan(Source::Import, &file)?.plan;
            w.export_plan(plan)
        });
        prop_assert_eq!(exported.unwrap(), file);
    }
}
