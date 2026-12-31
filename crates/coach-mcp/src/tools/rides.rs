//! Rides, fitness and best powers.

use coach_app_core::fitness::FitnessDay;
use coach_app_core::review::{RideLine, RideReview};
use coach_core::metrics::form_band;
use coach_core::model::{Id, Ride, feel_word};
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Call, Day, Done, ToolError, date_schema, object, period, tenth, without_nulls};

const RIDES: usize = 20;
const MOST_RIDES: usize = 100;
/// Most days of rides in one answer's period.
const MOST_DAYS: i64 = 3660;
/// Most points of the series of a ride.
const MOST_POINTS: usize = 300;
/// Above so many days the fitness is told by the week.
const DAILY_DAYS: usize = 120;
/// What this app computes all of this from.
const SOURCE: &str = "rides recorded or imported in this app";

pub(super) fn list_schema() -> Value {
    object(
        json!({
            "from": date_schema("First day."),
            "to": date_schema("Last day."),
            "offset": {"type": "integer", "minimum": 0},
            "limit": {"type": "integer", "minimum": 1, "maximum": MOST_RIDES},
        }),
        &[],
    )
}

fn line(ride: &RideLine) -> Value {
    let numbers = &ride.numbers;
    without_nulls(json!({
        "id": ride.id,
        "date": ride.date,
        "title": ride.title,
        "duration_s": numbers.duration.as_ref().map(|time| time.s),
        "distance_m": numbers.distance_m.map(f64::round),
        "average_heart_rate_bpm": numbers.average_heart_rate.map(f64::round),
        "normalized_power_w": numbers.normalized_power_w.map(f64::round),
        "load": numbers.load.map(f64::round),
        "is_imported": ride.is_imported.then_some(true),
    }))
}

pub(super) async fn list_rides(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        from: Option<Day>,
        to: Option<Day>,
        #[serde(default)]
        offset: usize,
        limit: Option<usize>,
    }
    let arguments: Arguments = call.arguments()?;
    let today = call.today();
    let (first, last) = period(today, arguments.from, arguments.to, (89, 0), MOST_DAYS)?;
    let rides = call.app.rides_between(first, last).await?;
    let limit = arguments.limit.unwrap_or(RIDES).clamp(1, MOST_RIDES);
    let shown: Vec<Value> = rides
        .iter()
        .rev()
        .skip(arguments.offset)
        .take(limit)
        .map(line)
        .collect();
    Ok(json!({
        "today": today,
        "from": first,
        "to": last,
        "total": rides.len(),
        "offset": arguments.offset,
        "rides": shown,
    })
    .into())
}

fn whole(series: &[Option<f32>]) -> Vec<Option<i64>> {
    series
        .iter()
        .map(|value| value.map(|value| value.round() as i64))
        .collect()
}

fn review(ride: &RideReview, with_series: bool) -> Value {
    let figures = &ride.figures;
    let zones = |zones: &[coach_app_core::preview::ZoneTime]| -> Vec<Value> {
        zones
            .iter()
            .filter(|zone| zone.time.s > 0.0)
            .map(|zone| json!({"zone": zone.zone, "time_s": zone.time.s}))
            .collect()
    };
    let efforts: Vec<Value> = ride
        .efforts
        .iter()
        .map(|effort| {
            without_nulls(json!({
                "name": effort.name,
                "planned_s": effort.planned.s,
                "ridden_s": effort.ridden.s,
                "is_completed": effort.is_completed,
                "target_low_w": effort.target_w.map(|(low, _)| low.round()),
                "target_high_w": effort.target_w.map(|(_, high)| high.round()),
                "average_power_w": effort.average_power_w.map(f64::round),
                "average_heart_rate_bpm": effort.average_heart_rate.map(f64::round),
                "max_heart_rate_bpm": effort.max_heart_rate.map(f64::round),
                "average_cadence_rpm": effort.average_cadence.map(f64::round),
                "on_target_share": effort.on_target.map(|share| (share * 100.0).round() / 100.0),
            }))
        })
        .collect();
    let notes = &ride.annotations;
    let mut value = json!({
        "id": ride.id,
        "title": ride.title,
        "when": ride.when,
        "is_imported": ride.is_imported,
        "planned": ride.planned.as_ref().map(|plan| without_nulls(json!({
            "session_id": plan.session,
            "title": plan.title,
            "duration_s": plan.planned.duration.as_ref().map(|time| time.s),
            "load": plan.planned.load.map(f64::round),
        }))),
        "figures": without_nulls(json!({
            "duration_s": figures.duration.s,
            "elapsed_s": figures.elapsed.s,
            "distance_m": figures.distance_m.map(f64::round),
            "ascent_m": figures.ascent_m.map(f64::round),
            "speed_kmh": figures.speed_kmh.map(tenth),
            "average_power_w": figures.average_power_w.map(f64::round),
            "normalized_power_w": figures.normalized_power_w.map(f64::round),
            "max_power_w": figures.max_power_w.map(f64::round),
            "best_minute_w": figures.best_minute_w.map(f64::round),
            "best_20_minutes_w": figures.best_20_minutes_w.map(f64::round),
            "intensity_factor": figures.intensity.map(|i| (i * 100.0).round() / 100.0),
            "load": figures.load.map(f64::round),
            "work_kj": figures.work_kj.round(),
            "cadence_rpm": figures.cadence_rpm.map(f64::round),
            "average_heart_rate_bpm": figures.average_heart_rate.map(f64::round),
            "max_heart_rate_bpm": figures.max_heart_rate.map(f64::round),
            "temperature_c": figures.temperature_c.map(tenth),
            "ftp_w": figures.ftp_w,
            "on_target_share": figures.on_target.map(|s| (s * 100.0).round() / 100.0),
        })),
        "efforts": efforts,
        "power_zones": zones(&ride.power_zones),
        "heart_rate_zones": zones(&ride.heart_rate_zones),
        "rider_says": without_nulls(json!({
            "effort_1_to_10": notes.rpe,
            // In a word: a number could be read backwards.
            "felt": notes.feel.and_then(feel_word),
            "note": (!notes.note.is_empty()).then_some(&notes.note),
        })),
        "ftp_test": ride.test.as_ref().map(|test| json!({
            "ftp_w": test.ftp_w,
            "best_w": test.best_w.round(),
            "reasoning": test.reasoning,
        })),
        "proposal_ids": ride.proposals,
    });
    if with_series {
        let series = &ride.series;
        value["series"] = json!({
            "step_s": series.step_s,
            "power_w": whole(&series.power_w),
            "target_w": whole(&series.target_w),
            "heart_rate_bpm": whole(&series.heart_rate),
            "cadence_rpm": whole(&series.cadence_rpm),
        });
    }
    without_nulls(value)
}

