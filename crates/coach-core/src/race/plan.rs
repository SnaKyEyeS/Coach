//! A race as it is written down, by the rider or by a coach.
//!
//! ```json
//! {
//!   "name": "Two laps of the hills",
//!   "seed": 7,
//!   "laps": 2,
//!   "bots": [
//!     {
//!       "name": "Anna",
//!       "level": {"w_per_kg": 4.1},
//!       "mass_kg": 55,
//!       "style": "climber",
//!       "orders": [
//!         {"attack": {"start": {"climb": 3}, "strength_percent_own_ftp": 150, "duration_s": 60}}
//!       ]
//!     }
//!   ],
//!   "groups": [
//!     {
//!       "name": "Bunch",
//!       "count": 8,
//!       "level": {"percent_rider_ftp": {"from": 90, "to": 105}},
//!       "style": "steady"
//!     }
//!   ]
//! }
//! ```
//!
//! | Field | Meaning |
//! |---|---|
//! | `name` | Required |
//! | `seed` | Required: the same race with the same seed has the same bots do the same |
//! | `laps` | Of a course that repeats; 1 if left out |
//! | `neutral_m` | Metres that the field rolls out behind a lead car before the race begins; none if left out |
//! | `bots`, `groups` | Bots one by one, and several alike. 1 to 20 in all |
//! | `level` | The bot's FTP: `w_per_kg` of its own mass, or `percent_rider_ftp`, so many percent of the watts of the rider's. In a group `from` the weakest `to` the strongest, spread evenly |
//! | `mass_kg` | Body mass; that of the rider if left out |
//! | `style` | `steady`, `climber`, `sprinter`, `attacker` or `wheel_sucker` |
//! | `orders` | Optional: what a bot has to do and when. All of a group have the same |
//! | `attack` | So hard, in percent of the bot's own FTP, for so long. The `start` is a `distance_m` from the start of the race, `before_finish_m`, or the foot of a `climb`: 1 is the first of the race, and those of every lap count |
//!
//! A field that is not in this table is an error. What does not depend on the rider or
//! the course is checked on reading; [`RacePlan::resolve`] checks the rest.

use core::ops::RangeInclusive;
use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use super::roll_out::LONGEST_M;
use crate::problem::{Problems, Report, Validate};

/// Most bots in one race.
pub const MOST_BOTS: u32 = 20;

/// What a bot's FTP may be, in percent of the rider's.
pub const RIDER_FTP_PERCENT: RangeInclusive<f64> = 30.0..=200.0;
/// What its body mass may be, in kg.
pub const MASS_KG: RangeInclusive<f64> = 30.0..=200.0;
/// How hard an attack may be, in percent of the bot's own FTP.
pub const STRENGTH_PERCENT: RangeInclusive<f64> = 100.0..=600.0;
/// How long it may last, in seconds.
pub const DURATION_S: RangeInclusive<u32> = 5..=3600;

/// Longest name, in characters.
const LONGEST_NAME: usize = 100;
/// Most laps of a written race; a rider can choose fewer, see
/// [`presets::MOST_LAPS`](super::presets::MOST_LAPS).
const MOST_WRITTEN_LAPS: u32 = 100;
/// Most orders for one bot.
const MOST_ORDERS: usize = 50;
/// The longest that a distance may be, in metres: as long as a course may be.
const LONGEST: f64 = 5_000_000.0;

/// A race against bots.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RacePlan {
    /// Its name.
    pub name: String,
    /// Where everything that is left to chance comes from.
    pub seed: u32,
    /// How often the course is ridden.
    #[serde(default = "one")]
    pub laps: u32,
    /// How many metres the field rolls out behind a lead car before the race begins.
    #[serde(default, skip_serializing_if = "is_none")]
    pub neutral_m: u32,
    /// Bots one by one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub bots: Vec<BotPlan>,
    /// Bots by the group.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub groups: Vec<GroupPlan>,
}

fn one() -> u32 {
    1
}

#[expect(clippy::trivially_copy_pass_by_ref, reason = "serde asks so")]
fn is_none(metres: &u32) -> bool {
    *metres == 0
}

