//! The two rows of numbers: the three big ones, then the rest.

use coach_session::RideSnapshot;
use gpui::{AnyElement, App, Div, FontWeight, IntoElement, div, prelude::*, relative};

use super::icons::Icon;
use super::label::label;
use super::metric_tile::{MetricTile, Prominence};
use crate::format::{clock, or_missing};
use crate::theme::{ActiveTheme, radius, space, text};
use crate::view_model::{Adherence, Arrangement, adherence};

fn hero_cell(tile: MetricTile) -> Div {
    div()
        .flex()
        .flex_col()
        .justify_center()
        .px(space::LG)
        .py(space::MD)
        .child(tile)
}

/// The zone of the target, as a chip in the zone's colour.
fn zone_chip(snapshot: &RideSnapshot, cx: &App) -> Option<AnyElement> {
    let zone = snapshot.target_zone()?;
    let theme = cx.theme();
    Some(
        div()
            .px(space::SM)
            .rounded(radius::SM)
            .border_1()
            .border_color(theme.zone_ink(zone))
            .text_color(theme.zone_ink(zone))
            .text_size(text::LABEL)
            .font_weight(FontWeight::SEMIBOLD)
            .child(zone.label())
            .into_any_element(),
    )
}

/// The target beside the power, and how far from it the rider is.
fn target_column(snapshot: &RideSnapshot, cx: &App) -> impl IntoElement {
    let theme = cx.theme();
    let verdict = snapshot
        .power_3s
        .zip(snapshot.target)
        .filter(|(power, _)| power.0 > 0)
        .map(|(power, target)| match adherence(power, target) {
            Adherence::OnTarget => ("● on target".to_owned(), theme.good),
            Adherence::Under(watts) => (format!("▲ {watts} W under"), theme.warning),
            Adherence::Over(watts) => (format!("▼ {watts} W over"), theme.warning),
        });
    div()
        .flex()
        .flex_col()
        .gap(space::XS)
        .child(
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .child(label("Target", cx))
                .children(zone_chip(snapshot, cx)),
        )
        .child(
            div()
                .flex()
                .items_baseline()
                .gap(space::SM)
                .text_color(theme.target)
                .child(
                    div()
                        .text_size(text::TARGET)
                        .font_weight(FontWeight::MEDIUM)
                        .child(or_missing(snapshot.target.map(|watts| watts.0))),
                )
                .child(
                    div()
                        .text_size(text::TITLE)
                        .text_color(theme.muted)
                        .child("W"),
                ),
        )
        .children(verdict.map(|(verdict, colour)| {
            div()
                .text_size(text::TITLE)
                .text_color(colour)
                .whitespace_nowrap()
                .child(verdict)
        }))
}

/// Power with its target, heart rate and cadence.
pub fn hero_metrics(snapshot: &RideSnapshot, arrangement: Arrangement, cx: &App) -> Div {
    let theme = cx.theme();
    let mut power = MetricTile::new(
        format!("Power 3 s · {}", snapshot.power.source),
        or_missing(snapshot.power_3s.map(|watts| watts.0)),
        "W",
        Prominence::Hero,
    )
    .icon(Icon::Power);
    // Once the workout is over there is no target to show.
    if snapshot.target.is_some() {
        power = power.aside(target_column(snapshot, cx));
    }
    let heart_rate = MetricTile::new(
        "Heart rate",
        or_missing(snapshot.heart_rate.map(|bpm| bpm.0)),
        "bpm",
        Prominence::Hero,
    )
    .icon(Icon::HeartRate);
    let cadence = MetricTile::new(
        "Cadence",
        or_missing(snapshot.cadence.map(|rpm| rpm.0.round())),
        "rpm",
        Prominence::Hero,
    )
    .icon(Icon::Cadence);
    let border = theme.border;
    let power = hero_cell(power);
    let heart_rate = hero_cell(heart_rate).flex_1();
    let cadence = hero_cell(cadence).flex_1();
    let row = || div().flex().border_b_1().border_color(border);
    let divided = |cell: Div| cell.border_l_1().border_color(border);
    match arrangement {
        Arrangement::Wide => row()
            .child(power.flex_grow_1().flex_basis(relative(0.46)))
            .child(divided(heart_rate).flex_basis(relative(0.27)))
            .child(divided(cadence).flex_basis(relative(0.27))),
        Arrangement::Tall => div()
            .flex()
            .flex_col()
            .child(row().child(power.flex_1()))
            .child(row().child(heart_rate).child(divided(cadence))),
    }
}

/// Averages, speed, distance and the other numbers glanced at now and then.
pub fn secondary_metrics(snapshot: &RideSnapshot, arrangement: Arrangement, cx: &App) -> Div {
    let theme = cx.theme();
    let watts = |value: Option<coach_core::units::Watts>| or_missing(value.map(|w| w.0));
    let kmh = format!("{:.1}", snapshot.speed.0 * 3.6);
    let second = snapshot.second_power.as_ref();
    let second_name = second.map_or_else(
        || "Second power".to_owned(),
        |power| format!("{} power", power.source),
    );
    let climbed = snapshot.course.map(|course| {
        let metres = format!("{:.0}", course.climbed.0);
        ("Climbed", metres, "m")
    });
    let entries = [
        ("1 s power", watts(snapshot.power.watts), "W"),
        ("Step avg", watts(snapshot.step_average), "W"),
        (
            &second_name,
            watts(second.and_then(|power| power.watts)),
            "W",
        ),
        ("Speed", kmh, "km/h"),
        (
            "Distance",
            format!("{:.1}", snapshot.distance.0 / 1000.0),
            "km",
        ),
        ("Elapsed", clock(snapshot.elapsed), ""),
        (
            "Temperature",
            or_missing(snapshot.temperature.map(|t| format!("{:.1}", t.0))),
            "°C",
        ),
    ];
    // Climbing sits after distance, and only when there is a course.
    let mut entries = Vec::from(entries);
    if let Some(climbed) = climbed {
        entries.insert(5, climbed);
    }
    let border = theme.border;
    let per_row = match arrangement {
        Arrangement::Wide => entries.len(),
        Arrangement::Tall => entries.len().div_ceil(2),
    };
    let mut cells = entries
        .into_iter()
        .map(|(name, value, unit)| {
            MetricTile::new(name.to_owned(), value, unit.to_owned(), Prominence::Compact)
        })
        .peekable();
    let mut rows = div().flex().flex_col();
    while cells.peek().is_some() {
        rows = rows.child(
            div().flex().border_b_1().border_color(border).children(
                cells
                    .by_ref()
                    .take(per_row)
                    .enumerate()
                    .map(|(index, tile)| {
                        div()
                            .flex_1()
                            .px(space::LG)
                            .py(space::SM)
                            .when(index > 0, |cell| cell.border_l_1().border_color(border))
                            .child(tile)
                    }),
            ),
        );
    }
    rows
}
