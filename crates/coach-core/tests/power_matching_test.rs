//! The workout of the test ride for power matching, against the rider's sheet.

use core::time::Duration;

use coach_core::model::Document;
use coach_core::units::Watts;
use coach_core::workout::{Limits, ResolvedTarget};

type TestResult = Result<(), Box<dyn core::error::Error>>;

#[test]
fn it_has_the_blocks_of_the_sheet() -> TestResult {
    // Seconds, watts, and the middle of the cadence asked for, if any.
    type Step = (u64, i16, Option<f32>);
    const NATURAL: Option<f32> = None;
    const BLOCKS: [&[Step]; 5] = [
        &[
            (300, 100, NATURAL),
            (300, 150, NATURAL),
            (300, 100, NATURAL),
        ],
        &[
            (72, 150, Some(80.0)),
            (72, 150, Some(95.0)),
            (72, 150, Some(80.0)),
            (72, 150, Some(95.0)),
            (72, 150, Some(80.0)),
        ],
        &[
            (180, 200, NATURAL),
            (180, 100, NATURAL),
            (180, 200, NATURAL),
        ],
        &[(300, 100, NATURAL)],
        // A shift, then a stop.
        &[(90, 100, NATURAL), (90, 100, NATURAL)],
    ];
    let text = include_str!("../../../examples/plans/power-matching-test.json");
    let Document::Workout(workout) = Document::from_json(text)? else {
        return Err("not a single workout".into());
    };
    assert_eq!(workout.name, "Power matching test");
    // The same watts whatever the FTP.
    for ftp in [150, 190, 300] {
        let resolved = workout.resolve(Watts(ftp), &Limits::default())?;
        assert_eq!(resolved.duration(), Duration::from_secs(38 * 60));
        let steps: Vec<Step> = resolved
            .steps()
            .iter()
            .map(|step| {
                let watts = match step.target {
                    ResolvedTarget::Steady(watts) => watts.0,
                    _ => 0,
                };
                let cadence = step.cadence.map(|c| f32::midpoint(c.low.0, c.high.0));
                (step.duration.as_secs(), watts, cadence)
            })
            .collect();
        assert_eq!(steps, BLOCKS.concat());
        assert!(resolved.steps().iter().all(|step| step.cue.is_some()));
    }
    Ok(())
}
