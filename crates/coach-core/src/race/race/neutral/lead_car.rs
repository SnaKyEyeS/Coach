//! The lead car as a body on the road: where it is, how it drives off, whom it shelters and how that
//! goes, how one rides up to it, and what the person is told of his pace.

use super::*;
use crate::race::lead_car::{GONE_M, LENGTH_M};
use crate::race::pace::{ON_PACE, PaceState};

/// The clear road from the foremost rider to the car, while it is there.
fn behind_the_car(race: &Race) -> Option<f64> {
    Some(race.lead_car()?.rear.along_m - race.riders()[0].place.along_m)
}

fn state(race: &Race) -> Option<PaceState> {
    race.roll_out().map(|car| car.pace.state)
}

/// It stands right in front of the first row, as far as a row is behind another, and it is there from
/// then on until it is gone; without a roll-out there never is one.
#[test]
fn the_car_stands_in_front_of_the_first_row() {
    for course in [flat(), once(&[(5000.0, 0.0)])] {
        for (bots, seed) in FIELDS {
            let race = race(&course, bots, 500, seed);
            let car = race.lead_car().unwrap();
            assert!((behind_the_car(&race).unwrap() - 0.7).abs() < 1e-9);
            assert_eq!((car.speed, car.is_leaving), (0.0, false));
            assert_eq!((car.rear.aside_m, car.length_m), (0.0, LENGTH_M));
            let my_row = race.riders()[0].place.along_m - along(&race, HUMAN);
            assert!((car.ahead_m - my_row - 0.7).abs() < 1e-9);
        }
    }
    let mut race = race(&flat(), 11, 0, 5);
    for _ in 0..100 {
        assert_eq!(race.lead_car(), None);
        race.advance(Watts(200), Duration::from_secs(1));
    }
}

/// From the flag on the gap behind it opens in the same time whatever he gives, wherever he was, up a
/// hill and down one: nobody is in it, and it tows nobody away. It gains no more than a car can, and at
/// five hundred metres it is gone.
#[test]
fn at_the_flag_the_car_drives_off_ahead_of_everybody() {
    let down = once(&[(1000.0, 0.0), (1000.0, 6.0), (1000.0, -6.0)]).repeating();
    for (road, course) in [("level", flat()), ("up", up_to_the_line()), ("down", down)] {
        for (bots, seed) in FIELDS {
            for (before, after) in [(130, 130), (300, 300), (300, 1200), (400, 2500), (150, 0)] {
                let of = format!("{road}, {bots} bots, {before} and {after} W");
                let mut race = race(&course, bots, 500, seed);
                roll_out(&mut race, &of, |_, _| before);
                let (mut gap_m, mut speed, mut gone) = (0.0, race.lead_car().unwrap().speed, None);
                for tenth in 1..=1300_u32 {
                    race.advance(Watts(after), TENTH);
                    let Some(car) = race.lead_car() else {
                        gone = Some(tenth);
                        break;
                    };
                    let now_m = behind_the_car(&race).unwrap();
                    assert!(car.is_leaving && now_m >= 0.0, "{of}: {now_m} m at {tenth}");
                    // Who begins to push now gains a tenth of a second on it, no more; and with what
                    // nobody has he gains on any car for a moment.
                    let is_a_person = after < 2500;
                    assert!(
                        now_m > gap_m - if is_a_person { 0.05 } else { 0.2 },
                        "{of}: {gap_m} to {now_m} m at {tenth}"
                    );
                    let gained = car.speed - speed;
                    assert!(
                        (0.0..=0.501).contains(&gained),
                        "{of}: {gained} m/s at {tenth}"
                    );
                    for (at, least_m) in [(20, 0.7), (40, 6.0), (60, 14.0)] {
                        assert!(
                            !is_a_person || tenth != at || now_m > least_m,
                            "{of}: {now_m} m at {at}"
                        );
                    }
                    (gap_m, speed) = (now_m, car.speed);
                }
                assert!(gap_m > GONE_M - 3.0, "{of}: {gap_m} m");
                assert!(gone.is_some_and(|at| at < 1250), "{of}: {gone:?}");
            }
        }
    }
}

