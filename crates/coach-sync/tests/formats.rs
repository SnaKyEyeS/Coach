//! Workout files: round trips, and files that are wrong.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use coach_core::units::Watts;
use coach_core::workout::{
    CadenceTarget, Limits, Node, PowerUnit, Repeat, ResolvedTarget, Step, Target, Workout,
};
use coach_sync::format::{WriteError, erg, fit_workout, read, zwo};
use proptest::prelude::*;

const FTP: Watts = Watts(200);

/// What is ridden: duration, target, cue, cadence of every step.
type Ridden = Vec<(
    Duration,
    ResolvedTarget,
    Option<String>,
    Option<CadenceTarget>,
)>;

fn ridden(workout: &Workout) -> Ridden {
    let resolved = workout.resolve(FTP, &Limits::default()).unwrap();
    resolved
        .steps()
        .iter()
        .map(|s| (s.duration, s.target, s.cue.clone(), s.cadence))
        .collect()
}

fn target(units: &'static [PowerUnit], with_free: bool) -> impl Strategy<Value = Target> {
    let value = (0_u32..=1500).prop_map(|tenths| f64::from(tenths) / 10.0);
    (
        0..if with_free { 4 } else { 3 },
        value.clone(),
        value,
        proptest::sample::select(units),
    )
        .prop_map(|(kind, a, b, unit)| match kind {
            0 => Target::Steady { value: a, unit },
            1 => Target::Range {
                low: a.min(b),
                high: a.max(b),
                unit,
            },
            2 => Target::Ramp {
                from: a,
                to: b,
                unit,
            },
            _ => Target::FreeRide,
        })
}

fn step(units: &'static [PowerUnit], with_free: bool) -> impl Strategy<Value = Step> {
    (
        1_u64..4000,
        target(units, with_free),
        proptest::option::of("[A-Za-z&<>\"é][A-Za-z0-9 &<>\"é%']{0,20}[a-z!]"),
        proptest::option::of((40_u8..110, 0_u8..20)),
    )
        .prop_map(|(seconds, target, cue, cadence)| {
            Step {
                cadence: cadence
                    .map(|(low, more)| CadenceTarget::between(low.into(), (low + more).into())),
                ..Step::new(Duration::from_secs(seconds), target)
            }
            .with_cue(cue.unwrap_or_default())
        })
}

fn workout(units: &'static [PowerUnit], with_free: bool) -> impl Strategy<Value = Workout> {
    let node = step(units, with_free)
        .prop_map(Node::Step)
        .prop_recursive(2, 12, 3, |inner| {
            (1_u32..4, proptest::collection::vec(inner, 1..4))
                .prop_map(|(times, steps)| Repeat { times, steps }.into())
        });
    (
        "[A-Za-z&<>\"é][A-Za-z0-9 &<>\"é×]{0,30}[a-z]",
        proptest::collection::vec(node, 1..5),
    )
        .prop_map(|(name, steps)| Workout {
            steps,
            ..Workout::new(name)
        })
        .prop_filter("too long to ride", |w| {
            w.duration() < Duration::from_secs(11 * 3600)
        })
}

const PERCENT: &[PowerUnit] = &[PowerUnit::PercentFtp];
const BOTH: &[PowerUnit] = &[PowerUnit::PercentFtp, PowerUnit::Watts];

