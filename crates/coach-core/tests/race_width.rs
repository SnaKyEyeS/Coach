//! A race and the width of its road: on an ordinary road a race stays what it is, to the last
//! bit, and on a lane of 3 m, as the worlds draw theirs, there is a place for everybody.

#![allow(clippy::unwrap_used)]

use std::time::Duration;

use coach_core::course::{Course, ORDINARY_ROAD};
use coach_core::physics::RidingParameters;
use coach_core::race::plan::{Attack, AttackStart, BotPlan, Level, Order, RacePlan, Style};
use coach_core::race::race::{Race, RiderView};
use coach_core::race::result::RiderId;
use coach_core::race::shelter::BICYCLE_LENGTH;
use coach_core::units::{GradePercent, Metres, Watts};

const FTP: Watts = Watts(250);
const MASS: f64 = 70.0;

/// Nearer than this across the road two riders touch, in metres.
const APART: f64 = 0.5;

/// What there is to ride on beside the middle of a lane of 3 m, in metres.
const EDGE_OF_A_LANE: f64 = 1.25;

const COUNTS: [usize; 10] = [1, 2, 3, 5, 6, 7, 8, 11, 16, 20];

const STYLES: [Style; 5] = [
    Style::Steady,
    Style::Climber,
    Style::Sprinter,
    Style::Attacker,
    Style::WheelSucker,
];

/// Every third one with two hills, the others level.
fn course(seed: u32) -> Course {
    let hills = [
        (900.0, 0.0),
        (500.0, 6.0),
        (900.0, -4.0),
        (300.0, 9.0),
        (900.0, 0.0),
    ];
    let level = [(3500.0, 0.0)];
    let stretches: &[(f64, f32)] = if seed.is_multiple_of(3) {
        &hills
    } else {
        &level
    };
    let stretches: Vec<_> = stretches
        .iter()
        .map(|(metres, percent)| (Metres(*metres), GradePercent(*percent)))
        .collect();
    Course::from_gradients(&stretches).unwrap()
}

/// From one bot to twenty, of all kinds and not quite equal; one of them is told to attack.
fn race(seed: u32, course: &Course) -> Race {
    let mut bots: Vec<_> = (0..COUNTS[seed as usize % COUNTS.len()])
        .map(|number| BotPlan {
            name: format!("Bot {number}"),
            level: Level::PercentRiderFtp(100.0 - (number % 5) as f64),
            mass_kg: None,
            style: STYLES[(number + seed as usize) % STYLES.len()],
            orders: Vec::new(),
        })
        .collect();
    bots[0].orders.push(Order::Attack(Attack {
        start: AttackStart::DistanceM(1200.0),
        strength_percent_own_ftp: 170.0,
        duration_s: 40,
    }));
    let plan = RacePlan {
        name: "Width".to_owned(),
        seed,
        laps: 1,
        neutral_m: 0,
        bots,
        groups: Vec::new(),
    };
    let resolved = plan.resolve(FTP, MASS, course).unwrap();
    let human = RidingParameters::default().with_rider(MASS);
    Race::new(&resolved, course.clone(), human)
}

/// What the person gives in this second: he holds wheels, does not start, goes past everybody,
/// lets everybody by, or stops now and then.
fn power(seed: u32, second: u32, race: &Race) -> Watts {
    let wheel = race.human().wheel.map_or(230.0, |wheel| wheel.power_w);
    Watts(match seed / 3 % 5 {
        0 => wheel.min(500.0) as i16,
        1 => 0,
        2 if (90..150).contains(&second) => 420,
        2 => 210,
        3 if second > 100 => 130,
        3 => 250,
        _ if second % 60 < 8 => 0,
        _ => (1.1 * wheel).min(500.0) as i16,
    })
}

/// Rides it in tenths of a second until everybody is home, 700 s at most; `look` sees every one.
fn ride(seed: u32, race: &mut Race, mut look: impl FnMut(&[RiderView])) {
    for tenths in 0..7000 {
        if race.is_over() {
            break;
        }
        race.advance(power(seed, tenths / 10, race), Duration::from_millis(100));
        look(&race.riders());
    }
}

/// FNV-1a over whole numbers: another one for any bit that is another one.
struct Digest(u64);

impl Digest {
    fn put(&mut self, bits: u64) {
        self.0 = (self.0 ^ bits).wrapping_mul(0x0000_0100_0000_01b3);
    }
}