/// Right behind it he has a large shelter, which goes over some seconds and never at a stroke; the same
/// for the first of the others.
#[test]
fn the_shelter_of_the_car_goes_as_the_gap_grows() {
    for (bots, seed) in FIELDS {
        let mut race = race(&flat(), bots, 500, seed);
        roll_out(&mut race, "", |_, _| 260);
        assert!(
            race.human().shelter > 0.65,
            "{bots}: {}",
            race.human().shelter
        );
        let shelters = |race: &Race| -> Vec<f64> {
            race.state
                .riders
                .iter()
                .map(|rider| rider.shelter)
                .collect()
        };
        let mut before = shelters(&race);
        for tenth in 1..=300 {
            race.advance(Watts(200), TENTH);
            let now = shelters(&race);
            let gap_m = behind_the_car(&race).unwrap();
            let lost = before[HUMAN] - now[HUMAN];
            // 0.7 all at once would be 0.7.
            assert!(lost < 0.05, "{bots} bots: {lost} at {tenth}, {gap_m} m");
            if tenth == 20 {
                assert!(now[HUMAN] > 0.45, "{bots} bots: {} after 2 s", now[HUMAN]);
            }
            before = now;
        }
    }
}

/// Whoever gives clearly more than the pace takes goes up to the car from whatever row, and is held
/// right behind it, in the middle; and he takes nobody along. Who gives what is easy keeps his place.
#[test]
fn he_rides_up_to_the_car_if_he_gives_clearly_more() {
    for width_m in [6.0, 3.0] {
        for (bots, seed) in FIELDS {
            for watts in [180, 260, 600, 1200] {
                let of = format!("{bots} bots, {watts} W on {width_m} m");
                let course = flat().on_a_road_of(Metres(width_m));
                let mut race = race(&course, bots, 1000, seed);
                let rows: Vec<f64> = (1..=bots as usize).map(|bot| along(&race, bot)).collect();
                roll_out(&mut race, &of, |race, tenth| {
                    // He comes up without a bump.
                    let car = race.lead_car().unwrap();
                    assert!(car.ahead_m > 0.15, "{of}: {} m at {tenth}", car.ahead_m);
                    if tenth > 700 {
                        assert!(car.ahead_m < 0.7, "{of}: {} m at {tenth}", car.ahead_m);
                        assert!(race.human().shelter > 0.6, "{of}");
                    }
                    // Once all are on their way.
                    if tenth < 50 { 150 } else { watts }
                });
                assert!(state(&race).is_none());
                // Nobody has gained more than a row on another.
                let gained: Vec<f64> = rows
                    .iter()
                    .enumerate()
                    .map(|(bot, from)| along(&race, bot + 1) - from)
                    .collect();
                let least = gained.iter().copied().fold(f64::INFINITY, f64::min);
                let most = gained.iter().copied().fold(0.0, f64::max);
                assert!(most - least < 4.0, "{of}: {least} to {most}");
            }
        }
    }
}

/// He rests right behind the car, for a while and for long: the car stops for him with the others behind
/// it, everybody short of its rear ([`roll_out`] sees to that), and goes on when he does.
#[test]
fn nobody_runs_into_the_car_when_it_stops() {
    for course in [flat(), up_to_the_line()] {
        for (bots, seed) in FIELDS {
            for rests in [30, 150, 700] {
                let of = format!("{bots} bots, {rests} tenths");
                let mut race = race(&course, bots, 1000, seed);
                let mut speed = 0.0;
                roll_out(&mut race, &of, |race, tenth| {
                    let car = race.lead_car().unwrap();
                    assert!(car.speed - speed > -0.151, "{of}: {speed} to {}", car.speed);
                    speed = car.speed;
                    if (400..400 + rests).contains(&tenth) {
                        0
                    } else {
                        260
                    }
                });
            }
        }
    }
}

