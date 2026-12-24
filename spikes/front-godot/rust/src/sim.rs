//! A simulated ride of the plan's SS1, on top of coach-core.

use std::collections::VecDeque;
use std::time::Duration;

use coach_core::metrics::{PowerZones, ZONE_COUNT};
use coach_core::model::PlanFile;
use coach_core::physics::{RidingParameters, VirtualBike};
use coach_core::units::{GradePercent, Watts};
use coach_core::workout::{Limits, ResolvedTarget, ResolvedWorkout};
use godot::builtin::{VarArray, VarDictionary, vdict};
use godot::meta::ToGodot;

pub const PLAN: &str = include_str!("../../../../examples/plans/ronde-van-vlaanderen.json");
pub const FTP: Watts = Watts(190);
/// Where the demo starts: 7:59 left in the first effort, as in the mock-up.
const START_S: f64 = 721.0;

pub fn resolved() -> Result<ResolvedWorkout, String> {
    let plan = PlanFile::from_json(PLAN).map_err(|e| e.to_string())?;
    plan.workout("SS1")
        .ok_or("no SS1")?
        .resolve(FTP, &Limits::default())
        .map_err(|e| e.to_string())
}

/// The name a rider reads for step `index`.
fn step_name(workout: &ResolvedWorkout, index: usize) -> String {
    let Some(step) = workout.steps().get(index) else {
        return "Finished".into();
    };
    match step.repeat {
        Some(r) if r.step == 1 => format!("Interval {} of {}", r.iteration, r.iterations),
        _ => step.cue.clone().unwrap_or_else(|| "Step".into()),
    }
}

/// One bar of a workout profile: duration, height at both ends in % FTP, zone.
pub fn bars(workout: &ResolvedWorkout) -> VarArray {
    let zones = PowerZones::default();
    let ftp = workout.ftp();
    workout
        .steps()
        .iter()
        .map(|step| {
            let from = step.target.watts_at(0.0).unwrap_or(0.0);
            let to = step.target.watts_at(1.0).unwrap_or(0.0);
            let zone = zones.index_of(f64::midpoint(from, to), ftp) as i64;
            vdict! {
                "s" => step.duration.as_secs_f64(),
                "from" => from / ftp.as_f64() * 100.0,
                "to" => to / ftp.as_f64() * 100.0,
                "zone" => zone,
            }
            .to_variant()
        })
        .collect()
}

pub fn workout_dictionary() -> VarDictionary {
    let Ok(workout) = resolved() else {
        return VarDictionary::new();
    };
    let bounds: VarArray = PowerZones::default()
        .upper_percent()
        .iter()
        .map(|p| ((p / 100.0 * FTP.as_f64()).round() as i64).to_variant())
        .collect();
    vdict! {
        "name" => workout.name(),
        "ftp" => i64::from(FTP.0),
        "total_s" => workout.duration().as_secs_f64(),
        "bars" => &bars(&workout),
        "zone_bounds" => &bounds,
    }
}

pub struct Snapshot {
    step: usize,
    name: String,
    target_percent: i64,
    left_s: f64,
    next_name: String,
    next_s: f64,
    next_watts: i64,
    power: i64,
    target: i64,
    heart: i64,
    heart_zone: i64,
    cadence: i64,
    zone: i64,
    zone_s: [f64; ZONE_COUNT],
    elapsed_s: f64,
    distance_m: f64,
    speed_ms: f64,
}

impl Snapshot {
    pub fn to_dictionary(&self) -> VarDictionary {
        let zone_s: VarArray = self.zone_s.iter().map(|s| s.to_variant()).collect();
        vdict! {
            "step" => self.step as i64,
            "name" => self.name.as_str(),
            "target_percent" => self.target_percent,
            "left_s" => self.left_s,
            "next_name" => self.next_name.as_str(),
            "next_s" => self.next_s,
            "next_watts" => self.next_watts,
            "power" => self.power,
            "target" => self.target,
            "heart" => self.heart,
            "heart_zone" => self.heart_zone,
            "cadence" => self.cadence,
            "zone" => self.zone,
            "zone_s" => &zone_s,
            "elapsed_s" => self.elapsed_s,
            "distance_m" => self.distance_m,
            "speed_ms" => self.speed_ms,
        }
    }
}

