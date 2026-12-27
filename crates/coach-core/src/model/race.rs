//! The race that the rider prepared last, with an identifier for each of its riders and their
//! attacks.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::problem::{Report, Validate};
use crate::race::laps::Laps;
use crate::race::plan::{Attack, AttackStart, BotPlan, Level, Order, RacePlan, Style};
use crate::race::presets::{FieldLevel, MOST_LAPS, Preset, PresetRider, Temper, attack};

/// Longest name of a rider, in characters.
pub const LONGEST_BOT_NAME: usize = 40;

/// Characters that have no shape of their own: spaces without a width, marks for the direction
/// of writing, joiners, fillers, selectors of a variant, tags. Within a word or an emoji they
/// have their use.
const UNSEEN: [(char, char); 16] = [
    ('\u{ad}', '\u{ad}'),
    ('\u{34f}', '\u{34f}'),
    ('\u{61c}', '\u{61c}'),
    ('\u{115f}', '\u{1160}'),
    ('\u{17b4}', '\u{17b5}'),
    ('\u{180b}', '\u{180f}'),
    ('\u{200b}', '\u{200f}'),
    ('\u{2028}', '\u{202e}'),
    ('\u{2060}', '\u{206f}'),
    ('\u{2800}', '\u{2800}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{fe00}', '\u{fe0f}'),
    ('\u{feff}', '\u{feff}'),
    ('\u{ffa0}', '\u{ffa0}'),
    ('\u{fff0}', '\u{fffb}'),
    ('\u{e0000}', '\u{e0fff}'),
];

/// Characters that break a line or turn the direction of all that follows: as much a control as
/// those that are called so.
const CONTROLS: [(char, char); 2] = [('\u{2028}', '\u{202e}'), ('\u{2066}', '\u{2069}')];

fn is_among(c: char, ranges: &[(char, char)]) -> bool {
    ranges.iter().any(|(from, to)| (*from..=*to).contains(&c))
}

/// What is seen of a name, to tell two of them apart by: without the characters that have no
/// shape, and in small letters.
#[must_use]
pub fn seen_name(name: &str) -> String {
    let seen: String = name.chars().filter(|c| !is_among(*c, &UNSEEN)).collect();
    seen.trim().to_lowercase()
}

/// Whether a rider can be called so: there is something to be seen, and nothing that controls
/// what stands around it.
#[must_use]
pub fn is_name(name: &str) -> bool {
    let is_control = |c: char| c.is_control() || is_among(c, &CONTROLS);
    !seen_name(name).is_empty() && !name.chars().any(is_control)
}

/// Most attacks that one rider can be given.
pub const MOST_ATTACKS: usize = 5;

/// What a race is called that has no name of its own.
const NAME: &str = "Race";
/// The first race of all.
const FIRST: Preset = Preset {
    level: FieldLevel::Even,
    temper: Temper::Mixed,
};
const FIRST_BOTS: u32 = 11;
const FIRST_LAPS: u32 = 2;
const FIRST_SEED: u32 = 1;

/// How long the neutral roll-out before a race can be, in metres; 0 is none.
pub const NEUTRAL_M: [u32; 5] = [0, 250, 500, 1000, 2000];
/// That of the first race of all.
const FIRST_NEUTRAL_M: u32 = 500;

fn first_neutral_m() -> u32 {
    FIRST_NEUTRAL_M
}

/// The last race, for the next time. It is kept without its course: the same race can be
/// ridden elsewhere.
///
/// # Identifiers
///
/// A rider and an attack keep theirs for as long as they are the same, whatever is changed
/// about them, and nobody else ever has it. Each is made from a number that is given out once.
/// The riders of a preset share one, and are counted with it; as their attacks are made anew
/// for every road, those of theirs also have the road, the laps and the seed in them.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LastRace {
    /// The level and the temper that were chosen last.
    pub preset: Preset,
    /// Whether the riders or their attacks were changed by hand since. If not, they are made
    /// anew from the preset for another course.
    pub is_customized: bool,
    /// Where everything that is left to chance comes from.
    pub seed: u32,
    /// The laps that the rider wants on a course that repeats.
    pub laps: u32,
    /// How many metres the field rolls out behind a lead car before the race: one of
    /// [`NEUTRAL_M`].
    #[serde(default = "first_neutral_m")]
    pub neutral_m: u32,
    /// The last number that was given out for an identifier. It only grows.
    pub last_number: u32,
    /// Who takes part besides the rider.
    pub bots: Vec<KeptBot>,
}

