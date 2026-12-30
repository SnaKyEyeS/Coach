//! What a ride looks like at one moment, as plain data for whoever displays it.

use std::sync::Arc;
use std::time::Duration;

use coach_core::control::{FreezeReason, MatchState, Matching};
use coach_core::gears::GearStatus;
use coach_core::metrics::ZONE_COUNT;
use coach_core::race::events::Event;
use coach_core::race::hold::Stance;
use coach_core::race::race::{LeadCarView, RiderView, RollOutView, WheelView};
use coach_core::race::result::Ranked;
use coach_core::units::{Bpm, Celsius, GradePercent, Metres, MetresPerSecond, Rpm, Watts};
use coach_core::workout::{self, CadenceTarget, RepeatPosition, ResolvedTarget};
use coach_devices::control::Load;

use crate::alert::Alert;
use crate::zone::Zone;

/// Whether the ride is advancing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RideState {
    /// Not started: waiting for the rider.
    Ready,
    /// The timer runs.
    Riding,
    /// The timer stands.
    Paused(PauseCause),
    /// Over.
    Finished,
}

/// Why the timer stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PauseCause {
    /// The rider asked. Only the rider ends it.
    Rider,
    /// The rider stopped pedalling. Pedalling ends it.
    NotPedalling,
    /// The trainer is lost. Pedalling ends it once it is back.
    TrainerLost,
    /// No meter tells the rider's power, in a race: the others would ride away from him.
    /// Pedalling ends it once one does.
    PowerLost,
    /// The computer slept. Pedalling ends it once nothing is missing any more.
    Slept(Missing),
}

/// What has not come back after the computer has slept, and has to before pedalling is enough
/// to go on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Missing {
    /// The trainer.
    pub trainer: bool,
    /// Any meter that tells the rider's power, in a race.
    pub power: bool,
}

/// What a step asks for, in watts as planned.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum StepTarget {
    /// ERG, from one power to another; both equal unless it is a ramp.
    Power {
        /// At the start.
        from: f64,
        /// At the end.
        to: f64,
    },
    /// ERG off.
    FreeRide,
}

impl StepTarget {
    /// Mean target over the step; `None` for a free ride.
    #[must_use]
    pub fn mean(self) -> Option<f64> {
        match self {
            Self::Power { from, to } => Some(f64::midpoint(from, to)),
            Self::FreeRide => None,
        }
    }
}

/// One step of the workout.
#[derive(Debug, Clone, PartialEq)]
pub struct Step {
    /// Name shown to the rider.
    pub name: Arc<str>,
    /// Planned length.
    pub duration: Duration,
    /// What the rider has added to it.
    pub added: Duration,
    /// Planned target.
    pub target: StepTarget,
    /// The bounds of a target that is met anywhere between them; `target` has their
    /// middle then.
    pub range: Option<(f64, f64)>,
    /// Where it is in a set, if it is repeated.
    pub set: Option<RepeatPosition>,
    /// Suggested cadence.
    pub cadence: Option<CadenceTarget>,
}

impl Step {
    /// How long it is, with what was added.
    #[must_use]
    pub fn length(&self) -> Duration {
        self.duration + self.added
    }
}

impl From<&workout::Step<ResolvedTarget>> for Step {
    fn from(step: &workout::Step<ResolvedTarget>) -> Self {
        let target = match (step.target.watts_at(0.0), step.target.watts_at(1.0)) {
            (Some(from), Some(to)) => StepTarget::Power { from, to },
            _ => StepTarget::FreeRide,
        };
        let cue = step.cue.as_deref().unwrap_or(match target {
            StepTarget::Power { .. } => "Ride",
            StepTarget::FreeRide => "Free ride",
        });
        // The first step of a repeated block is what the rider counts.
        let name = match step.repeat {
            Some(repeat) if repeat.step == 1 => {
                format!("{cue} {} of {}", repeat.iteration, repeat.iterations)
            }
            _ => cue.to_owned(),
        };
        Self {
            name: name.into(),
            duration: step.duration,
            added: Duration::ZERO,
            target,
            range: match step.target {
                ResolvedTarget::Range { low, high } => Some((low.as_f64(), high.as_f64())),
                _ => None,
            },
            set: step.set,
            cadence: step.cadence,
        }
    }
}

/// Total length of a workout, with what was added to its steps.
#[must_use]
pub fn total_duration(steps: &[Step]) -> Duration {
    steps.iter().map(Step::length).sum()
}

/// Where the ride is inside the workout.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StepPosition {
    /// Index of the current step.
    pub index: usize,
    /// Time spent in it.
    pub elapsed: Duration,
    /// Time left in it.
    pub remaining: Duration,
}

/// State of the link to one device.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LinkState {
    /// Data is arriving.
    Connected,
    /// Setting up the link.
    Connecting,
    /// The link is up, but what the device is needed for does not arrive.
    Silent,
    /// The link dropped; it is being remade.
    Lost,
}