proptest! {
    #![proptest_config(ProptestConfig::with_cases(200))]

    #[test]
    fn zwo_rides_the_same_after_a_round_trip(workout in workout(PERCENT, true)) {
        let text = zwo::write(&workout, None).unwrap();
        let back = read(text.as_bytes(), "other").unwrap();
        prop_assert_eq!(&back.workout.name, &workout.name);
        prop_assert_eq!(back.left_out, vec![]);
        // A range written upside down cannot be told: it is none. A ramp between
        // two equal ends stays one.
        prop_assert_eq!(ridden(&back.workout), ridden(&workout));
    }

    #[test]
    fn erg_keeps_the_line_of_power(workout in workout(BOTH, false)) {
        for unit in [PowerUnit::Watts, PowerUnit::PercentFtp] {
            let text = erg::write(&workout, unit, Some(FTP)).unwrap();
            let back = read(text.as_bytes(), "other").unwrap();
            prop_assert_eq!(back.ftp, Some(FTP));
            let (before, after) = (ridden(&workout), ridden(&back.workout));
            prop_assert_eq!(before.len(), after.len());
            for (a, b) in before.iter().zip(&after) {
                prop_assert_eq!(a.0, b.0);
                prop_assert_eq!(&a.2, &b.2);
                for progress in [0.0, 0.5, 1.0] {
                    let (a, b) = (a.1.watts_at(progress), b.1.watts_at(progress));
                    prop_assert!((a.unwrap() - b.unwrap()).abs() <= 1.0, "{:?} {:?}", a, b);
                }
            }
        }
    }

    #[test]
    fn fit_keeps_the_tree_and_whole_numbers(workout in workout(BOTH, true)) {
        let back = read(&fit_workout::write(&workout).unwrap(), "other").unwrap().workout;
        prop_assert_eq!(&back.name, &workout.name);
        prop_assert_eq!(back.steps.len(), workout.steps.len());
        for (a, b) in ridden(&workout).iter().zip(&ridden(&back)) {
            prop_assert_eq!(a.0, b.0);
            prop_assert_eq!(&a.2, &b.2);
            let (a, b) = (a.1.watts_at(0.5), b.1.watts_at(0.5));
            prop_assert_eq!(a.is_some(), b.is_some());
            // A whole percent of 200 W is 2 W, and a ramp's middle is its range's.
            prop_assert!((a.unwrap_or(0.0) - b.unwrap_or(0.0)).abs() <= 2.0, "{:?} {:?}", a, b);
        }
    }

    #[test]
    fn no_file_brings_a_reader_down(bytes in proptest::collection::vec(any::<u8>(), 0..400), cut in 0_usize..2000) {
        let _ = read(&bytes, "x");
        let workout = Workout::new("Cut").repeat(3, &[
            Step::new(Duration::from_secs(60), Target::percent(90.0)).with_cue("On"),
            Step::new(Duration::from_secs(60), Target::percent(50.0)),
        ]);
        let files = [
            zwo::write(&workout, None).unwrap().into_bytes(),
            erg::write(&workout, PowerUnit::PercentFtp, None).unwrap().into_bytes(),
            fit_workout::write(&workout).unwrap(),
        ];
        for file in files {
            let whole = file.len();
            let cut = cut % whole;
            let _ = read(&file[..cut], "x");
            // One damaged byte.
            let mut damaged = file.clone();
            damaged[cut] ^= 0x15;
            let _ = read(&damaged, "x");
        }
    }
}

fn zwo_error(steps: &str) -> String {
    let text =
        format!("<workout_file>\n<name>W</name>\n<workout>\n{steps}\n</workout></workout_file>");
    match zwo::read(&text, "x") {
        Ok(import) => panic!("was read: {import:?}"),
        Err(problems) => problems.to_string(),
    }
}

#[test]
fn a_zwift_file_is_read_as_documented() {
    let text = r#"<?xml version="1.0" encoding="UTF-8"?>
<workout_file>
  <author>A. Coach</author>
  <name> Over &amp; under </name>
  <description>Hard.</description>
  <sportType>bike</sportType>
  <tags><tag name="threshold"/><tag name=" "/></tags>
  <workout>
    <Warmup Duration="600" PowerLow="0.45" PowerHigh="0.70"/>
    <IntervalsT Repeat="3" OnDuration="120" OffDuration="60" OnPower="0.92" OffPower="1.08" Cadence="70">
      <textevent timeoffset="0" message="Under"/>
      <textevent timeoffset="90" message="Nearly there"/>
    </IntervalsT>
    <SteadyState Duration="300" PowerLow="0.61" PowerHigh="0.71" Power="0.66"/>
    <FreeRide Duration="1200" FlatRoad="1"/>
    <Cooldown Duration="300" PowerLow="0.45" PowerHigh="0.65"/>
  </workout>
</workout_file>"#;
    let import = read(text.as_bytes(), "file").unwrap();
    let step = |seconds, target| Step::new(Duration::from_secs(seconds), target);
    let expected = Workout {
        description: "Hard.".to_owned(),
        tags: vec!["threshold".to_owned()],
        ..Workout::new("Over & under")
            .step(step(600, Target::percent_ramp(45.0, 70.0)))
            .repeat(
                3,
                &[
                    step(120, Target::percent(92.0))
                        .with_cue("Under")
                        .with_cadence(CadenceTarget::exactly(70.0)),
                    step(60, Target::percent(108.0)),
                ],
            )
            .step(step(300, Target::percent_range(61.0, 71.0)))
            .step(step(1200, Target::FreeRide))
            .step(step(300, Target::percent_ramp(65.0, 45.0)))
    };
    assert_eq!(import.workout, expected);
    let left_out: Vec<String> = import.left_out.iter().map(ToString::to_string).collect();
    assert_eq!(
        left_out,
        ["line 12, <textevent>: a step has one message only: \"Nearly there\" is left out"]
    );
}

