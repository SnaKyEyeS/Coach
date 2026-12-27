//! What the independent reviewer of the lead car tried on 2026-12-27: many races without it against the
//! code of before, riders and fields and loops that nobody expects behind it, what it does to his
//! shelter, and for whom the bar says that the field waits. Everything is simulated.

use super::*;
use crate::race::pace::PaceState;

/// Every third second another power, now and then nothing and now and then a sprint.
/// For the one test that compares with the code of before to the bit, which is for one platform.
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn restless(chance: &mut Chance, watts: &mut i16) {
    const GIVES: [i16; 9] = [0, 60, 130, 180, 220, 260, 330, 500, 900];
    if chance.share() < 0.3 {
        *watts = GIVES[(chance.share() * 9.0) as usize % 9];
    }
}

/// A race of so many riders for one of this FTP, after so many neutral metres.
fn race_for(course: &Course, laps: u32, bots: u32, neutral_m: u32, ftp: i16) -> Race {
    let laps = Laps::after_a_roll_out(course, laps, neutral_m);
    let preset = Preset {
        level: [FieldLevel::Easier, FieldLevel::Even][bots as usize % 2],
        temper: [Temper::Lively, Temper::Mixed, Temper::Calm][bots as usize % 3],
    };
    let resolved = preset
        .plan(bots, &laps, bots + neutral_m)
        .resolve(Watts(ftp), 70.0, course)
        .unwrap();
    Race::new(&resolved, course.clone(), human())
}

/// Without neutral metres nothing of the car is in a race: this number is that of the code before it, for
/// riders from 120 to 420 W, alone with one and among twenty, on the level, over hills of 11 % and on
/// lanes, whole states and not only places. The car is in the shelter, in the holding of a wheel and in
/// what the bots see of him, which all races share. Whoever changes a race on purpose makes it anew.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn without_metres_no_state_of_any_race_is_another() {
    let steep = [(500.0, 2.0), (400.0, 11.0), (400.0, -11.0), (500.0, -2.0)];
    let mut print = 0xcbf2_9ce4_8422_2325_u64;
    for (course, laps) in [
        (once(&[(6000.0, 0.0)]), 1),
        (once(&steep).repeating(), 2),
        (once(&steep).repeating().on_a_road_of(Metres(3.0)), 2),
    ] {
        for (bots, ftp) in [(1, 250), (3, 420), (8, 120), (13, 330), (20, 200)] {
            let mut race = race_for(&course, laps, bots, 0, ftp);
            let mut chance = Chance::new(bots, 77);
            let mut watts = 200;
            for _ in 0..200 {
                restless(&mut chance, &mut watts);
                race.advance(Watts(watts), Duration::from_secs(3));
                let state = serde_json::to_string(race.state()).unwrap();
                for byte in state.bytes() {
                    print = (print ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
                }
            }
        }
    }
    assert_eq!(print, 0x35dd_54f1_d632_a932, "{print:#018x}");
}

/// For whoever has 90 W of FTP or 450, gives half of it, all of it or 1200 W, with one other or twenty, down
/// a hill, up a wall and on a loop shorter than the roll-out: the flag drops, he is with the others then,
/// the car is gone within two minutes, and no rider is ever in it.
#[test]
fn whoever_he_is_the_flag_drops_and_nobody_is_in_the_car() {
    let down = once(&[(1000.0, 0.0), (1000.0, 6.0), (1000.0, -6.0)]).repeating();
    let wall = once(&[(1500.0, 0.0), (1000.0, -11.0), (1000.0, 11.0)]).repeating();
    let short = once(&[(400.0, 0.0)]).repeating();
    for (road, course) in [
        ("level", flat()),
        ("down", down),
        ("up", wall),
        ("400 m", short),
    ] {
        for ftp in [90, 250, 450] {
            for watts in [ftp / 2, ftp, 1200] {
                for (bots, neutral_m) in [(1, 1000), (7, 250), (20, 500)] {
                    let of =
                        format!("{road}, {ftp} W of FTP, {watts} W, {bots} bots, {neutral_m} m");
                    // On the short loop the grid of twenty has no room.
                    if road == "400 m" && bots == 20 {
                        continue;
                    }
                    let mut race = race_for(&course, 3, bots, neutral_m, ftp);
                    let mut tenths = 0;
                    while race.roll_out().is_some() {
                        race.advance(Watts(watts), TENTH);
                        tenths += 1;
                        // 1000 m at 2 km/h, which is what 45 W are on 11 %.
                        assert!(tenths < 25_000, "{of}: no flag");
                        assert!(race.lead_car().unwrap().ahead_m >= 0.0, "{of}: {tenths}");
                    }
                    assert!(behind_all(&race) < TOGETHER, "{of}: {}", behind_all(&race));
                    let mut after = 0;
                    while let Some(car) = race.lead_car() {
                        let foremost = race.riders()[0].place.along_m;
                        // A hand's breadth, for one who begins to push while it passes a step.
                        assert!(car.rear.along_m > foremost - 0.05, "{of}: {after}");
                        race.advance(Watts(watts), TENTH);
                        after += 1;
                        assert!(after < 1200, "{of}: it is still there");
                    }
                }
            }
        }
    }
}

