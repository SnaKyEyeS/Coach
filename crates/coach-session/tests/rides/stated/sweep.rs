//! **Whatever is stated, it is no worse than nothing stated**: the same rides, on the same bicycle and trainer,
//! with a statement and without one.

use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

use coach_core::model::TrainerGear;
use coach_devices::transport::sim::Speedometer;
use coach_session::RideCommand::{Pause, Resume};

use super::super::play::{Kind, Trip, judge, play};
use super::super::scene::Do;
use super::super::second::{most_until_the_next, over_hills};
use super::super::{TELLS, press};
use super::{LATE, starts};

/// Teeth in front and behind that somebody may state: what there is, a slip of the pen, and what no bicycle has.
const SAID: [(u8, u8); 9] = [
    (30, 14),
    (34, 14),
    (40, 14),
    (50, 14),
    (52, 14),
    (34, 17),
    (50, 11),
    (20, 60),
    (70, 9),
];
/// And that are there.
const REAL: [(u8, u8); 6] = [(34, 14), (40, 14), (50, 14), (52, 14), (50, 11), (56, 11)];
const WHEELS: [f64; 4] = [62.0, 20.0, 10.0, 5.0];
const METERS: [(&str, Option<Speedometer>); 3] = [("told", TELLS), ("late", LATE), ("none", None)];

fn metres((chainring, sprocket): (u8, u8)) -> f64 {
    TrainerGear {
        chainring,
        sprocket,
    }
    .development()
}

/// What happens in a ride, the bicycle and the trainer apart.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Scene {
    /// Two minutes from a standstill, in a gear for his cadence, a middle one and the hardest.
    Start(f32),
    /// The same with a pause of a minute, in which a light wheel comes to rest: after half a minute, and after
    /// some seconds, in which nothing can have been learned.
    Pause(f32),
    /// Ten minutes of a person over hills.
    Hills(u64),
}

const SCENES: [Scene; 7] = [
    Scene::Start(0.0),
    Scene::Start(4.0),
    Scene::Start(-4.0),
    Scene::Pause(0.0),
    Scene::Pause(4.0),
    Scene::Pause(-4.0),
    Scene::Hills(4),
];

impl Scene {
    fn trips(self, flywheel: f64, real: f64) -> Vec<Trip> {
        match self {
            Self::Start(slope) => starts(slope, flywheel, None, real),
            Self::Pause(slope) => {
                let mut trips = starts(slope, flywheel, None, real);
                for (trip, (at, stays)) in trips.iter_mut().zip([(30.0, 5), (8.0, 9), (8.0, -3)]) {
                    trip.stays = Some(stays);
                    trip.seconds = at + 120.0;
                    trip.acts = vec![
                        (at, press(Pause)),
                        (at, Do::Rest),
                        (at + 60.0, press(Resume)),
                        (at + 60.0, Do::Ride),
                    ];
                }
                trips
            }
            Self::Hills(rides) => (0..rides)
                .map(|seed| {
                    let mut trip = over_hills(seed, Kind::Virtual, flywheel);
                    trip.plant.development = real;
                    trip
                })
                .collect(),
        }
    }
}

/// The worst of some rides: watts that one order brings when it comes and until the next one, watts within a
/// second, and seconds with less than half of the load.
#[derive(Debug, Clone, Copy, Default)]
struct Worst {
    one: f64,
    later: f64,
    second: f64,
    half: f64,
}

impl Worst {
    fn of(trip: &Trip) -> Self {
        let seen = play(trip);
        let verdict = judge(trip, &seen, 0.0);
        Self {
            one: verdict.one.0,
            later: most_until_the_next(&seen).0,
            second: verdict.sec.0,
            half: verdict.half.0,
        }
    }

    fn or(self, other: Self) -> Self {
        Self {
            one: self.one.max(other.one),
            later: self.later.max(other.later),
            second: self.second.max(other.second),
            half: self.half.max(other.half),
        }
    }
}

/// The worst of each of these groups of rides.
fn worst_of_each(groups: &[Vec<Trip>]) -> Vec<Worst> {
    let rides: Vec<(usize, &Trip)> = groups
        .iter()
        .enumerate()
        .flat_map(|(group, trips)| trips.iter().map(move |trip| (group, trip)))
        .collect();
    let next = AtomicUsize::new(0);
    let worst = Mutex::new(vec![Worst::default(); groups.len()]);
    std::thread::scope(|scope| {
        for _ in 0..6 {
            scope.spawn(|| {
                while let Some((group, trip)) = rides.get(next.fetch_add(1, Ordering::Relaxed)) {
                    let this = Worst::of(trip);
                    let mut worst = worst.lock().unwrap();
                    worst[*group] = worst[*group].or(this);
                }
            });
        }
    });
    worst.into_inner().unwrap()
}

/// One bicycle on one trainer in one scene, with a statement, or without one.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Cell {
    meter: &'static str,
    flywheel: f64,
    real: (u8, u8),
    scene: Scene,
    said: Option<(u8, u8)>,
}

