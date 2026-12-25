//! The example race, on a course with the climbs it speaks of.

use coach_core::course::Course;
use coach_core::race::plan::{RacePlan, Style};
use coach_core::units::{GradePercent, Metres, Watts};

type TestResult = Result<(), Box<dyn core::error::Error>>;

/// 8 km with climbs at 1.5 and 5 km.
fn hills() -> Result<Course, coach_core::course::CourseError> {
    Course::from_gradients(&[
        (Metres(1500.0), GradePercent(0.0)),
        (Metres(800.0), GradePercent(6.0)),
        (Metres(2700.0), GradePercent(-1.5)),
        (Metres(600.0), GradePercent(8.0)),
        (Metres(2400.0), GradePercent(-2.0)),
    ])
}

#[test]
fn the_example_race_can_be_ridden() -> TestResult {
    let text = include_str!("../../../examples/races/two-laps-of-the-hills.json");
    let race = RacePlan::from_json(text)?.resolve(Watts(190), 60.0, &hills()?.repeating())?;
    assert_eq!(race.finish_m, 16_000.0);
    assert_eq!(race.bots.len(), 12);
    let anna = &race.bots[0];
    assert!((anna.ftp_w - 225.5).abs() < 1e-9);
    assert_eq!(anna.style, Style::Climber);
    // The first climb of the first lap and the second of the second.
    let starts: Vec<_> = anna.attacks.iter().map(|attack| attack.start_m).collect();
    assert!((starts[0] - 1500.0).abs() < 50.0 && (starts[1] - 13_000.0).abs() < 50.0);
    assert_eq!(race.bots[1].attacks[0].start_m, 15_750.0);
    // Without a mass of his own Carl weighs what the rider does.
    assert_eq!(race.bots[2].mass_kg, 60.0);
    Ok(())
}

#[test]
fn it_cannot_be_ridden_on_a_flat_road() -> TestResult {
    let text = include_str!("../../../examples/races/two-laps-of-the-hills.json");
    let flat = Course::from_gradients(&[(Metres(20_000.0), GradePercent(0.0))])?;
    let problems = RacePlan::from_json(text)?.resolve(Watts(190), 60.0, &flat);
    // The laps, and Anna's two climbs.
    assert!(problems.is_err_and(|problems| problems.all().len() == 3));
    Ok(())
}
