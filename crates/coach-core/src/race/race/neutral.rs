//! The neutral roll-out before a race: what the field does behind the lead car, what the person can
//! do there, and that the race after it is the one without it.
#![allow(clippy::unwrap_used, clippy::panic)]

use proptest::prelude::*;

use super::*;
use crate::race::laps::{Laps, Misplaced};
use crate::race::plan::{Attack, AttackStart, BotPlan, Level, Order, RacePlan, Style};
use crate::race::presets::{FieldLevel, Preset, Temper};
use crate::race::shelter::BICYCLE_LENGTH;

mod lead_car;
mod lead_car_reviewed;
mod reviewed;

const TENTH: Duration = STEP;
/// Whoever is no further behind the last of the others than this has not been dropped, in metres.
const TOGETHER: f64 = 5.0;

fn human() -> RidingParameters {
    RidingParameters::default().with_rider(70.0)
}

fn once(stretches: &[(f64, f32)]) -> Course {
    let stretches: Vec<_> = stretches
        .iter()
        .map(|(metres, percent)| (Metres(*metres), GradePercent(*percent)))
        .collect();
    Course::from_gradients(&stretches).unwrap()
}

/// 5 km level, a loop.
fn flat() -> Course {
    once(&[(5000.0, 0.0)]).repeating()
}

/// A loop whose last kilometre, and so the road before its line, goes up at 6 %.
fn up_to_the_line() -> Course {
    once(&[(1000.0, 0.0), (1000.0, -6.0), (1000.0, 6.0)]).repeating()
}

/// Lively riders, the ones who attack the most, so many metres behind a car first.
fn plan(course: &Course, laps: u32, bots: u32, neutral_m: u32, seed: u32) -> RacePlan {
    let preset = Preset {
        level: FieldLevel::Even,
        temper: Temper::Lively,
    };
    preset.plan(bots, &Laps::after_a_roll_out(course, laps, neutral_m), seed)
}

fn race(course: &Course, bots: u32, neutral_m: u32, seed: u32) -> Race {
    let plan = plan(course, 1, bots, neutral_m, seed);
    let resolved = plan.resolve(Watts(250), 70.0, course).unwrap();
    Race::new(&resolved, course.clone(), human())
}

/// Fields of all sizes, each with a race of its own.
const FIELDS: [(u32, u32); 6] = [(1, 1), (3, 2), (5, 3), (11, 4), (11, 5), (20, 6)];

fn speed(race: &Race, index: usize) -> f64 {
    race.state.riders[index].bike.state().speed_mps
}

fn along(race: &Race, index: usize) -> f64 {
    race.state.riders[index].place().along_m
}

/// Where the line is, while there is one.
fn line_m(race: &Race) -> Option<f64> {
    race.state.neutral().map(RollOut::line_m)
}

/// How far he is behind the last of the others, from wheel to wheel: below 0 among them.
fn behind_all(race: &Race) -> f64 {
    let bots = 1..race.state.riders.len();
    let last = bots
        .map(|bot| along(race, bot))
        .fold(f64::INFINITY, f64::min);
    last - BICYCLE_LENGTH - along(race, HUMAN)
}