/// A rider of it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeptBot {
    /// What he is known by.
    pub id: String,
    /// What he is called.
    pub name: String,
    /// His FTP, in percent of that of the rider.
    pub level_percent: f64,
    /// Body mass in kg. None: that of the rider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f64>,
    /// How he rides.
    pub style: Style,
    /// What is planned for him.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attacks: Vec<KeptAttack>,
}

/// An attack that is planned.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KeptAttack {
    /// What it is known by.
    pub id: String,
    /// Where, how hard and how long.
    pub attack: Attack,
}

impl KeptBot {
    fn new(id: String, rider: PresetRider) -> Self {
        Self {
            id,
            name: rider.name.to_owned(),
            level_percent: rider.percent,
            mass_kg: None,
            style: rider.style,
            attacks: Vec::new(),
        }
    }
}

impl LastRace {
    /// The first race of all, on this road.
    #[must_use]
    pub fn first(road: Option<&Laps>) -> Self {
        Self {
            preset: FIRST,
            is_customized: false,
            seed: FIRST_SEED,
            laps: FIRST_LAPS,
            neutral_m: FIRST_NEUTRAL_M,
            last_number: 1,
            bots: Vec::new(),
        }
        .remade(FIRST_BOTS, road)
    }

    /// It with so many riders from its preset, and their attacks on this road; without a road
    /// there are none.
    fn remade(self, bots: u32, road: Option<&Laps>) -> Self {
        let number = self.last_number;
        let riders = self.preset.riders(bots).into_iter().zip(1..);
        let mut made: Vec<KeptBot> = riders
            .map(|(rider, index)| KeptBot::new(format!("r{number}-{index}"), rider))
            .collect();
        if let Some(road) = road {
            let plan = self.preset.plan(bots, road, self.seed);
            let digest = road.digest(self.seed);
            let mut index = 0;
            for (bot, planned) in made.iter_mut().zip(plan.bots) {
                for Order::Attack(attack) in planned.orders {
                    index += 1;
                    bot.attacks.push(KeptAttack {
                        id: format!("a{number}-{index}-{digest:x}"),
                        attack,
                    });
                }
            }
        }
        Self {
            is_customized: false,
            bots: made,
            ..self
        }
    }

    /// How many riders there are besides the rider.
    fn count(&self) -> u32 {
        u32::try_from(self.bots.len()).unwrap_or(u32::MAX)
    }

    /// A number that nobody had.
    fn next_number(&mut self) -> u32 {
        self.last_number = self.last_number.saturating_add(1);
        self.last_number
    }

    /// The same race on this road: unless it was changed by hand, its attacks are where they
    /// make sense there. Without a road it is as it was.
    #[must_use]
    pub fn on(self, road: Option<&Laps>) -> Self {
        if self.is_customized || road.is_none() {
            return self;
        }
        let bots = self.count();
        self.remade(bots, road)
    }

    /// Has a preset make so many riders and their attacks in the place of those there are.
    /// If that is what made them, nothing changes.
    pub fn make_anew(&mut self, preset: Preset, bots: u32, road: Option<&Laps>) {
        if !self.is_customized && (self.preset, self.count()) == (preset, bots) {
            return;
        }
        self.next_number();
        self.preset = preset;
        *self = self.clone().remade(bots, road);
    }

    /// Has the same riders race with other events. The attacks of a preset are others then.
    pub fn shuffle(&mut self, road: Option<&Laps>) {
        self.seed = self.seed.wrapping_add(1);
        *self = self.clone().on(road);
    }

    /// Has one more rider take part. False if there are as many as there can be.
    pub fn add_bot(&mut self) -> bool {
        let names: Vec<&str> = self.bots.iter().map(|bot| &*bot.name).collect();
        let Some(rider) = self.preset.another(&names) else {
            return false;
        };
        let id = format!("r{}", self.next_number());
        self.bots.push(KeptBot::new(id, rider));
        true
    }

    /// Plans an attack for this rider, as one of his style makes it. Its identifier; none if
    /// there is no such rider.
    pub fn add_attack(&mut self, bot_id: &str, start: AttackStart) -> Option<String> {
        let index = self.bots.iter().position(|bot| bot.id == bot_id)?;
        let id = format!("a{}", self.next_number());
        let bot = self.bots.get_mut(index)?;
        bot.attacks.push(KeptAttack {
            id: id.clone(),
            attack: attack(bot.style, start),
        });
        Some(id)
    }