/// One device of the ride.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceStatus {
    /// Its name.
    pub name: Arc<str>,
    /// What it provides in this ride.
    pub role: Arc<str>,
    /// State of the link.
    pub link: LinkState,
    /// Battery charge in percent, when the device reports it.
    pub battery: Option<u8>,
}

/// One point of the recent history, taken once per second of ride time.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct HistorySample {
    /// Ride time of the sample.
    pub at: Duration,
    /// Reference power.
    pub power: Option<Watts>,
    /// Target power at that moment.
    pub target: Option<Watts>,
    /// Heart rate.
    pub heart_rate: Option<Bpm>,
}

/// The power of one second of a workout, by where in the workout it was ridden.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RiddenSecond {
    /// The step.
    pub step: usize,
    /// How far into the step.
    pub at: Duration,
    /// Reference power.
    pub power: Option<Watts>,
}

/// A power meter's current value.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PowerReading {
    /// Which meter, e.g. "Trainer", or what the rider calls it.
    pub source: Arc<str>,
    /// Whether that is the trainer, whatever it is called.
    pub is_trainer: bool,
    /// Latest value, `None` if the meter is silent.
    pub watts: Option<Watts>,
}

/// Where the rider is on the course.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CourseProgress {
    /// Metres climbed so far.
    pub climbed: Metres,
    /// Altitude now.
    pub altitude: Metres,
    /// Gradient now.
    pub gradient: GradePercent,
    /// Laps completed, on a course that repeats.
    pub lap: u32,
    /// Distance along the course in this lap. Before the line of a loop, where a race rolls out, it
    /// is below 0.
    pub distance_in_lap: Metres,
}

/// How far a race is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RaceStage {
    /// The rider has not crossed the line. Before the start, too, and while the race is still
    /// [neutral](RaceStatus::roll_out).
    Racing,
    /// He is over the line, and others are not.
    Finished,
    /// Everybody is, or the ride has been ended.
    Over,
}

/// Riders who ride together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RaceGroup {
    /// How far ahead of the rider it is, in seconds; negative behind him, 0 his own. To the
    /// last of a group ahead, and to the first of one behind. By the clock of who leads the
    /// race: how long he took from the one place to the other.
    pub ahead_s: f64,
    /// How many they are.
    pub size: usize,
    /// Whether the rider is among them.
    pub has_me: bool,
    /// Where the first of them is, in metres from the beginning of the course.
    pub place: Metres,
}

/// A race at one moment. Places are in metres from the beginning of the course, every lap
/// counted.
#[derive(Debug, Clone, PartialEq)]
pub struct RaceStatus {
    /// How far it is.
    pub stage: RaceStage,
    /// The neutral roll-out behind the lead car, while it lasts. Nobody has a place yet, and no gap
    /// counts: what is said of both is where they are on the road.
    pub roll_out: Option<RollOutView>,
    /// The lead car: from the grid on, and after the flag until it is out of sight.
    pub lead_car: Option<LeadCarView>,
    /// The ride time at which the race began, and from which its times count: when the flag
    /// dropped, or 0 without a roll-out. None before.
    pub began: Option<Duration>,
    /// Where it begins, in metres from the beginning of the course: 0, but after a roll-out on a
    /// road that is no loop.
    pub start: Metres,
    /// The lap the rider is in, from 1. The last one also after the finish.
    pub lap: u32,
    /// How many there are.
    pub laps: u32,
    /// Where the rider is on the course: what profile and map go by. It goes on past the
    /// finish; during a roll-out before the line of a loop it is below 0.
    pub place: Metres,
    /// Where it ends.
    pub length: Metres,
    /// How far the rider has to go: in the race, without what is left of the roll-out.
    pub left: Metres,
    /// His place in the race, from 1.
    pub rank: usize,
    /// The share of the air drag that the others save him, and the lead car; a little below 0 level
    /// with one.
    pub shelter: f64,
    /// What he does about the wheel ahead.
    pub stance: Stance,
    /// The wheel that he holds, or is lined up behind, with what it takes to stay there.
    pub wheel: Option<WheelView>,
    /// The groups on the road, the foremost first. Who has finished is in none.
    pub groups: Vec<RaceGroup>,
    /// Everybody, the first of the race first. They stand still when the timer does,
    /// whatever speed they had.
    pub riders: Vec<RiderView>,
    /// All that has happened, in the order of time. It only grows; see
    /// [`events_since`](Self::events_since).
    pub events: Arc<[Event]>,
    /// Who has finished, the first one first.
    pub result: Arc<[Ranked]>,
}

impl RaceStatus {
    /// What has happened since there were so many events.
    #[must_use]
    pub fn events_since(&self, count: usize) -> &[Event] {
        self.events.get(count..).unwrap_or_default()
    }
}