/// Rides until the flag drops, for ten minutes at most, `power` by the tenth of a second; and holds
/// every step to what is so in every roll-out. How many tenths it took.
fn roll_out(race: &mut Race, of: &str, mut power: impl FnMut(&Race, u32) -> i16) -> u32 {
    for tenth in 0..6000 {
        let Some(before) = race.roll_out() else {
            assert_eq!(race.began(), Some(TENTH * tenth), "{of}");
            return tenth;
        };
        assert_eq!(race.began(), None, "{of}");
        let watts = power(race, tenth);
        let before_it = race.state.clone();
        race.advance(Watts(watts), TENTH);
        // Nothing of a race: no attack, nobody away or dropped, no time.
        assert!(race.events().is_empty(), "{of}: {:?}", race.events());
        assert_eq!(race.state.now_s(), 0.0);
        let line_m = line_m(race).unwrap_or(f64::INFINITY);
        for (index, rider) in race.state.riders.iter().enumerate() {
            assert!(rider.place().along_m <= line_m, "{of}: {index} at {tenth}");
            assert_eq!(rider.finished_s, None);
        }
        for seen in race.state.seen() {
            assert!(race.roll_out().is_none() || !seen.attacks, "{of}: {tenth}");
        }
        // Nobody loses his speed at a stroke, not even in the step in which the flag drops.
        for (index, (now, before)) in race.state.riders.iter().zip(before_it.riders).enumerate() {
            let lost = before.bike.state().speed_mps - now.bike.state().speed_mps;
            assert!(lost < 0.6, "{of}: {index} loses {lost} m/s at {tenth}");
        }
        // The car goes on, and never too fast.
        let left_m = race.roll_out().map_or(0.0, |car| car.left_m);
        let done_m = before.left_m - left_m;
        assert!((0.0..=0.973).contains(&done_m), "{of}: {done_m} at {tenth}");
    }
    panic!("{of}: no flag");
}

/// Who pedals evenly rolls out in the field: the pace is easy for him, he is never left behind, and
/// has the shelter of the bunch.
#[test]
fn who_pedals_evenly_rolls_out_with_the_field() {
    for course in [flat(), once(&[(5000.0, 0.0)])] {
        for (bots, seed) in FIELDS {
            for watts in [125, 150, 190] {
                let of = format!("{bots} bots, {watts} W");
                let mut race = race(&course, bots, 500, seed);
                let mut sheltered = 0;
                let tenths = roll_out(&mut race, &of, |race, _| {
                    assert!(behind_all(race) < TOGETHER, "{of}: {}", behind_all(race));
                    assert_eq!(race.groups().len(), 1, "{of}");
                    sheltered += u32::from(race.human().shelter > 0.3);
                    watts
                });
                // 500 m at some 30 km/h, and the time to get there.
                assert!((640..860).contains(&tenths), "{of}: {tenths}");
                // Whoever did not start in the first row has a wheel for most of the way.
                let car = race.state.roll_out.as_ref().unwrap();
                let first_row = car.begin_m() + line_up_m(bots as usize + 1);
                let is_first = race.state.human_start_m >= first_row - 0.1;
                assert!(is_first || 2 * sheltered > tenths, "{of}: {sheltered}");
                assert!((7.3..9.73).contains(&speed(&race, HUMAN)), "{of}");
            }
        }
    }
}

/// He clips in for 40 s: the field stands in its rows around him, and sets off with him.
#[test]
fn the_field_waits_for_one_who_starts_late() {
    for (bots, seed) in FIELDS {
        let of = format!("{bots} bots");
        let mut race = race(&flat(), bots, 500, seed);
        let rows: Vec<f64> = (0..=bots as usize)
            .map(|rider| along(&race, rider))
            .collect();
        let tenths = roll_out(&mut race, &of, |race, tenth| {
            if tenth >= 400 {
                assert!(behind_all(race) < TOGETHER, "{of}: {}", behind_all(race));
                return 140;
            }
            let car = race.roll_out().unwrap();
            assert_eq!((car.left_m, car.waits), (500.0, true), "{of}");
            for (rider, row) in rows.iter().enumerate() {
                assert_eq!(along(race, rider), *row, "{of}: {rider}");
            }
            0
        });
        assert!((1040..1260).contains(&tenths), "{of}: {tenths}");
    }
}

/// He stops on the way for a minute and more. All stop with him, where they are, and nobody rides
/// round him; he is with them when the flag drops.
#[test]
fn the_field_waits_for_one_who_stops() {
    for (bots, seed) in FIELDS {
        let of = format!("{bots} bots");
        // Up a hill he stands within seconds.
        let mut race = race(&up_to_the_line(), bots, 500, seed);
        let mut waited = 0;
        roll_out(&mut race, &of, |race, tenth| {
            let gap = behind_all(race);
            assert!(gap < TOGETHER, "{of}: {gap} at {tenth}");
            if !(200..900).contains(&tenth) {
                return 190;
            }
            if tenth > 350 {
                waited += u32::from(race.roll_out().unwrap().waits);
                for rider in 0..=bots as usize {
                    assert!(speed(race, rider) < 0.05, "{of}: {rider} at {tenth}");
                }
            }
            0
        });
        assert_eq!(waited, 549, "{of}");
        assert!(behind_all(&race) < TOGETHER, "{of}: {}", behind_all(&race));
    }
}

