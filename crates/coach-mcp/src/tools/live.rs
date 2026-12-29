//! The ride as it happens, if the rider lets the coach see it.

use coach_app_core::ride::LiveRide;
use coach_core::model::settings::COACH_SEES_LIVE_RIDE;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, Done, ToolError, without_nulls};

fn describe(ride: &LiveRide) -> Value {
    let zones: Vec<Value> = ride
        .zone_times
        .iter()
        .filter(|zone| zone.time.s > 0.0)
        .map(|zone| json!({"zone": zone.zone, "time_s": zone.time.s}))
        .collect();
    without_nulls(json!({
        "riding": true,
        "progress": ride.progress,
        "elapsed_s": ride.elapsed.s,
        "remaining_s": ride.remaining.as_ref().map(|time| time.s),
        "step": ride.step_name,
        "step_target": ride.step_target,
        "step_left_s": ride.step_left.as_ref().map(|time| time.s),
        "next_step": ride.next_name,
        "next_step_target": ride.next_target,
        "power_3s_w": ride.power_3s_w,
        "step_average_power_w": ride.step_average_w,
        "target_w": ride.target_w,
        "power_zone": ride.power_zone,
        "power_zone_times": zones,
        "heart_rate_bpm": ride.heart_rate,
        "heart_rate_zone": ride.heart_rate_zone,
        "cadence_rpm": ride.cadence_rpm,
        "speed_kmh": ride.speed_kmh,
        "distance_m": ride.distance_m.map(f64::round),
        "gradient_percent": ride.gradient_percent,
        "intensity_percent": ride.intensity_percent,
        "alerts": ride.alerts.iter().map(|alert| &alert.title).collect::<Vec<_>>(),
    }))
}

pub(super) async fn get_live_ride(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct None {}
    let None {} = call.arguments()?;
    // Read at each call: the rider may turn it off at any moment.
    let is_allowed = call.app.settings().latest().get(&COACH_SEES_LIVE_RIDE);
    if is_allowed != Some(true) {
        return Err(ToolError::new(
            "The rider has not turned on live following, so the ride cannot be seen. The rider can \
             allow it in the settings, under \"Let the coach follow the ride\".",
        ));
    }
    let live = call.app.live_ride().latest();
    Ok(live
        .ride
        .as_ref()
        .map_or_else(|| json!({"riding": false}), describe)
        .into())
}
