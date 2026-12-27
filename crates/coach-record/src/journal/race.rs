//! What a journal has of a race: in its first line all that is needed to make the race
//! again, and in its entries what was put into it and what came of it.
//!
//! A rider is a number here: 0 is the person on the trainer, 1 the first bot of
//! [`RaceRecord::bots`], and so on.

use coach_core::course::ORDINARY_ROAD;
use coach_core::physics::RidingParameters;
use coach_core::race::events::{Event, EventKind};
use coach_core::race::hold::Stance;
use coach_core::race::plan::Style;
use coach_core::race::resolve::{ResolvedAttack, ResolvedBot, ResolvedRace, ResolvedRollOut};
use coach_core::race::result::{Ranked, RiderId};
use coach_core::units::MetresPerSecond;
use serde::{Deserialize, Serialize};

/// A race as it was at its start.
///
/// With the course and the power that the [`race_power`](super::Body::RacePower) entries
/// tell of it is ridden again as it was, to the last bit, by the version of the app that
/// recorded it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceRecord {
    /// Where everything that was left to chance comes from.
    pub seed: u32,
    /// Where it ends, in metres from the beginning of the course, every lap counted.
    pub finish_m: f64,
    /// The width of its road, in metres. A journal without it is of a race from before roads
    /// had one, when all were ridden on 6 m.
    #[serde(default = "ordinary_road_m")]
    pub road_width_m: f64,
    /// The neutral metres before the race. None if it began from the standstill.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub roll_out: Option<RollOutRecord>,
    /// To know the course by.
    pub course_digest: u64,
    /// Where the person started, in metres from the beginning of the course; below 0 before the
    /// line of a loop, after which the race begins. His place at any time is this and the distance
    /// he has ridden.
    pub start_m: f64,
    /// The person and his bicycle, as the simulation takes them.
    pub rider: BicycleRecord,
    /// The others.
    pub bots: Vec<RaceBotRecord>,
}

/// The neutral roll-out before a race, behind a lead car.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RollOutRecord {
    /// How long it was.
    pub length_m: f64,
    /// The power that the pace was made for.
    pub power_w: f64,
}

fn ordinary_road_m() -> f64 {
    ORDINARY_ROAD.0
}

/// A rider on his bicycle, as the simulation takes them.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BicycleRecord {
    /// Of everything that moves.
    pub mass_kg: f64,
    /// Coefficient of rolling resistance.
    pub rolling_resistance: f64,
    /// Drag area.
    pub drag_area_m2: f64,
    /// Density of the air.
    pub air_density_kg_m3: f64,
    /// Share of the power that reaches the wheel.
    pub efficiency: f64,
    /// Inertia of the wheels, as a mass.
    pub wheel_mass_kg: f64,
    /// Highest speed.
    pub max_speed_mps: f32,
}

/// A bot.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RaceBotRecord {
    /// What it is called.
    pub name: String,
    /// Its FTP.
    pub ftp_w: f64,
    /// Body mass.
    pub mass_kg: f64,
    /// How it rides, as in a race file.
    pub style: Style,
    /// Its planned attacks, by where they start.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attacks: Vec<RaceAttackRecord>,
}

/// An attack that was planned.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RaceAttackRecord {
    /// Where it starts, in metres from the beginning of the course.
    pub start_m: f64,
    /// Its power.
    pub power_w: f64,
    /// How long it lasts.
    pub duration_s: u32,
}

/// Something that happened in a race.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RaceEventRecord {
    /// When, in seconds of riding since the start of the race: since the flag, after a roll-out.
    pub time_s: f64,
    /// Where the rider was, in metres from the beginning of the course.
    pub place_m: f64,
    /// Who.
    pub rider: usize,
    /// What.
    pub event: RaceEventKind,
    /// His place in the race, for who crossed the line.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rank: Option<usize>,
}

/// What can happen to a rider: [`EventKind`] without the place at the finish.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceEventKind {
    /// He tries to get away.
    Attack,
    /// He is ahead of the bunch.
    Away,
    /// The bunch has him back.
    Caught,
    /// He could not stay with the bunch.
    Dropped,
    /// He is in the bunch again.
    Back,
    /// He crossed the line.
    Finished,
    /// Written by a newer version.
    #[serde(other)]
    Unknown,
}

/// The person among the others at one moment, and the help he has got to hold a wheel.
///
/// The help changes the speed of the simulated bicycle and nothing else: the trainer is
/// never told of it. Without it the speeds of a race cannot be explained by the power.
///
/// Rounded, as nothing is worked out from it. Where he is, is in the `position` that comes
/// with it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RacePlaceRecord {
    /// Whether the race has not begun: the field rolls out behind the lead car. The first entry
    /// without it is that of the race, and the times of a race count from there.
    #[serde(default, skip_serializing_if = "core::ops::Not::not")]
    pub is_neutral: bool,
    /// His place in the race; before it his place on the road, which counts for nothing.
    pub rank: usize,
    /// The share of the air drag that the others save him.
    pub shelter: f64,
    /// What he does about the wheel ahead.
    pub stance: RaceStance,
    /// Whose wheel he holds, or is lined up behind.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub wheel: Option<usize>,
    /// How far ahead that wheel is.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gap_m: Option<f64>,
    /// The work that was added to his since the start.
    pub pushed_j: f64,
    /// What the brakes that he has not got have taken off his motion since the start.
    pub braked_j: f64,
}

/// What the person does about the wheel ahead: [`Stance`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RaceStance {
    /// He rides by himself.
    Free,
    /// He is kept on a wheel.
    Holding,
    /// He goes past.
    Passing,
    /// He lets the others by.
    FallingBack,
    /// Written by a newer version.
    #[serde(other)]
    Unknown,
}

