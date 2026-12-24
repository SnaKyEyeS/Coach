//! The rider.

use coach_app_core::App;
use coach_app_core::rider::{RiderState, ZoneRange};
use jiff::civil::Date;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::{Call, Day, Done, ToolError, tenth, without_nulls};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Arguments {
    date: Option<Day>,
}

pub(super) async fn get_rider(call: Call) -> Result<Done, ToolError> {
    let arguments: Arguments = call.arguments()?;
    let today = call.today();
    let date = arguments.date.map_or(today, |day| day.0);
    let rider = call.app.rider_on(date).await?;
    Ok(describe(&rider, date, today).into())
}

/// The rider today, for the resource.
pub(crate) async fn rider_today(app: &App) -> Result<Value, ToolError> {
    let today = app.calendar().latest().today;
    let rider = app.rider_on(today).await?;
    Ok(describe(&rider, today, today))
}

fn zones(ranges: &[ZoneRange], unit: &str) -> Value {
    ranges
        .iter()
        .map(|range| {
            let mut zone = Map::new();
            zone.insert("zone".to_owned(), range.zone.into());
            if !range.name.is_empty() {
                zone.insert("name".to_owned(), range.name.clone().into());
            }
            zone.insert(format!("low_{unit}"), range.low.into());
            if let Some(high) = range.high {
                zone.insert(format!("high_{unit}"), high.into());
            }
            Value::Object(zone)
        })
        .collect()
}

fn describe(rider: &RiderState, date: Date, today: Date) -> Value {
    let mut figures = Vec::new();
    let mut not_set = Vec::new();
    for figure in rider.figures.iter() {
        match &figure.current {
            Some(entry) => {
                let mut value = serde_json::to_value(&entry.value).unwrap_or_default();
                if let Value::Object(fields) = &mut value {
                    fields.insert("set_on".to_owned(), entry.from.to_string().into());
                    if !entry.note.is_empty() {
                        fields.insert("note".to_owned(), entry.note.clone().into());
                    }
                }
                figures.push(value);
            }
            None => not_set.push(figure.name.clone()),
        }
    }
    without_nulls(json!({
        "today": today,
        "date": date,
        "figures": figures,
        "not_set": not_set,
        "watts_per_kg": rider.watts_per_kg.map(|value| (value * 100.0).round() / 100.0),
        "power_zones": zones(&rider.power_zones, "w"),
        "heart_rate_zones": zones(&rider.heart_rate_zones, "bpm"),
        "bike": rider.bike.as_ref().map(|bike| json!({
            "name": bike.name,
            "mass_kg": tenth(bike.mass_kg),
        })),
        "next_ftp_test": rider.next_test.as_ref().map(|test| json!({
            "date": test.date,
            "session_id": test.session,
        })),
    }))
}
