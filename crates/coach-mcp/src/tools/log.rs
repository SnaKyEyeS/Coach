//! The coaching log: the coach's own notebook.

use coach_core::model::{EntityLink, Id, LogEntry, PlannedSession, Ride, Source};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, Day, Done, ToolError, date_schema, object, period};

const ENTRIES: usize = 30;
const MOST_ENTRIES: usize = 100;
/// Longest a note is shown, in characters.
const LONGEST_SHOWN: usize = 2000;

pub(super) fn list_schema() -> Value {
    object(
        json!({
            "from": date_schema("First day."),
            "to": date_schema("Last day."),
            "limit": {"type": "integer", "minimum": 1, "maximum": MOST_ENTRIES},
        }),
        &[],
    )
}

pub(super) fn add_schema() -> Value {
    object(
        json!({
            "text": {"type": "string"},
            "date": date_schema("The day it is about; default today."),
            "ride_id": {"type": "string"},
            "session_id": {"type": "string"},
        }),
        &["text"],
    )
}

pub(super) async fn get_coach_log(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        from: Option<Day>,
        to: Option<Day>,
        limit: Option<usize>,
    }
    let arguments: Arguments = call.arguments()?;
    let today = call.today();
    let (first, last) = period(today, arguments.from, arguments.to, (59, 0), 3660)?;
    let entries = call.app.coach_log(first, last).await?;
    let limit = arguments.limit.unwrap_or(ENTRIES).clamp(1, MOST_ENTRIES);
    let shown: Vec<Value> = entries
        .iter()
        .rev()
        .take(limit)
        .map(|entry| {
            let text: String = entry.data.text.chars().take(LONGEST_SHOWN).collect();
            json!({"date": entry.data.date, "by": entry.source, "text": text})
        })
        .collect();
    Ok(json!({"from": first, "to": last, "total": entries.len(), "entries": shown}).into())
}

pub(super) async fn add_log_entry(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        text: String,
        date: Option<Day>,
        ride_id: Option<Id<Ride>>,
        session_id: Option<Id<PlannedSession>>,
    }
    let arguments: Arguments = call.arguments()?;
    let entry = LogEntry {
        date: arguments.date.map_or_else(|| call.today(), |day| day.0),
        text: arguments.text,
        links: arguments
            .ride_id
            .map(EntityLink::Ride)
            .into_iter()
            .chain(arguments.session_id.map(EntityLink::Session))
            .collect(),
    };
    let date = entry.date;
    call.app.add_log_entry(Source::Coach, entry).await?;
    Ok(json!({"noted_for": date}).into())
}