/// One bot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BotPlan {
    /// What it is called.
    pub name: String,
    /// How strong it is.
    pub level: Level,
    /// Body mass in kg. Default: that of the rider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f64>,
    /// How it rides.
    pub style: Style,
    /// What it has to do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Order>,
}

/// Several bots that differ in their level only.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct GroupPlan {
    /// What they are called, each with its number after it.
    pub name: String,
    /// How many they are.
    pub count: u32,
    /// How strong they are.
    pub level: Level<Spread>,
    /// Body mass in kg of each. Default: that of the rider.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mass_kg: Option<f64>,
    /// How they ride.
    pub style: Style,
    /// What each of them has to do.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub orders: Vec<Order>,
}

/// How strong a bot is, told as its FTP.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum Level<T = f64> {
    /// In watts per kg of its own mass.
    #[serde(rename = "w_per_kg")]
    WattsPerKg(T),
    /// In percent of the watts of the rider's FTP.
    #[serde(rename = "percent_rider_ftp")]
    PercentRiderFtp(T),
}

/// Values spread evenly over a group.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spread {
    /// The lowest.
    pub from: f64,
    /// The highest.
    pub to: f64,
}

/// How a bot rides.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Evenly, taking its turn in the wind.
    Steady,
    /// Waits for the climbs.
    Climber,
    /// Waits for the finish.
    Sprinter,
    /// Tries to get away.
    Attacker,
    /// Stays behind others.
    WheelSucker,
}

impl Style {
    /// Every one.
    pub const ALL: [Self; 5] = [
        Self::Steady,
        Self::Climber,
        Self::Sprinter,
        Self::Attacker,
        Self::WheelSucker,
    ];

    /// Its name on the screen.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Steady => "Steady",
            Self::Climber => "Climber",
            Self::Sprinter => "Sprinter",
            Self::Attacker => "Attacker",
            Self::WheelSucker => "Wheel sucker",
        }
    }
}

/// Something a bot has to do.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Order {
    /// Ride away from the others.
    Attack(Attack),
}

/// An attack.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Attack {
    /// Where it starts.
    pub start: AttackStart,
    /// How hard it is, in percent of the bot's own FTP.
    pub strength_percent_own_ftp: f64,
    /// How long it lasts, in seconds.
    pub duration_s: u32,
}

/// Where an attack starts.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AttackStart {
    /// So many metres from the beginning of the course, every lap counted. Whoever starts
    /// further along attacks at once.
    DistanceM(f64),
    /// So many metres before the finish.
    BeforeFinishM(f64),
    /// At the foot of this climb: 1 is the first of the race, and those of every lap
    /// count.
    Climb(u32),
}

impl RacePlan {
    /// Reads and checks a race written in the format of [this module](self).
    ///
    /// # Errors
    /// What is wrong with it.
    pub fn from_json(json: &str) -> Result<Self, Problems> {
        crate::problem::from_json(json)
    }
}

impl<T> Level<T> {
    /// Its value, the name of that in JSON, and the lowest and highest it may be.
    fn parts(&self) -> (&T, &'static str, f64, f64) {
        match self {
            Self::WattsPerKg(value) => (value, "w_per_kg", 1.0, 8.0),
            Self::PercentRiderFtp(value) => (
                value,
                "percent_rider_ftp",
                *RIDER_FTP_PERCENT.start(),
                *RIDER_FTP_PERCENT.end(),
            ),
        }
    }
}

impl Validate for Level {
    fn check(&self, report: &mut Report) {
        let (value, name, low, high) = self.parts();
        report.within(name, *value, low, high);
    }
}

impl Validate for Level<Spread> {
    fn check(&self, report: &mut Report) {
        let (spread, name, low, high) = self.parts();
        report.field(name, |report| {
            report.within("from", spread.from, low, high);
            report.within("to", spread.to, low, high);
            report.ensure(
                spread.from <= spread.to,
                "to",
                format!("must not be below from, which is {}", spread.from),
            );
        });
    }
}

impl Validate for Order {
    fn check(&self, report: &mut Report) {
        match self {
            Self::Attack(attack) => report.field("attack", |report| attack.check(report)),
        }
    }
}

