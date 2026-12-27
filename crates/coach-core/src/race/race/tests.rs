//! The rules of a race, one by one. Those of the design are: alone is alone (1), the same
//! race is the same (2), no free energy for a bot (3) nor for the human who holds a wheel (4,
//! more of it in `hold`), two bots are never in the same place (5), everything is a number
//! (6), and a saved race goes on as it was (7).
#![allow(clippy::unwrap_used)]

use proptest::prelude::*;
use serde_json::{Value, json};

use super::*;
use crate::race::hold::Help;
use crate::race::lane::NARROWEST_M;
use crate::race::plan::{Attack, AttackStart, BotPlan, Level, Order, RacePlan, Style};
use crate::race::shelter::{BICYCLE_LENGTH, shelter};
use crate::units::Metres;

const SECOND: Duration = Duration::from_secs(1);

const STYLES: [Style; 5] = [
    Style::Steady,
    Style::Climber,
    Style::Sprinter,
    Style::Attacker,
    Style::WheelSucker,
];

fn human() -> RidingParameters {
    RidingParameters::default().with_rider(70.0)
}

fn road(stretches: &[(f64, f32)]) -> Course {
    let stretches: Vec<_> = stretches
        .iter()
        .map(|(metres, percent)| (Metres(*metres), GradePercent(*percent)))
        .collect();
    Course::from_gradients(&stretches).unwrap()
}

/// 600 m level, 500 m up, 400 m down and 500 m level.
fn hill() -> Course {
    road(&[(600.0, 0.0), (500.0, 6.0), (400.0, -7.0), (500.0, 0.0)])
}

fn bot(number: usize, watts_per_kg: f64, style: Style) -> BotPlan {
    BotPlan {
        name: format!("Bot {number}"),
        level: Level::WattsPerKg(watts_per_kg),
        mass_kg: None,
        style,
        orders: Vec::new(),
    }
}

fn plan(seed: u32, bots: Vec<BotPlan>) -> RacePlan {
    RacePlan {
        name: "Test".to_owned(),
        seed,
        laps: 1,
        neutral_m: 0,
        bots,
        groups: Vec::new(),
    }
}

fn start(plan: &RacePlan, course: &Course) -> Race {
    let resolved = plan.resolve(Watts(250), 70.0, course).unwrap();
    Race::new(&resolved, course.clone(), human())
}

/// So many equal bots on this course.
fn equal(seed: u32, count: usize, course: &Course) -> Race {
    let bots = (0..count).map(|n| bot(n, 3.5, Style::Steady)).collect();
    start(&plan(seed, bots), course)
}

/// The race to the last bit. What is written holds every number exactly.
fn written(race: &Race) -> String {
    serde_json::to_string(race.state()).unwrap()
}

/// Whether two bots are in the same place.
fn collision(race: &Race) -> Option<(usize, usize)> {
    let bots = &race.state.riders[1..];
    (0..bots.len())
        .flat_map(|one| (0..one).map(move |other| (one, other)))
        .find(|(one, other)| {
            let (one, other) = (bots[*one].place(), bots[*other].place());
            (one.along_m - other.along_m).abs() < BICYCLE_LENGTH - 1e-6
                && (one.aside_m - other.aside_m).abs() < super::super::sight::APART - 1e-9
        })
}

/// Any plan that is allowed, on the hill.
fn any_plan() -> impl Strategy<Value = RacePlan> {
    let order = (0.0..1999.0, 100.0..600.0, 5_u32..120).prop_map(|(start, strength, seconds)| {
        Order::Attack(Attack {
            start: AttackStart::DistanceM(start),
            strength_percent_own_ftp: strength,
            duration_s: seconds,
        })
    });
    let bot = (
        1.0..8.0,
        prop::option::of(30.0..200.0),
        prop::sample::select(&STYLES),
        prop::collection::vec(order, 0..3),
    );
    let bots = prop::collection::vec(bot, 1..=20);
    (any::<u32>(), bots).prop_map(|(seed, bots)| {
        let bots = bots.into_iter().enumerate();
        let bots = bots.map(|(number, (level, mass_kg, style, orders))| BotPlan {
            mass_kg,
            orders,
            ..self::bot(number, level, style)
        });
        plan(seed, bots.collect())
    })
}

/// Any power, and for how many milliseconds: also none, spikes, and nonsense.
fn any_riding() -> impl Strategy<Value = Vec<(i16, u64)>> {
    let power = prop_oneof![
        4 => 100_i16..400,
        1 => Just(0_i16),
        1 => 800_i16..2000,
        1 => any::<i16>(),
    ];
    prop::collection::vec((power, 0_u64..9000), 5..40)
}

/// Rule 1. Once the others are far, only the road is left.
#[test]
fn one_who_is_alone_rides_as_without_a_race() {
    let course = road(&[(1500.0, 1.0), (500.0, -2.0), (3000.0, 2.0)]);
    let mut race = start(&plan(1, vec![bot(0, 7.0, Style::Steady)]), &course);
    // A strong bot is soon away.
    race.advance(Watts(120), 60 * SECOND);
    let gap = race.riders()[1].gap_m;
    assert!(gap > 50.0, "{gap}");
    let mut plain = race.state.riders[HUMAN].bike.clone();
    let mut bot = race.state.riders[1].clone();
    for second in 0..240 {
        let power = Watts(100 + second % 7 * 30);
        for _ in 0..10 {
            let gradient = race.road.gradient(plain.distance().0);
            plain.advance(power, gradient, STEP);
            let gradient = race.road.gradient(bot.bike.distance().0);
            race.advance(power, STEP);
            bot.bike
                .advance(Watts(race.state.riders[1].power_w), gradient, STEP);
        }
        assert_eq!(race.state.riders[HUMAN].bike, plain);
        assert_eq!(race.state.riders[1].bike, bot.bike);
    }
    assert_eq!(race.human().shelter, 0.0);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(12))]

    /// Rules 2, 5, 6 and 7 at once, on any race and any riding: they need the same rides.
    #[test]
    fn whatever_happens_the_rules_hold(
        plan in any_plan(),
        riding in any_riding(),
        cuts in prop::collection::vec(1_u64..700, 1..8),
        saved_at in any::<prop::sample::Index>(),
        width_m in prop::sample::select(&[6.0, 3.0, NARROWEST_M, 10.0]),
    ) {
        let course = hill().on_a_road_of(Metres(width_m));
        let mut whole = start(&plan, &course);
        let mut cut = start(&plan, &course);
        let saved_at = saved_at.index(riding.len());
        let mut lengths = cuts.iter().cycle();
        for (index, (power, millis)) in riding.into_iter().enumerate() {
            let power = Watts(power);
            // In one go, and in pieces of any length.
            whole.advance(power, Duration::from_millis(millis));
            let mut left = millis;
            while left > 0 {
                let part = lengths.next().map_or(left, |length| left.min(*length));
                cut.advance(power, Duration::from_millis(part));
                prop_assert_eq!(collision(&cut), None);
                left -= part;
            }
            // One of the two goes on from what was saved.
            if index == saved_at {
                let read: RaceState = serde_json::from_str(&written(&cut)).unwrap();
                prop_assert_eq!(&read, cut.state());
                cut = Race::resume(read, course.clone()).unwrap();
            }
        }
        prop_assert_eq!(whole.state(), cut.state());
        // Not a number is written as null, and that is not read back.
        prop_assert!(serde_json::from_str::<RaceState>(&written(&whole)).is_ok());
        for view in whole.riders() {
            for value in [
                view.place.along_m, view.place.aside_m, view.speed, view.shelter,
                view.gap_m, view.gap_s, view.ranked.distance_m,
            ] {
                prop_assert!(value.is_finite());
            }
            prop_assert!((0.0..=22.0).contains(&view.speed));
            prop_assert!(Lane::of(width_m).has(view.place.aside_m));
        }
        let human = whole.human();
        prop_assert!(human.gradient.0.is_finite() && human.shelter.is_finite());
        prop_assert!((0.0..=300.0).contains(&human.kept_j));
    }
}