/// He stops wherever he is, close behind a wheel or behind the line, and then gives his power again:
/// the field sets off with him. Held behind somebody who stands he cannot move first.
#[test]
fn the_field_sets_off_again_when_he_pedals() {
    for course in [flat(), up_to_the_line()] {
        for (bots, seed) in FIELDS {
            for from in [60, 230, 400] {
                let of = format!("{bots} bots, from {from}");
                let mut race = race(&course, bots, 1000, seed);
                let mut stood = None;
                roll_out(&mut race, &of, |race, tenth| {
                    let waits = race.roll_out().unwrap().waits;
                    if tenth > from && stood.is_none() && waits && speed(race, HUMAN) == 0.0 {
                        stood = Some(tenth);
                    }
                    match stood {
                        // Until he has stood for a while.
                        None if tenth > from => 0,
                        Some(since) if tenth < since + 100 => 0,
                        Some(since) => {
                            let pace = speed(race, HUMAN);
                            assert!(tenth < since + 200 || pace > 1.0, "{of}: {pace} at {tenth}");
                            170
                        }
                        None => 170,
                    }
                });
                assert!(stood.is_some(), "{of}");
            }
        }
    }
}

/// He sprints into the car, from the first row and from the last: he does not pass it, his speed is
/// that of the field, and what he gives is no attack before the flag.
#[test]
fn nobody_passes_the_car() {
    for (bots, seed) in FIELDS {
        for watts in [300, 600, 1200] {
            let of = format!("{bots} bots, {watts} W");
            let mut race = race(&flat(), bots, 500, seed);
            let (mut before, mut there) = (0.0, 0);
            roll_out(&mut race, &of, |race, tenth| {
                let (now, car) = (speed(race, HUMAN), race.lead_car().unwrap());
                // From behind he comes up to it faster than it goes, and brakes in time.
                there += u32::from(car.ahead_m < 0.3);
                if tenth > 50 {
                    let faster = now - car.speed;
                    assert!(there < 10 || faster < 1.0, "{of}: {faster} m/s at {tenth}");
                    // And the brakes come on as those of a bicycle do.
                    assert!(before - now < 0.51, "{of}: {before} to {now} at {tenth}");
                }
                before = now;
                if (150..400).contains(&tenth) {
                    watts
                } else {
                    200
                }
            });
        }
    }
}

/// What the brakes take off him is no gift: his account of a wheel holds what it holds in a race, and
/// he comes out of the roll-out with the speed of the field.
#[test]
fn what_he_gives_too_much_is_lost() {
    for watts in [150, 400] {
        let mut race = race(&flat(), 11, 500, 5);
        roll_out(&mut race, "", |_, _| watts);
        assert!(race.human().kept_j <= super::super::hold::MOST_KEPT);
        assert!((speed(&race, HUMAN) - 8.6).abs() < 0.3);
    }
}

/// Up a hill he gives less than the pace takes: the field goes as fast as he does.
#[test]
fn up_a_hill_the_field_goes_with_him() {
    let course = up_to_the_line();
    // Half of 250 W carry him at 2.3 m/s on 6 %, and 75 W at 1.45.
    for (watts, pace) in [(75, 1.45), (110, 2.1), (160, 2.3), (250, 2.3)] {
        for (bots, seed) in FIELDS {
            let of = format!("{watts} W, {bots} bots");
            let mut race = race(&course, bots, 250, seed);
            let (mut from, mut to) = (f64::NAN, f64::NAN);
            let tenths = roll_out(&mut race, &of, |race, tenth| {
                assert!(behind_all(race) < TOGETHER, "{of}: {}", behind_all(race));
                let left_m = race.roll_out().unwrap().left_m;
                match tenth {
                    200 => from = left_m,
                    800 => to = left_m,
                    _ => {}
                }
                watts
            });
            let car = (from - to) / 60.0;
            assert!(tenths > 800 && (car - pace).abs() < 0.25, "{of}: {car} m/s");
        }
    }
}

