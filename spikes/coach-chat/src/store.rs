//! Toy in-memory store: invented sample data only.

use std::sync::{Arc, Mutex, MutexGuard};

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};

pub const TODAY: &str = "2026-12-23 (Wednesday)";

#[derive(Debug, Clone, Serialize)]
pub struct Profile {
    pub ftp_w: u16,
    pub weight_kg: f32,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Step {
    /// Duration in seconds (30 to 14400).
    pub duration_s: u32,
    /// Target power in percent of FTP (30 to 150).
    pub ftp_percent: u16,
}

#[derive(Debug, Clone, Serialize, Deserialize, JsonSchema)]
pub struct Workout {
    pub name: String,
    pub steps: Vec<Step>,
}

impl Workout {
    pub fn minutes(&self) -> u32 {
        self.steps.iter().map(|s| s.duration_s).sum::<u32>() / 60
    }

    fn validate(&self) -> Result<(), String> {
        if self.name.trim().is_empty() {
            return Err("name is empty".into());
        }
        if self.steps.is_empty() || self.steps.len() > 200 {
            return Err("a workout needs 1 to 200 steps".into());
        }
        for (i, s) in self.steps.iter().enumerate() {
            if !(30..=14_400).contains(&s.duration_s) {
                return Err(format!("step {i}: duration_s {} outside 30..=14400", s.duration_s));
            }
            if !(30..=150).contains(&s.ftp_percent) {
                return Err(format!("step {i}: ftp_percent {} outside 30..=150", s.ftp_percent));
            }
        }
        if self.minutes() > 360 {
            return Err("longer than 6 hours".into());
        }
        Ok(())
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct Planned {
    pub id: u32,
    /// ISO date.
    pub date: String,
    pub workout: Workout,
}

/// A validated-on-demand modification; nothing changes until `apply`.
#[derive(Debug, Clone)]
pub enum Change {
    Move { id: u32, to: String },
    Create { date: String, workout: Workout },
}

#[derive(Debug)]
pub struct Data {
    pub profile: Profile,
    pub sessions: Vec<Planned>,
    /// Bumped on every applied change.
    pub revision: u64,
}

#[derive(Clone)]
pub struct Store(Arc<Mutex<Data>>);

fn check_date(d: &str) -> Result<(), String> {
    let b = d.as_bytes();
    let digits = |r: std::ops::Range<usize>| d.get(r).and_then(|x| x.parse::<u32>().ok());
    let ok = b.len() == 10
        && b[4] == b'-'
        && b[7] == b'-'
        && digits(0..4).is_some()
        && digits(5..7).is_some_and(|m| (1..=12).contains(&m))
        && digits(8..10).is_some_and(|d| (1..=31).contains(&d));
    if ok { Ok(()) } else { Err(format!("'{d}' is not a YYYY-MM-DD date")) }
}

impl Store {
    pub fn sample() -> Self {
        let step = |min: u32, pct: u16| Step { duration_s: min * 60, ftp_percent: pct };
        let planned = |id, date: &str, name: &str, steps| Planned {
            id,
            date: date.into(),
            workout: Workout { name: name.into(), steps },
        };
        Store(Arc::new(Mutex::new(Data {
            profile: Profile { ftp_w: 250, weight_kg: 72.0 },
            sessions: vec![
                planned(1, "2026-12-22", "Endurance", vec![step(60, 65)]),
                planned(2, "2026-12-23", "Sweet spot 3x12", vec![step(15, 60), step(36, 90), step(10, 55)]),
                planned(3, "2026-12-25", "Over-unders", vec![step(15, 60), step(30, 97), step(10, 55)]),
                planned(4, "2026-12-27", "Long endurance", vec![step(150, 65)]),
            ],
            revision: 0,
        })))
    }

    pub fn lock(&self) -> MutexGuard<'_, Data> {
        self.0.lock().unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Validates a change and describes it for the approval card.
    pub fn describe(&self, change: &Change) -> Result<String, String> {
        let data = self.lock();
        match change {
            Change::Move { id, to } => {
                check_date(to)?;
                let s = data.sessions.iter().find(|s| s.id == *id).ok_or(format!("no session {id}"))?;
                Ok(format!("Move '{}' from {} to {to}", s.workout.name, s.date))
            }
            Change::Create { date, workout } => {
                check_date(date)?;
                workout.validate()?;
                Ok(format!("Create '{}' ({} min) on {date}", workout.name, workout.minutes()))
            }
        }
    }

    pub fn apply(&self, change: Change) -> Result<String, String> {
        let done = self.describe(&change)?;
        let mut data = self.lock();
        match change {
            Change::Move { id, to } => {
                let s = data.sessions.iter_mut().find(|s| s.id == id).ok_or(format!("no session {id}"))?;
                s.date = to;
            }
            Change::Create { date, workout } => {
                let id = data.sessions.iter().map(|s| s.id).max().unwrap_or(0) + 1;
                data.sessions.push(Planned { id, date, workout });
            }
        }
        data.revision += 1;
        Ok(done)
    }

    pub fn summary(&self) -> String {
        let data = self.lock();
        let mut s: Vec<_> = data.sessions.iter().collect();
        s.sort_by(|a, b| a.date.cmp(&b.date));
        let list: Vec<_> = s.iter().map(|p| format!("{}:{}", p.date, p.workout.name)).collect();
        format!("rev {} | {}", data.revision, list.join(", "))
    }
}
