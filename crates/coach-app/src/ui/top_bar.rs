//! Workout name, totals, intensity and ride state.

use coach_session::{PauseCause, RideSnapshot, RideState, total_duration};
use gpui::{App, FontWeight, IntoElement, Window, div, prelude::*};

use super::label::label;
use crate::format::{clock, countdown};
use crate::theme::{ActiveTheme, extent, radius, space, text};

/// The bar at the top of the window.
#[derive(IntoElement)]
pub struct TopBar {
    snapshot: RideSnapshot,
}

impl TopBar {
    /// A bar for this moment of the ride.
    pub fn new(snapshot: &RideSnapshot) -> Self {
        Self {
            snapshot: snapshot.clone(),
        }
    }
}

fn pair(name: &str, value: String, cx: &App) -> impl IntoElement {
    div()
        .flex()
        .items_baseline()
        .gap(space::SM)
        .child(label(name, cx))
        .child(div().text_size(text::BODY).child(value))
}

impl RenderOnce for TopBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let snapshot = &self.snapshot;
        let theme = cx.theme();
        let chip = match snapshot.state {
            RideState::Riding => None,
            RideState::Ready => Some(("READY · pedal or space to start", theme.accent)),
            RideState::Paused(cause) => {
                let content = match cause {
                    PauseCause::Rider => "PAUSED · space to resume",
                    PauseCause::NotPedalling => "PAUSED · pedal to resume",
                    PauseCause::TrainerLost => "PAUSED · waiting for the trainer",
                    PauseCause::PowerLost => "PAUSED · waiting for a power meter",
                    PauseCause::Slept(missing) if missing.trainer => {
                        "PAUSED · the computer slept, waiting for the trainer"
                    }
                    PauseCause::Slept(missing) if missing.power => {
                        "PAUSED · the computer slept, waiting for a power meter"
                    }
                    PauseCause::Slept(_) => "PAUSED · the computer slept, pedal to resume",
                };
                Some((content, theme.accent))
            }
            RideState::Finished => Some(("FINISHED · q to quit", theme.good)),
        };
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .h(extent::TOP_BAR)
            .px(space::LG)
            .bg(theme.panel)
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::MD)
                    .child(
                        div()
                            .text_size(text::BODY)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(snapshot.workout_name.to_string()),
                    )
                    .children(chip.map(|(content, colour)| {
                        div()
                            .px(space::SM)
                            .rounded(radius::SM)
                            .bg(colour)
                            .text_color(theme.background)
                            .text_size(text::LABEL)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(content)
                    }))
                    // What the rider has to know, the most important only.
                    .children(snapshot.alerts.first().map(|alert| {
                        div()
                            .text_size(text::LABEL)
                            .text_color(theme.warning)
                            .whitespace_nowrap()
                            .child(alert.title())
                    })),
            )
            .child(
                div()
                    .flex()
                    .gap(space::XL)
                    .child(pair(
                        "Workout",
                        format!(
                            "{} / {}",
                            clock(snapshot.position()),
                            clock(total_duration(&snapshot.steps))
                        ),
                        cx,
                    ))
                    .child(pair("Remaining", countdown(snapshot.remaining), cx))
                    .child(pair("FTP", format!("{} W", snapshot.ftp.0), cx))
                    .child(pair(
                        "Intensity",
                        format!("{} %", snapshot.intensity_percent),
                        cx,
                    )),
            )
    }
}
