//! From a race as it is written to plain numbers: for this rider, on this course.

use serde::{Deserialize, Serialize};

use super::plan::{Attack, AttackStart, BotPlan, GroupPlan, Level, Order, RacePlan, Spread, Style};
use super::road::line_up_m;
use crate::course::{AfterTheEnd, Course};
use crate::problem::{Problems, Report, Validate};
use crate::units::Watts;

/// A race in plain numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedRace {
    /// Where everything that is left to chance comes from.
    pub seed: u32,
    /// Where it ends, in metres from the start, every lap counted.
    pub finish_m: f64,
    /// Who takes part besides the rider: those named one by one, then the groups.
    pub bots: Vec<ResolvedBot>,
}

/// A bot in plain numbers.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedBot {
    /// What it is called.
    pub name: String,
    /// Its FTP in watts.
    pub ftp_w: f64,
    /// Body mass in kg.
    pub mass_kg: f64,
    /// How it rides.
    pub style: Style,
    /// Its attacks, by where they start.
    pub attacks: Vec<ResolvedAttack>,
}

/// An attack in plain numbers. The legs may not give as much: that is for the race to see.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResolvedAttack {
    /// Where it starts, in metres from the beginning of the course; always before the finish.
    pub start_m: f64,
    /// Its power in watts.
    pub power_w: f64,
    /// How long it lasts, in seconds.
    pub duration_s: u32,
}

impl RacePlan {
    /// The race against a rider of this FTP and mass, on this course.
    ///
    /// # Errors
    /// Everything that is wrong with it, by itself ([`Validate`]), with the rider's
    /// figures, or on this course: laps of a course that does not repeat, a climb it does
    /// not have, an attack that does not start before the finish, a race no longer than the
    /// rows at its start.
    pub fn resolve(
        &self,
        rider_ftp: Watts,
        rider_mass_kg: f64,
        course: &Course,
    ) -> Result<ResolvedRace, Problems> {
        self.validate()?;
        let rider = Rider {
            ftp_w: rider_ftp.as_f64(),
            mass_kg: rider_mass_kg,
        };
        let mut report = Report::default();
        rider.check(&mut report);
        let repeats = course.after_the_end() != AfterTheEnd::Over;
        report.ensure(
            self.laps == 1 || repeats,
            "laps",
            format!(
                "must be 1 on a course that does not repeat, not {}",
                self.laps
            ),
        );
        let road = Road::new(course, self.laps);
        let bots_in_all = self
            .groups
            .iter()
            .map(|group| group.count as usize)
            .sum::<usize>()
            + self.bots.len();
        let rows_m = line_up_m(bots_in_all + 1);
        report.ensure(
            road.finish_m > rows_m,
            "laps",
            format!(
                "make a race of {:.0} m, and its riders line up over the first {rows_m:.0} m",
                road.finish_m
            ),
        );
        let mut bots = Vec::new();
        report.field("bots", |report| {
            for (index, bot) in self.bots.iter().enumerate() {
                let attacks = report.item(index, |report| road.attacks(&bot.orders, report));
                bots.push(rider.bot(bot, &attacks));
            }
        });
        report.field("groups", |report| {
            for (index, group) in self.groups.iter().enumerate() {
                let attacks = report.item(index, |report| road.attacks(&group.orders, report));
                bots.extend(group.members().map(|bot| rider.bot(&bot, &attacks)));
            }
        });
        report.finish()?;
        Ok(ResolvedRace {
            seed: self.seed,
            finish_m: road.finish_m,
            bots,
        })
    }
}

impl GroupPlan {
    /// Its bots one by one, from the weakest to the strongest. A single one is half way.
    fn members(&self) -> impl Iterator<Item = BotPlan> + '_ {
        (0..self.count).map(|index| {
            let share = match self.count {
                1 => 0.5,
                count => f64::from(index) / f64::from(count - 1),
            };
            let at = |spread: Spread| spread.from + (spread.to - spread.from) * share;
            BotPlan {
                name: format!("{} {}", self.name, index + 1),
                level: match self.level {
                    Level::WattsPerKg(spread) => Level::WattsPerKg(at(spread)),
                    Level::PercentRiderFtp(spread) => Level::PercentRiderFtp(at(spread)),
                },
                mass_kg: self.mass_kg,
                style: self.style,
                orders: self.orders.clone(),
            }
        })
    }
}