/// Rule 3. What the bots ride is what fresh legs of their kind give, step by step, and what
/// they do not get from anywhere else.
#[test]
fn a_bot_gives_no_more_than_its_legs_do() {
    let bots: Vec<_> = (0..10)
        .map(|n| BotPlan {
            orders: vec![Order::Attack(Attack {
                start: AttackStart::DistanceM(300.0),
                strength_percent_own_ftp: 600.0,
                duration_s: 60,
            })],
            ..bot(n, 3.0 + 0.1 * n as f64, STYLES[n % 5])
        })
        .collect();
    let course = hill();
    let race_plan = plan(3, bots);
    let resolved = race_plan.resolve(Watts(250), 70.0, &course).unwrap();
    let mut race = start(&race_plan, &course);
    let mut legs: Vec<_> = resolved
        .bots
        .iter()
        .map(|bot| bot.style.traits().legs(bot.ftp_w, bot.mass_kg))
        .collect();
    let mut hardest: f64 = 0.0;
    while !race.is_over() && race.elapsed() < 400 * SECOND {
        race.advance(Watts(250), STEP);
        for (rider, legs) in race.state.riders[1..].iter().zip(&mut legs) {
            let power = Watts(rider.power_w);
            assert!(power.as_f64() <= legs.most(STEP));
            assert_eq!(legs.ride(power.as_f64(), STEP), power);
            assert!(legs.freshness() >= 0.0);
            hardest = hardest.max(power.as_f64());
        }
    }
    // They were at their limits.
    assert!(hardest > 700.0, "{hardest}");
}

/// Rules 3 and 4, step by step and for everybody: what a rider gains in speed and in height,
/// and what the tyres and the air take from him, is paid by his legs. The person has besides
/// what is in his account, and nothing gets into that but what the brakes took from him.
#[test]
fn nobody_gets_energy_from_anywhere_else() {
    let course = road(&[(500.0, 0.0), (400.0, 6.0), (500.0, -7.0), (2000.0, 0.0)]);
    let (mut pushed, mut braked) = (0, 0);
    for seed in 0..5 {
        let bots = (0..11).map(|n| bot(n, 3.0 + 0.1 * n as f64, STYLES[n % 5]));
        let mut race = start(&plan(seed, bots.collect()), &course);
        // What he gained in all without having paid for it: it must not be more than nothing.
        let mut free_j = 0.0;
        while !race.is_over() && race.elapsed() < 500 * SECOND {
            let before = race.state.riders.clone();
            let kept_j = race.human().kept_j;
            // What his wheel takes, too much of it, too little, and at times nothing.
            let second = race.elapsed().as_secs();
            let takes_w = race.human().wheel.map_or(230.0, |wheel| wheel.power_w);
            let times = [1.0, 1.3, 0.8, 1.0, 1.1, 0.0, 1.6][(second / 7 % 7) as usize];
            race.advance(Watts((times * takes_w).min(600.0) as i16), STEP);
            for (index, (rider, before)) in race.state.riders.iter().zip(&before).enumerate() {
                let own = rider.bike.parameters();
                let (from, to) = (before.bike.state(), rider.bike.state());
                let gradient = race.road.gradient(from.distance_m);
                // The balance of forces is that at the end of a step.
                let resistance = own.power_at(to.speed_mps, gradient, rider.shelter, 0.0);
                let motion = own.mass + own.wheel_mass;
                let gained = motion * (to.speed_mps - from.speed_mps) * to.speed_mps;
                let paid = f64::from(rider.power_w) * STEP_S;
                let free = gained + (resistance * STEP_S - paid) * own.efficiency;
                if index != HUMAN {
                    assert!(free < 1e-3, "seed {seed}, bot {index}: {free} J");
                    continue;
                }
                let into_account = race.human().kept_j - kept_j;
                pushed += u32::from(into_account < -1.0);
                braked += u32::from(into_account > 1.0);
                // Taken by the brakes it is reckoned over the step, and here at its end.
                let rounding = 0.01 * into_account.abs() + 1e-3;
                assert!(
                    free + into_account < rounding,
                    "seed {seed}: {free} {into_account} J"
                );
                free_j += free;
            }
        }
        assert!(free_j < 0.0, "seed {seed}: {free_j} J");
    }
    assert!(pushed > 100 && braked > 100, "{pushed} {braked}");
}

/// The person as he was before a step, what he gave in it, and what was decided for him.
struct Decided {
    of: String,
    power: Watts,
    /// The riders as they were, the person first.
    seen: Vec<Seen>,
    bike: VirtualBike,
    hold: Hold,
    help: Help,
}

/// What is decided for the person in the next step if he gives so much, on a road where these
/// others are not: they are a kilometre behind.
fn decided(race: &Race, power: Watts, without: &[usize]) -> (Hold, Help) {
    let mut state = race.state.clone();
    let mut riders = state.seen();
    // The air is that of the race: the question is what is done, not what the wind does.
    state.find_shelter(&riders);
    for index in without {
        riders[*index].place.along_m -= 1000.0;
    }
    let me = &state.riders[HUMAN];
    let at = Moment {
        sight: Sight {
            me: HUMAN,
            riders: &riders,
            groups: &Groups::new(&front_to_back(&riders), &riders),
            lane: Lane::of(state.road_width_m),
            slowest_mps: 0.0,
        },
        road: &race.road,
        rolling: Rolling {
            parameters: me.bike.parameters(),
            speed: riders[HUMAN].speed,
            gradient: race.road.gradient(riders[HUMAN].place.along_m),
            shelter: me.shelter,
        },
        now_s: state.now_s(),
        car: state.neutral().map(RollOut::line),
    };
    let mut hold = state.hold;
    let help = hold.decide(&at, power.as_f64(), STEP_S);
    (hold, help)
}

/// Ninety races of 3 km, on a road and on a lane, in which he holds wheels, passes everybody or is
/// passed; `look` is shown every step before it is ridden, with the race as it is after it.
fn ride_among_others(mut look: impl FnMut(&Race, &Race, Decided)) {
    for width_m in [6.0, 3.0] {
        let course = road(&[(3000.0, 0.0)]).on_a_road_of(Metres(width_m));
        for (count, manner) in [4, 11, 20]
            .into_iter()
            .flat_map(|n| [(n, 0), (n, 1), (n, 2)])
        {
            for seed in 0..5 {
                let mut race = equal(seed, count, &course);
                while race.state.riders[HUMAN].finished_s.is_none() && race.elapsed() < 400 * SECOND
                {
                    let second = race.elapsed().as_secs();
                    let wheel_w = race.human().wheel.map_or(230.0, |wheel| wheel.power_w);
                    let power = Watts(match manner {
                        0 => (1.02 * wheel_w).min(500.0) as i16,
                        1 if (60..120).contains(&second) => 400,
                        1 => 200,
                        _ if second > 60 => 130,
                        _ => 250,
                    });
                    let (hold, help) = decided(&race, power, &[]);
                    let decided = Decided {
                        of: format!(
                            "{width_m} m, {count} bots, {manner}, {seed}, {} s",
                            race.state.now_s()
                        ),
                        power,
                        seen: race.state.seen(),
                        bike: race.state.riders[HUMAN].bike.clone(),
                        hold,
                        help,
                    };
                    let before = race.clone();
                    race.advance(power, STEP);
                    look(&before, &race, decided);
                }
            }
        }
    }
}

/// How far ahead of the person another one is, from place to place, and how far aside of him.
fn from_him(seen: &[Seen], other: usize) -> (f64, f64) {
    let (me, other) = (seen[HUMAN].place, seen[other].place);
    (
        other.along_m - me.along_m,
        (other.aside_m - me.aside_m).abs(),
    )
}