/// Where everybody was in every tenth of a second of sixty races, how fast, in whose shelter
/// and with what power, to the last bit.
///
/// The number was made anew on 2026-12-25, on purpose, for a decision of the owner: when somebody
/// is beside the person, the app takes for him the nearest line on which nobody is, if there is
/// one (`Hold::line`). Until then it was `0x652e_1426_ed0c_c862`, that of the simulator from
/// before roads had a width (`a9c52cf`), when all races were ridden on 6 m; so it was shown that
/// the width of the road changed none of them.
///
/// Made anew on 2026-12-26, on purpose, after an independent review: the person is pushed and
/// braked only behind the wheel that he holds, in its line and with a gap (`is_behind` in
/// `race/sight.rs`); until then, `0xae5d_d637_fbb7_855c`, also while he rode beside it. And he is
/// told of a wheel only there, which is what the person of these races goes by.
///
/// Made anew once more on 2026-12-26, on purpose; until then `0x30a1_df7d_2aa1_7404`. The power
/// that the person is told for a wheel is what it takes to go with it as it gains and loses speed,
/// and to come up to its speed (`Told` in `race/hold.rs`), and the person of these races gives it;
/// what only brings him up to a wheel is not passing it; he follows the one he has been sitting
/// behind for a second (`Sight::sits_behind`); and bots do not fall back in the first second.
///
/// And later on 2026-12-26, after a review; until then `0x72a4_1195_1c7b_9b1b`. Only the power told
/// for a wheel is another one (behind a new wheel, and calmer: `Told::next`), and so are the races
/// of those who give it. Of one who does not look at it every race is what it was.
///
/// A simulator that is changed on purpose gives another number, and then the new one belongs
/// here; a change of the width of roads is no such purpose. The powers and roots are those of the
/// computer's C library, so another computer may give another number too.
#[test]
fn on_an_ordinary_road_sixty_races_are_what_they_were_to_the_last_bit() {
    let mut digest = Digest(0xcbf2_9ce4_8422_2325);
    for seed in 0..60 {
        let mut race = race(seed, &course(seed));
        ride(seed, &mut race, |riders| {
            for rider in riders {
                let place = rider.place;
                for number in [place.along_m, place.aside_m, rider.speed, rider.shelter] {
                    digest.put(number.to_bits());
                }
                digest.put(rider.power.0 as u64);
            }
        });
        digest.put(race.human().kept_j.to_bits());
        for ranked in race.ranking() {
            digest.put(ranked.time_s.unwrap_or(-1.0).to_bits());
        }
    }
    assert_eq!(digest.0, 0x75cf_9246_a4ca_765b, "{:#018x}", digest.0);
}

/// A road that says it is 6 m wide is one that says nothing.
#[test]
fn a_road_of_six_metres_is_an_ordinary_one() {
    for seed in 0..10 {
        let ordinary = course(seed);
        let told = ordinary.clone().on_a_road_of(Metres(6.0));
        assert_eq!((ordinary.road_width(), &told), (ORDINARY_ROAD, &ordinary));
        let (mut one, mut other) = (race(seed, &ordinary), race(seed, &told));
        ride(seed, &mut one, |_| {});
        ride(seed, &mut other, |_| {});
        assert_eq!(one.state(), other.state());
    }
}

/// Sixty races on a lane of 3 m, looked at in every step: no two bots are ever in one place,
/// nobody leaves the lane, and all of them come home.
#[test]
fn on_a_lane_of_three_metres_two_bots_are_never_in_one_place() {
    let (mut beside, mut farthest) = (0_u32, 0.0_f64);
    for seed in 0..60 {
        let lane = course(seed).on_a_road_of(Metres(3.0));
        let mut race = race(seed, &lane);
        ride(seed, &mut race, |riders| {
            for (index, one) in riders.iter().enumerate() {
                let aside_m = one.place.aside_m;
                assert!(aside_m.abs() <= EDGE_OF_A_LANE, "seed {seed}: {aside_m}");
                farthest = farthest.max(aside_m.abs());
                if one.ranked.rider == RiderId::Human {
                    continue;
                }
                let others = riders[index + 1..].iter();
                for other in others.filter(|other| other.ranked.rider != RiderId::Human) {
                    let along = (one.place.along_m - other.place.along_m).abs();
                    let aside = (aside_m - other.place.aside_m).abs();
                    // A bit less, for those who are just so far apart.
                    let are_level = along < BICYCLE_LENGTH - 1e-6;
                    assert!(
                        !are_level || aside >= APART - 1e-9,
                        "seed {seed}: {one:?} {other:?}"
                    );
                    beside += u32::from(are_level);
                }
            }
        });
        let ranking = race.ranking();
        let mut bots = ranking.iter().filter(|r| r.rider != RiderId::Human);
        assert!(bots.all(|bot| bot.time_s.is_some()), "seed {seed}");
    }
    // They were side by side, and at the edge.
    assert!(beside > 100_000 && farthest > 1.2, "{beside} {farthest}");
}