pub struct Ride {
    workout: ResolvedWorkout,
    bike: VirtualBike,
    elapsed: f64,
    power: f64,
    heart: f64,
    cadence: f64,
    recent: VecDeque<(f64, f64)>,
    zone_s: [f64; ZONE_COUNT],
}

fn watts(target: ResolvedTarget, progress: f64) -> f64 {
    target.watts_at(progress).unwrap_or(120.0)
}

impl Ride {
    pub fn new() -> Result<Self, String> {
        let mut ride = Self {
            workout: resolved()?,
            bike: VirtualBike::new(RidingParameters::default().with_rider(60.0)),
            elapsed: 0.0,
            power: 90.0,
            heart: 96.0,
            cadence: 88.0,
            recent: VecDeque::new(),
            zone_s: [0.0; ZONE_COUNT],
        };
        while ride.elapsed < START_S {
            ride.advance(Duration::from_secs(1));
        }
        Ok(ride)
    }

    /// Step index, seconds into it.
    fn position(&self) -> (usize, f64) {
        let mut left = self.elapsed;
        for (index, step) in self.workout.steps().iter().enumerate() {
            let length = step.duration.as_secs_f64();
            if left < length {
                return (index, left);
            }
            left -= length;
        }
        (self.workout.steps().len(), 0.0)
    }

    pub fn advance(&mut self, by: Duration) {
        let dt = by.as_secs_f64();
        self.elapsed += dt;
        if self.elapsed >= self.workout.duration().as_secs_f64() {
            self.elapsed = 0.0;
        }
        let (index, into) = self.position();
        let step = &self.workout.steps()[index.min(self.workout.steps().len() - 1)];
        let target = watts(step.target, into / step.duration.as_secs_f64());
        let t = self.elapsed;
        let noise = 3.0 * (t * 1.7).sin() + 2.0 * (t * 0.53).sin() + 1.5 * (t * 4.3).sin();
        self.power += (target - self.power) * (dt / 2.5).min(1.0);
        let power = (self.power + noise).max(0.0);
        self.heart += (88.0 + power * 0.39 - self.heart) * (dt / 45.0).min(1.0);
        self.cadence = 90.0 + 2.5 * (t * 0.31).sin() + (t * 1.1).sin();
        self.recent.push_back((t, power));
        while self.recent.front().is_some_and(|&(at, _)| at < t - 3.0 || at > t) {
            self.recent.pop_front();
        }
        let zone = PowerZones::default().index_of(power, FTP);
        self.zone_s[zone] += dt;
        // A road that rolls, so that speed and climbing move.
        let grade = 3.0 * (self.bike.distance().0 / 180.0).sin();
        self.bike
            .advance(Watts::rounded(power), GradePercent(grade as f32), by);
    }

    pub fn snapshot(&self) -> Snapshot {
        let (index, into) = self.position();
        let steps = self.workout.steps();
        let step = &steps[index.min(steps.len() - 1)];
        let ftp = FTP.as_f64();
        let zones = PowerZones::default();
        let target = watts(step.target, into / step.duration.as_secs_f64());
        let power = self.recent.iter().map(|p| p.1).sum::<f64>() / self.recent.len().max(1) as f64;
        let next = steps.get(index + 1);
        // Heart-rate zones of the rider's intervals.icu profile are not read
        // here: a stand-in from the threshold heart rate (180).
        let heart_zone = [0.81, 0.89, 0.93, 0.99, 1.02, 1.06]
            .iter()
            .position(|&b| self.heart <= b * 180.0)
            .unwrap_or(ZONE_COUNT - 1);
        Snapshot {
            step: index,
            name: step_name(&self.workout, index),
            target_percent: (target / ftp * 100.0).round() as i64,
            left_s: step.duration.as_secs_f64() - into,
            next_name: next.map_or_else(|| "Finish".into(), |_| step_name(&self.workout, index + 1)),
            next_s: next.map_or(0.0, |s| s.duration.as_secs_f64()),
            next_watts: next.map_or(0.0, |s| watts(s.target, 0.0)).round() as i64,
            power: power.round() as i64,
            target: target.round() as i64,
            heart: self.heart.round() as i64,
            heart_zone: heart_zone as i64,
            cadence: self.cadence.round() as i64,
            zone: zones.index_of(power, FTP) as i64,
            zone_s: self.zone_s,
            elapsed_s: self.elapsed,
            distance_m: self.bike.distance().0,
            speed_ms: f64::from(self.bike.speed().0),
        }
    }
}
