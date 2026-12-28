//! What version 10 does to the data that SQL cannot: dates become weeks and days, also
//! inside proposals that are kept.
//!
//! It works on the stored JSON and not on the types of `coach_core::model`: those go on
//! changing, and a migration does not. What it cannot make sense of it leaves as it is, to
//! be told as a row that cannot be read, rather than stop the app from opening.
//!
//! - A plan's week 1 is the Monday of its earliest session or phase (of its goal if it has
//!   neither), and it has as many weeks as reach its last session, phase or goal.
//! - Every entry of the calendar that is of a plan becomes a session of the plan, at the week
//!   and day it was first planned for, with an identifier of its own. The entry stays where
//!   it is, under the identifier it had, and names it.
//! - A plan with a session still to do from today on is followed from week 1, put aside or
//!   not, so that nothing moves on the calendar. The others are not followed.
//! - A proposal that adds or changes a plan is put into the new shape. One that was
//!   carried out on plans cannot be taken back any more.

use std::collections::BTreeMap;

use coach_core::model::{Id, PlanSession};
use jiff::civil::Date;
use jiff::{Span, Timestamp, ToSpan as _};
use rusqlite::Connection;
use serde_json::{Map, Value, json};

use crate::Error;

/// Where the weeks of a plan lie.
#[derive(Debug, Clone, Copy)]
struct Layout {
    /// The Monday of week 1; none for a plan without any date.
    first: Option<Date>,
    weeks: i64,
}

impl Layout {
    /// From the days of the sessions, the phases and the goal's day.
    fn of(sessions: &[Date], phases: &[Value], goal: Option<Date>) -> Self {
        let starts = phases.iter().filter_map(|phase| date(phase, "start"));
        let first = sessions.iter().copied().chain(starts).min().or(goal);
        let first = first.map(monday);
        let ends = phases.iter().filter_map(|phase| date(phase, "end"));
        let last = sessions.iter().copied().chain(ends).chain(goal).max();
        let weeks = first
            .zip(last)
            .map_or(1, |(first, last)| week(first, last).max(1));
        Self { first, weeks }
    }

    /// Puts the phases of a plan by their days into its weeks: in the order of their days,
    /// none sharing a week and none past the plan's last.
    fn phases(self, plan: &mut Value) {
        let phases = plan.get_mut("phases").and_then(Value::as_array_mut);
        let (Some(first), Some(phases)) = (self.first, phases) else {
            return;
        };
        let mut dated = Vec::new();
        let mut undated = Vec::new();
        for phase in std::mem::take(phases) {
            match (date(&phase, "start"), date(&phase, "end")) {
                (Some(start), Some(end)) => dated.push((start, end, phase)),
                _ => undated.push(phase),
            }
        }
        dated.sort_by_key(|&(start, end, _)| (start, end));

        // Forwards: a week that two phases share is the earlier one's, unless the later has
        // no other: then the earlier ends a week sooner.
        let mut placed: Vec<(i64, i64, Value)> = Vec::new();
        for (start, end, phase) in dated {
            let start = week(first, start);
            let end = week(first, end).max(start);
            let (mut from, mut to) = (start, end);
            if let Some((before_from, before_to, _)) = placed.last_mut()
                && *before_to >= start
            {
                if end <= *before_to && start > *before_from {
                    *before_to = start - 1;
                } else {
                    from = *before_to + 1;
                    to = end.max(from);
                }
            }
            placed.push((from, to, phase));
        }

        // Backwards: what was pushed past the plan's last week makes those before it end
        // sooner. One that is left without a week is told with the one after it.
        let mut last_free = self.weeks;
        let mut kept: Vec<Value> = Vec::new();
        for (from, to, mut phase) in placed.into_iter().rev() {
            let to = to.min(last_free);
            if to < 1 {
                if let Some(after) = kept.last_mut() {
                    join(&phase, after);
                }
                continue;
            }
            let from = from.min(to);
            last_free = from - 1;
            if let Some(phase) = phase.as_object_mut() {
                phase.remove("start");
                phase.remove("end");
                phase.insert("first_week".to_owned(), json!(from));
                phase.insert("last_week".to_owned(), json!(to));
            }
            kept.push(phase);
        }
        kept.reverse();
        phases.extend(kept);
        phases.extend(undated);
    }
}

