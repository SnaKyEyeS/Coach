//! Races made from two words: how strong the others are, and how lively the racing is.
//!
//! What comes out is a [`RacePlan`] like any other, for a course and its laps: the same words,
//! number of riders and seed give the same one. The riders are the same for every seed; the
//! seed decides where the planned attacks fall, as it decides everything that is left to
//! chance in the race itself.
//!
//! The numbers in the two tables are judgement, not measured on anybody.

use serde::{Deserialize, Serialize};

use super::chance::Chance;
use super::laps::{LAST_PART, Laps};
use super::plan::{Attack, AttackStart, BotPlan, Level, MOST_BOTS, Order, RacePlan, Spread, Style};

/// Most laps that a rider can choose. A race file may have more.
pub const MOST_LAPS: u32 = 20;
/// What such a race is called.
const NAME: &str = "Race";
/// The stream of chance that the attacks are planned by. A race has one for its rows and one
/// for each bot, from 0 on.
const PLACES: u32 = u32::MAX;

/// What the riders are called: first names only, one for each that can be there.
const NAMES: [&str; MOST_BOTS as usize] = [
    "Anna", "Ben", "Carl", "Dora", "Emil", "Fay", "Gus", "Hana", "Ivo", "Jill", "Karim", "Lena",
    "Milo", "Nora", "Omar", "Petra", "Quinn", "Rosa", "Sven", "Tilda",
];

/// How strong the others are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FieldLevel {
    /// Most are weaker than the rider.
    Easier,
    /// About as strong.
    Even,
    /// Most are stronger.
    Harder,
}

impl FieldLevel {
    /// Every one, the easiest first.
    pub const ALL: [Self; 3] = [Self::Easier, Self::Even, Self::Harder];

    /// The FTP of the weakest and of the strongest, in percent of the rider's. The others are
    /// spread evenly between them.
    #[must_use]
    pub const fn percent(self) -> Spread {
        let (from, to) = match self {
            Self::Easier => (75.0, 95.0),
            Self::Even => (90.0, 105.0),
            Self::Harder => (100.0, 115.0),
        };
        Spread { from, to }
    }

    /// The level of a rider, from 0, among so many from the strongest to the weakest, in whole
    /// percent of the rider's FTP. A single one is half way.
    fn percent_of(self, index: usize, riders: usize) -> f64 {
        let Spread { from, to } = self.percent();
        let share = match riders {
            0 | 1 => 0.5,
            count => index as f64 / (count - 1) as f64,
        };
        (to - (to - from) * share).round()
    }

    /// Its name on the screen.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Easier => "Easier",
            Self::Even => "Even",
            Self::Harder => "Harder",
        }
    }
}

/// How lively the racing is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Temper {
    /// Hardly anybody tries to get away.
    Calm,
    /// Some of everything.
    Mixed,
    /// Many attack.
    Lively,
}

/// A temper in numbers.
struct Mood {
    /// How many of a hundred riders have each style. Of two as many, the first one listed
    /// comes first.
    styles: [(Style, u32); 5],
    /// How many attacks are planned, if there are riders enough: one for every two.
    attacks: usize,
}

const CALM: Mood = Mood {
    styles: [
        (Style::Steady, 50),
        (Style::WheelSucker, 20),
        (Style::Climber, 15),
        (Style::Sprinter, 15),
        (Style::Attacker, 0),
    ],
    attacks: 0,
};

const MIXED: Mood = Mood {
    styles: [
        (Style::Steady, 35),
        (Style::Climber, 20),
        (Style::Attacker, 15),
        (Style::Sprinter, 15),
        (Style::WheelSucker, 15),
    ],
    attacks: 2,
};

const LIVELY: Mood = Mood {
    styles: [
        (Style::Attacker, 35),
        (Style::Climber, 20),
        (Style::Steady, 20),
        (Style::Sprinter, 15),
        (Style::WheelSucker, 10),
    ],
    attacks: 4,
};

impl Temper {
    /// Every one, the calmest first.
    pub const ALL: [Self; 3] = [Self::Calm, Self::Mixed, Self::Lively];