/// What the power-match controller is doing.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ControlStatus {
    /// Whether the trainer is matched to a separate power meter.
    pub matching: Matching,
    /// The controller's state.
    pub state: MatchState,
    /// Watts added to the target.
    pub correction: f64,
    /// Share of the target asked for; below 1 at a slow cadence.
    pub easing: f64,
    /// What the trainer was told to hold; `None` when it is free.
    pub commanded: Option<Watts>,
}

impl ControlStatus {
    /// The state in a few words.
    #[must_use]
    pub fn describe(&self) -> &'static str {
        match self.state {
            MatchState::Idle => "resistance free",
            MatchState::PassThrough => match self.matching {
                Matching::TrainerIsReference => "the trainer is the reference",
                Matching::On | Matching::Off => "matching off",
            },
            MatchState::Tracking => "matched to the power meter",
            MatchState::Frozen(FreezeReason::Settling | FreezeReason::Collecting) => "settling",
            MatchState::Frozen(FreezeReason::LowCadence) => "eased for a slow cadence",
            MatchState::Frozen(FreezeReason::UnsteadyCadence) => "waiting for a steady cadence",
            MatchState::Frozen(FreezeReason::Interrupted) => "waiting for steady pedalling",
            MatchState::Frozen(FreezeReason::TrainerNotFollowing) => {
                "power does not follow the trainer"
            }
            MatchState::Frozen(FreezeReason::ReferenceUnexpected) => {
                "power meter differs, checking"
            }
            MatchState::ReferenceLost => "power meter lost, correction kept",
            MatchState::ReferenceImplausible => "power meter too low, correction kept",
        }
    }
}

/// What the trainer is asked to hold, whatever kind of load it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ResistanceStatus {
    /// What the ride asks for now, whether or not the timer runs; `None` in a
    /// free-ride step of a workout.
    pub aim: Option<Load>,
    /// What the trainer was last told to hold; `None` when it is free.
    pub held: Option<Load>,
}

/// Everything there is to show at one moment.
#[derive(Debug, Clone, PartialEq)]
pub struct RideSnapshot {
    /// Waiting, running, paused or finished.
    pub state: RideState,
    /// Name of the workout, if there is one.
    pub workout_name: Option<Arc<str>>,
    /// The workout's steps; none in a ride without a workout.
    pub steps: Arc<[Step]>,
    /// The current step; `None` once the workout is over, or without one.
    pub step: Option<StepPosition>,
    /// Functional threshold power. `None` if it is not known: there are no zones then.
    pub ftp: Option<Watts>,
    /// The FTP that the workout's watts were computed from, if the rider's is not known.
    /// To draw its shape by; nothing is judged by it.
    pub assumed_ftp: Option<Watts>,
    /// No target goes above this, whatever the intensity.
    pub max_power: Watts,
    /// Intensity applied to every target, in percent (100 = as planned).
    pub intensity_percent: u16,
    /// Time ridden, pauses excluded.
    pub elapsed: Duration,
    /// Time left in the workout; zero without one.
    pub remaining: Duration,
    /// Target power now, intensity applied; shown during a pause too. `None` in
    /// a free ride.
    pub target: Option<Watts>,
    /// The power reference in use.
    pub power: PowerReading,
    /// The other power meter, if there is one.
    pub second_power: Option<PowerReading>,
    /// Reference power averaged over the last 3 s.
    pub power_3s: Option<Watts>,
    /// Reference power averaged over the current step so far.
    pub step_average: Option<Watts>,
    /// Time spent in each of the rider's power zones so far, zone 1 first.
    pub time_in_zones: [Duration; ZONE_COUNT],
    /// Cadence.
    pub cadence: Option<Rpm>,
    /// Heart rate.
    pub heart_rate: Option<Bpm>,
    /// Speed of the simulated bicycle, from the reference power and the gradient.
    /// Zero unless riding; `None` in a ride that goes nowhere.
    pub speed: Option<MetresPerSecond>,
    /// Distance the simulated bicycle has covered. In a race that is not the place on the
    /// course, for the riders line up along it.
    pub distance: Option<Metres>,
    /// Where the rider is on the course, if there is one.
    pub course: Option<CourseProgress>,
    /// The race, if it is one. The same one until something in it has moved.
    pub race: Option<Arc<RaceStatus>>,
    /// Temperature, if a device reports it.
    pub temperature: Option<Celsius>,
    /// The devices of the ride.
    pub devices: Arc<[DeviceStatus]>,
    /// What the trainer is asked to hold; `None` if none is controlled.
    pub resistance: Option<ResistanceStatus>,
    /// The virtual gear. `None` where there are none: in a step with a power target too.
    pub gears: Option<GearStatus>,
    /// What the power matching of a workout is doing; `None` in other rides and
    /// without a trainer.
    pub control: Option<ControlStatus>,
    /// What the rider has to know now, the most important first.
    pub alerts: Arc<[Alert]>,
    /// Recent samples, oldest first.
    pub history: Arc<[HistorySample]>,
    /// The power of the whole workout so far, second by second in the order of the
    /// workout. A skipped part is missing; of one that was gone back to there is what was
    /// ridden last. Empty without a workout.
    pub ridden: Arc<[RiddenSecond]>,
}