/// Puts the name and the notes of a phase in front of those of the one after it, as far as
/// a name and a note may be long.
fn join(earlier: &Value, later: &mut Value) {
    for (field, between, longest) in [("name", ", ", 200), ("notes", "\n\n", 20_000)] {
        let texts = [earlier, later].map(|phase| phase.get(field).and_then(Value::as_str));
        let texts: Vec<&str> = texts.into_iter().flatten().collect();
        if !texts.is_empty() {
            let joined: String = texts.join(between).chars().take(longest).collect();
            later[field] = json!(joined);
        }
    }
}

fn monday(day: Date) -> Date {
    day.saturating_sub(i64::from(day.weekday().to_monday_zero_offset()).days())
}

/// Which week of those that begin on `first` holds `day`, from 1; 1 for one before.
fn week(first: Date, day: Date) -> i64 {
    let days = first.until(day).map_or(0, |span: Span| span.get_days());
    i64::from(days.div_euclid(7)).max(0) + 1
}

fn weekday(day: Date) -> &'static str {
    const DAYS: [&str; 7] = [
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    DAYS[usize::from(day.weekday().to_monday_zero_offset().unsigned_abs())]
}

fn date(value: &Value, field: &str) -> Option<Date> {
    value.get(field)?.as_str()?.parse().ok()
}

fn goal_day(plan: &Value) -> Option<Date> {
    date(plan.get("goal")?, "date")
}

fn phases_of(plan: &Value) -> &[Value] {
    let phases = plan.get("phases").and_then(Value::as_array);
    phases.map_or(&[], Vec::as_slice)
}

/// A row of a table, as far as this needs it.
struct Row {
    id: String,
    source: String,
    created_ms: i64,
    data: Value,
}

/// The rows of a table whose content is JSON, in the order they were made.
fn rows(connection: &Connection, table: &str) -> Result<Vec<Row>, Error> {
    let sql = format!("SELECT id, source, created_ms, data FROM {table} ORDER BY seq");
    let mut statement = connection.prepare(&sql)?;
    let rows = statement.query_map([], |row| {
        let data: String = row.get(3)?;
        Ok(Row {
            id: row.get(0)?,
            source: row.get(1)?,
            created_ms: row.get(2)?,
            data: serde_json::from_str(&data).unwrap_or_default(),
        })
    })?;
    Ok(rows.collect::<rusqlite::Result<_>>()?)
}

fn write(connection: &Connection, table: &str, id: &str, data: &Value) -> Result<(), Error> {
    let sql = format!("UPDATE {table} SET data = ?2 WHERE id = ?1");
    connection.execute(&sql, (id, data.to_string()))?;
    Ok(())
}

/// The day an entry of the calendar was first planned for.
fn planned_for(session: &Value) -> Option<Date> {
    date(session, "moved_from").or_else(|| date(session, "date"))
}

pub(super) fn run(connection: &Connection, today: Date, now_ms: i64) -> Result<(), Error> {
    let mut of_plan: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    for row in rows(connection, "planned_session")? {
        if let Some(plan) = row.data.get("plan").and_then(Value::as_str) {
            of_plan.entry(plan.to_owned()).or_default().push(row);
        }
    }
    let mut layouts = BTreeMap::new();
    for plan in rows(connection, "plan")? {
        let sessions = of_plan.remove(&plan.id).unwrap_or_default();
        let days: Vec<Date> = sessions
            .iter()
            .filter_map(|row| planned_for(&row.data))
            .collect();
        let mut data = plan.data;
        let layout = Layout::of(&days, phases_of(&data), goal_day(&data));
        layout.phases(&mut data);
        let is_to_come = sessions.iter().any(|row| {
            let status = row.data.get("status").and_then(Value::as_str);
            status.is_none_or(|status| status == "planned")
                && date(&row.data, "date").is_some_and(|day| day >= today)
        });
        let standing = match layout.first {
            Some(first) if is_to_come => {
                json!({"followed": {"starts": first.to_string(), "from_week": 1}})
            }
            _ => json!("not_followed"),
        };
        if let Some(object) = data.as_object_mut() {
            object.remove("is_archived");
            object.insert("weeks".to_owned(), json!(layout.weeks));
            object.insert("standing".to_owned(), standing);
            write(connection, "plan", &plan.id, &data)?;
        }
        for row in sessions {
            split(connection, &plan.id, row, layout, now_ms)?;
        }
        layouts.insert(plan.id, layout);
    }
    proposals(connection, today, &layouts)
}