/// **What is promised.** The help that holds a wheel may brake him *behind that wheel*, and nowhere
/// else. Behind it is in its line, no more than 0.35 m aside, with a gap of 0.1 m at least.
/// Everywhere else, and so beside whoever it be, he rides as his legs, the slope and the air take
/// him, to the last bit: with no push and no brake. And he "holds" a wheel, or is told of one and
/// of what it takes, only there too.
///
/// The numbers are written out here, and the bicycle is ridden by hand: neither is asked of the
/// code that is judged.
#[test]
fn he_is_braked_only_behind_a_wheel() {
    let (mut braked, mut pushed, mut beside) = (0, 0, 0);
    ride_among_others(|_, race, at| {
        let of = &at.of;
        let is_behind = |seen: &[Seen], wheel: usize| {
            let (ahead, aside) = from_him(seen, wheel);
            aside <= 0.35 && ahead - BICYCLE_LENGTH >= 0.1
        };
        let me = &race.state.riders[HUMAN];
        let mut alone = at.bike.clone();
        let gradient = race.road.gradient(alone.distance().0);
        alone.advance_sheltered(at.power, gradient, me.shelter, 0.0, STEP);
        if me.bike != alone {
            let wheel = at.hold.wheel().unwrap();
            assert!(is_behind(&at.seen, wheel), "{of}: helped beside {wheel}");
            braked += u32::from(at.help.braking_n > 0.0);
            pushed += u32::from(at.help.push_w > 0.0);
        }
        // And after the step, for all who look at it.
        let human = race.human();
        let seen = race.state.seen();
        if let Some(wheel) = human.wheel {
            assert!(is_behind(&seen, wheel.rider.index()), "{of}: {wheel:?}");
        } else {
            assert_ne!(human.stance, Stance::Holding, "{of}");
        }
        beside += u32::from((1..seen.len()).any(|other| {
            let (ahead, aside) = from_him(&seen, other);
            ahead.abs() < BICYCLE_LENGTH && aside < 0.6
        }));
    });
    assert!(
        braked > 5_000 && pushed > 1_000 && beside > 10_000,
        "braked {braked}, pushed {pushed}, beside somebody {beside}"
    );
}

/// Whoever is beside him, only his line and his shelter depend on it. Three things are asked in
/// every step, and none of them of a second copy of the rule:
///
/// 1. If those beside him were not there, and he had the same wheel, the push, the brake, what he
///    is told and whether he holds it or goes past would be the same to the last bit.
/// 2. His shelter is that of the places on the road, by the function for everybody.
/// 3. No body is a limit for him: he rides as far as his power, the slope, that shelter and what
///    was decided about the wheel take him.
///
/// Where the help may brake him is in [`he_is_braked_only_behind_a_wheel`].
#[test]
fn who_is_beside_him_never_slows_him() {
    let (mut compared, mut braked) = (0, 0);
    // For how many tenths of a second his handlebar touches another one.
    let mut touches = 0;
    ride_among_others(|before, race, at| {
        let of = &at.of;
        let beside: Vec<usize> = (1..at.seen.len())
            .filter(|other| {
                let (ahead, aside) = from_him(&at.seen, *other);
                ahead.abs() < BICYCLE_LENGTH && aside < 1.0
            })
            .collect();
        if !beside.is_empty() && at.hold.wheel().is_some() {
            let (hold, help) = decided(before, at.power, &beside);
            // Without them another wheel may be free, and he be on that one.
            if hold.wheel() == at.hold.wheel() {
                let done = |hold: &Hold, help: Help| {
                    let told = hold.told_w().to_bits();
                    (hold.stance(), told, help.push_w, help.braking_n)
                };
                assert_eq!(done(&at.hold, at.help), done(&hold, help), "{of}");
                compared += 1;
                braked += u32::from(help.braking_n > 0.0);
            }
        }

        let me = &race.state.riders[HUMAN];
        let mine = at.seen[HUMAN].place;
        let near = at.seen[1..].iter().map(|seen| seen.place);
        let near: Vec<Place> = near
            .filter(|place| (place.along_m - mine.along_m).abs() < SHELTER_WITHIN)
            .collect();
        let sheltered = shelter(mine, &near);
        assert_eq!(me.shelter.to_bits(), sheltered.to_bits(), "{of}");

        let mut bike = at.bike;
        let gradient = race.road.gradient(bike.distance().0);
        let pushed = Watts(at.power.0 + at.help.push_w as i16);
        bike.advance_sheltered(pushed, gradient, sheltered, at.help.braking_n, STEP);
        assert_eq!(me.bike, bike, "{of}");

        let is_touched = race.state.riders[1..].iter().any(|bot| {
            let (one, other) = (bot.place(), me.place());
            (one.along_m - other.along_m).abs() < BICYCLE_LENGTH
                && (one.aside_m - other.aside_m).abs() < 0.42
        });
        touches += u32::from(is_touched);
    });
    // The free line is not for nothing: with the lines as they were before it, 8492.
    assert!(touches < 3500, "touches {touches}");
    assert!(
        compared > 5_000 && braked > 1_500,
        "compared {compared}, braked {braked}"
    );
}

/// Rule 4. Whoever gives too little loses the wheel, and his account ends where it began.
#[test]
fn too_little_power_loses_the_wheel() {
    let mut race = equal(2, 8, &road(&[(8000.0, 0.0)]));
    race.advance(Watts(220), 60 * SECOND);
    race.advance(Watts(60), 60 * SECOND);
    let behind = race
        .riders()
        .iter()
        .position(|view| view.ranked.rider == RiderId::Human);
    assert_eq!(behind, Some(8));
    let me = race.riders()[8];
    assert!(me.gap_m > 60.0, "{}", me.gap_m);
    assert!(race.human().kept_j < 1.0);
}

/// Rule 5, for the human: he is never held up by anybody, not even at a standstill, and
/// everybody gets past one who stands in the way.
#[test]
fn who_stands_still_keeps_nobody_from_the_finish() {
    for (seed, count) in [(0, 1), (1, 2), (2, 5), (3, 12), (4, 20)] {
        let mut race = equal(seed, count, &road(&[(1200.0, 0.0)]));
        race.advance(Watts(0), 260 * SECOND);
        let home = race.ranking().iter().filter(|r| r.time_s.is_some()).count();
        assert_eq!(home, count, "seed {seed}");
        assert!(!race.is_over());
    }
}

#[test]
fn a_strong_rider_goes_through_all_of_them() {
    let course = road(&[(3000.0, 0.0)]);
    let mut race = equal(1, 20, &course);
    race.advance(Watts(150), 40 * SECOND);
    race.advance(Watts(900), 30 * SECOND);
    let first = race.riders()[0];
    assert_eq!(first.ranked.rider, RiderId::Human);
    assert!(race.riders()[1].gap_m > 50.0);
    assert!(
        race.events()
            .iter()
            .any(|e| e.rider == RiderId::Human && e.kind == EventKind::Attack)
    );
}

#[test]
fn it_goes_on_after_the_first_until_all_are_home() {
    let course = road(&[(1000.0, 0.0)]);
    let mut race = equal(4, 6, &course);
    let mut firsts = Vec::new();
    while !race.is_over() && race.elapsed() < 600 * SECOND {
        race.advance(Watts(120), SECOND);
        firsts.extend(race.ranking()[0].time_s);
    }
    assert!(race.is_over());
    let result = race.ranking();
    // The first stays the first, with the same time.
    assert!(firsts.len() > 10 && firsts.iter().all(|time| Some(*time) == result[0].time_s));
    assert!(result.iter().map(|r| r.rank).eq(1..=7));
    assert!(
        result
            .windows(2)
            .all(|pair| pair[0].time_s <= pair[1].time_s)
    );
    assert_eq!(result[6].rider, RiderId::Human);
    // As the events tell it.
    let told: Vec<_> = race
        .events()
        .iter()
        .filter_map(|event| match event.kind {
            EventKind::Finished(rank) => Some((rank, event.rider, Some(event.time_s))),
            _ => None,
        })
        .collect();
    let ranked: Vec<_> = result.iter().map(|r| (r.rank, r.rider, r.time_s)).collect();
    assert_eq!(told, ranked);
    // What comes after changes nothing.
    race.advance(Watts(700), 120 * SECOND);
    let later: Vec<_> = race
        .ranking()
        .iter()
        .map(|r| (r.rank, r.rider, r.time_s))
        .collect();
    assert_eq!(later, ranked);
    assert_eq!(collision(&race), None);
}