    /// It as a race over so many laps, with the attacks for which `is_there` is true.
    #[must_use]
    pub fn plan(&self, laps: u32, is_there: impl Fn(AttackStart) -> bool) -> RacePlan {
        let bots = self.bots.iter().map(|bot| BotPlan {
            name: bot.name.clone(),
            level: Level::PercentRiderFtp(bot.level_percent),
            mass_kg: bot.mass_kg,
            style: bot.style,
            orders: bot
                .attacks
                .iter()
                .filter(|kept| is_there(kept.attack.start))
                .map(|kept| Order::Attack(kept.attack))
                .collect(),
        });
        RacePlan {
            name: NAME.to_owned(),
            seed: self.seed,
            laps,
            neutral_m: self.neutral_m,
            bots: bots.collect(),
            groups: Vec::new(),
        }
    }
}

impl Validate for LastRace {
    fn check(&self, report: &mut Report) {
        self.plan(self.laps, |_| true).check(report);
        report.within("laps", self.laps.into(), 1.0, MOST_LAPS.into());
        let mut known = BTreeSet::new();
        report.field("bots", |report| {
            for (index, bot) in self.bots.iter().enumerate() {
                report.item(index, |report| {
                    report.text("name", &bot.name, LONGEST_BOT_NAME);
                    let is_name = is_name(&bot.name);
                    report.ensure(
                        is_name,
                        "name",
                        "has nothing to be seen, or control characters",
                    );
                    let count = bot.attacks.len();
                    report.ensure(
                        count <= MOST_ATTACKS,
                        "attacks",
                        format!("must be at most {MOST_ATTACKS}, not {count}"),
                    );
                    let attacks = bot.attacks.iter().map(|kept| &kept.id);
                    for id in [&bot.id].into_iter().chain(attacks) {
                        report.ensure(known.insert(id), "id", format!("\"{id}\" is there twice"));
                    }
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::course::{Course, CourseError};
    use crate::units::{GradePercent, Metres};

    type TestResult = Result<(), Box<dyn core::error::Error>>;

    /// A lap with a climb, so long before it.
    fn road(before_m: f64, laps: u32) -> Result<Laps, CourseError> {
        let course = Course::from_gradients(&[
            (Metres(before_m), GradePercent(0.0)),
            (Metres(1000.0), GradePercent(6.0)),
            (Metres(3000.0), GradePercent(-2.0)),
        ])?;
        Ok(Laps::new(&course.repeating(), laps))
    }

    fn ids(race: &LastRace) -> (Vec<String>, Vec<String>) {
        let riders = race.bots.iter().map(|bot| bot.id.clone()).collect();
        let attacks = race.bots.iter().flat_map(|bot| &bot.attacks);
        (riders, attacks.map(|kept| kept.id.clone()).collect())
    }

    fn differ(before: &[String], after: &[String]) -> bool {
        before.iter().all(|id| !after.contains(id))
    }

    #[test]
    fn the_same_race_has_the_same_identifiers_and_another_one_others() -> TestResult {
        let here = road(2000.0, 2)?;
        let race = LastRace::first(Some(&here));
        race.validate()?;
        let (riders, attacks) = ids(&race);
        assert_eq!((riders.len(), attacks.len()), (11, 2));
        assert_eq!(race.clone().on(Some(&here)), race);
        // The same riders elsewhere, on more laps, and with other events: other attacks.
        for there in [road(2010.0, 2)?, road(2000.0, 3)?] {
            let moved = ids(&race.clone().on(Some(&there)));
            assert_eq!(moved.0, riders);
            assert!(differ(&attacks, &moved.1));
        }
        let mut shuffled = race.clone();
        shuffled.shuffle(Some(&here));
        assert_eq!(ids(&shuffled).0, riders);
        assert!(differ(&attacks, &ids(&shuffled).1));
        // Back again they are those of before.
        let there = road(2010.0, 2)?;
        let back = race.clone().on(Some(&there)).on(Some(&here));
        assert_eq!(back, race);

        // Other riders, also if what makes them was there before.
        let preset = |level, temper| Preset { level, temper };
        let mut seen = vec![ids(&race)];
        let mut next = race.clone();
        for (preset, count) in [
            (preset(FieldLevel::Harder, Temper::Mixed), 11),
            (preset(FieldLevel::Harder, Temper::Lively), 11),
            (preset(FieldLevel::Harder, Temper::Lively), 12),
            (race.preset, 11),
        ] {
            next.make_anew(preset, count, Some(&here));
            next.validate()?;
            let now = ids(&next);
            for (riders, attacks) in &seen {
                assert!(differ(riders, &now.0) && differ(attacks, &now.1));
            }
            seen.push(now);
            // Chosen again nothing changes.
            let same = next.clone();
            next.make_anew(preset, count, Some(&here));
            assert_eq!(next, same);
        }
        Ok(())
    }

    #[test]
    fn nobody_gets_the_identifier_of_somebody_who_was_there() -> TestResult {
        let here = road(2000.0, 2)?;
        let mut race = LastRace::first(Some(&here));
        let mut seen: BTreeSet<String> = ids(&race).0.into_iter().collect();
        race.is_customized = true;
        for _ in 0..30 {
            let gone = race.bots.remove(0);
            assert!(race.add_bot());
            let new = race.bots.last().ok_or("nobody")?;
            assert_eq!(new.name, gone.name);
            assert!(seen.insert(new.id.clone()), "{}", new.id);
            race.validate()?;
        }
        let bot = race.bots[0].id.clone();
        for _ in 0..30 {
            let id = race.add_attack(&bot, AttackStart::Climb(1));
            assert!(seen.insert(id.ok_or("no attack")?));
            race.bots[0].attacks.clear();
        }
        assert_eq!(race.add_attack("nobody", AttackStart::Climb(1)), None);
        Ok(())
    }

    #[test]
    fn what_is_kept_can_be_edited() -> TestResult {
        let here = road(2000.0, 2)?;
        let mut race = LastRace::first(Some(&here));
        race.is_customized = true;
        while race.add_bot() {}
        assert_eq!(race.bots.len(), 20);
        let bot = race.bots[0].id.clone();
        while race.bots[0].attacks.len() < MOST_ATTACKS {
            race.add_attack(&bot, AttackStart::BeforeFinishM(900.0));
        }
        race.validate()?;
        let wrong = |change: fn(&mut LastRace)| {
            let mut race = race.clone();
            change(&mut race);
            let problems = race.validate().err();
            problems.map(|problems| problems.to_string())
        };
        assert_eq!(
            wrong(|race| race.laps = 21).as_deref(),
            Some("laps: must be from 1 to 20, not 21")
        );
        assert_eq!(
            wrong(|race| race.bots[1].id = race.bots[0].id.clone()).as_deref(),
            Some("bots[1].id: \"r1-1\" is there twice")
        );
        let race_of = |name: &str| {
            let mut race = race.clone();
            name.clone_into(&mut race.bots[0].name);
            race.validate().map_err(|problems| problems.to_string())
        };
        let wrong_name = "bots[0].name: has nothing to be seen, or control characters";
        for name in [
            "A\nB",
            "\u{200b}",
            "\u{202e}xx",
            "\u{2066}xx",
            "\u{fe0f}\u{200d}",
        ] {
            assert_eq!(race_of(name), Err(wrong_name.to_owned()), "{name:?}");
        }
        let long = "bots[0].name: must have at most 40 characters, not 41";
        assert_eq!(race_of(&"x".repeat(41)), Err(long.to_owned()));
        // Joiners within an emoji and a Persian word, and a selector after a heart.
        let family = "\u{1f468}\u{200d}\u{1f469}\u{200d}\u{1f467}";
        let persian = "\u{645}\u{6cc}\u{200c}\u{62e}\u{648}\u{627}\u{647}\u{645}";
        for name in [
            "Zoë",
            "Анна",
            "安娜",
            "O'Neil",
            family,
            persian,
            "\u{2764}\u{fe0f}",
        ] {
            assert_eq!(race_of(name), Ok(()), "{name:?}");
        }
        assert_eq!(seen_name(" An\u{200b}na "), "anna");
        let many = wrong(|race| {
            let id = race.bots[0].id.clone();
            race.add_attack(&id, AttackStart::Climb(1));
        });
        assert_eq!(
            many.as_deref(),
            Some("bots[0].attacks: must be at most 5, not 6")
        );
        Ok(())
    }
}
