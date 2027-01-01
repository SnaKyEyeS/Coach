//! How a ride behaves.

use std::time::Duration;

use coach_core::control::PowerMatchConfig;
use coach_core::engine::EngineConfig;
use coach_core::gears::GearsConfig;
use coach_core::metrics::PowerZones;
use coach_core::physics::{EQUIPMENT_MASS, RidingParameters};
use coach_core::road_load::PlayedShelter;
use coach_core::trainer::TrainerFigures;
use coach_core::units::{GradePercent, Watts};
use coach_devices::device::STALE_AFTER;

/// How a slope, a course or a level of the brake is passed on to the trainer. A
/// workout's power targets have [`PowerMatchConfig`] instead.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResistanceConfig {
    /// Share of a course's gradient that the trainer simulates. Speed always
    /// follows the whole of it. Default 1.
    pub gradient_share: f32,
    /// Steepest climb asked for, also where a recorded course is steeper.
    /// Default 20 %.
    pub max_gradient: GradePercent,
    /// Steepest descent asked for. Default −20 %.
    pub min_gradient: GradePercent,
    /// How fast the gradient may rise, in percent per second. It falls at once.
    /// Default 2.
    pub gradient_rise: f32,
    /// How fast the level of the brake may rise, in percent per second. It falls
    /// at once. Default 10.
    pub level_rise: f32,
    /// What is taken for granted about the trainer, with virtual gears and with real ones.
    pub trainer: TrainerFigures,
}

impl Default for ResistanceConfig {
    fn default() -> Self {
        Self {
            gradient_share: 1.0,
            max_gradient: GradePercent(20.0),
            min_gradient: GradePercent(-20.0),
            gradient_rise: 2.0,
            level_rise: 10.0,
            trainer: TrainerFigures::default(),
        }
    }
}

/// Behaviour of a ride that a user may want to change.
#[derive(Debug, Clone, PartialEq)]
pub struct RideConfig {
    /// The workout engine.
    pub engine: EngineConfig,
    /// The power-match controller. Its command range is narrowed to what the
    /// trainer accepts.
    pub power_match: PowerMatchConfig,
    /// Whether the trainer is corrected so that the power reference reads the
    /// target. Default yes; can be changed while riding.
    pub matching: bool,
    /// Whether pedalling starts the ride. Default yes.
    pub auto_start: bool,
    /// How long the rider must have been seen not pedalling before the timer
    /// stops; `None` never stops it. Default 2 s, on top of the 3 s sensors take
    /// to notice. In a race only once everybody is home, whatever is set here: before that
    /// legs rest on a descent or behind a wheel, and only the rider knows when he wants the
    /// others to wait.
    pub auto_pause: Option<Duration>,
    /// How long the workout goes on without the trainer before it waits for it.
    /// Default 10 s: a reconnection usually takes less.
    pub trainer_grace: Duration,
    /// A power meter silent for this long is lost. Default 5 s.
    pub stale_after: Duration,
    /// How much history snapshots carry. Default 10 min.
    pub history: Duration,
    /// Slopes, courses and levels of the brake.
    pub resistance: ResistanceConfig,
    /// The virtual gears of a ride on a road, and of the free steps of a workout; none
    /// for a trainer whose real gears are shifted. Default none.
    pub gears: Option<GearsConfig>,
    /// A shelter from the wind that is played as if there were riders around, to try what the
    /// trainer makes of it. It is felt, and does not make the simulated bicycle faster.
    /// Default none. A race has riders around, and does without.
    pub shelter: PlayedShelter,
    /// Whether the ride ends where the course does, if the course does not repeat and
    /// there is neither a workout, which ends by itself, nor a race, which only the rider
    /// ends. Default yes (decision 300). If not, it
    /// goes on along a flat road until the rider ends it.
    pub finish_at_course_end: bool,
    /// The simulated bicycle, which gives speed and distance.
    pub riding: RidingParameters,
    /// Body mass of the rider in kg, for the simulated bicycle and the journal.
    /// Unknown, the journal says nothing and `riding` is taken as it is.
    pub weight_kg: Option<f32>,
    /// Mass of the bicycle and of what is worn and carried, in kg: what moves
    /// besides the rider when his mass is known. Default [`EQUIPMENT_MASS`].
    pub equipment_kg: f64,
    /// The rider's power zones, for the time in each. Default: Coggan's.
    pub zones: PowerZones,
    /// The rider's FTP, if it is known. Without it a ride without a workout has no
    /// zones and no load; a workout brings the one it was made with.
    pub ftp: Option<Watts>,
    /// The FTP that the workout's watts were computed from is not the rider's: it stands in
    /// for one that is not known. The orders follow from it, and nothing else does: no
    /// zones, no load, and none in the journal.
    pub is_ftp_assumed: bool,
}

impl Default for RideConfig {
    fn default() -> Self {
        Self {
            engine: EngineConfig::default(),
            power_match: PowerMatchConfig::default(),
            matching: true,
            auto_start: true,
            auto_pause: Some(Duration::from_secs(2)),
            trainer_grace: Duration::from_secs(10),
            stale_after: STALE_AFTER,
            history: Duration::from_secs(600),
            resistance: ResistanceConfig::default(),
            gears: None,
            shelter: PlayedShelter::default(),
            finish_at_course_end: true,
            riding: RidingParameters::default(),
            weight_kg: None,
            equipment_kg: EQUIPMENT_MASS,
            zones: PowerZones::default(),
            ftp: None,
            is_ftp_assumed: false,
        }
    }
}