/// The rider whom the bots are measured by.
struct Rider {
    ftp_w: f64,
    mass_kg: f64,
}

impl Rider {
    /// The limits are those of the profile.
    fn check(&self, report: &mut Report) {
        report.within("the rider's FTP in watts", self.ftp_w, 50.0, 600.0);
        report.within("the rider's mass in kg", self.mass_kg, 30.0, 200.0);
    }

    fn bot(&self, bot: &BotPlan, attacks: &[(f64, Attack)]) -> ResolvedBot {
        let mass_kg = bot.mass_kg.unwrap_or(self.mass_kg);
        let ftp_w = match bot.level {
            Level::WattsPerKg(watts) => watts * mass_kg,
            Level::PercentRiderFtp(percent) => percent / 100.0 * self.ftp_w,
        };
        let attacks = attacks.iter().map(|&(start_m, attack)| ResolvedAttack {
            start_m,
            power_w: attack.strength_percent_own_ftp / 100.0 * ftp_w,
            duration_s: attack.duration_s,
        });
        ResolvedBot {
            name: bot.name.clone(),
            ftp_w,
            mass_kg,
            style: bot.style,
            attacks: attacks.collect(),
        }
    }
}

/// All the laps of the course, one after another.
struct Road {
    finish_m: f64,
    /// Where the climbs begin.
    climbs_m: Vec<f64>,
}

impl Road {
    fn new(course: &Course, laps: u32) -> Self {
        let lap_m = course.length().0;
        let feet: Vec<f64> = course.climbs().iter().map(|climb| climb.start.0).collect();
        let climbs_m = (0..laps)
            .flat_map(|lap| feet.iter().map(move |foot| foot + f64::from(lap) * lap_m))
            .collect();
        Self {
            finish_m: lap_m * f64::from(laps),
            climbs_m,
        }
    }

    /// The attacks among the orders with where they start, in the order of the road.
    fn attacks(&self, orders: &[Order], report: &mut Report) -> Vec<(f64, Attack)> {
        let mut attacks = Vec::new();
        report.field("orders", |report| {
            for (index, Order::Attack(attack)) in orders.iter().enumerate() {
                let start = report.item(index, |report| {
                    report.field("attack", |report| self.start(attack.start, report))
                });
                attacks.extend(start.map(|start| (start, *attack)));
            }
        });
        attacks.sort_by(|(a, _), (b, _)| a.total_cmp(b));
        attacks
    }