    /// Its row of the table.
    const fn mood(self) -> &'static Mood {
        match self {
            Self::Calm => &CALM,
            Self::Mixed => &MIXED,
            Self::Lively => &LIVELY,
        }
    }

    /// Its name on the screen.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Calm => "Calm",
            Self::Mixed => "Mixed",
            Self::Lively => "Lively",
        }
    }

    /// The styles of so many riders. One rider more leaves the others as they are, and
    /// each style is spread over the list (the method of Sainte-Laguë, which shares out the
    /// seats of a parliament so).
    fn styles(self, count: usize) -> Vec<Style> {
        let mut shares = self.mood().styles.map(|(style, share)| (style, share, 1));
        let mut styles = Vec::with_capacity(count);
        while styles.len() < count {
            // The largest share for the seats it has. `a / b > c / d` without dividing.
            let next = shares.iter_mut().reduce(|best, one| {
                if one.1 * best.2 > best.1 * one.2 {
                    one
                } else {
                    best
                }
            });
            let Some(next) = next else { break };
            next.2 += 2;
            styles.push(next.0);
        }
        styles
    }

    /// How many attacks are planned with so many riders.
    fn attacks(self, riders: usize) -> usize {
        self.mood().attacks.min(riders.div_ceil(2))
    }
}

/// The two words that a race is made from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    /// How strong the others are.
    pub level: FieldLevel,
    /// How lively the racing is.
    pub temper: Temper,
}

/// A rider as a preset makes him.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PresetRider {
    /// His name.
    pub name: &'static str,
    /// His FTP, in whole percent of that of the person on the trainer.
    pub percent: f64,
    /// How he rides.
    pub style: Style,
}

impl Preset {
    /// So many riders, 1 to [`MOST_BOTS`], the strongest first. Each has the body mass of the
    /// person on the trainer.
    #[must_use]
    pub fn riders(self, count: u32) -> Vec<PresetRider> {
        let count = count.clamp(1, MOST_BOTS) as usize;
        (0..)
            .zip(self.temper.styles(count))
            .zip(NAMES)
            .map(|((index, style), name)| PresetRider {
                name,
                percent: self.level.percent_of(index, count),
                style,
            })
            .collect()
    }

    /// A race against these [`riders`](Self::riders) over these laps, with their roll-out.
    ///
    /// On a course too short for anybody to attack, no attack is planned.
    #[must_use]
    pub fn plan(self, riders: u32, laps: &Laps, seed: u32) -> RacePlan {
        let riders = self.riders(riders).into_iter();
        let mut bots: Vec<BotPlan> = riders
            .map(|rider| BotPlan {
                name: rider.name.to_owned(),
                level: Level::PercentRiderFtp(rider.percent),
                mass_kg: None,
                style: rider.style,
                orders: Vec::new(),
            })
            .collect();
        for (start, first) in self.starts(laps, bots.len(), seed) {
            let free = |bot: &&mut BotPlan| bot.orders.is_empty();
            let rank = |bot: &&mut BotPlan| {
                let is_it = |style: &Style| *style == bot.style;
                first.iter().position(is_it).unwrap_or(first.len())
            };
            if let Some(bot) = bots.iter_mut().filter(free).min_by_key(rank) {
                bot.orders.push(Order::Attack(attack(bot.style, start)));
            }
        }
        RacePlan {
            name: NAME.to_owned(),
            seed,
            laps: laps.count(),
            neutral_m: laps.wanted_neutral_m(),
            bots,
            groups: Vec::new(),
        }
    }

    /// One more rider beside those with these names, in the middle of the level, with a name
    /// that nobody has. None if there are [`MOST_BOTS`].
    #[must_use]
    pub fn another(self, names: &[&str]) -> Option<PresetRider> {
        let is_free = |name: &&&str| {
            let mut known = names.iter().map(|known| known.trim());
            !known.any(|known| known.eq_ignore_ascii_case(name))
        };
        if names.len() >= MOST_BOTS as usize {
            return None;
        }
        Some(PresetRider {
            name: NAMES.iter().find(is_free)?,
            percent: self.level.percent_of(0, 1),
            style: self.temper.styles(names.len() + 1).pop()?,
        })
    }