#[test]
fn the_time_is_that_at_the_line_and_not_of_the_step() {
    // Alone behind a bot that is far ahead, at a steady speed.
    let course = road(&[(2000.0, 0.0)]);
    let mut race = start(&plan(1, vec![bot(0, 8.0, Style::Steady)]), &course);
    let mut before = (0.0, 0.0);
    while race.state.riders[HUMAN].finished_s.is_none() && race.elapsed() < 900 * SECOND {
        let rider = &race.state.riders[HUMAN];
        before = (rider.place().along_m, race.state.now_s());
        race.advance(Watts(200), STEP);
    }
    let rider = &race.state.riders[HUMAN];
    let speed = rider.bike.state().speed_mps;
    let expected = before.1 + (2000.0 - before.0) / speed;
    let time = rider.finished_s.unwrap();
    assert!((time - expected).abs() < 1e-3, "{time}, not {expected}");
}

#[test]
fn one_can_end_it() {
    let mut race = equal(4, 6, &hill());
    race.advance(Watts(200), 30 * SECOND);
    race.end();
    let as_it_was = race.clone();
    race.advance(Watts(200), 30 * SECOND);
    assert_eq!(race, as_it_was);
    assert!(race.is_over());
    assert!(race.ranking().iter().all(|ranked| ranked.time_s.is_none()));
}

#[test]
fn a_call_of_any_length_comes_back() {
    let mut race = equal(4, 1, &road(&[(100.0, 0.0)]));
    race.advance(Watts(i16::MIN), Duration::from_nanos(1));
    race.end();
    race.advance(Watts(i16::MAX), Duration::MAX);
    assert_eq!(race.elapsed(), Duration::from_nanos(1));
}

#[test]
fn a_race_goes_on_only_where_it_was() {
    let mut race = equal(4, 3, &hill());
    race.advance(Watts(200), 5 * SECOND);
    let state = race.state().clone();
    let other = Race::resume(state.clone(), road(&[(500.0, 0.0)]));
    assert_eq!(other, Err(ResumeError::OtherCourse));
    // As long as the other, and not the same road.
    let flat = road(&[(hill().length().0, 0.0)]);
    assert_eq!(flat.length(), hill().length());
    let other = Race::resume(state.clone(), flat);
    assert_eq!(other, Err(ResumeError::OtherCourse));
    let mut broken = state;
    broken.bots.pop();
    assert_eq!(Race::resume(broken, hill()), Err(ResumeError::Broken));
}

/// A race can be saved and carried on at any moment, on a road of any width.
#[test]
fn a_race_on_a_road_of_an_odd_width_can_be_carried_on() {
    for width_m in [2.8, 3.0, 3.01, 3.24, 3.7, 28.0 / 9.0, 6.0] {
        let course = road(&[(1500.0, 0.0)]).on_a_road_of(Metres(width_m));
        let mut race = equal(3, 11, &course);
        for second in 0..150 {
            race.advance(Watts(220), SECOND);
            assert!(race.is_sound(), "{width_m} m, {second} s");
            let saved = serde_json::from_str(&written(&race)).unwrap();
            let again = Race::resume(saved, course.clone()).unwrap();
            assert_eq!(again.state, race.state, "{width_m} m, {second} s");
        }
    }
}

/// The gaps on a race that is spread out: by the clock at the same place.
#[test]
fn gaps_are_told_in_metres_and_in_seconds() {
    let course = road(&[(3000.0, 0.0)]);
    let mut race = start(&plan(1, vec![bot(0, 6.0, Style::Steady)]), &course);
    let mut passed = None;
    race.advance(Watts(100), 60 * SECOND);
    let mark = race.riders()[0].place.along_m;
    let first_at = race.elapsed().as_secs_f64();
    while passed.is_none() {
        race.advance(Watts(100), STEP);
        let me = race.riders()[1];
        if me.place.along_m >= mark {
            passed = Some((race.elapsed().as_secs_f64() - first_at, me));
        }
    }
    let (seconds, me) = passed.unwrap();
    assert!((me.gap_s - seconds).abs() < 0.3, "{} {seconds}", me.gap_s);
    let first = race.riders()[0];
    assert_eq!(first.gap_s, 0.0);
    assert!((me.gap_m - (first.place.along_m - me.place.along_m)).abs() < 1e-9);
    assert_eq!(race.groups(), [[RiderId::Bot(0)], [RiderId::Human]]);
}

/// An order is obeyed, where and when it was given.
#[test]
fn a_bot_attacks_when_it_is_told_to() {
    let mut plan = plan(6, (0..8).map(|n| bot(n, 3.5, Style::Steady)).collect());
    plan.bots[2].orders.push(Order::Attack(Attack {
        start: AttackStart::DistanceM(700.0),
        strength_percent_own_ftp: 180.0,
        duration_s: 30,
    }));
    let mut race = start(&plan, &road(&[(3000.0, 0.0)]));
    race.advance(Watts(150), 150 * SECOND);
    let attack = race
        .events()
        .iter()
        .find(|e| e.kind == EventKind::Attack)
        .unwrap();
    assert_eq!(attack.rider, RiderId::Bot(2));
    assert!(
        (700.0..730.0).contains(&attack.distance_m),
        "{}",
        attack.distance_m
    );
    // Wherever it was among them, it got out.
    assert!(race.elapsed().as_secs_f64() > attack.time_s + 30.0);
    assert_eq!(race.ranking()[0].rider, RiderId::Bot(2));
}

/// Turns are drawn by lot and some are short, so one race says little: over several of them
/// everybody works who is there.
#[test]
fn everybody_takes_his_turn_in_the_wind() {
    let mut led = [0; 6];
    let (mut idle, mut together) = (0, 0);
    for seed in 0..24 {
        let mut race = equal(seed, 5, &road(&[(6000.0, 0.0)]));
        let mut here = [0; 6];
        for _ in 0..300 {
            race.advance(Watts(0), SECOND);
            here[race.ranking()[0].rider.index()] += 1;
        }
        let views = race.riders();
        let bots = views
            .iter()
            .filter(|view| view.ranked.rider != RiderId::Human);
        for view in bots.filter(|view| view.gap_m < 25.0) {
            together += 1;
            idle += usize::from(here[view.ranked.rider.index()] < 5);
        }
        for (all, here) in led.iter_mut().zip(here) {
            *all += here;
        }
    }
    // 1440 s for each on average.
    assert!(led[1..].iter().all(|seconds| *seconds > 960), "{led:?}");
    assert!(together > 90 && 7 * idle < together, "{idle} of {together}");
}

/// These seeds on an ordinary road, and again on a lane as the worlds have it.
fn on_a_road_and_on_a_lane(
    seeds: impl Iterator<Item = u32> + Clone,
) -> impl Iterator<Item = (u32, f64)> {
    let widths = [6.0, 3.0].into_iter();
    widths.flat_map(move |width_m| seeds.clone().map(move |seed| (seed, width_m)))
}

/// Nobody gets stuck behind another, or behind one who does not ride: on a level road all are
/// soon faster than walking and stay so, and all come home. `examples/races` looks at
/// thousands of races, rows `crawl-few` to `crawl-many`.
#[test]
fn nobody_crawls() {
    // 4 m/s; no more than so many seconds, and not at the start.
    const LONGEST: u32 = 5;
    // Those after the first ones got stuck before 2026-12-24.
    let stuck = [125, 173, 266, 1179, 1380, 1397, 1444, 1940];
    for (seed, width_m) in on_a_road_and_on_a_lane((0..24).chain(stuck)) {
        let count = [2, 3, 4, 5, 5, 8, 11, 20][seed as usize % 8];
        // One who never starts, one who is slow, and one who does what his wheel takes.
        let rides = |race: &Race| match seed / 8 % 3 {
            0 => 0.0,
            1 => 140.0,
            _ => race
                .human()
                .wheel
                .map_or(230.0, |wheel| wheel.power_w)
                .min(500.0),
        };
        let course = road(&[(2500.0, 0.0)]).on_a_road_of(Metres(width_m));
        let mut race = equal(seed, count, &course);
        let mut slow = vec![0; count + 1];
        for second in 0..500 {
            race.advance(Watts(rides(&race) as i16), SECOND);
            for (slow, rider) in slow.iter_mut().zip(&race.state.riders).skip(1) {
                let speed = rider.bike.state().speed_mps;
                let is_slow = second > 60 && rider.finished_s.is_none() && speed < 4.0;
                *slow = if is_slow { *slow + 1 } else { 0 };
                assert!(
                    *slow <= LONGEST,
                    "seed {seed}, {width_m} m, {count} bots, {second} s"
                );
            }
        }
        let bots = &race.state.riders[1..];
        assert!(
            bots.iter().all(|bot| bot.finished_s.is_some()),
            "seed {seed}, {width_m} m, {count} bots"
        );
    }
}