/// The flag drops when the first of the field are where the first row stands in a race without a
/// roll-out, and the clock of the race begins then. For the next half a minute the field speeds up
/// together: nobody jumps, nobody is dropped, nobody attacks.
#[test]
fn at_the_flag_the_race_begins_on_the_move() {
    for (bots, seed) in FIELDS {
        for watts in [140, 200] {
            let of = format!("{bots} bots, {watts} W");
            let mut race = race(&flat(), bots, 500, seed);
            let tenths = roll_out(&mut race, &of, |_, _| watts);
            let first_row = line_up_m(bots as usize + 1);
            let front = race.riders()[0].place.along_m;
            assert!((front - first_row).abs() < 1.5, "{of}: {front}");
            let at_the_flag = speed(&race, 1);
            assert!(
                (7.0..9.73).contains(&at_the_flag),
                "{of}: {at_the_flag} m/s"
            );
            for tenth in 1..=300 {
                let number = race
                    .human()
                    .wheel
                    .map_or(watts, |wheel| wheel.power_w as i16);
                let speeds: Vec<f64> = (0..=bots as usize).map(|n| speed(&race, n)).collect();
                race.advance(Watts(number.clamp(watts, 260)), TENTH);
                assert!((race.state.now_s() - 0.1 * f64::from(tenth)).abs() < 1e-9);
                assert_eq!(race.elapsed(), TENTH * (tenths + tenth));
                for (rider, before) in speeds.iter().enumerate().skip(1) {
                    let gained = (speed(&race, rider) - before) / STEP_S;
                    assert!(gained < 1.6, "{of}: {rider} gains {gained} m/s² at {tenth}");
                    assert!(
                        speed(&race, rider) > at_the_flag - 1.2,
                        "{of}: {rider} at {tenth}"
                    );
                }
            }
            assert!(race.events().is_empty(), "{of}: {:?}", race.events());
            assert_eq!(race.groups().len(), 1, "{of}");
            let faster = speed(&race, 1) - at_the_flag;
            assert!((-0.3..3.5).contains(&faster), "{of}: {faster} m/s");
        }
    }
}

/// On a loop nothing of the race itself is another: its finish, its laps, its planned attacks. Its
/// times count from the flag, and are a little shorter than from the standstill.
#[test]
fn on_a_loop_the_race_is_the_one_without_it() {
    let course = once(&[(900.0, 0.0), (600.0, 4.0), (600.0, -4.0), (400.0, 0.0)]).repeating();
    let (with, without) = (plan(&course, 2, 11, 500, 3), plan(&course, 2, 11, 0, 3));
    assert_eq!(with.bots, without.bots);
    let laps = [500, 0].map(|metres| Laps::after_a_roll_out(&course, 2, metres));
    assert_eq!(laps[0].digest(3), laps[1].digest(3));
    assert_eq!((laps[0].start_m(), laps[0].race_m()), (0.0, 5000.0));
    assert_eq!(laps[0].open_road(12), laps[1].open_road(12));

    let ride = |plan: &RacePlan| {
        let resolved = plan.resolve(Watts(250), 70.0, &course).unwrap();
        assert_eq!(resolved.finish_m, 5000.0);
        let mut race = Race::new(&resolved, course.clone(), human());
        for _ in 0..2000 {
            let watts = race.human().wheel.map_or(200.0, |wheel| wheel.power_w);
            race.advance(Watts(watts.min(320.0) as i16), Duration::from_secs(1));
        }
        assert!(race.is_over());
        (resolved, race)
    };
    let ((resolved, rolled), (plain, stood)) = (ride(&with), ride(&without));
    assert_eq!(resolved.bots, plain.bots);
    let first = |race: &Race| race.ranking()[0].time_s.unwrap();
    let sooner = first(&stood) - first(&rolled);
    assert!((0.0..25.0).contains(&sooner), "{sooner} s");
    // Every place, time and event is of the race.
    let attacks = |race: &Race| {
        let attacks = race.events().iter();
        let attacks = attacks.filter(|event| event.kind == EventKind::Attack);
        attacks.map(|event| event.distance_m).collect::<Vec<_>>()
    };
    assert!(!attacks(&rolled).is_empty());
    assert!(attacks(&rolled).iter().all(|at_m| *at_m > line_up_m(12)));
    // What he has ridden is more by the roll-out.
    let (rolled, stood) = (rolled.human(), stood.human());
    let before = |human: HumanView| human.ridden_m - human.along_m;
    assert!((before(rolled) - before(stood) - 500.0).abs() < 1e-6);
}