impl Cell {
    fn trips(self) -> Vec<Trip> {
        let meter = METERS.iter().find(|(name, _)| *name == self.meter);
        let mut trips = self.scene.trips(self.flywheel, metres(self.real));
        for trip in &mut trips {
            trip.meter = meter.unwrap().1;
            trip.said = self.said.map(metres);
        }
        trips
    }

    /// Watts of one order, and within a second, that nobody would tell from any other ride. The bound means 60 and
    /// 120; the rest is what a wheel gains between two readings. Over hills a light one gains more, and most where
    /// its speed is told late, with nothing stated as well as with anything: two rides of ten minutes are never
    /// the same there, whoever says what.
    fn usual(self) -> (f64, f64) {
        match self.scene {
            Scene::Hills(_) if self.flywheel < 20.0 => (190.0, 300.0),
            Scene::Hills(_) => (90.0, 125.0),
            _ => (75.0, 125.0),
        }
    }
}

/// Plays them all, each beside the same with nothing stated. What is worse for the statement, and all of it as
/// lines to be counted.
fn compare(stated: &[Cell]) -> (Vec<String>, Vec<String>) {
    let mut cells: Vec<Cell> = Vec::new();
    for cell in stated {
        for cell in [
            Cell {
                said: None,
                ..*cell
            },
            *cell,
        ] {
            if !cells.contains(&cell) {
                cells.push(cell);
            }
        }
    }
    let trips: Vec<Vec<Trip>> = cells.iter().map(|cell| cell.trips()).collect();
    let worst = worst_of_each(&trips);
    let without = |cell: &Cell| {
        let same = Cell {
            said: None,
            ..*cell
        };
        worst[cells.iter().position(|cell| *cell == same).unwrap()]
    };
    let (mut lines, mut worse) = (Vec::new(), Vec::new());
    for (cell, with) in cells.iter().zip(&worst) {
        lines.push(line(cell, with));
        let (usual, without) = (cell.usual(), without(cell));
        if with.one > without.one.max(usual.0) + 5.0
            || with.second > without.second.max(usual.1) + 5.0
        {
            worse.push(format!(
                "{}\n  for {}",
                line(cell, with),
                line(cell, &without)
            ));
        }
    }
    (lines, worse)
}

fn line(cell: &Cell, worst: &Worst) -> String {
    let teeth = |(front, rear): (u8, u8)| format!("{front}x{rear}");
    format!(
        "SWEEP;{};{};{};{:?};{};{:.0};{:.0};{:.0};{:.1}",
        cell.meter,
        cell.flywheel,
        teeth(cell.real),
        cell.scene,
        cell.said.map_or("-".to_owned(), teeth),
        worst.one,
        worst.later,
        worst.second,
        worst.half
    )
}

/// Every statement on every bicycle, each three times: once for each way in which a trainer tells its speed or
/// does not, on flywheels and in scenes that take turns. As long as what was stated passed for known one in four
/// was worse for it, by orders of up to 4394 W; after a pause also where the speed is told.
#[test]
fn whatever_is_stated_is_no_worse_than_nothing() {
    let pairs = REAL.iter().flat_map(|real| SAID.map(|said| (*real, said)));
    let cells: Vec<Cell> = pairs
        .enumerate()
        .flat_map(|(n, (real, said))| {
            METERS.iter().enumerate().map(move |(of, (meter, _))| Cell {
                meter,
                flywheel: WHEELS[(n + n / 9 + of) % WHEELS.len()],
                real,
                scene: SCENES[(2 * n + n / 9 + 3 * of) % SCENES.len()],
                said: Some(said),
            })
        })
        .collect();
    let (_, worse) = compare(&cells);
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}

/// A pause some seconds after the start, down a hill, and the hardest gear there is: nothing is known when he goes
/// on, and a light wheel gains some m/s until the next order. As long as that was reckoned with the stated gear it
/// was 181 W within a second, for 71 with nothing stated.
#[test]
fn what_the_legs_gain_is_not_taken_from_the_statement() {
    let cells: Vec<Cell> = METERS
        .iter()
        .flat_map(|(meter, _)| {
            [(10.0, (34, 17)), (20.0, (34, 14))].map(|(flywheel, said)| Cell {
                meter,
                flywheel,
                real: (56, 11),
                scene: Scene::Pause(-4.0),
                said: Some(said),
            })
        })
        .collect();
    let (_, worse) = compare(&cells);
    assert!(worse.is_empty(), "{}", worse.join("\n"));
}

/// Everything against everything: a table of it, with watts of one order when it comes, until the next one, and
/// within a second, and seconds with less than half of the load.
#[test]
#[ignore = "takes a quarter of an hour"]
fn everything_that_can_be_stated() {
    let mut cells = Vec::new();
    for (meter, _) in METERS {
        for flywheel in WHEELS {
            for real in REAL {
                for scene in SCENES {
                    cells.extend(SAID.map(|said| Cell {
                        meter,
                        flywheel,
                        real,
                        scene,
                        said: Some(said),
                    }));
                }
            }
        }
    }
    let (lines, worse) = compare(&cells);
    println!("{}", lines.join("\n"));
    assert!(
        worse.is_empty(),
        "{} are worse:\n{}",
        worse.len(),
        worse.join("\n")
    );
}