/// For how many seconds somebody has been held up behind this rider by now: slower than half of
/// what he would do alone, and not on his way to more.
fn held_up_behind(race: &Race, slow: usize, held: &mut [u32], before: &mut [f64]) -> u32 {
    let there = race.state.riders[slow].place().along_m;
    for (index, rider) in race.state.riders.iter().enumerate().skip(1) {
        let gap = there - rider.place().along_m;
        let gradient = race.road.gradient(rider.place().along_m);
        let alone = human().steady_speed(245.0, gradient, 0.0);
        let speed = rider.bike.state().speed_mps;
        let is_held = index != slow
            && rider.finished_s.is_none()
            && (0.0..12.0).contains(&gap)
            && speed < 0.5 * alone
            && speed < before[index] + 0.1;
        held[index] = if is_held { held[index] + 1 } else { 0 };
        before[index] = speed;
    }
    held.iter().copied().max().unwrap_or(0)
}

/// Whoever stops pedalling on the way is ridden round, by all and at once, whether he stops for
/// good, for a while, or goes on with next to nothing. `examples/races` looks at a thousand
/// races, rows `stops-flat` and `stops-hills`.
#[test]
fn nobody_waits_behind_one_who_stops() {
    let courses = [
        road(&[(9000.0, 0.0)]),
        road(&[(3000.0, 0.0), (1500.0, 5.0), (2500.0, -3.0), (2000.0, 0.0)]),
    ];
    // In those after the first ones somebody waited for up to 41 s before 2026-12-25.
    let stuck = [44, 70, 107, 271, 286, 321, 357, 402];
    for (seed, width_m) in on_a_road_and_on_a_lane((0..12).chain(stuck)) {
        let count = [2, 3, 5, 8, 11, 20][seed as usize % 6];
        let bots = (0..count).map(|n| {
            let style = STYLES[(n + seed as usize) % STYLES.len()];
            bot(n, 3.5 - 0.035 * (n % 4) as f64, style)
        });
        let course = courses[seed as usize / 6 % 2].clone();
        let course = course.on_a_road_of(Metres(width_m));
        let mut race = start(&plan(seed, bots.collect()), &course);
        let (mut held, mut before) = (vec![0; count + 1], vec![0.0; count + 1]);
        for second in 0..1500 {
            // With the others until then, and by then some of them are tired.
            let since = second - 200 - 35 * (seed as i32 % 12);
            let watts = match seed / 12 % 3 {
                _ if since < 0 => race.human().wheel.map_or(230.0, |wheel| wheel.power_w),
                0 => 0.0,
                1 if since < 20 => 0.0,
                1 => 200.0,
                _ => 60.0,
            };
            race.advance(Watts(watts.min(500.0) as i16), SECOND);
            if since < 0 {
                continue;
            }
            let longest = held_up_behind(&race, HUMAN, &mut held, &mut before);
            assert!(
                longest <= 5,
                "seed {seed}, {width_m} m, {count} bots, {second} s"
            );
        }
        let is_home = |rider: &Rider| rider.finished_s.is_some();
        assert!(race.state.riders[1..].iter().all(is_home), "seed {seed}");
    }
}

/// It is nothing about the person: a bot far too weak for the others keeps nobody either.
#[test]
fn nobody_waits_behind_a_bot_that_has_nothing_left() {
    for seed in 0..12 {
        let mut bots: Vec<_> = (0..6).map(|n| bot(n, 3.5, Style::Steady)).collect();
        bots[2] = bot(2, 1.0, Style::Steady);
        let mut race = start(&plan(seed, bots), &road(&[(4000.0, 0.0)]));
        let (mut held, mut before) = ([0; 7], [0.0; 7]);
        for second in 0..600 {
            race.advance(Watts(0), SECOND);
            if second > 60 {
                let longest = held_up_behind(&race, 3, &mut held, &mut before);
                assert!(longest <= 5, "seed {seed}, {second} s");
            }
        }
        let first = race.ranking().into_iter().take(5);
        assert!(first.into_iter().all(|ranked| ranked.time_s.is_some()));
    }
}

/// Whoever only freewheels for a few seconds is given them: those behind him ease with him.
#[test]
fn who_freewheels_for_a_moment_is_not_overrun() {
    let (mut behind, mut passed) = (0, 0);
    for seed in 0..12 {
        let mut race = equal(seed, 8, &road(&[(8000.0, 0.0)]));
        for second in 0..400 {
            let mine = race.state.riders[HUMAN].place().along_m;
            let followers: Vec<usize> = (1..9)
                .filter(|index| {
                    let gap = mine - race.state.riders[*index].place().along_m;
                    (0.0..12.0).contains(&gap)
                })
                .collect();
            if second >= 100 && second % 40 == 0 {
                race.advance(Watts(0), 5 * SECOND);
                let mine = race.state.riders[HUMAN].place().along_m;
                let is_past = |index: &&usize| race.state.riders[**index].place().along_m > mine;
                behind += followers.len();
                passed += followers.iter().filter(is_past).count();
            }
            let watts = race.human().wheel.map_or(230.0, |wheel| wheel.power_w);
            race.advance(Watts(watts.min(500.0) as i16), SECOND);
        }
    }
    assert!(behind > 100 && 3 * passed < behind, "{passed} of {behind}");
}

#[test]
fn a_climb_drops_the_weak_who_come_home_by_themselves() {
    let course = road(&[(800.0, 0.0), (1500.0, 7.0), (300.0, 0.0)]);
    let mut bots: Vec<_> = (0..9).map(|n| bot(n, 4.0, Style::Steady)).collect();
    bots[3] = bot(3, 2.8, Style::Steady);
    let mut race = start(&plan(5, bots), &course);
    race.advance(Watts(280), 800 * SECOND);
    let weak = RiderId::Bot(3);
    let is_dropped = |e: &&Event| e.rider == weak && e.kind == EventKind::Dropped;
    let dropped = *race.events().iter().find(is_dropped).unwrap();
    assert!((800.0..2300.0).contains(&dropped.distance_m), "{dropped:?}");
    let last = race.ranking()[9];
    assert_eq!(last.rider, weak);
    assert!(last.time_s.is_some());
}

/// A small sample of what `examples/races` looks at in the large.
#[test]
fn the_stronger_wins_more_and_the_kind_of_finish_decides() {
    let wins = |course: &Course, bots: &dyn Fn() -> Vec<BotPlan>, first: usize| {
        let races = (0..12).filter(|seed| {
            let mut race = start(&plan(*seed, bots()), course);
            while race.ranking()[0].time_s.is_none() && race.elapsed() < 900 * SECOND {
                race.advance(Watts(0), 5 * SECOND);
            }
            matches!(race.ranking()[0].rider, RiderId::Bot(bot) if bot < first)
        });
        races.count()
    };
    let level = road(&[(1500.0, 0.0)]);
    let uphill = road(&[(500.0, 0.0), (2500.0, 7.0)]);
    // One of six is 15 % stronger: by chance he would win 2 of 12.
    let strong = || {
        let mut bots: Vec<_> = (0..6).map(|n| bot(n, 3.4, Style::Steady)).collect();
        bots[0] = bot(0, 3.9, Style::Steady);
        bots
    };
    let found = wins(&uphill, &strong, 1);
    assert!(found >= 6, "{found}");
    // Three sprinters against three climbers.
    let mixed = || {
        let style = |n: usize| {
            if n < 3 {
                Style::Sprinter
            } else {
                Style::Climber
            }
        };
        (0..6).map(|n| bot(n, 3.5, style(n))).collect()
    };
    let found = wins(&level, &mixed, 3);
    assert!(found >= 8, "{found}");
    let found = wins(&uphill, &mixed, 3);
    assert!(found <= 4, "{found}");
}