/// Before the line of a loop is the end of the lap before: gradient, altitude, and a hill that he
/// climbs there.
#[test]
fn before_the_line_of_a_loop_is_the_end_of_its_lap() {
    let course = up_to_the_line();
    let mut race = race(&course, 5, 500, 1);
    assert!((race.human().gradient.0 - 6.0).abs() < 0.01);
    roll_out(&mut race, "", |_, _| 180);
    let climbed = race.human().climbed.0;
    // 500 m at 6 %.
    assert!((climbed - 29.9).abs() < 1.5, "{climbed}");
    assert_eq!(course.lap_at(Metres(-300.0)), (0, Metres(-300.0)));
}

/// A road that is no loop has nothing before its start: its first metres are the roll-out, a quarter
/// of it at most, and the race is what remains. One that begins again with a jump is none.
#[test]
fn a_road_without_a_lap_before_rolls_out_on_its_first_metres() {
    let long = once(&[(4000.0, 0.0), (1000.0, 5.0)]);
    let short = once(&[(1624.0, 0.0)]);
    let tiny = once(&[(150.0, 0.0)]);
    for (course, wanted, length) in [
        (&long, 500, 500.0),
        (&long.clone().repeating(), 500, 500.0),
        (&short, 500, 400.0),
        (&short, 2000, 400.0),
        (&short, 250, 250.0),
        (&tiny, 500, 0.0),
    ] {
        let laps = Laps::after_a_roll_out(course, 1, wanted);
        assert_eq!((laps.neutral_m(), laps.start_m()), (length, length));
        assert_eq!(laps.finish_m(), course.length().0);
        assert_eq!(laps.race_m(), course.length().0 - length);
        let mut race = race(course, 11, wanted, 2);
        assert!((0.0..=line_up_m(12)).contains(&along(&race, HUMAN)));
        if length == 0.0 {
            assert_eq!(
                (race.roll_out(), race.began()),
                (None, Some(Duration::ZERO))
            );
            continue;
        }
        roll_out(&mut race, "", |_, _| 150);
        let front = race.riders()[0].place.along_m;
        assert!((front - length - line_up_m(12)).abs() < 1.5, "{front}");
        for _ in 0..1200 {
            race.advance(Watts(210), Duration::from_secs(1));
        }
        let first = race.ranking()[0].time_s.unwrap();
        let mps = laps.race_m() / first;
        assert!((7.0..13.0).contains(&mps), "{mps} m/s");
    }
}

