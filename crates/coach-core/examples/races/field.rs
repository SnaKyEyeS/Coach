//! Races to look at: who rides, where, and how the person on the trainer would.

use std::sync::OnceLock;
use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::RidingParameters;
use coach_core::race::plan::{Attack, AttackStart, BotPlan, Level, Order, RacePlan, Style};
use coach_core::race::race::Race;
use coach_core::race::result::RiderId;
use coach_core::units::{GradePercent, Metres, Watts};

use crate::Failure;
use crate::person::Person;

/// The FTP and the mass of the person on the trainer.
pub const FTP: i16 = 250;
pub const MASS: f64 = 70.0;

/// A bot with so many percent of the rider's FTP and his mass.
pub fn bot(number: usize, percent: f64, style: Style) -> BotPlan {
    BotPlan {
        name: format!("{style:?} {number}"),
        level: Level::PercentRiderFtp(percent),
        mass_kg: None,
        style,
        orders: Vec::new(),
    }
}

/// So many of one kind and level.
pub fn bots(count: usize, percent: f64, style: Style) -> Vec<BotPlan> {
    (1..=count)
        .map(|number| bot(number, percent, style))
        .collect()
}

/// Eleven bots of all kinds, from 92 to 104 %, one of them with an order to attack at 9 km.
pub fn all_kinds() -> Vec<BotPlan> {
    let styles = [
        (Style::Climber, 100.0),
        (Style::Climber, 104.0),
        (Style::Sprinter, 98.0),
        (Style::Sprinter, 102.0),
        (Style::Attacker, 100.0),
        (Style::Attacker, 96.0),
        (Style::Steady, 104.0),
        (Style::Steady, 98.0),
        (Style::Steady, 92.0),
        (Style::WheelSucker, 100.0),
        (Style::WheelSucker, 94.0),
    ];
    let mut bots: Vec<_> = (1..)
        .zip(styles)
        .map(|(number, (style, percent))| bot(number, percent, style))
        .collect();
    bots[4].orders.push(attack_at(9000.0, 175.0, 50));
    bots
}

/// An attack so many metres into the race.
pub fn attack_at(metres: f64, percent: f64, seconds: u32) -> Order {
    Order::Attack(Attack {
        start: AttackStart::DistanceM(metres),
        strength_percent_own_ftp: percent,
        duration_s: seconds,
    })
}

/// A level road.
pub fn flat(metres: f64) -> Result<Course, Failure> {
    Ok(Course::from_gradients(&[(
        Metres(metres),
        GradePercent(0.0),
    )])?)
}

/// 5 km level, then 4 km at 6 % to the finish.
pub fn summit() -> Result<Course, Failure> {
    Ok(Course::from_gradients(&[
        (Metres(5000.0), GradePercent(0.0)),
        (Metres(4000.0), GradePercent(6.0)),
    ])?)
}

/// 20 km with two climbs, and a level finish.
pub fn hills() -> Result<Course, Failure> {
    Ok(Course::from_gradients(&[
        (Metres(4000.0), GradePercent(0.0)),
        (Metres(1500.0), GradePercent(5.0)),
        (Metres(2500.0), GradePercent(-3.0)),
        (Metres(3000.0), GradePercent(0.0)),
        (Metres(900.0), GradePercent(7.0)),
        (Metres(2100.0), GradePercent(-3.0)),
        (Metres(6000.0), GradePercent(0.0)),
    ])?)
}

/// 48 km with five climbs, the last one 6 km before the line: about an hour and a half.
pub fn long_hills() -> Result<Course, Failure> {
    let mut stretches = vec![(Metres(4000.0), GradePercent(0.0))];
    for _ in 0..4 {
        stretches.extend([
            (Metres(2000.0), GradePercent(5.0)),
            (Metres(3000.0), GradePercent(-3.0)),
            (Metres(4000.0), GradePercent(0.3)),
        ]);
    }
    stretches.push((Metres(1200.0), GradePercent(6.5)));
    stretches.push((Metres(2400.0), GradePercent(-3.0)));
    stretches.push((Metres(4400.0), GradePercent(0.0)));
    Ok(Course::from_gradients(&stretches)?)
}

/// 160 km of gentle ups and downs.
pub fn rolling() -> Result<Course, Failure> {
    let stretch = |index: usize| {
        (
            Metres(4000.0),
            GradePercent([0.0, 2.0, 0.0, -2.0][index % 4]),
        )
    };
    Ok(Course::from_gradients(
        &(0..40).map(stretch).collect::<Vec<_>>(),
    )?)
}

/// How wide the roads of all races are, in metres, if not as usual.
pub static ROAD_WIDTH_M: OnceLock<f64> = OnceLock::new();

/// A race of these bots at its start.
pub fn race(bots: Vec<BotPlan>, course: &Course, seed: u32) -> Result<Race, Failure> {
    let plan = RacePlan {
        name: "Test".to_owned(),
        seed,
        laps: 1,
        neutral_m: 0,
        bots,
        groups: Vec::new(),
    };
    let course = match ROAD_WIDTH_M.get() {
        Some(width) => &course.clone().on_a_road_of(Metres(*width)),
        None => course,
    };
    let resolved = plan.resolve(Watts(FTP), MASS, course)?;
    let human = RidingParameters::default().with_rider(MASS);
    Ok(Race::new(&resolved, course.clone(), human))
}

/// Rides a race until all bots are home, or for five hours; `look` sees it every tenth of
/// a second.
pub fn ride(race: &mut Race, person: &mut Person, mut look: impl FnMut(&Race)) {
    let mut home = 0;
    for tenths in 0..180_000 {
        race.advance(person.power(tenths, race), Duration::from_millis(100));
        look(race);
        if tenths % 100 == 0 {
            home = race.ranking().iter().filter(|r| r.time_s.is_some()).count();
        }
        let bots = race.ranking().len() - 1;
        let is_absent = person.is_absent();
        if home > bots || (is_absent && home >= bots) {
            break;
        }
    }
}

/// The bots in the order of the result, by their place in the list.
pub fn bots_by_rank(race: &Race) -> Vec<usize> {
    let ranking = race.ranking();
    let bots = ranking.iter().filter_map(|ranked| match ranked.rider {
        RiderId::Bot(index) => Some(index),
        RiderId::Human => None,
    });
    bots.collect()
}