impl Validate for Attack {
    fn check(&self, report: &mut Report) {
        report.field("start", |report| match self.start {
            AttackStart::DistanceM(metres) => report.within("distance_m", metres, 0.0, LONGEST),
            AttackStart::BeforeFinishM(metres) => {
                report.within("before_finish_m", metres, 0.0, LONGEST);
            }
            AttackStart::Climb(number) => {
                report.ensure(number > 0, "climb", "must be at least 1, the first climb");
            }
        });
        let strength = self.strength_percent_own_ftp;
        let (low, high) = STRENGTH_PERCENT.into_inner();
        report.within("strength_percent_own_ftp", strength, low, high);
        let (low, high) = DURATION_S.into_inner();
        report.within(
            "duration_s",
            self.duration_s.into(),
            low.into(),
            high.into(),
        );
    }
}

/// Checks what a bot and a group have in common.
fn check_mass_and_orders(mass_kg: Option<f64>, orders: &[Order], report: &mut Report) {
    if let Some(kg) = mass_kg {
        report.within("mass_kg", kg, *MASS_KG.start(), *MASS_KG.end());
    }
    report.ensure(
        orders.len() <= MOST_ORDERS,
        "orders",
        format!("must be at most {MOST_ORDERS}, not {}", orders.len()),
    );
    report.field("orders", |report| {
        for (index, order) in orders.iter().enumerate() {
            report.item(index, |report| order.check(report));
        }
    });
}