    /// Where the attacks start, each with the styles that it suits best. The first half at the
    /// feet of climbs, if there are any; the others in the last third, each in a part of its
    /// own.
    fn starts(self, laps: &Laps, riders: usize, seed: u32) -> Vec<(AttackStart, &'static [Style])> {
        const UPHILL: &[Style] = &[Style::Climber, Style::Attacker, Style::Steady];
        const LATE: &[Style] = &[Style::Attacker, Style::Steady, Style::Climber];
        let count = self.temper.attacks(riders);
        let Some((from, to)) = laps.open_road(riders + 1) else {
            return Vec::new();
        };
        let mut chance = Chance::new(seed, PLACES);
        let mut feet: Vec<_> = laps
            .feet()
            .filter(|foot| (from..=to).contains(&foot.at_m))
            .collect();
        chance.shuffle(&mut feet);
        feet.truncate(count.div_ceil(2));
        let late = count - feet.len();
        let feet = feet
            .iter()
            .map(|foot| (AttackStart::Climb(foot.number), UPHILL));
        let finish = laps.finish_m();
        let last_part = from.max(finish * (1.0 - LAST_PART));
        let piece = (to - last_part).max(0.0) / late.max(1) as f64;
        let places = (0..late).map(|index| {
            let at = last_part + piece * (index as f64 + chance.share());
            // In steps of ten metres, if that is still on the open road.
            let before = finish - at;
            let round = (before / 10.0).round() * 10.0;
            let is_open = (finish - to..=finish - last_part).contains(&round);
            let before = if is_open { round } else { before };
            (AttackStart::BeforeFinishM(before), LATE)
        });
        feet.chain(places).collect()
    }
}