/// The identifier of the session of a plan that an entry of the calendar stands for: one
/// of its own, the same whenever the migration is run on the same data.
fn slot_of(entry: &str, created_ms: i64) -> Id<PlanSession> {
    let created = Timestamp::from_millisecond(created_ms).unwrap_or(Timestamp::UNIX_EPOCH);
    Id::derived(created, &format!("the session of the plan of {entry}"))
}

/// Makes the session of the plan that an entry of the calendar stands for, and has the
/// entry name it.
fn split(
    connection: &Connection,
    plan: &str,
    row: Row,
    layout: Layout,
    now_ms: i64,
) -> Result<(), Error> {
    let (Some(first), Some(day)) = (layout.first, planned_for(&row.data)) else {
        return Ok(());
    };
    let mut session = Map::new();
    session.insert("plan".to_owned(), json!(plan));
    session.insert("week".to_owned(), json!(week(first, day)));
    session.insert("day".to_owned(), json!(weekday(day)));
    for field in ["title", "workout", "test", "duration_s", "notes"] {
        if let Some(value) = row.data.get(field) {
            session.insert(field.to_owned(), value.clone());
        }
    }
    let slot = slot_of(&row.id, row.created_ms).to_string();
    connection.execute(
        "INSERT INTO plan_session (id, source, revision, created_ms, updated_ms, data)
         VALUES (?1, ?2, 1, ?3, ?4, ?5)",
        (
            &slot,
            &row.source,
            row.created_ms,
            now_ms,
            Value::Object(session).to_string(),
        ),
    )?;
    let mut data = row.data;
    data["slot"] = json!(slot);
    write(connection, "planned_session", &row.id, &data)
}

/// Whether a change adds, changes or removes a plan.
fn is_of_a_plan(change: &Value) -> bool {
    ["create_plan", "replace_plan", "remove_plan"]
        .iter()
        .any(|kind| change.get(kind).is_some())
}

fn proposals(
    connection: &Connection,
    today: Date,
    layouts: &BTreeMap<String, Layout>,
) -> Result<(), Error> {
    // By the entry of the calendar: the plan it is of and the session it names.
    let mut slots = BTreeMap::new();
    for row in rows(connection, "planned_session")? {
        if let (Some(plan), Some(slot)) = (row.data.get("plan"), row.data.get("slot")) {
            slots.insert(row.id, (plan.clone(), slot.clone()));
        }
    }
    for row in rows(connection, "proposal")? {
        let mut data = row.data;
        let before = data.clone();
        let is_pending = data.get("status").and_then(Value::as_str) == Some("pending");
        let mut is_of_plans = false;
        if let Some(changes) = data.pointer_mut("/draft/changes")
            && let Some(changes) = changes.as_array_mut()
        {
            for change in changes {
                is_of_plans |= is_of_a_plan(change);
                // One that still waits is followed where carrying it out would have put
                // sessions on the calendar to come.
                convert(change, layouts, is_pending.then_some(today));
            }
        }
        if let Some(fallen) = data.get_mut("fallen").and_then(Value::as_array_mut) {
            for fallen in fallen {
                if let Some(change) = fallen.get_mut("change") {
                    convert(change, layouts, None);
                }
            }
        }
        if let Some(reversal) = data.pointer_mut("/decision/reversal")
            && let Some(reversal) = reversal.as_array_mut()
        {
            is_of_plans |= reversal
                .iter()
                .any(|step| step.pointer("/thing/kind") == Some(&json!("plan")));
            if is_of_plans {
                reversal.clear();
            }
            // Taking back gives an entry the content it had: with the slot it has now.
            for step in reversal {
                give_slot(step, &slots);
            }
        }
        if data != before {
            write(connection, "proposal", &row.id, &data)?;
        }
    }
    Ok(())
}

