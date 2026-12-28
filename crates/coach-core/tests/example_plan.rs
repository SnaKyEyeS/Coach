//! The example plan against what it is meant to say. It was written in watts at
//! an FTP of 190 W; the file has percentages, within a watt of them.

use core::time::Duration;

use coach_core::model::{PlanDay, PlanFile, WorkoutRef, ending_on, place};
use coach_core::units::Watts;
use coach_core::workout::intervals_icu::to_text;
use coach_core::workout::{Limits, ResolvedTarget, ResolvedWorkout};
use jiff::ToSpan as _;
use jiff::civil::date;

type TestResult = Result<(), Box<dyn core::error::Error>>;

const FTP: Watts = Watts(190);

fn plan() -> Result<PlanFile, Box<dyn core::error::Error>> {
    let text = include_str!("../../../examples/plans/ronde-van-vlaanderen.json");
    Ok(PlanFile::from_json(text)?)
}

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

/// How many steps of `length` lie between these watts.
fn steps_at(workout: &ResolvedWorkout, low: i16, high: i16, length: Duration) -> usize {
    workout
        .steps()
        .iter()
        .filter(|step| {
            let bounds = match step.target {
                ResolvedTarget::Steady(watts) => (watts.0, watts.0),
                ResolvedTarget::Range { low, high } => (low.0, high.0),
                _ => return false,
            };
            step.duration == length && bounds.0.abs_diff(low) <= 1 && bounds.1.abs_diff(high) <= 1
        })
        .count()
}

#[test]
fn workouts_have_the_watts_and_minutes_of_the_plan() -> TestResult {
    /// Code; total minutes; then the work as (watts low, watts high, minutes,
    /// times).
    type Planned = (&'static str, u64, &'static [(i16, i16, u64, usize)]);
    const PLANNED: [Planned; 13] = [
        ("E", 75, &[(115, 135, 60, 1)]),
        ("E60", 60, &[(115, 135, 45, 1)]),
        ("E+T", 75, &[(145, 160, 10, 3), (118, 118, 5, 3)]),
        ("SS1", 65, &[(165, 175, 10, 3)]),
        ("SS2", 77, &[(165, 175, 15, 3)]),
        ("SS3", 75, &[(170, 178, 20, 2)]),
        ("T1", 70, &[(180, 190, 10, 3)]),
        ("T2", 75, &[(185, 195, 15, 2)]),
        ("OU", 67, &[(175, 175, 2, 9), (205, 205, 1, 9)]),
        ("B1", 60, &[(260, 280, 1, 8)]),
        ("B2", 65, &[(230, 250, 2, 6)]),
        ("OPEN", 45, &[(220, 220, 1, 3)]),
        ("REC", 40, &[(95, 95, 40, 1)]),
    ];
    let plan = plan()?;
    assert_eq!(plan.workouts.len(), PLANNED.len());
    for (code, total, work) in PLANNED {
        let workout = plan.workout(code).ok_or(code)?;
        let resolved = workout.resolve(FTP, &Limits::default())?;
        assert_eq!(resolved.duration(), minutes(total), "{code}");
        for &(low, high, length, times) in work {
            let found = steps_at(&resolved, low, high, minutes(length));
            assert_eq!(found, times, "{code}: {low}-{high} W");
        }
        let cues = [resolved.steps().first(), resolved.steps().last()]
            .map(|step| step.and_then(|step| step.cue.as_deref()));
        let expected = match code {
            // Easy from end to end.
            "REC" => ["Very easy"; 2],
            _ => ["Warm-up", "Cool-down"],
        };
        assert_eq!(cues, expected.map(Some), "{code}");
    }
    Ok(())
}

#[test]
fn workouts_can_be_sent_to_intervals_icu() -> TestResult {
    let plan = plan()?;
    for workout in &plan.workouts {
        assert!(to_text(&workout.workout).is_ok(), "{}", workout.code);
    }
    assert_eq!(
        to_text(plan.workout("B1").ok_or("B1")?).as_deref(),
        Ok("- Warm-up 15m ramp 50-70%\n\n\
            8x\n- Climb, seated 1m 137-147% 60-70rpm\n- Easy 3m 55%\n\n\
            - Cool-down 13m ramp 60-45%\n")
    );
    Ok(())
}

#[test]
fn sessions_fall_where_the_plan_has_them() -> TestResult {
    let plan = plan()?;
    let days: Vec<_> = plan.sessions.iter().map(|s| (s.week, s.day)).collect();
    assert!(days.is_sorted());
    let mut once = days.clone();
    once.dedup();
    assert_eq!(once.len(), plan.sessions.len(), "one session a day");
    let resting = [PlanDay::Monday, PlanDay::Friday];
    assert!(days.iter().all(|(_, day)| !resting.contains(day)));
    // Every week is in a phase.
    for week in 1..=plan.weeks {
        let is_of = |p: &&coach_core::model::Phase| (p.first_week..=p.last_week).contains(&week);
        assert_eq!(plan.phases.iter().filter(is_of).count(), 1, "week {week}");
    }

    // The long rides, in minutes: 16 weeks, then the event.
    let of_its_own = plan
        .sessions
        .iter()
        .filter_map(|session| match &session.workout {
            Some(WorkoutRef::Inline(workout)) => Some(workout),
            _ => None,
        });
    let long: Vec<u64> = of_its_own
        .filter(|workout| workout.name == "Long ride")
        .map(|workout| workout.duration().as_secs() / 60)
        .collect();
    assert_eq!(
        long,
        [
            120, 135, 150, 105, 165, 180, 195, 120, 210, 240, 255, 150, 270, 300, 330, 180
        ]
    );
    // Every session says what to ride; two leave it to the rider how to test.
    let tests: Vec<_> = plan.sessions.iter().filter(|s| s.test.is_some()).collect();
    let tests: Vec<_> = tests.iter().map(|s| (s.week, s.day)).collect();
    assert_eq!(tests, [(4, PlanDay::Thursday), (12, PlanDay::Thursday)]);
    assert!(
        plan.sessions
            .iter()
            .all(|s| s.workout.is_some() || s.test.is_some())
    );
    Ok(())
}

/// Followed so that it ends on its goal, before it begins, the plan puts its sessions on
/// the days it had when it was written with dates: from Monday 7 December 2026 to the
/// week of the event.
#[test]
fn ending_on_its_goal_it_falls_on_the_days_it_was_written_for() -> TestResult {
    // Week by week from Monday: where there is a session.
    const WEEKS: [&str; 17] = [
        ".xxx.x.", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx",
        ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.xx", ".xxx.x.",
        ".xxx...",
    ];
    let plan = plan()?;
    assert_eq!(usize::from(plan.weeks), WEEKS.len());
    let goal = plan.goal.as_ref().and_then(|goal| goal.date);
    let goal = goal.ok_or("no goal date")?;
    assert_eq!(goal, date(2027, 4, 3));
    let today = date(2026, 12, 1);
    let start = ending_on(plan.weeks, goal, today, 1).ok_or("over")?;
    assert_eq!((start.starts, start.from_week), (date(2026, 12, 7), 1));
    let placed = place(&plan.sessions, start.starts, start.from_week, today);
    let placed: Vec<_> = placed.into_iter().map(|(date, _)| date).collect();
    let mut expected = Vec::new();
    for (week, days) in (0_i64..).zip(WEEKS) {
        for (day, mark) in (0_i64..).zip(days.chars()) {
            if mark == 'x' {
                expected.push(start.starts.saturating_add((week * 7 + day).days()));
            }
        }
    }
    assert_eq!(expected.len(), 81);
    assert_eq!(placed, expected);
    Ok(())
}