pub(super) async fn get_ride(call: Call) -> Result<Done, ToolError> {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Arguments {
        id: Id<Ride>,
        #[serde(default)]
        series_points: usize,
    }
    let Arguments { id, series_points } = call.arguments()?;
    let points = series_points.min(MOST_POINTS);
    let ride = call.app.ride_review(id, points.max(1)).await?;
    Ok(review(&ride, points > 0).into())
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Period {
    from: Option<Day>,
    to: Option<Day>,
}

pub(super) async fn get_fitness(call: Call) -> Result<Done, ToolError> {
    let Period { from, to } = call.arguments()?;
    let today = call.today();
    let (first, last) = period(today, from, to, (41, 0), 1100)?;
    let fitness = call.app.fitness_between(first, last).await?;
    let step = if fitness.days.len() > DAILY_DAYS {
        7
    } else {
        1
    };
    let forecast = fitness.forecast.as_ref().map(|forecast| {
        let step = if forecast.days.len() > DAILY_DAYS {
            7
        } else {
            1
        };
        json!({
            "if": "the followed plans are ridden as written, at today's FTP",
            "step_days": step,
            "days": fitness_days(&forecast.days, step),
            "sessions_without_load": forecast.sessions_without_load,
        })
    });
    Ok(without_nulls(json!({
        "source": SOURCE,
        "from": first,
        "to": last,
        "step_days": step,
        "days": fitness_days(&fitness.days, step),
        "forecast": forecast,
        "rides_without_load": fitness.rides_without_load,
        "note": "Fitness and fatigue start from zero at the first ride in the app, so with few \
                 weeks of rides they are too low. A day's load is the sum over step_days.",
    }))
    .into())
}

/// Every `step` days, the last among them, each with the load since the one before.
fn fitness_days(all: &[FitnessDay], step: usize) -> Vec<Value> {
    // Weeks are counted back from the last day, so that it is always there.
    let skipped = (step - all.len() % step) % step;
    let mut days = Vec::new();
    let mut load = 0.0;
    for (index, day) in all.iter().enumerate() {
        load += day.load;
        if !(index + skipped + 1).is_multiple_of(step) {
            continue;
        }
        days.push(json!({
            "date": day.date,
            "load": load.round(),
            "fitness": tenth(day.fitness),
            "fatigue": tenth(day.fatigue),
            "form": tenth(day.form),
            "form_zone": form_band(day.form.round()).name,
        }));
        load = 0.0;
    }
    days
}

pub(super) async fn get_power_curve(call: Call) -> Result<Done, ToolError> {
    let Period { from, to } = call.arguments()?;
    let today = call.today();
    let (first, last) = period(today, from, to, (89, 0), MOST_DAYS)?;
    let fitness = call.app.fitness_between(first, last).await?;
    let points: Vec<Value> = fitness
        .power_curve
        .iter()
        .map(|point| {
            json!({
                "duration_s": point.time.s,
                "power_w": point.power_w.round(),
                "date": point.date,
                "ride_id": point.ride,
            })
        })
        .collect();
    Ok(json!({"source": SOURCE, "from": first, "to": last, "points": points}).into())
}
