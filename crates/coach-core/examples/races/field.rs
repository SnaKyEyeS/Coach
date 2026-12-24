//! Races to look at: who rides, where, and how the person on the trainer would.

use std::time::Duration;

use coach_core::course::Course;
use coach_core::physics::RidingParameters;
use coach_core::race::plan::{Attack, AttackStart, BotPlan, Level, Order, RacePlan, Style};
use coach_core::race::race::Race;
use coach_core::race::result::RiderId;
use coach_core::units::{GradePercent, Metres, Watts};

use crate::Failure;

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

/// How the person on the trainer rides: his power at a time in seconds.
#[derive(Debug, Clone, Copy)]
pub enum Human {
    /// Stands at the start.
    Absent,
    Constant(i16),
    /// 10 % up and down every half second, and nothing at all for a second in every forty.
    Noisy(i16),
    /// Does what the wheel ahead takes and a little more, up to this power, and looks at
    /// it once a second; without a wheel 80 % of it. Uneven like [`Human::Noisy`].
    Follows(i16),
    /// Steady, but for a minute at twice the power from this second on.
    Attacks(i16, u32),
}

impl Human {
    pub fn power(self, tenths: u32, race: &Race) -> Watts {
        let second = tenths / 10;
        Watts(match self {
            Self::Absent => 0,
            Self::Constant(watts) => watts,
            Self::Follows(most) => {
                let wanted = race.human().wheel.map_or(0.8 * f64::from(most), |wheel| {
                    wheel.power_w * 1.05 + 25.0 * (wheel.gap_m - 1.0).clamp(0.0, 6.0)
                });
                let wanted = wanted.min(f64::from(most)) as i16;
                return Self::Noisy(wanted).power(tenths, race);
            }
            Self::Noisy(_) if second % 40 == 39 => 0,
            Self::Noisy(watts) => {
                // Any numbers will do that are not regular.
                let hash = (tenths / 5).wrapping_mul(2_654_435_761) >> 16;
                let share = f64::from(hash % 1000) / 500.0 - 1.0;
                (f64::from(watts) * (1.0 + 0.1 * share)) as i16
            }
            Self::Attacks(watts, at) if (at..at + 60).contains(&second) => 2 * watts,
            Self::Attacks(watts, _) => watts,
        })
    }
}

/// A race of these bots at its start.
pub fn race(bots: Vec<BotPlan>, course: &Course, seed: u32) -> Result<Race, Failure> {
    let plan = RacePlan {
        name: "Test".to_owned(),
        seed,
        laps: 1,
        bots,
        groups: Vec::new(),
    };
    let resolved = plan.resolve(Watts(FTP), MASS, course)?;
    let human = RidingParameters::default().with_rider(MASS);
    Ok(Race::new(&resolved, course.clone(), human))
}

/// Rides a race until all bots are home, or for five hours; `look` sees it every tenth of
/// a second.
pub fn ride(race: &mut Race, human: Human, mut look: impl FnMut(&Race)) {
    let mut home = 0;
    for tenths in 0..180_000 {
        race.advance(human.power(tenths, race), Duration::from_millis(100));
        look(race);
        if tenths % 100 == 0 {
            home = race.ranking().iter().filter(|r| r.time_s.is_some()).count();
        }
        let bots = race.ranking().len() - 1;
        let is_absent = matches!(human, Human::Absent);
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