/// A race that no plan resolves to is nonsense, and still nothing to break down over.
#[test]
fn a_race_that_makes_no_sense_does_no_harm() {
    let sane = plan(
        1,
        vec![bot(0, 3.5, Style::Attacker), bot(1, 3.5, Style::Climber)],
    );
    let sane = sane.resolve(Watts(250), 70.0, &hill()).unwrap();
    for (finish_m, ftp_w, mass_kg) in [
        (f64::NAN, 200.0, 70.0),
        (f64::INFINITY, f64::NAN, 70.0),
        (-5.0, f64::INFINITY, 70.0),
        (500.0, -200.0, f64::NAN),
        (0.0, 0.0, 0.0),
    ] {
        let mut race = sane.clone();
        race.finish_m = finish_m;
        for bot in &mut race.bots {
            (bot.ftp_w, bot.mass_kg) = (ftp_w, mass_kg);
        }
        let mut race = Race::new(&race, hill(), human());
        race.advance(Watts(200), 100 * SECOND);
        assert!(
            race.riders()
                .iter()
                .all(|view| view.place.along_m.is_finite())
        );
        assert!(race.human().shelter.is_finite());
    }
}

/// Who has done his turn at the front eases off, and the others go by; at their end there is
/// a wheel for him, and he is still one of them.
#[test]
fn the_human_can_leave_the_front() {
    let (mut done, mut fallen) = (0, 0);
    for seed in 0..8 {
        let mut race = equal(seed, 11, &road(&[(9000.0, 0.0)]));
        race.advance(Watts(200), 90 * SECOND);
        let is_first = |race: &Race| race.ranking()[0].rider == RiderId::Human;
        // To the front, and there for a while.
        let mut led = 0;
        while led < 8 && race.elapsed() < 300 * SECOND {
            race.advance(Watts(if is_first(&race) { 270 } else { 380 }), SECOND);
            led = if is_first(&race) { led + 1 } else { 0 };
        }
        // He eases off until the others are by, and then does what his wheel takes.
        let (mut fell_back, mut held) = (false, false);
        for _ in 0..60 {
            let wheel = race.human().wheel;
            let watts = wheel.map_or(160.0, |w| w.power_w + 25.0 * (w.gap_m - 1.0).max(0.0));
            race.advance(Watts(watts.min(400.0) as i16), SECOND);
            fell_back |= race.human().stance == Stance::FallingBack;
            held |= race.human().stance == Stance::Holding;
        }
        let groups = race.groups();
        let own = groups.iter().find(|group| group.contains(&RiderId::Human));
        done += usize::from(led >= 8 && held && own.is_some_and(|own| own.len() > 3));
        fallen += usize::from(fell_back);
    }
    // In the others somebody took the front from him before.
    assert!(done >= 6 && fallen >= 3, "{done} and {fallen} of 8");
    // Steady power at the front is no sign of that, however slow it is.
    let mut race = equal(3, 11, &road(&[(9000.0, 0.0)]));
    for _ in 0..200 {
        race.advance(Watts(170), SECOND);
        assert_ne!(race.human().stance, Stance::FallingBack);
    }
}

#[test]
fn a_few_who_share_the_work_are_faster_than_one() {
    let seconds = |count: usize| {
        let mut race = equal(2, count, &road(&[(8000.0, 0.0)]));
        while race.ranking()[0].time_s.is_none() && race.elapsed() < 1500 * SECOND {
            race.advance(Watts(0), 5 * SECOND);
        }
        race.ranking()[0].time_s.unwrap()
    };
    let (alone, four) = (seconds(1), seconds(4));
    assert!(four < 0.96 * alone, "{four} against {alone}");
}

/// Where a rider is in the race, by what he shows.
fn me(race: &Race) -> RiderView {
    let riders = race.riders();
    riders
        .into_iter()
        .find(|v| v.ranked.rider == RiderId::Human)
        .unwrap()
}

/// Whoever stops pedalling coasts: by the physics, and he is as much in the race as before.
#[test]
fn without_a_wheel_he_coasts_as_anybody_does() {
    // Alone behind a strong bot, on a level road and downhill.
    for gradient in [0.0, -4.0] {
        let course = road(&[(1500.0, 0.0), (12_000.0, gradient)]);
        let mut race = start(&plan(1, vec![bot(0, 7.0, Style::Steady)]), &course);
        race.advance(Watts(120), 180 * SECOND);
        for seconds in [5, 20, 60] {
            let mut plain = race.state.riders[HUMAN].bike.clone();
            for _ in 0..10 * seconds {
                plain.advance(Watts(0), race.road.gradient(plain.distance().0), STEP);
            }
            race.advance(Watts(0), seconds * SECOND);
            assert_eq!(race.state.riders[HUMAN].bike, plain);
            assert!(me(&race).ranked.time_s.is_none() && !race.is_over());
            race.advance(Watts(200), 30 * SECOND);
        }
    }
}

#[test]
fn on_a_descent_he_keeps_his_wheel_without_pedalling() {
    for seconds in [5, 20, 60] {
        let mut race = equal(3, 11, &road(&[(1500.0, 0.0), (9000.0, -5.0)]));
        while me(&race).place.along_m < 1900.0 || race.human().stance != Stance::Holding {
            // As a rider does who looks at his wheel.
            let wheel = race.human().wheel;
            let watts = wheel.map_or(180.0, |w| w.power_w + 25.0 * (w.gap_m - 1.0).max(0.0));
            race.advance(Watts(watts.clamp(0.0, 350.0) as i16), SECOND);
            assert!(race.elapsed() < 600 * SECOND);
        }
        race.advance(Watts(0), seconds * SECOND);
        let bunch = &race.groups()[0];
        assert!(
            bunch.len() > 8 && bunch.contains(&RiderId::Human),
            "{seconds} s"
        );
        assert!(me(&race).speed > 12.0, "{seconds} s: {}", me(&race).speed);
    }
}

#[test]
fn on_a_level_road_he_loses_the_bunch_and_not_the_race() {
    for (seconds, most_lost, is_lost) in [(5, 8.0, false), (20, 60.0, true), (60, 400.0, true)] {
        let mut race = equal(3, 11, &road(&[(6000.0, 0.0)]));
        race.advance(Watts(200), 90 * SECOND);
        let gap = me(&race).gap_m;
        race.advance(Watts(0), seconds * SECOND);
        let lost = me(&race).gap_m - gap;
        assert!(
            lost < most_lost && (lost > 15.0) == is_lost,
            "{seconds} s: {lost} m"
        );
        assert!(
            me(&race).speed > 1.0 || seconds == 60,
            "{}",
            me(&race).speed
        );
        // On he goes, and home he comes.
        race.advance(Watts(230), 1200 * SECOND);
        assert!(me(&race).ranked.time_s.is_some() && race.is_over());
    }
}