/// How a rider has done.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct RaceRankRecord {
    /// Who.
    pub rider: usize,
    /// His place, from 1.
    pub rank: usize,
    /// His time in seconds of riding since the start of the race, if he has finished.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub time_s: Option<f64>,
    /// Where he was at the end of the ride, in metres from the beginning of the course.
    pub place_m: f64,
}

impl RaceRecord {
    /// Where the race itself began, in metres from the beginning of the course: 0, but after a
    /// roll-out on a road that is no loop, whose first metres it was. On a loop the riders stood
    /// before the line.
    #[must_use]
    pub fn began_at_m(&self) -> f64 {
        let on_the_course = self.roll_out.filter(|_| self.start_m >= 0.0);
        on_the_course.map_or(0.0, |roll_out| roll_out.length_m)
    }
}

impl RaceEventRecord {
    pub(super) fn is_finite(&self) -> bool {
        self.time_s.is_finite() && self.place_m.is_finite()
    }
}

impl RacePlaceRecord {
    pub(super) fn is_finite(&self) -> bool {
        let gap_m = self.gap_m.unwrap_or(0.0);
        [self.shelter, gap_m, self.pushed_j, self.braked_j]
            .iter()
            .all(|value| value.is_finite())
    }
}

impl RaceRankRecord {
    pub(super) fn is_finite(&self) -> bool {
        self.time_s.unwrap_or(0.0).is_finite() && self.place_m.is_finite()
    }
}

// ---- To and from the race itself -------------------------------------------------------

/// The number of a rider.
#[must_use]
pub fn rider_number(rider: RiderId) -> usize {
    match rider {
        RiderId::Human => 0,
        RiderId::Bot(bot) => bot.saturating_add(1),
    }
}

impl From<&ResolvedBot> for RaceBotRecord {
    fn from(bot: &ResolvedBot) -> Self {
        let attacks = bot.attacks.iter().map(|attack| RaceAttackRecord {
            start_m: attack.start_m,
            power_w: attack.power_w,
            duration_s: attack.duration_s,
        });
        Self {
            name: bot.name.clone(),
            ftp_w: bot.ftp_w,
            mass_kg: bot.mass_kg,
            style: bot.style,
            attacks: attacks.collect(),
        }
    }
}

impl From<&RaceRecord> for ResolvedRace {
    fn from(record: &RaceRecord) -> Self {
        let bots = record.bots.iter().map(|bot| ResolvedBot {
            name: bot.name.clone(),
            ftp_w: bot.ftp_w,
            mass_kg: bot.mass_kg,
            style: bot.style,
            attacks: (bot.attacks.iter())
                .map(|attack| ResolvedAttack {
                    start_m: attack.start_m,
                    power_w: attack.power_w,
                    duration_s: attack.duration_s,
                })
                .collect(),
        });
        Self {
            seed: record.seed,
            finish_m: record.finish_m,
            road_width_m: record.road_width_m,
            roll_out: record.roll_out.map(|record| ResolvedRollOut {
                length_m: record.length_m,
                power_w: record.power_w,
            }),
            bots: bots.collect(),
        }
    }
}

impl From<ResolvedRollOut> for RollOutRecord {
    fn from(roll_out: ResolvedRollOut) -> Self {
        Self {
            length_m: roll_out.length_m,
            power_w: roll_out.power_w,
        }
    }
}

impl From<RidingParameters> for BicycleRecord {
    fn from(riding: RidingParameters) -> Self {
        Self {
            mass_kg: riding.mass,
            rolling_resistance: riding.rolling_resistance,
            drag_area_m2: riding.drag_area,
            air_density_kg_m3: riding.air_density,
            efficiency: riding.efficiency,
            wheel_mass_kg: riding.wheel_mass,
            max_speed_mps: riding.max_speed.0,
        }
    }
}

impl From<BicycleRecord> for RidingParameters {
    fn from(record: BicycleRecord) -> Self {
        Self {
            mass: record.mass_kg,
            rolling_resistance: record.rolling_resistance,
            drag_area: record.drag_area_m2,
            air_density: record.air_density_kg_m3,
            efficiency: record.efficiency,
            wheel_mass: record.wheel_mass_kg,
            max_speed: MetresPerSecond(record.max_speed_mps),
        }
    }
}

impl From<&Event> for RaceEventRecord {
    fn from(event: &Event) -> Self {
        let (kind, rank) = match event.kind {
            EventKind::Attack => (RaceEventKind::Attack, None),
            EventKind::Away => (RaceEventKind::Away, None),
            EventKind::Caught => (RaceEventKind::Caught, None),
            EventKind::Dropped => (RaceEventKind::Dropped, None),
            EventKind::Back => (RaceEventKind::Back, None),
            EventKind::Finished(rank) => (RaceEventKind::Finished, Some(rank)),
        };
        Self {
            time_s: event.time_s,
            place_m: event.distance_m,
            rider: rider_number(event.rider),
            event: kind,
            rank,
        }
    }
}

impl From<Stance> for RaceStance {
    fn from(stance: Stance) -> Self {
        match stance {
            Stance::Free => Self::Free,
            Stance::Holding => Self::Holding,
            Stance::Passing => Self::Passing,
            Stance::FallingBack => Self::FallingBack,
        }
    }
}

impl From<&Ranked> for RaceRankRecord {
    fn from(ranked: &Ranked) -> Self {
        Self {
            rider: rider_number(ranked.rider),
            rank: ranked.rank,
            time_s: ranked.time_s,
            place_m: ranked.distance_m,
        }
    }
}