impl Validate for RacePlan {
    fn check(&self, report: &mut Report) {
        report.title("name", &self.name, LONGEST_NAME);
        report.within("laps", self.laps.into(), 1.0, MOST_WRITTEN_LAPS.into());
        report.within("neutral_m", self.neutral_m.into(), 0.0, LONGEST_M);

        let in_groups: u64 = self.groups.iter().map(|group| u64::from(group.count)).sum();
        let count = in_groups + self.bots.len() as u64;
        report.ensure(
            (1..=u64::from(MOST_BOTS)).contains(&count),
            "bots",
            format!("must be 1 to {MOST_BOTS} with those of the groups, not {count}"),
        );

        let mut names = BTreeSet::new();
        let mut check_name = |name: &str, report: &mut Report| {
            report.title("name", name, LONGEST_NAME);
            let is_new = names.insert(name.trim().to_lowercase());
            report.ensure(is_new, "name", format!("\"{name}\" is there twice"));
        };
        report.field("bots", |report| {
            for (index, bot) in self.bots.iter().enumerate() {
                report.item(index, |report| {
                    check_name(&bot.name, report);
                    report.field("level", |report| bot.level.check(report));
                    check_mass_and_orders(bot.mass_kg, &bot.orders, report);
                });
            }
        });
        report.field("groups", |report| {
            for (index, group) in self.groups.iter().enumerate() {
                report.item(index, |report| {
                    check_name(&group.name, report);
                    report.within("count", group.count.into(), 1.0, MOST_BOTS.into());
                    report.field("level", |report| group.level.check(report));
                    check_mass_and_orders(group.mass_kg, &group.orders, report);
                });
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    fn plan() -> Value {
        json!({
            "name": "Test",
            "seed": 7,
            "laps": 2,
            "bots": [{
                "name": "Anna",
                "level": {"w_per_kg": 4.1},
                "mass_kg": 55.5,
                "style": "wheel_sucker",
                "orders": [
                    {"attack": {
                        "start": {"climb": 3},
                        "strength_percent_own_ftp": 150,
                        "duration_s": 60
                    }}
                ]
            }],
            "groups": [{
                "name": "Bunch",
                "count": 8,
                "level": {"percent_rider_ftp": {"from": 90, "to": 105}},
                "style": "steady"
            }]
        })
    }

    /// What is said of the plan with the value at `pointer` replaced.
    fn problem_with(pointer: &str, value: Value) -> String {
        let mut plan = plan();
        if let Some(place) = plan.pointer_mut(pointer) {
            *place = value;
        }
        RacePlan::from_json(&plan.to_string())
            .err()
            .map(|problems| problems.to_string())
            .unwrap_or_default()
    }

    #[test]
    fn what_is_written_is_read_back() -> Result<(), Box<dyn core::error::Error>> {
        let read = RacePlan::from_json(&plan().to_string())?;
        assert_eq!(read.bots[0].style, Style::WheelSucker);
        assert_eq!(read.groups[0].mass_kg, None);
        let written = serde_json::to_string(&read)?;
        assert_eq!(RacePlan::from_json(&written)?, read);
        Ok(())
    }

    #[test]
    fn what_may_be_left_out() -> Result<(), Problems> {
        let read = RacePlan::from_json(
            r#"{"name": "Duel", "seed": 1, "bots": [
                {"name": "Ben", "level": {"percent_rider_ftp": 100}, "style": "steady"}
            ]}"#,
        )?;
        assert_eq!((read.laps, read.neutral_m), (1, 0));
        assert_eq!((read.bots[0].mass_kg, read.bots[0].orders.len()), (None, 0));
        Ok(())
    }

    #[test]
    fn mistakes_are_told_with_their_place() {
        let attack = "/bots/0/orders/0/attack";
        let cases = [
            ("/name", json!(" "), "name: must not be empty"),
            ("/laps", json!(0), "laps: must be from 1 to 100, not 0"),
            (
                "/groups/0/count",
                json!(20),
                "bots: must be 1 to 20 with those of the groups, not 21",
            ),
            (
                "/groups/0/name",
                json!("anna"),
                "groups[0].name: \"anna\" is there twice",
            ),
            (
                "/bots/0/level",
                json!({"w_per_kg": 12}),
                "bots[0].level.w_per_kg: must be from 1 to 8, not 12",
            ),
            (
                "/groups/0/level/percent_rider_ftp/to",
                json!(80),
                "groups[0].level.percent_rider_ftp.to: must not be below from, which is 90",
            ),
            (
                "/bots/0/mass_kg",
                json!(3),
                "bots[0].mass_kg: must be from 30 to 200, not 3",
            ),
            (
                &format!("{attack}/start"),
                json!({"climb": 0}),
                "bots[0].orders[0].attack.start.climb: must be at least 1, the first climb",
            ),
            (
                &format!("{attack}/start"),
                json!({"before_finish_m": -5}),
                "bots[0].orders[0].attack.start.before_finish_m: must be from 0 to 5000000, not -5",
            ),
            (
                &format!("{attack}/strength_percent_own_ftp"),
                json!(90),
                "bots[0].orders[0].attack.strength_percent_own_ftp: must be from 100 to 600, not 90",
            ),
            (
                &format!("{attack}/duration_s"),
                json!(1),
                "bots[0].orders[0].attack.duration_s: must be from 5 to 3600, not 1",
            ),
        ];
        for (pointer, value, message) in cases {
            assert_eq!(problem_with(pointer, value), message);
        }
        // All at once, and nobody to race against.
        assert_eq!(
            RacePlan::from_json(r#"{"name": "", "seed": 1}"#).map_err(|p| p.to_string()),
            Err(
                "name: must not be empty; bots: must be 1 to 20 with those of the groups, not 0"
                    .to_owned()
            )
        );
    }

    #[test]
    fn what_is_not_known_is_refused() {
        for (pointer, value, part) in [
            (
                "/bots/0/style",
                json!("lazy"),
                "bots[0].style: unknown variant `lazy`",
            ),
            (
                "/bots/0/level",
                json!({"watts": 200}),
                "unknown variant `watts`",
            ),
            (
                "/bots/0/orders/0",
                json!({"sleep": {}}),
                "unknown variant `sleep`",
            ),
            (
                "/bots/0/orders/0/attack/start",
                json!({"km": 12}),
                "unknown variant `km`",
            ),
            (
                "/groups/0",
                json!({"name": "Bunch", "cout": 8}),
                "groups[0].cout: unknown field `cout`",
            ),
            ("/seed", json!(-1), "seed: "),
        ] {
            let problem = problem_with(pointer, value);
            assert!(problem.contains(part), "{problem}");
        }
    }
}