/// The person goes along with an attack if his legs do: in the shelter of the one who tries
/// to get away, and not beside it.
#[test]
fn the_human_can_follow_an_attack() {
    let (mut held, mut saved, mut steps) = (0, 0.0, 0);
    for seed in 0..10 {
        let mut plan = plan(seed, (0..8).map(|n| bot(n, 3.5, Style::Steady)).collect());
        plan.bots[3].orders.push(Order::Attack(Attack {
            start: AttackStart::DistanceM(1500.0),
            strength_percent_own_ftp: 170.0,
            duration_s: 45,
        }));
        let mut race = start(&plan, &road(&[(6000.0, 0.0)]));
        let mut begun = None;
        while race.elapsed() < 300 * SECOND {
            let now = race.elapsed().as_secs_f64();
            let (me, him) = (me(&race), race.state.seen()[4]);
            if him.attacks && begun.is_none() {
                begun = Some(now);
            }
            // Before, what his wheel takes; then what the wheel of the one who goes does.
            let gap = him.place.along_m - me.place.along_m - BICYCLE_LENGTH;
            if begun == Some(now) && gap.abs() > 20.0 {
                // They were not together when he went.
                break;
            }
            let watts = if begun.is_some() {
                let wanted = him.speed + (0.35 * (gap - 0.8)).clamp(-1.0, 1.5);
                let gain = 0.9 * (wanted - me.speed);
                human().power_at(me.speed, GradePercent(0.0), me.shelter, gain)
            } else {
                race.human()
                    .wheel
                    .map_or(200.0, |wheel| 1.05 * wheel.power_w)
            };
            race.advance(Watts(watts.clamp(0.0, 700.0) as i16), STEP);
            match begun.map(|begun| now - begun) {
                Some(15.0..45.0) => {
                    held += usize::from(race.human().stance == Stance::Holding);
                    saved += me.shelter;
                    steps += 1;
                }
                Some(45.0..) => break,
                _ => {}
            }
        }
    }
    // In five races at least.
    assert!(steps > 5 * 300, "{steps}");
    let steps = f64::from(steps);
    assert!(
        f64::from(held as u32) > 0.7 * steps,
        "held {held} of {steps}"
    );
    assert!(saved > 0.2 * steps, "{}", saved / steps);
}

/// The air does not know of the line: when the one ahead crosses it, nothing changes for the
/// one behind.
#[test]
fn shelter_does_not_end_at_the_line() {
    let mut largest: f64 = 0.0;
    for seed in 0..4 {
        let mut race = equal(seed, 11, &road(&[(1500.0, 0.0)]));
        let mut is_after = false;
        while !race.is_over() && race.elapsed() < 400 * SECOND {
            let before = race.riders();
            let wheel = race.human().wheel;
            let watts = wheel.map_or(230.0, |wheel| 1.05 * wheel.power_w).min(700.0);
            race.advance(Watts(watts as i16), STEP);
            let home = |views: &[RiderView]| {
                views
                    .iter()
                    .filter(|view| view.ranked.time_s.is_some())
                    .count()
            };
            let after = race.riders();
            // The step in which somebody comes home, and the next, which is the first to know.
            let arrives = home(&after) != home(&before);
            if !arrives && !is_after {
                continue;
            }
            is_after = arrives;
            for view in &after {
                let was = before
                    .iter()
                    .find(|v| v.ranked.rider == view.ranked.rider)
                    .unwrap();
                largest = largest.max((view.shelter - was.shelter).abs());
            }
        }
    }
    // Riders who go aside change it by as much as this in a step; the line changed it by 0.5.
    assert!(largest < 0.2, "{largest}");
}

/// Who stands where at the start is drawn by lot, for the person too, and all stand on
/// the course, the last row at its beginning.
#[test]
fn the_rows_are_drawn_by_lot() {
    let course = road(&[(500.0, 0.0)]);
    let mut rows = [0; 6];
    for seed in 0..240 {
        let race = equal(seed, 11, &course);
        let along = |view: &RiderView| view.place.along_m;
        let views = race.riders();
        assert!((along(&views[0]) - 5.0 * ROWS).abs() < 1e-9);
        assert_eq!(along(&views[11]), 0.0);
        assert_eq!(race.human().ridden_m, 0.0);
        rows[(along(&me(&race)) / ROWS).round() as usize] += 1;
    }
    // 40 on average.
    assert!(
        rows.iter().all(|count| (20..=62).contains(count)),
        "{rows:?}"
    );
}

/// The course begins where the last row stands. What was ordered for a place that somebody
/// has already passed there is due as soon as the race starts.
#[test]
fn an_attack_among_the_rows_is_due_at_once() {
    for start_m in [0.0, 1.0] {
        let bots = (0..11).map(|n| BotPlan {
            orders: vec![Order::Attack(Attack {
                start: AttackStart::DistanceM(start_m),
                strength_percent_own_ftp: 150.0,
                duration_s: 30,
            })],
            ..bot(n, 3.5, Style::Steady)
        });
        let mut race = start(&plan(3, bots.collect()), &road(&[(3000.0, 0.0)]));
        race.advance(Watts(200), 5 * SECOND);
        let attacks = race.events().iter();
        let attacks = attacks.filter(|event| event.kind == EventKind::Attack);
        assert_eq!(attacks.count(), 11, "{start_m}");
    }
}

/// The distance that he has ridden counts from where he stood; the rest goes by the course.
#[test]
fn the_human_has_ridden_from_his_own_start() {
    let course = road(&[(2000.0, 0.0)]);
    for seed in 0..12 {
        let mut race = equal(seed, 11, &course);
        let from_m = race.human().along_m;
        race.advance(Watts(250), 60 * SECOND);
        let read = serde_json::from_str(&written(&race)).unwrap();
        let human = Race::resume(read, course.clone()).unwrap().human();
        assert_eq!(human.along_m, me(&race).place.along_m);
        assert_eq!(human.ridden_m, human.along_m - from_m);
        assert!(human.ridden_m > 300.0);
    }
}

/// What the ride reads of him is what his bicycle did, and the help he got adds up.
#[test]
fn the_ride_is_told_his_bicycle_and_his_help() {
    let course = hill();
    let mut race = equal(3, 6, &course);
    let mut most_kept = 0.0_f64;
    for second in 0..240 {
        race.advance(Watts(if second % 50 > 45 { 60 } else { 190 }), SECOND);
        let human = race.human();
        most_kept = most_kept.max(human.kept_j);
        // What does not fit into the account is lost, and nothing else is.
        assert!(human.pushed_j <= human.braked_j + 1e-6);
        assert!(human.kept_j <= human.braked_j - human.pushed_j + 1e-6);
    }
    let (human, bike) = (race.human(), &race.state.riders[HUMAN].bike);
    assert_eq!((human.speed, human.climbed), (bike.speed(), bike.climbed()));
    assert!(human.climbed.0 > 20.0, "{:?}", human.climbed);
    assert!(human.pushed_j > 10.0 && most_kept > 10.0, "{human:?}");
}

#[test]
fn a_race_made_by_hand_is_looked_at() {
    let course = hill();
    let bots = vec![bot(0, 3.5, Style::Steady)];
    let resolved = plan(1, bots).resolve(Watts(250), 70.0, &course).unwrap();
    let is_sound = |race: &ResolvedRace| Race::new(race, course.clone(), human()).is_sound();
    assert!(is_sound(&resolved));
    let mut broken = [resolved.clone(), resolved.clone(), resolved.clone()];
    broken[0].finish_m = f64::NAN;
    broken[1].finish_m += 700.0;
    broken[2].bots[0].ftp_w = -3.0;
    assert!(!broken.iter().any(is_sound));
    // The number by which a course is known.
    let digest = |course: &Course| Race::new(&resolved, course.clone(), human()).course_digest();
    assert_ne!(digest(&course), digest(&course.clone().repeating()));
}

/// Laps of 40 m, with rows that take up more than half of one; and a race made by hand that
/// ends among its rows.
#[test]
fn a_course_hardly_longer_than_the_rows() {
    let course = road(&[(40.0, 0.0)]).repeating();
    let bots = (0..20).map(|n| bot(n, 3.5, Style::Steady)).collect();
    let laps = RacePlan {
        laps: 25,
        ..plan(4, bots)
    };
    let mut resolved = laps.resolve(Watts(250), 70.0, &course).unwrap();
    for finish_m in [1000.0, 10.0] {
        resolved.finish_m = finish_m;
        let mut race = Race::new(&resolved, course.clone(), human());
        race.advance(Watts(250), 300 * SECOND);
        assert!(race.is_over(), "{finish_m}");
        let times = race
            .ranking()
            .into_iter()
            .map(|ranked| ranked.time_s.unwrap());
        assert!(times.is_sorted(), "{finish_m}");
    }
}