fn give_slot(step: &mut Value, slots: &BTreeMap<String, (Value, Value)>) {
    let Some(thing) = step.get_mut("thing") else {
        return;
    };
    if thing.get("kind") != Some(&json!("planned_session")) {
        return;
    }
    let Some(id) = thing.get("id").and_then(Value::as_str).map(str::to_owned) else {
        return;
    };
    if let Some(former) = thing.pointer_mut("/before/data")
        && let Some((plan, slot)) = slots.get(&id)
        && former.get("plan") == Some(plan)
    {
        former["slot"] = slot.clone();
    }
}

/// Puts a change that adds or changes a plan into the new shape.
fn convert(change: &mut Value, layouts: &BTreeMap<String, Layout>, follow_from: Option<Date>) {
    if let Some(file) = change.get_mut("create_plan") {
        if file.get("version") == Some(&json!(2)) || file.get("plan").is_some() {
            return;
        }
        let mut file = file.take();
        let follow = convert_file(&mut file, follow_from);
        let mut content = json!({ "plan": file });
        if let Some(starts) = follow {
            content["follow"] = json!({"starts": starts.to_string()});
        }
        change["create_plan"] = content;
    } else if let Some(content) = change.get_mut("replace_plan") {
        let known = content
            .get("id")
            .and_then(Value::as_str)
            .and_then(|id| layouts.get(id))
            .copied();
        let Some(plan) = content.get_mut("plan") else {
            return;
        };
        let goal = goal_day(plan);
        let mut layout = Layout::of(&[], phases_of(plan), goal);
        if let Some(Layout {
            first: Some(first),
            weeks,
        }) = known
        {
            // The plan's own weeks, as far as they go.
            let reaches = phases_of(plan)
                .iter()
                .filter_map(|phase| date(phase, "end"))
                .chain(goal)
                .map(|day| week(first, day))
                .max();
            layout = Layout {
                first: Some(first),
                weeks: weeks.max(reaches.unwrap_or(1)),
            };
        }
        layout.phases(plan);
        if let Some(object) = plan.as_object_mut() {
            object.remove("is_archived");
            object.insert("weeks".to_owned(), json!(layout.weeks));
        }
    }
}

/// Puts a plan file of version 1 into version 2. Gives the Monday of its week 1 if it has a
/// session from `follow_from` on.
fn convert_file(file: &mut Value, follow_from: Option<Date>) -> Option<Date> {
    let sessions = file.get("sessions").and_then(Value::as_array);
    let days: Vec<Date> = sessions
        .into_iter()
        .flatten()
        .filter_map(|session| date(session, "date"))
        .collect();
    let layout = Layout::of(&days, phases_of(file), goal_day(file));
    layout.phases(file);
    if let Some(sessions) = file.get_mut("sessions").and_then(Value::as_array_mut)
        && let Some(first) = layout.first
    {
        for session in sessions {
            if let Some(day) = date(session, "date")
                && let Some(session) = session.as_object_mut()
            {
                session.remove("date");
                session.insert("week".to_owned(), json!(week(first, day)));
                session.insert("day".to_owned(), json!(weekday(day)));
            }
        }
    }
    if let Some(object) = file.as_object_mut() {
        object.insert("version".to_owned(), json!(2));
        object.insert("weeks".to_owned(), json!(layout.weeks));
    }
    let is_to_come = follow_from.is_some_and(|today| days.iter().any(|day| *day >= today));
    layout.first.filter(|_| is_to_come)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests;
