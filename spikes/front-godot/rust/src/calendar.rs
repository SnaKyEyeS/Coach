//! What the calendar shows: the plan's sessions and a few invented rides.

use coach_core::model::{PlanFile, WorkoutRef};
use coach_core::workout::{Limits, Workout};
use godot::builtin::{VarArray, VarDictionary, vdict};
use godot::meta::ToGodot;

use crate::sim::{FTP, PLAN, bars};

/// The spike's "today".
const TODAY: &str = "2026-12-24";

fn entry(date: &str, name: &str, workout: &Workout, done: bool) -> VarDictionary {
    let Ok(resolved) = workout.resolve(FTP, &Limits::default()) else {
        return vdict! { "date" => date, "name" => name, "duration_s" => 0.0, "bars" => &VarArray::new(), "done" => done };
    };
    vdict! {
        "date" => date,
        "name" => name,
        "duration_s" => resolved.duration().as_secs_f64(),
        "bars" => &bars(&resolved),
        "done" => done,
    }
}

pub fn entries() -> VarArray {
    let mut out = VarArray::new();
    let Ok(plan) = PlanFile::from_json(PLAN) else {
        return out;
    };
    // Invented rides before today.
    let invented = [
        ("2026-11-24", "E", 31, 134, 121, 40),
        ("2026-12-01", "SS1", 30, 152, 146, 62),
        ("2026-12-04", "E", 28, 136, 123, 41),
        ("2026-12-08", "SS1", 31, 154, 149, 65),
        ("2026-12-10", "E", 26, 137, 124, 43),
        ("2026-12-12", "E+T", 47, 141, 131, 92),
        ("2026-12-15", "SS1", 31, 156, 151, 68),
        ("2026-12-16", "E", 11, 138, 124, 42),
        ("2026-12-17", "E+T", 47, 136, 124, 106),
        ("2026-12-21", "SS1", 33, 150, 148, 66),
        ("2026-12-23", "E", 26, 134, 129, 57),
    ];
    for (date, code, km, hr, np, load) in invented {
        if let Some(workout) = plan.workout(code) {
            let mut e = entry(date, &workout.name, workout, true);
            e.set("km", km);
            e.set("hr", hr);
            e.set("np", np);
            e.set("load", load);
            out.push(&e.to_variant());
        }
    }
    for session in &plan.sessions {
        let date = session.date.to_string();
        if date.as_str() < TODAY {
            continue;
        }
        let workout = match &session.workout {
            Some(WorkoutRef::Code(code)) => plan.workout(code),
            Some(WorkoutRef::Inline(workout)) => Some(workout),
            None => None,
        };
        let e = match workout {
            Some(w) => entry(&date, session.title.as_deref().unwrap_or(&w.name), w, false),
            None => vdict! {
                "date" => date.as_str(),
                "name" => session.title.as_deref().unwrap_or("Ride"),
                "duration_s" => f64::from(session.duration_s.unwrap_or(0)),
                "bars" => &VarArray::new(),
                "done" => false,
            },
        };
        out.push(&e.to_variant());
    }
    out
}