/// What he has right behind the car is more than the 0.70 of the car: the bunch behind him helps as it
/// helps whoever leads one, so it is 0.83, and inside the first rows up to 0.86. And whatever he does, it is
/// lost no faster than behind riders: by half of the air within a second at most, which is swinging out of a
/// bunch, and not the car.
#[test]
fn his_shelter_goes_no_faster_than_from_a_bunch() {
    let wall = once(&[(1500.0, 0.0), (1000.0, -11.0), (1000.0, 11.0)]).repeating();
    let mut most = 0.0_f64;
    for course in [flat(), flat().on_a_road_of(Metres(3.0)), wall] {
        for bots in [1, 8, 20] {
            for seed in 1..=4 {
                for before_w in [130, 260, 1200] {
                    let of = format!("{bots} bots, race {seed}, {before_w} W");
                    let mut race = race(&course, bots, 500, seed);
                    let mut shelters = Vec::new();
                    let mut after = 0;
                    while after < 200 {
                        after += u32::from(race.roll_out().is_none());
                        race.advance(Watts(if after > 0 { 1200 } else { before_w }), TENTH);
                        let shelter = race.human().shelter;
                        for (steps, bound) in [(1, 0.20), (10, 0.50)] {
                            if let Some(from) = shelters.len().checked_sub(steps) {
                                let lost = shelters[from] - shelter;
                                assert!(lost < bound, "{of}: {lost} in {steps} steps");
                            }
                        }
                        shelters.push(shelter);
                    }
                    most = shelters.into_iter().fold(most, f64::max);
                }
            }
        }
    }
    assert!((0.80..0.87).contains(&most), "{most}");
}

/// On a lane of 3 m a sprint from the grid with 1200 W goes through the field, and a bot is held up behind
/// another: it loses a metre a second in one step, as bots do in such a crowd without a car. Nothing of that
/// comes to him: his shelter moves as it always does.
#[test]
fn a_bot_that_is_held_up_on_a_lane_does_nothing_to_his_shelter() {
    let mut race = race(&flat().on_a_road_of(Metres(3.0)), 11, 500, 5);
    let mut held_up = 0.0_f64;
    for tenth in 0..400 {
        let before: Vec<f64> = (0..=11).map(|rider| speed(&race, rider)).collect();
        let (shelter, mine) = (race.human().shelter, before[HUMAN]);
        race.advance(Watts(1200), TENTH);
        for (rider, before) in before.iter().enumerate().skip(1) {
            held_up = held_up.max(before - speed(&race, rider));
        }
        let lost = shelter - race.human().shelter;
        assert!(lost < 0.06, "{lost} at {tenth}");
        assert!(mine - speed(&race, HUMAN) < 0.5, "{mine} at {tenth}");
    }
    // The scene is still that scene.
    assert!(held_up > 0.5, "{held_up}");
}

/// Whether he is the one behind the gap that holds the car back, reckoned apart from the car.
fn holds_it_back(race: &Race) -> bool {
    let seen = race.state.seen();
    let mut ahead_m = line_m(race).unwrap() - 0.7;
    let (mut who, mut most) = (None, race.lead_car().unwrap().speed + 0.05);
    for index in front_to_back(&seen) {
        let along_m = seen[index].place.along_m;
        let keeps_up = seen[index].speed + 0.5 * (2.0 - (ahead_m - along_m));
        if keeps_up < most {
            (who, most) = (Some(index), keeps_up);
        }
        ahead_m = along_m - BICYCLE_LENGTH;
    }
    who == Some(HUMAN)
}

/// "The field waits for you" is said of him and not of somebody else for whom it waits: nearly always when it
/// is said he has held the car back within the last four seconds, and where he goes on doing so it is said.
#[test]
fn the_field_is_said_to_wait_for_him_only_where_it_does() {
    for (road, course) in [("level", flat()), ("up 6 %", up_to_the_line())] {
        let (mut said, mut rightly, mut holds, mut unsaid) = (0, 0, 0, 0);
        for bots in [2, 11, 20] {
            for seed in 1..=3 {
                for easy in [false, true] {
                    let mut race = race(&course, bots, 500, seed);
                    let mut since = 1000;
                    let mut for_long = 0;
                    for tenth in 0..6000 {
                        let is_him = holds_it_back(&race);
                        since = if is_him { 0 } else { since + 1 };
                        for_long = if is_him { for_long + 1 } else { 0 };
                        // Two fifths of his FTP, or by turns more and less than what is easy.
                        let watts = match tenth / 150 % 2 {
                            _ if easy => 100,
                            0 => 150,
                            _ => 60,
                        };
                        race.advance(Watts(watts), TENTH);
                        let Some(pace) = race.roll_out().map(|car| car.pace) else {
                            break;
                        };
                        if tenth < 250 {
                            continue;
                        }
                        let is_said = pace.state == PaceState::FieldWaits;
                        said += u32::from(is_said);
                        rightly += u32::from(is_said && since < 40);
                        holds += u32::from(for_long > 40);
                        unsaid += u32::from(for_long > 40 && !is_said);
                    }
                }
            }
        }
        let share = |part: u32, of: u32| f64::from(part) / f64::from(of);
        assert!(said > 500 && holds > 500, "{road}: {said}, {holds}");
        assert!(share(rightly, said) > 0.9, "{road}: {rightly} of {said}");
        assert!(share(unsaid, holds) < 0.2, "{road}: {unsaid} of {holds}");
    }
}
