//! How a climb comes to the legs, against the road's own way: how soon it is there, and how fast it
//! takes the cadence. A road does not wait, and no trainer should be harsher.

use coach_devices::control::Load;

use crate::judge::{takes, whole};
use crate::scene::{Kind, RIDES_ON_AT_MOST, Rider, Scene, Trainer, USUAL_DEVELOPMENT};
use crate::stage::Seen;

/// Rider and bicycle, and what of his power reaches the road.
const MASS: f64 = 80.0;
const EFFICIENCY: f64 = 0.976;
/// Over so many metres the slope of a road changes.
const CHANGES_OVER: f64 = 20.0;

/// What came of a climb.
#[derive(Debug, Clone, Copy)]
pub struct Climb {
    /// Seconds from its foot until half of what it adds, and nine tenths, are at the legs. None if
    /// not while it was looked at.
    pub half: Option<f64>,
    pub nine_tenths: Option<f64>,
    /// The same on the road.
    pub road_half: f64,
    pub road_nine_tenths: f64,
    /// The cadence after ten seconds, here and on the road, with nobody shifting.
    pub after_ten: (f64, f64),
    /// The most that the cadence falls within a second, against the road's most.
    pub falls: f64,
}

impl core::fmt::Display for Climb {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let seconds = |at: Option<f64>| at.map_or("never".into(), |at| format!("{at:.1}"));
        let (half, most) = (seconds(self.half), seconds(self.nine_tenths));
        let (here, there) = self.after_ten;
        write!(
            f,
            "half after {half} s, nine tenths after {most} (road {:.1}, {:.1}); {here:.0} rpm after \
             10 s (road {there:.0}), falling at most {:.2} times as fast",
            self.road_half, self.road_nine_tenths, self.falls
        )
    }
}

/// A ride into a climb by somebody who gives the same power all the time.
#[must_use]
pub fn into(road: (f32, f32), rider: Rider, trainer: Trainer, kind: Kind) -> Scene {
    Scene {
        rider,
        trainer,
        rides_on: RIDES_ON_AT_MOST,
        ..Scene::quiet(kind, road)
    }
}

/// Speed and cadence of a bicycle that gets to the same place at the same speed of the legs, and
/// how much of the slope it has, every twentieth of a second for so many seconds.
fn on_the_road(scene: &Scene, watts: f64, rpm: f64, metres: f64, seconds: f64) -> Vec<(f64, f64)> {
    const STEP: f64 = 0.05;
    let (from, to) = (f64::from(scene.road.0), f64::from(scene.road.1));
    let (mut speed, mut place) = (rpm / 60.0 * metres, 0.0);
    let mut seen = Vec::new();
    while (seen.len() as f64) * STEP < seconds {
        let share = (place / CHANGES_OVER).min(1.0);
        let slope = (from + (to - from) * share) / 100.0;
        let force = MASS * 9.806_65 * (slope + 0.004) + 0.5 * 0.32 * 1.225 * speed * speed;
        speed += (EFFICIENCY * watts / speed.max(0.5) - force) / (MASS + 1.4) * STEP;
        speed = speed.max(0.0);
        place += speed * STEP;
        seen.push((share, speed / metres * 60.0));
    }
    seen
}

/// Within a second, over a series with a value every twentieth of one.
fn most_lost(cadences: impl Iterator<Item = f64>) -> f64 {
    let cadences: Vec<f64> = cadences.collect();
    let windows = cadences.windows(21);
    windows
        .map(|second| second[0] - second[20])
        .fold(0.0, f64::max)
}

/// Looks at the seconds after its foot.
#[must_use]
pub fn look(scene: &Scene, seen: &Seen) -> Option<Climb> {
    let foot = seen.looks.iter().find(|look| look.at > seen.road_at)?;
    let ride: Vec<_> = seen
        .looks
        .iter()
        .filter(|look| look.at > seen.road_at)
        .collect();
    let metres = foot.gear.map_or(USUAL_DEVELOPMENT, |ratio| ratio * 2.136);
    let long = seen.looks.last()?.at - seen.road_at;
    let road = on_the_road(scene, scene.rider.watts, foot.cadence, metres, long);
    // What the climb adds, at the speed of now: from the load at its foot to all of it.
    let held = |at: f64| {
        let load = seen.loads.iter().rev().find(|(then, ..)| *then <= at);
        load.and_then(|(_, load, _)| *load)
    };
    let before: Option<Load> = held(seen.road_at);
    let there = |share: f64| {
        let is_there = ride.iter().skip(2).find(|look| {
            let [low, now, all] =
                [before, held(look.at), whole(scene, look)].map(|load| takes(load, look.wheel));
            now - low >= share * (all - low)
        });
        is_there.map(|look| look.at - seen.road_at)
    };
    let on_road = |share| road.iter().filter(|(slope, _)| *slope < share).count() as f64 * 0.05;
    let ten = ride.iter().find(|look| look.at > seen.road_at + 10.0)?;
    let trainer_falls = most_lost(ride.iter().take(400).map(|look| look.cadence));
    let road_falls = most_lost(road.iter().take(400).map(|(_, rpm)| *rpm));
    Some(Climb {
        half: there(0.5),
        nine_tenths: there(0.9),
        road_half: on_road(0.5),
        road_nine_tenths: on_road(0.9),
        after_ten: (ten.cadence, road.get(200)?.1),
        falls: trainer_falls / road_falls.max(0.1),
    })
}