#[test]
fn a_wrong_zwift_file_says_where() {
    let error = zwo_error(
        "<SteadyState Duration=\"ten\" Power=\"0.5\"/>\n<SteadyState Duration=\"60\"/>\n<Jump/>",
    );
    for part in [
        "line 4, <SteadyState>.Duration: must be a number, not \"ten\"",
        "line 5, <SteadyState>.Power: is missing",
        "line 6, <Jump>: is not a kind of step",
    ] {
        assert!(error.contains(part), "{error}");
    }
    // Percent where a fraction belongs, minutes far beyond a ride, no steps.
    let error = zwo_error("<SteadyState Duration=\"60\" Power=\"65\"/>");
    assert!(
        error.contains("line 4, <SteadyState>: target") && error.contains("6500"),
        "{error}"
    );
    assert!(
        zwo_error("<FreeRide Duration=\"1e9\"/>").contains("Duration: must be a number of seconds")
    );
    assert!(zwo_error("<FreeRide Duration=\"-5\"/>").contains("line 4"));
    assert!(zwo_error("<IntervalsT Repeat=\"2.5\" OnDuration=\"1\" OffDuration=\"1\" OnPower=\"1\" OffPower=\"1\"/>").contains("Repeat"));
    assert!(!zwo_error("").is_empty());
    for text in [
        "<workout_file><workout><FreeRide",
        "<gpx/>",
        "<workout_file/>",
        "<workout_file><sportType>run</sportType><workout/></workout_file>",
    ] {
        assert!(zwo::read(text, "x").is_err(), "{text}");
    }
}

#[test]
fn an_erg_file_is_read_and_its_repeats_found() {
    let text = "[COURSE HEADER]\r\nVERSION = 2\r\nDESCRIPTION = Two by two\r\nFTP = 210\r\nMINUTES WATTS\r\n\
        [END COURSE HEADER]\r\n[COURSE DATA]\r\n0.00\t100\r\n5.00\t150\r\n5.00\t200\r\n7.00\t200\r\n7.00\t100\r\n9.00\t100\r\n\
        9.00\t200\r\n11.00\t200\r\n11.00\t100\r\n13.00\t100\r\nLAP\r\n[END COURSE DATA]\r\n\
        [COURSE TEXT]\r\n0\tWarm up\t10\r\n30\tSpin\t10\r\n[END COURSE TEXT]\r\n";
    let import = read(text.as_bytes(), "file").unwrap();
    let step = |seconds, watts| Step::new(Duration::from_secs(seconds), Target::watts(watts));
    let ramp = Target::Ramp {
        from: 100.0,
        to: 150.0,
        unit: PowerUnit::Watts,
    };
    let expected = Workout::new("Two by two")
        .step(Step::new(Duration::from_secs(300), ramp).with_cue("Warm up"))
        .repeat(2, &[step(120, 200.0), step(120, 100.0)]);
    assert_eq!(import.workout, expected);
    assert_eq!(import.ftp, Some(Watts(210)));
    assert_eq!(import.left_out.len(), 1);
}