/// An attack as a rider of this style makes it of his own accord.
#[must_use]
pub fn attack(style: Style, start: AttackStart) -> Attack {
    let traits = style.traits();
    Attack {
        start,
        strength_percent_own_ftp: (traits.attack_power * 100.0).round(),
        duration_s: traits.attack_s as u32,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::Course;
    use crate::problem::Validate as _;
    use crate::race::road::line_up_m;
    use crate::units::{GradePercent, Metres, Watts};

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    fn course(road: &[(f64, f32)]) -> Result<Course, crate::course::CourseError> {
        let road = road.iter().map(|(m, g)| (Metres(*m), GradePercent(*g)));
        Course::from_gradients(&road.collect::<Vec<_>>())
    }

    fn all() -> impl Iterator<Item = Preset> {
        let of = |level| Temper::ALL.map(|temper| Preset { level, temper });
        FieldLevel::ALL.into_iter().flat_map(of)
    }

    /// Where the attacks start, in metres.
    fn starts(plan: &RacePlan, laps: &Laps) -> Result<Vec<f64>, Box<dyn core::error::Error>> {
        let mut starts = Vec::new();
        for order in plan.bots.iter().flat_map(|bot| &bot.orders) {
            let Order::Attack(attack) = order;
            starts.push(laps.place(attack.start)?);
        }
        Ok(starts)
    }

    #[test]
    fn every_choice_gives_a_race_that_can_be_ridden() -> TestResult {
        let hills = [
            (2000.0, 0.0),
            (1000.0, 6.0),
            (2000.0, -3.0),
            (700.0, 5.0),
            (1500.0, -35.0 / 15.0),
        ];
        let lap = course(&hills)?.repeating();
        let laps = 1..=MOST_LAPS;
        let roads = [
            (lap, laps.clone()),
            (course(&hills)?, 1..=1),
            (course(&[(5000.0, 0.0)])?.repeating(), laps.clone()),
            // A climb from the very start, where the riders line up.
            (course(&[(800.0, 7.0), (800.0, -7.0)])?.repeating(), laps),
            (course(&[(60.0, 0.0)])?, 1..=1),
            (course(&[(27.0, 0.0)])?, 1..=1),
        ];
        for (course, counts) in roads {
            for laps in counts.map(|count| Laps::new(&course, count)) {
                for (preset, riders) in all().flat_map(|p| (1..=MOST_BOTS).map(move |n| (p, n))) {
                    let plan = preset.plan(riders, &laps, 7);
                    let race = plan.resolve(Watts(200), 60.0, &course)?;
                    assert_eq!(race.bots.len(), riders as usize);
                    assert_eq!(race.finish_m, laps.finish_m());
                    let starts = starts(&plan, &laps)?;
                    let wanted = preset.temper.attacks(riders as usize);
                    let is_open = laps.open_road(riders as usize + 1).is_some();
                    assert_eq!(starts.len(), if is_open { wanted } else { 0 });
                    for start in starts {
                        assert!(start > line_up_m(riders as usize + 1), "{preset:?} {start}");
                        assert!(start < laps.finish_m(), "{preset:?} {start}");
                    }
                }
            }
        }
        Ok(())
    }

    #[test]
    fn the_level_is_spread_evenly_and_the_mass_is_the_riders() -> TestResult {
        let laps = Laps::new(&course(&[(5000.0, 0.0)])?, 1);
        let percents = |level, riders| -> Vec<f64> {
            let temper = Temper::Mixed;
            let plan = Preset { level, temper }.plan(riders, &laps, 1);
            assert!(plan.bots.iter().all(|bot| bot.mass_kg.is_none()));
            let level = |bot: &BotPlan| match bot.level {
                Level::PercentRiderFtp(percent) => percent,
                Level::WattsPerKg(_) => f64::NAN,
            };
            plan.bots.iter().map(level).collect()
        };
        assert_eq!(percents(FieldLevel::Even, 4), [105.0, 100.0, 95.0, 90.0]);
        assert_eq!(percents(FieldLevel::Easier, 2), [95.0, 75.0]);
        assert_eq!(percents(FieldLevel::Harder, 1), [108.0]);
        Ok(())
    }

    #[test]
    fn the_styles_are_as_many_as_the_table_says() {
        for temper in Temper::ALL {
            let mood = temper.mood();
            assert_eq!(mood.styles.iter().map(|(_, share)| share).sum::<u32>(), 100);
            let twenty = temper.styles(20);
            for (style, share) in mood.styles {
                let count = twenty.iter().filter(|one| **one == style).count();
                let wanted = f64::from(share) / 100.0 * 20.0;
                assert!((count as f64 - wanted).abs() <= 1.0, "{temper:?} {style:?}");
            }
            // One more changes nobody.
            for count in 1..20 {
                assert_eq!(temper.styles(count), twenty[..count]);
            }
        }
        assert_eq!(Temper::Lively.styles(1), [Style::Attacker]);
    }

    #[test]
    fn attacks_come_at_climbs_and_late() -> TestResult {
        let road = course(&[(3000.0, 0.0), (1000.0, 6.0), (4000.0, -1.5)])?;
        let laps = Laps::new(&road.repeating(), 6);
        let lively = Preset {
            level: FieldLevel::Even,
            temper: Temper::Lively,
        };
        let mut seen = Vec::new();
        for seed in 0..50 {
            let plan = lively.plan(12, &laps, seed);
            let attacks: Vec<_> = plan
                .bots
                .iter()
                .flat_map(|bot| {
                    bot.orders
                        .iter()
                        .map(move |Order::Attack(a)| (bot, a.start))
                })
                .collect();
            type Planned<'a> = Vec<(&'a BotPlan, AttackStart)>;
            let (uphill, late): (Planned<'_>, Planned<'_>) = attacks
                .into_iter()
                .partition(|(_, start)| matches!(start, AttackStart::Climb(_)));
            assert_eq!((uphill.len(), late.len()), (2, 2));
            assert_ne!(uphill[0].1, uphill[1].1);
            assert!(uphill.iter().all(|(bot, _)| bot.style == Style::Climber));
            for (bot, start) in late {
                assert_eq!(bot.style, Style::Attacker);
                assert!(laps.place(start)? >= 32_000.0 - 1e-6);
            }
            let starts = starts(&plan, &laps)?;
            assert!(!seen.contains(&starts), "seed {seed} is one that was there");
            seen.push(starts);
            // The riders are those of any other seed.
            let who = |plan: &RacePlan| -> Vec<_> {
                let bots = plan.bots.iter();
                bots.map(|bot| (bot.name.clone(), bot.style)).collect()
            };
            assert_eq!(who(&plan), who(&lively.plan(12, &laps, 0)));
            assert_eq!(plan, lively.plan(12, &laps, seed));
        }
        Ok(())
    }

    #[test]
    fn whoever_comes_later_has_a_name_of_his_own() {
        for preset in all() {
            let riders = preset.riders(3);
            let mut names: Vec<&str> = riders.iter().map(|rider| rider.name).collect();
            names.remove(1);
            while let Some(one) = preset.another(&names) {
                assert!(!names.contains(&one.name) && NAMES.contains(&one.name));
                names.push(one.name);
            }
            assert_eq!(names.len(), MOST_BOTS as usize);
        }
    }

    #[test]
    fn a_planned_attack_is_one_that_its_legs_give() -> TestResult {
        for style in Style::ALL {
            let planned = attack(style, AttackStart::Climb(1));
            planned.validate()?;
            let length = core::time::Duration::from_secs(planned.duration_s.into());
            let most = style.traits().legs(100.0, 70.0).most(length);
            assert!(most >= planned.strength_percent_own_ftp, "{style:?}");
        }
        Ok(())
    }
}