    /// Where on the road that is, if it is on it.
    fn start(&self, start: AttackStart, report: &mut Report) -> Option<f64> {
        let finish = self.finish_m;
        let found = match start {
            AttackStart::DistanceM(metres) if metres < finish => Ok(metres),
            AttackStart::DistanceM(metres) => Err(format!(
                "is {metres} m into the race, which is over after {finish:.0} m"
            )),
            AttackStart::BeforeFinishM(metres) if metres > 0.0 && metres <= finish => {
                Ok(finish - metres)
            }
            AttackStart::BeforeFinishM(metres) => Err(format!(
                "must be more than 0 m and at most the {finish:.0} m of the race before the \
                 finish, not {metres} m"
            )),
            AttackStart::Climb(number) => number
                .checked_sub(1)
                .and_then(|index| self.climbs_m.get(index as usize))
                .copied()
                .ok_or_else(|| match self.climbs_m.len() {
                    0 => format!("is climb {number}, and the race has none"),
                    count => {
                        format!("is climb {number}, and the race has {count}, all laps counted")
                    }
                }),
        };
        match found {
            Ok(metres) => Some(metres),
            Err(message) => {
                report.field("start", |report| report.problem(message));
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::units::{GradePercent, Metres};

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    const FTP: Watts = Watts(200);

    /// 10 km with climbs at 2 and 6 km, a kilometre each.
    fn course() -> Result<Course, crate::course::CourseError> {
        Course::from_gradients(&[
            (Metres(2000.0), GradePercent(0.0)),
            (Metres(1000.0), GradePercent(6.0)),
            (Metres(3000.0), GradePercent(-2.0)),
            (Metres(1000.0), GradePercent(5.0)),
            (Metres(3000.0), GradePercent(0.0)),
        ])
    }

    fn attack(start: AttackStart) -> Order {
        Order::Attack(Attack {
            start,
            strength_percent_own_ftp: 150.0,
            duration_s: 60,
        })
    }

    fn bot(name: &str, level: Level, orders: Vec<Order>) -> BotPlan {
        BotPlan {
            name: name.to_owned(),
            level,
            mass_kg: None,
            style: Style::Steady,
            orders,
        }
    }

    fn race(laps: u32, bots: Vec<BotPlan>, groups: Vec<GroupPlan>) -> RacePlan {
        RacePlan {
            name: "Test".to_owned(),
            seed: 7,
            laps,
            bots,
            groups,
        }
    }

    fn bunch(count: u32) -> GroupPlan {
        GroupPlan {
            name: "Bunch".to_owned(),
            count,
            level: Level::PercentRiderFtp(Spread {
                from: 90.0,
                to: 104.0,
            }),
            mass_kg: Some(70.0),
            style: Style::Sprinter,
            orders: vec![attack(AttackStart::BeforeFinishM(500.0))],
        }
    }

    #[test]
    fn levels_become_watts() -> TestResult {
        let light = BotPlan {
            mass_kg: Some(50.0),
            ..bot("Light", Level::WattsPerKg(4.0), vec![])
        };
        let bots = vec![
            light,
            bot("Same mass", Level::WattsPerKg(4.0), vec![]),
            bot("Twin", Level::PercentRiderFtp(100.0), vec![]),
        ];
        let resolved = race(1, bots, vec![]).resolve(FTP, 60.0, &course()?)?;
        let found: Vec<_> = resolved.bots.iter().map(|b| (b.ftp_w, b.mass_kg)).collect();
        assert_eq!(found, [(200.0, 50.0), (240.0, 60.0), (200.0, 60.0)]);
        assert_eq!((resolved.seed, resolved.finish_m), (7, 10_000.0));
        Ok(())
    }

    #[test]
    fn a_group_is_spread_evenly() -> TestResult {
        let resolved = race(1, vec![], vec![bunch(8)]).resolve(FTP, 60.0, &course()?)?;
        assert_eq!(resolved.bots.len(), 8);
        for (index, bot) in (0_u32..).zip(&resolved.bots) {
            assert_eq!(bot.name, format!("Bunch {}", index + 1));
            // From 180 W to 208 W.
            let watts = 180.0 + 4.0 * f64::from(index);
            assert!((bot.ftp_w - watts).abs() < 1e-9, "{}", bot.ftp_w);
            assert_eq!((bot.mass_kg, bot.style), (70.0, Style::Sprinter));
            assert_eq!(bot.attacks.len(), 1);
            assert_eq!(bot.attacks[0].start_m, 9500.0);
            assert!((bot.attacks[0].power_w - 1.5 * watts).abs() < 1e-9);
        }
        let single = race(1, vec![], vec![bunch(1)]).resolve(FTP, 60.0, &course()?)?;
        assert!((single.bots[0].ftp_w - 194.0).abs() < 1e-9);
        Ok(())
    }

    #[test]
    fn attacks_are_found_on_the_road_over_all_laps() -> TestResult {
        let course = course()?.repeating();
        let climbs = course.climbs();
        assert_eq!(climbs.len(), 2);
        let orders = vec![
            attack(AttackStart::BeforeFinishM(1000.0)),
            attack(AttackStart::Climb(4)),
            attack(AttackStart::Climb(1)),
            attack(AttackStart::DistanceM(12_000.0)),
        ];
        let bots = vec![bot("Anna", Level::PercentRiderFtp(100.0), orders)];
        let resolved = race(2, bots, vec![]).resolve(FTP, 60.0, &course)?;
        let starts: Vec<_> = resolved.bots[0].attacks.iter().map(|a| a.start_m).collect();
        let last_climb = climbs[1].start.0 + 10_000.0;
        assert_eq!(starts, [climbs[0].start.0, 12_000.0, last_climb, 19_000.0]);
        // As a race is saved and read back.
        let json = serde_json::to_string(&resolved)?;
        assert_eq!(serde_json::from_str::<ResolvedRace>(&json)?, resolved);
        Ok(())
    }

    #[test]
    fn what_is_impossible_is_told_all_at_once() -> TestResult {
        let orders = vec![
            attack(AttackStart::DistanceM(10_000.0)),
            attack(AttackStart::BeforeFinishM(10_000.5)),
            attack(AttackStart::BeforeFinishM(0.0)),
            attack(AttackStart::Climb(3)),
            attack(AttackStart::DistanceM(9_999.0)),
        ];
        let bots = vec![bot("Anna", Level::PercentRiderFtp(100.0), orders)];
        let problems = race(1, bots, vec![])
            .resolve(Watts(0), f64::NAN, &course()?)
            .err()
            .ok_or("must be refused")?;
        let told: Vec<_> = problems.all().iter().map(ToString::to_string).collect();
        assert_eq!(
            told,
            [
                "the rider's FTP in watts: must be from 50 to 600, not 0",
                "the rider's mass in kg: must be from 30 to 200, not NaN",
                "bots[0].orders[0].attack.start: is 10000 m into the race, which is over \
                 after 10000 m",
                "bots[0].orders[1].attack.start: must be more than 0 m and at most the 10000 m \
                 of the race before the finish, not 10000.5 m",
                "bots[0].orders[2].attack.start: must be more than 0 m and at most the 10000 m \
                 of the race before the finish, not 0 m",
                "bots[0].orders[3].attack.start: is climb 3, and the race has 2, all laps \
                 counted",
            ]
        );
        Ok(())
    }

    #[test]
    fn a_group_has_its_mistakes_told_once() -> TestResult {
        let flat = Course::from_gradients(&[(Metres(400.0), GradePercent(0.0))])?;
        let group = GroupPlan {
            orders: vec![attack(AttackStart::Climb(1))],
            ..bunch(5)
        };
        let told = race(2, vec![], vec![group])
            .resolve(FTP, 60.0, &flat)
            .map_err(|problems| problems.to_string());
        assert_eq!(
            told,
            Err("laps: must be 1 on a course that does not repeat, not 2; \
                 groups[0].orders[0].attack.start: is climb 1, and the race has none"
                .to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_race_is_longer_than_its_rows() -> TestResult {
        let short = Course::from_gradients(&[(Metres(20.0), GradePercent(0.0))])?.repeating();
        let told = |laps, count| {
            let group = GroupPlan {
                orders: vec![],
                ..bunch(count)
            };
            race(laps, vec![], vec![group])
                .resolve(FTP, 60.0, &short)
                .map(|resolved| resolved.finish_m)
                .map_err(|problems| problems.to_string())
        };
        let refused = "laps: make a race of 20 m, and its riders line up over the first 24 m";
        assert_eq!(told(1, 20), Err(refused.to_owned()));
        assert_eq!((told(2, 20), told(1, 5)), (Ok(40.0), Ok(20.0)));
        Ok(())
    }

    #[test]
    fn a_plan_that_is_wrong_by_itself_is_not_resolved() -> TestResult {
        let nobody = race(1, vec![], vec![]);
        assert_eq!(
            nobody.resolve(FTP, 60.0, &course()?).err(),
            nobody.validate().err()
        );
        assert!(nobody.validate().is_err());
        Ok(())
    }
}