#[test]
fn a_wrong_erg_file_says_where() {
    let error = |data: &str| {
        let text = format!(
            "[COURSE HEADER]\nMINUTES PERCENT\n[END COURSE HEADER]\n[COURSE DATA]\n{data}\n"
        );
        read(text.as_bytes(), "x").map_or_else(|e| e.to_string(), |i| panic!("was read: {i:?}"))
    };
    assert!(
        error("0 50\n1 fifty").contains("line 6: must have a power after the time, not \"fifty\"")
    );
    assert!(error("0 50\n1").contains("line 6"));
    assert!(error("0 50\n2 50\n1 50").contains("line 7: goes back in time"));
    assert!(error("5 50\n6 50").contains("must be at 0 minutes"));
    assert!(error("0 50\n9999 50").contains("line 6"));
    // Watts in a file that says percent.
    assert!(error("0 250\n10 250").contains("line 6: target"));
    assert!(error("").contains("no steps"));
    let no_unit = "[COURSE HEADER]\n[END COURSE HEADER]\n[COURSE DATA]\n0 50\n1 50\n";
    let no_unit = read(no_unit.as_bytes(), "x").unwrap_err().to_string();
    assert!(
        no_unit.contains("must say MINUTES WATTS or MINUTES PERCENT"),
        "{no_unit}"
    );
}

#[test]
fn what_a_format_cannot_say_is_refused() {
    let free = Workout::new("w").step(Step::new(Duration::from_secs(60), Target::FreeRide));
    assert_eq!(
        erg::write(&free, PowerUnit::Watts, Some(FTP)),
        Err(WriteError::NotExpressible {
            step: 1,
            what: "is a free ride"
        })
    );
    let watts = Workout::new("w").step(Step::new(Duration::from_secs(60), Target::watts(150.0)));
    assert_eq!(
        zwo::write(&watts, None),
        Err(WriteError::NeedsFtp { step: 1 })
    );
    assert!(
        zwo::write(&watts, Some(FTP))
            .unwrap()
            .contains("Power=\"0.75\"")
    );
    assert!(matches!(
        zwo::write(&Workout::new("w"), None),
        Err(WriteError::Invalid(_))
    ));
}

/// The owner's own files, compared with the plan made from the same document.
/// `COACH_ZWO_DIR=~/Downloads/Ronde27 cargo test -p coach-sync --test formats -- --ignored --nocapture`
#[test]
#[ignore = "needs the owner's files: COACH_ZWO_DIR"]
fn the_owners_zwift_files() {
    let dir = std::env::var_os("COACH_ZWO_DIR").expect("COACH_ZWO_DIR");
    let plan = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/plans/ronde-van-vlaanderen.json"
    );
    let plan =
        coach_core::model::PlanFile::from_json(&std::fs::read_to_string(plan).unwrap()).unwrap();
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|f| f.unwrap().path())
        .collect();
    files.sort();
    let mut count = 0;
    for path in files
        .iter()
        .filter(|p| p.extension().is_some_and(|e| e == "zwo"))
    {
        let stem = path.file_stem().unwrap().to_string_lossy();
        let import = read(&std::fs::read(path).unwrap(), &stem).unwrap();
        assert!(import.left_out.is_empty());
        let again = read(zwo::write(&import.workout, None).unwrap().as_bytes(), "x").unwrap();
        assert_eq!(ridden(&again.workout), ridden(&import.workout), "{stem}");
        count += 1;
        let code = if stem == "ET" { "E+T" } else { &stem };
        let minutes = |w: &Workout| w.duration().as_secs_f64() / 60.0;
        let twin = plan.workouts.iter().find(|w| w.code == code);
        println!(
            "{stem}: \"{}\", {} min; plan: {}",
            import.workout.name,
            minutes(&import.workout),
            twin.map_or_else(
                || "-".to_owned(),
                |t| format!("\"{}\", {} min", t.workout.name, minutes(&t.workout))
            )
        );
        if let Some(twin) = twin {
            let show = |w: &Workout| {
                w.steps
                    .iter()
                    .map(|n| format!("    {n:?}\n"))
                    .collect::<String>()
            };
            println!(
                "  file\n{}  plan\n{}",
                show(&import.workout),
                show(&twin.workout)
            );
        }
    }
    println!("{count} files read");
    assert!(count > 0);
}
