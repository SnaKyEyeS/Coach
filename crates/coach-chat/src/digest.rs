//! What a new conversation is told first: the rider in brief, so that the coach
//! does not start from nothing, without the whole history.

use std::fmt::Write as _;

use coach_app_core::{App, Result};
use jiff::ToSpan as _;

use crate::context::quoted;

/// Rides told of, the latest.
const RIDES: usize = 5;
/// Days of rides and of the log looked back on.
const RIDES_DAYS: i64 = 28;
const LOG_DAYS: i64 = 60;
const LOG_ENTRIES: usize = 6;
/// Longest note of the log, in characters.
const LOG_LINE: usize = 300;
/// Longest name of a plan, goal, session or ride.
const NAME: usize = 100;

/// A short account of the rider, the plan, the last rides and the coaching log.
///
/// # Errors
/// If the data cannot be read.
pub async fn digest(app: &App) -> Result<String> {
    let calendar = app.calendar().latest();
    let today = calendar.today;
    let mut text = format!("Today is {} {today}.\n", today.strftime("%A"));

    let rider = app.rider().latest();
    text += "\nRider:\n";
    for figure in rider.figures.iter() {
        if let Some(entry) = &figure.current {
            let (value, unit) = coach_app_core::rider::value_text(&entry.value);
            let _ = writeln!(
                text,
                "- {}: {value} {unit} (set {})",
                figure.name, entry.from
            );
        }
    }

    let plan = app.plan().latest();
    for row in plan.plans.iter().filter(|row| row.is_followed) {
        let _ = write!(text, "\nPlan followed: {}", quoted(&row.name, NAME));
        if let Some(goal) = plan.goals.iter().find(|goal| goal.plan == row.id) {
            let name = quoted(&goal.name, NAME);
            let _ = write!(text, ", for {name} on {}", goal.goal_date);
        }
        if let Some(progress) = &row.progress {
            let _ = write!(text, "; week {} of {}", progress.week, progress.of_weeks);
        }
        text += ".\n";
    }
    if let Some(next) = &calendar.next {
        let title = quoted(&next.title, NAME);
        let _ = writeln!(text, "Next session: {} {title}.", next.date);
    }

    let from = today.saturating_sub(RIDES_DAYS.days());
    let rides = app.rides_between(from, today).await?;
    if !rides.is_empty() {
        let _ = writeln!(text, "\nLast rides ({} in {RIDES_DAYS} days):", rides.len());
        for ride in rides.iter().rev().take(RIDES) {
            let numbers = &ride.numbers;
            let _ = write!(text, "- {} {}", ride.date, quoted(&ride.title, NAME));
            if let Some(time) = &numbers.duration {
                let _ = write!(text, ", {}", time.text);
            }
            if let Some(load) = numbers.load {
                let _ = write!(text, ", load {load:.0}");
            }
            text.push('\n');
        }
    }

    let entries = app
        .coach_log(today.saturating_sub(LOG_DAYS.days()), today)
        .await?;
    if !entries.is_empty() {
        text += "\nYour coaching log, latest first:\n";
        for entry in entries.iter().rev().take(LOG_ENTRIES) {
            let note = quoted(&entry.data.text, LOG_LINE);
            let _ = writeln!(text, "- {}: {note}", entry.data.date);
        }
    }

    let pending = app.proposals().latest().pending.len();
    if pending > 0 {
        let _ = writeln!(text, "\nProposals that wait for the rider: {pending}.");
    }
    Ok(text)
}