/// No place is below 0, so a race that has one was not saved by this.
#[test]
fn a_place_before_the_course_is_refused() {
    let course = road(&[(2000.0, 0.0)]);
    let race = equal(1, 4, &course);
    let good: Value = serde_json::from_str(&written(&race)).unwrap();
    for path in ["/riders/2/bike/distance_m", "/human_start_m"] {
        let mut damaged = good.clone();
        *damaged.pointer_mut(path).unwrap() = json!(-1.0);
        let state = serde_json::from_value(damaged).unwrap();
        let resumed = Race::resume(state, course.clone());
        assert_eq!(resumed.err(), Some(ResumeError::Broken), "{path}");
    }
}

/// Whoever is behind one who does not start goes round him at once.
#[test]
fn nobody_waits_behind_one_who_does_not_start() {
    for seed in 0..12 {
        let mut race = equal(seed, 4, &road(&[(2000.0, 0.0)]));
        race.advance(Watts(0), 25 * SECOND);
        let views = race.riders();
        let gap = views[3].gap_m;
        assert!(gap < 60.0, "seed {seed}: the last one is {gap} m behind");
        assert_eq!(views[4].ranked.rider, RiderId::Human);
    }
}

/// The path of every number in a saved race.
fn numbers(value: &Value, path: &str, found: &mut Vec<String>) {
    match value {
        Value::Number(_) => found.push(path.to_owned()),
        Value::Array(values) => {
            for (index, value) in values.iter().enumerate() {
                numbers(value, &format!("{path}/{index}"), found);
            }
        }
        Value::Object(fields) => {
            for (name, value) in fields {
                numbers(value, &format!("{path}/{name}"), found);
            }
        }
        _ => {}
    }
}

/// Every number of a saved race is replaced by nonsense, one after another. Either it is
/// refused, or it makes no difference that matters: the race goes on, nobody gives more than
/// a rider can, and he is where he would be.
#[test]
fn a_damaged_race_is_refused_or_does_no_harm() {
    let course = hill().repeating();
    let mut bots: Vec<_> = (0..2).map(|n| bot(n, 3.5, STYLES[n])).collect();
    bots[0].orders.push(Order::Attack(Attack {
        start: AttackStart::DistanceM(3000.0),
        strength_percent_own_ftp: 150.0,
        duration_s: 30,
    }));
    let plan = RacePlan {
        laps: 2,
        ..plan(5, bots)
    };
    let mut race = start(&plan, &course);
    race.advance(Watts(200), Duration::from_millis(95_030));
    let good: Value = serde_json::from_str(&written(&race)).unwrap();
    let before = me(&race).place.along_m;
    race.advance(Watts(200), 4 * SECOND);
    let expected = me(&race).place.along_m - before;
    let mut paths = Vec::new();
    numbers(&good, "", &mut paths);
    assert!(paths.len() > 100);
    let nonsense = [
        json!(0),
        json!(-1),
        json!(3),
        json!(1e300),
        json!(-1e300),
        json!(1e15),
        json!(u64::MAX),
    ];
    let mut refused = 0;
    for (path, value) in paths
        .iter()
        .flat_map(|path| nonsense.iter().map(move |v| (path, v)))
    {
        let mut damaged = good.clone();
        *damaged.pointer_mut(path).unwrap() = value.clone();
        let read = serde_json::from_str::<RaceState>(&damaged.to_string());
        let resumed = read
            .ok()
            .and_then(|state| Race::resume(state, course.clone()).ok());
        let Some(mut race) = resumed else {
            refused += 1;
            continue;
        };
        let before = me(&race).place.along_m;
        race.advance(Watts(200), 4 * SECOND);
        let gone = me(&race).place.along_m - before;
        assert!((gone - expected).abs() < 30.0, "{path} = {value}: {gone} m");
        assert!(
            (0.0..=300.0).contains(&race.human().kept_j),
            "{path} = {value}"
        );
        for view in race.riders() {
            let numbers = [view.speed, view.gap_m, view.gap_s, view.shelter];
            assert!(
                numbers.iter().all(|number| number.is_finite()),
                "{path} = {value}"
            );
            assert!(view.power.0 < 1500, "{path} = {value}: {:?}", view.power);
        }
    }
    println!("{} cases, {refused} refused", paths.len() * nonsense.len());
    // Most of them; what is left is, for one, where a rider is on the road.
    let share = f64::from(refused) / (paths.len() * nonsense.len()) as f64;
    assert!(share > 0.7, "{share}");
}

#[test]
fn a_light_bot_has_less_drag_and_an_equal_one_the_same() {
    assert_eq!(with_mass(human(), 70.0), human());
    // 0.32 m² · (50 / 70)^0.312 and · (95 / 70)^0.312.
    for (mass_kg, area) in [(50.0, 0.288_11), (95.0, 0.351_99)] {
        let own = with_mass(human(), mass_kg);
        assert_eq!(own.mass, mass_kg + EQUIPMENT_MASS);
        assert!((own.drag_area - area).abs() < 1e-5, "{}", own.drag_area);
    }
    // With the same watts per kg the heavier one is still the faster on the level.
    let speed = |mass_kg: f64| {
        with_mass(human(), mass_kg).steady_speed(4.0 * mass_kg, GradePercent(0.0), 0.0)
    };
    assert!(speed(95.0) > speed(70.0) && speed(70.0) > speed(50.0));
}

/// A race of three, ridden for so long, saved, its hold told otherwise and carried on.
fn with_hold(ridden: Duration, hold: &Value) -> Result<Race, ResumeError> {
    let course = road(&[(6000.0, 0.0)]);
    let mut race = equal(3, 2, &course);
    race.advance(Watts(200), ridden);
    let mut state = serde_json::to_value(race.state()).unwrap();
    // He goes hard: whether that is an attack is for the hold to say.
    state["burst"]["is_on"] = json!(true);
    for (key, value) in hold.as_object().unwrap() {
        state["hold"][key] = value.clone();
    }
    Race::resume(serde_json::from_value(state).unwrap(), course)
}

/// The others take his hard riding for an attack while he is in the wind: with no wheel to
/// follow, or going past one; not on his way to one or behind it.
#[test]
fn he_is_seen_to_attack_only_in_the_wind() {
    for (stance, wheel, is_behind, attacks) in [
        ("free", json!(null), false, true),
        ("free", json!(1), false, false),
        ("holding", json!(1), true, false),
        ("passing", json!(1), false, true),
    ] {
        let hold = json!({"stance": stance, "wheel": wheel, "is_behind": is_behind});
        let race = with_hold(90 * SECOND, &hold).unwrap();
        assert_eq!(race.state.seen()[HUMAN].attacks, attacks, "{hold}");
    }
}

/// A saved race whose hold says what no race comes to is not carried on.
#[test]
fn a_saved_race_with_an_impossible_hold_is_not_carried_on() {
    let told = |steady_w: f64| json!({"told": {"steady_w": steady_w, "gaining_w": 0.0, "lacking_w": 0.0, "wheel_speed": 9.0}});
    for (hold, is_sound) in [
        (
            json!({"stance": "holding", "wheel": 1, "is_behind": true}),
            true,
        ),
        // Held from beside it.
        (
            json!({"stance": "holding", "wheel": 1, "is_behind": false}),
            false,
        ),
        // Behind nobody.
        (
            json!({"stance": "free", "wheel": null, "is_behind": true}),
            false,
        ),
        (json!({"sits": [1, 0.5]}), true),
        (json!({"sits": [3, 0.5]}), false),
        (json!({"sits": [1, -0.5]}), false),
        (told(160.0), true),
        (told(-1.0), false),
    ] {
        let resumed = with_hold(30 * SECOND, &hold);
        assert_eq!(resumed.is_ok(), is_sound, "{hold}");
        if !is_sound {
            assert_eq!(resumed, Err(ResumeError::Broken), "{hold}");
        }
    }
}