/// An attack in the metres before such a race is none, wherever it was put; all that are made for
/// the road are after them.
#[test]
fn nobody_attacks_before_the_race_begins() {
    let course = once(&[(200.0, 0.0), (800.0, 5.0), (3000.0, 0.0)]);
    let laps = Laps::after_a_roll_out(&course, 1, 1000);
    let before = |at_m| {
        Err(Misplaced::BeforeTheStart {
            at_m,
            start_m: 994.0,
        })
    };
    let foot = laps.foot(1).unwrap().at_m;
    assert!((laps.start_m() - 994.0).abs() < 0.01);
    let told = |start| {
        laps.place(start).map_err(|why| match why {
            Misplaced::BeforeTheStart { at_m, start_m } => Misplaced::BeforeTheStart {
                at_m,
                start_m: start_m.round(),
            },
            other => other,
        })
    };
    assert_eq!(told(AttackStart::Climb(1)), before(foot));
    assert_eq!(told(AttackStart::DistanceM(900.0)), before(900.0));
    assert_eq!(told(AttackStart::DistanceM(1200.0)), Ok(1200.0));
    assert!(laps.open_road(12).unwrap().0 > 1000.0);
    for seed in 0..20 {
        for bot in plan(&course, 1, 11, 1000, seed).bots {
            for Order::Attack(attack) in bot.orders {
                assert!(laps.place(attack.start).unwrap() > 1000.0);
            }
        }
    }
}

/// No metres are no roll-out: what is resolved, saved and ridden has no word of it.
#[test]
fn without_metres_the_race_is_as_it_was() {
    let course = flat();
    let plan = plan(&course, 1, 11, 0, 9);
    assert!(!serde_json::to_string(&plan).unwrap().contains("neutral"));
    let resolved = plan.resolve(Watts(250), 70.0, &course).unwrap();
    assert_eq!(resolved.roll_out, None);
    let mut race = Race::new(&resolved, course, human());
    assert_eq!(
        (race.roll_out(), race.began()),
        (None, Some(Duration::ZERO))
    );
    race.advance(Watts(200), Duration::from_secs(30));
    assert!(
        !serde_json::to_string(race.state())
            .unwrap()
            .contains("roll_out")
    );
    assert_eq!(race.state.now_s(), 30.0);
}

fn saved(race: &Race) -> Race {
    let text = serde_json::to_string(race.state()).unwrap();
    let state = serde_json::from_str(&text).unwrap();
    Race::resume(state, race.road.course().clone()).unwrap()
}

/// Saved and carried on at any moment, and however the time is cut, it is the same race: across the
/// roll-out, the flag and what follows.
#[test]
fn a_roll_out_goes_on_as_it_was() {
    for course in [up_to_the_line(), once(&[(3000.0, 0.0)])] {
        let mut one = race(&course, 11, 250, 7);
        let (mut two, mut other) = (one.clone(), one.clone());
        for tenth in 0..2400_u32 {
            let watts = Watts([170, 170, 0, 420, 170][(tenth / 70) as usize % 5]);
            one.advance(watts, TENTH);
            two.advance(watts, Duration::from_millis(33));
            two.advance(watts, Duration::from_millis(67));
            other.advance(watts, TENTH);
            if tenth % 9 == 4 {
                other = saved(&other);
            }
            assert_eq!(one.state, two.state, "{tenth}");
            assert_eq!(one.state, other.state, "{tenth}");
        }
        assert!(one.began().is_some());
    }
}

/// What cannot have been is refused, as everywhere in a race that is read.
#[test]
fn a_roll_out_that_cannot_be_is_refused() {
    let course = flat();
    let mut race = race(&course, 5, 500, 1);
    race.advance(Watts(150), Duration::from_secs(20));
    let sound = serde_json::to_value(race.state()).unwrap();
    let resumed = |value| {
        let state = serde_json::from_value(value).ok()?;
        Race::resume(state, course.clone()).ok()
    };
    assert!(resumed(sound.clone()).is_some());
    for (field, value) in [
        ("length_m", serde_json::json!(-1.0)),
        ("length_m", serde_json::json!(1e9)),
        ("power_w", serde_json::json!(-5)),
        ("start_m", serde_json::json!(500.0)),
        ("gaining", serde_json::json!(1e9)),
        // It has not come so far, and will not drop in the future.
        ("flag", serde_json::json!(100)),
        ("flag", serde_json::json!(100_000)),
        // It drives off with the flag, and not before.
        (
            "leaving",
            serde_json::json!({"rear_m": 900.0, "speed": 9.0, "since_s": 1.0}),
        ),
        ("unhindered", serde_json::json!(-1.0)),
        ("pace", serde_json::json!({"value": 1.5, "state": "held"})),
    ] {
        let mut broken = sound.clone();
        broken["roll_out"][field] = value;
        assert!(resumed(broken).is_none(), "{field}");
    }
    let mut broken = sound;
    broken["roll_out"]["car"]["distance_m"] = serde_json::json!(200.0);
    assert!(resumed(broken).is_none());

    race.advance(Watts(150), Duration::from_secs(60));
    let sound = serde_json::to_value(race.state()).unwrap();
    assert!(race.lead_car().is_some_and(|car| car.is_leaving));
    assert!(resumed(sound.clone()).is_some());
    for (field, value) in [("rear_m", -500.0), ("speed", -1.0), ("since_s", -1.0)] {
        let mut broken = sound.clone();
        broken["roll_out"]["leaving"][field] = serde_json::json!(value);
        assert!(resumed(broken).is_none(), "{field}");
    }
}