impl RideSnapshot {
    /// The current step, `None` once the workout is over.
    #[must_use]
    pub fn current_step(&self) -> Option<&Step> {
        self.steps.get(self.step?.index)
    }

    /// The step after the current one.
    #[must_use]
    pub fn next_step(&self) -> Option<&Step> {
        self.steps.get(self.step?.index + 1)
    }

    /// Position in the workout as it is now, with what was added to its steps; differs
    /// from `elapsed` after a skip.
    #[must_use]
    pub fn position(&self) -> Duration {
        let Some(position) = self.step else {
            return total_duration(&self.steps);
        };
        let done = self.steps.get(..position.index).unwrap_or_default();
        let planned = self.steps.get(position.index).map(Step::length);
        total_duration(done) + position.elapsed.min(planned.unwrap_or_default())
    }

    /// The zone the workout asks for now: steady, unlike the measured power.
    #[must_use]
    pub fn target_zone(&self) -> Option<Zone> {
        let (target, ftp) = self.target.zip(self.ftp)?;
        Some(Zone::of(target.as_f64(), ftp))
    }

    /// The zone being ridden, from the 3 s power; `None` when not pedalling.
    #[must_use]
    pub fn power_zone(&self) -> Option<Zone> {
        self.power_3s
            .filter(|watts| watts.0 > 0)
            .zip(self.ftp)
            .map(|(watts, ftp)| Zone::of(watts.as_f64(), ftp))
    }

    /// Whether quitting now would interrupt a ride.
    #[must_use]
    pub fn is_in_progress(&self) -> bool {
        matches!(self.state, RideState::Riding | RideState::Paused(_))
    }

    /// A planned power with the intensity applied, as the engine computes it.
    #[must_use]
    pub fn at_intensity(&self, planned: f64) -> Watts {
        Watts::rounded(planned * f64::from(self.intensity_percent) / 100.0).min(self.max_power)
    }
}

#[cfg(test)]
mod tests {
    use coach_core::workout::{Limits, Target, Workout, WorkoutError};

    use super::*;

    /// An hour: three intervals of 10 min between a warm-up and a cool-down.
    fn sweet_spot() -> Workout {
        let step = |cue: &str, length: u64, target| {
            workout::Step::new(Duration::from_secs(length * 60), target).with_cue(cue)
        };
        Workout::new("Sweet spot 3 × 10")
            .step(step("Warm-up", 10, Target::percent_ramp(45.0, 70.0)))
            .repeat(
                3,
                &[
                    step("Sweet spot", 10, Target::percent_range(87.0, 92.0)),
                    step("Easy", 5, Target::percent(50.0)),
                ],
            )
            .step(step("Cool-down", 5, Target::percent_ramp(65.0, 45.0)))
    }

    #[test]
    fn steps_are_named_as_the_rider_counts_them() -> Result<(), WorkoutError> {
        let workout = sweet_spot().resolve(Watts(190), &Limits::default())?;
        let steps: Vec<Step> = workout.steps().iter().map(Step::from).collect();
        let names: Vec<&str> = steps.iter().map(|step| &*step.name).collect();
        assert_eq!(
            names,
            [
                "Warm-up",
                "Sweet spot 1 of 3",
                "Easy",
                "Sweet spot 2 of 3",
                "Easy",
                "Sweet spot 3 of 3",
                "Easy",
                "Cool-down"
            ]
        );
        assert_eq!(
            steps[0].target,
            StepTarget::Power {
                from: 86.0,
                to: 133.0
            }
        );
        // The middle of 165 to 175 W: what ERG aims at.
        assert_eq!(steps[1].target.mean(), Some(170.0));
        assert_eq!(total_duration(&steps), Duration::from_secs(3600));
        Ok(())
    }

    #[test]
    fn steps_without_a_cue_still_have_a_name() -> Result<(), WorkoutError> {
        let minute = Duration::from_secs(60);
        let workout = Workout::new("w")
            .step(workout::Step::new(minute, Target::percent(50.0)))
            .step(workout::Step::new(minute, Target::FreeRide))
            .resolve(Watts(190), &Limits::default())?;
        let names: Vec<_> = workout.steps().iter().map(|s| Step::from(s).name).collect();
        assert_eq!(names, ["Ride".into(), "Free ride".into()]);
        Ok(())
    }
}