/// What the number and the word say: nothing is given, too little, what is easy, what goes past others,
/// far too much; and the word changes seldom.
#[test]
fn the_pace_says_what_the_field_and_the_car_do_about_him() {
    use PaceState::{FieldWaits, Held, OnPace};
    for (road, course) in [("level", flat()), ("up 6 %", up_to_the_line())] {
        for (watts, expected) in [
            (0, FieldWaits),
            (60, FieldWaits),
            (128, OnPace),
            (300, Held),
        ] {
            for (bots, seed) in FIELDS {
                let of = format!("{road}, {watts} W, {bots} bots");
                let mut race = race(&course, bots, 500, seed);
                assert_eq!(race.roll_out().unwrap().pace.value, 0.0);
                // What is easy in the bunch is more than it takes right behind the car.
                let is_first = race.lead_car().unwrap().ahead_m < 1.0;
                if expected == OnPace && is_first {
                    continue;
                }
                let (mut asked, mut so, mut changes, mut last) = (0, 0, 0, None);
                for tenth in 0..1500 {
                    let Some(car) = race.roll_out() else { break };
                    let pace = car.pace;
                    assert!((0.0..=1.0).contains(&pace.value), "{of}");
                    let (low, high) = ON_PACE;
                    match pace.state {
                        FieldWaits => assert!(pace.value < low + 0.08, "{of}: {pace:?}"),
                        OnPace => assert!((low - 0.02..=high + 0.02).contains(&pace.value), "{of}"),
                        Held => assert!(pace.value > high - 0.04, "{of}: {pace:?}"),
                    }
                    if tenth > 250 {
                        (asked, so) = (asked + 1, so + u32::from(pace.state == expected));
                        changes += u32::from(last.is_some_and(|last| last != pace.state));
                        last = Some(pace.state);
                    }
                    // As a person's, his power is not even.
                    let watts = f64::from(watts) * (1.0 + 0.1 * (f64::from(tenth) / 6.0).sin());
                    race.advance(Watts(watts as i16), TENTH);
                }
                // A long field that waits comes on in waves, and he is with them now and then.
                let share = if watts == 60 && bots > 10 { 0.3 } else { 0.9 };
                assert!(
                    f64::from(so) > share * f64::from(asked),
                    "{of}: {so} of {asked}"
                );
                assert!(
                    changes <= if watts == 60 { asked / 40 } else { 1 },
                    "{of}: {changes}"
                );
            }
        }
    }
}

/// Down a hill he rolls against the brakes without pedalling: that is not too much of his.
#[test]
fn who_rolls_behind_the_car_gives_nothing_too_much() {
    let course = once(&[(1000.0, 0.0), (1000.0, 6.0), (1000.0, -6.0)]).repeating();
    for (bots, seed) in FIELDS {
        let mut race = race(&course, bots, 500, seed);
        roll_out(&mut race, "", |race, tenth| {
            assert!(
                tenth < 130 || state(race) != Some(PaceState::Held),
                "{bots} at {tenth}"
            );
            if tenth < 100 { 150 } else { 0 }
        });
    }
}

/// For whoever wants to see it.
#[test]
#[ignore = "prints a table, checks nothing"]
fn show_the_pace() {
    for (road, course) in [("level", flat()), ("up 6 %", up_to_the_line())] {
        for watts in [0_i16, 40, 60, 75, 90, 100, 110, 125, 140, 160, 200, 300] {
            for (bots, seed) in FIELDS {
                let mut race = race(&course, bots, 500, seed);
                let (mut words, mut values, mut tenth) = (Vec::new(), Vec::new(), 0);
                while let Some(car) = race.roll_out().filter(|_| tenth < 3000) {
                    if words.last().is_none_or(|(_, word)| *word != car.pace.state) {
                        words.push((tenth, car.pace.state));
                    }
                    if tenth > 200 {
                        values.push(car.pace.value);
                    }
                    // As a person's, his power is not even.
                    let watts = f64::from(watts) * (1.0 + 0.1 * (f64::from(tenth) / 6.0).sin());
                    race.advance(Watts(watts as i16), TENTH);
                    tenth += 1;
                }
                let least = values.iter().copied().fold(f64::INFINITY, f64::min);
                let most = values.iter().copied().fold(0.0, f64::max);
                println!(
                    "{road} {watts:3} W, {bots:2} bots: {tenth:4}, {least:.2} to {most:.2}, shelter {:.2} {words:?}",
                    race.human().shelter
                );
            }
        }
    }
}