fn any_field() -> impl Strategy<Value = Vec<BotPlan>> {
    let bot = (
        1.0..8.0,
        prop::option::of(30.0..200.0),
        0_usize..5,
        0.0..1500.0,
    );
    prop::collection::vec(bot, 1..=20).prop_map(|bots| {
        let bots = bots.into_iter().enumerate();
        bots.map(|(number, (level, mass_kg, style, start))| BotPlan {
            name: format!("Bot {number}"),
            level: Level::WattsPerKg(level),
            mass_kg,
            style: Style::ALL[style],
            orders: vec![Order::Attack(Attack {
                start: AttackStart::BeforeFinishM(start + 1.0),
                strength_percent_own_ftp: 300.0,
                duration_s: 30,
            })],
        })
        .collect()
    })
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(40))]

    /// Whoever takes part and whatever he does, on a road and on a lane: nobody is beyond the line,
    /// nobody in another, nobody left behind, and the race can be saved at any time.
    #[test]
    fn whatever_he_does_the_field_stays_together(
        seed in any::<u32>(),
        bots in any_field(),
        riding in prop::collection::vec(prop_oneof![Just(0_i16), 60_i16..400, 800_i16..2000], 10),
        is_loop in any::<bool>(),
        width_m in 2.8..8.0,
        neutral_m in 50_u32..600,
        slope in -8.0_f32..8.0,
    ) {
        let course = once(&[(1500.0, 0.0), (500.0, slope), (500.0, -slope), (500.0, 0.0)]);
        let course = course.on_a_road_of(Metres(width_m));
        let course = if is_loop { course.repeating() } else { course };
        let plan = RacePlan {
            name: "Test".to_owned(),
            seed,
            laps: 1,
            neutral_m,
            bots,
            groups: Vec::new(),
        };
        let resolved = plan.resolve(Watts(250), 70.0, &course).unwrap();
        let mut race = Race::new(&resolved, course, human());
        for tenth in 0..2400_usize {
            race.advance(Watts(riding[tenth / 60 % riding.len()]), TENTH);
            if tenth % 50 == 0 {
                prop_assert!(race.is_sound(), "{tenth}");
                prop_assert_eq!(&saved(&race).state, &race.state);
            }
            let Some(line_m) = line_m(&race) else { continue };
            let front = race.riders()[0].place.along_m;
            prop_assert!(front <= line_m, "{} beyond {}", front, line_m);
            prop_assert!(behind_all(&race) < 8.0, "{} m at {}", behind_all(&race), tenth);
            prop_assert!(race.events().is_empty());
            let bots = &race.state.riders[1..];
            for (one, rider) in bots.iter().enumerate() {
                for other in &bots[..one] {
                    let (one, other) = (rider.place(), other.place());
                    prop_assert!(
                        (one.along_m - other.along_m).abs() >= BICYCLE_LENGTH - 1e-6
                            || (one.aside_m - other.aside_m).abs()
                                >= super::super::sight::APART - 1e-9
                    );
                }
            }
        }
    }
}
