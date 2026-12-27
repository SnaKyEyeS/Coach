//! What the trainer is told while the field rolls out behind a lead car, and when the flag drops.

use super::*;
use crate::snapshot::RideSnapshot;

/// An easy race on a level loop, so many neutral metres first.
fn rolling(riders: u32, neutral_m: u32, seed: u32) -> Outcome<RideMode> {
    let course = flat(5000.0)?.repeating();
    let preset = Preset {
        level: FieldLevel::Easier,
        temper: Temper::Mixed,
    };
    let laps = Laps::after_a_roll_out(&course, 1, neutral_m);
    let race = preset.plan(riders, &laps, seed);
    let race = race.resolve(FTP, WEIGHT.into(), &course)?;
    Ok(RideMode::race(race, Arc::new(course)))
}

fn snapshot(raced: &Raced) -> RideSnapshot {
    raced.bunch.bench.machine.snapshot()
}

/// Held behind the car and let go at the flag, with 350 W where the pace takes a hundred: the
/// trainer gets the very same orders as from an empty road with the same shelters played to it. It
/// is told of a gradient and of a shelter, and neither the car nor the flag is in them.
#[test]
fn the_trainer_never_hears_of_the_car() -> TestResult {
    for with_gears in [true, false] {
        for (riders, seed) in [(1, 1), (6, 2), (11, 3)] {
            let of = format!("{riders} riders, gears {with_gears}");
            let mode = rolling(riders, 500, seed)?;
            let (raced, shelters) = with_its_shelters(&mode, with_gears, 150, |second| {
                match second {
                    0..15 => Legs::Give(150.0),
                    // As the flag drops, too: that is after some 70 s.
                    15..90 => Legs::Give(350.0),
                    _ => Legs::Race,
                }
            })?;
            let status = raced.status()?;
            let began = status.began.ok_or("no flag")?.as_secs_f64();
            assert!((60.0..90.0).contains(&began), "{began} s, {of}");
            // Alone he would have come much further.
            let alone = on_an_empty_road(&raced, shelters, flat(5000.0)?.repeating())?;
            let far = |raced: &Raced| snapshot(raced).distance.unwrap_or_default().0;
            assert!(far(&alone) > far(&raced) + 100.0, "{of}");
            assert_eq!(alone.bunch.roads(), raced.bunch.roads(), "{of}");
        }
    }
    Ok(())
}

/// Every load of a roll-out, of the flag and of the race's first minute keeps to the bounds of any
/// other: for one who starts late, who sprints into the car, who stops on the way.
#[test]
fn the_load_keeps_to_its_bounds_up_to_the_flag_and_after_it() -> TestResult {
    type Ways = [(&'static str, fn(u32) -> Legs); 4];
    let ways: Ways = [
        ("evenly", |_| Legs::Give(140.0)),
        (
            "late",
            |second| {
                if second < 40 { Legs::Rest } else { Legs::Race }
            },
        ),
        ("sprints", |second| match second {
            20..30 | 50..58 => Legs::Give(600.0),
            _ => Legs::Give(150.0),
        }),
        ("stops", |second| {
            if (30..60).contains(&second) {
                Legs::Rest
            } else {
                Legs::Give(160.0)
            }
        }),
    ];
    for with_gears in [true, false] {
        for (name, legs) in ways {
            for seed in 1..=3 {
                let of = format!("{name}, race {seed}, gears {with_gears}");
                let mut raced = Raced::start(&rolling(8, 500, seed)?, with_gears, seed.into())?;
                for second in 0..200 {
                    raced.second(legs(second))?;
                    assert_eq!(raced.bunch.bench.state(), RideState::Riding, "{of}");
                }
                assert!(raced.status()?.began.is_some(), "{of}");
                raced.assert_bounded(&of);
                raced.assert_light_at_rest(&of);
            }
        }
    }
    Ok(())
}
