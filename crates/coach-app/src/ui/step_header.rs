//! The current step with its countdown, and what comes next.

use coach_core::units::Watts;
use coach_session::{RideSnapshot, Step, StepTarget, Zone};
use gpui::{App, FontWeight, IntoElement, Window, div, prelude::*, relative};

use super::label::label;
use crate::format::{clock, countdown};
use crate::theme::{ActiveTheme, extent, space, text};

/// The head of the ride screen.
#[derive(IntoElement)]
pub struct StepHeader {
    snapshot: RideSnapshot,
}

impl StepHeader {
    /// A header for this moment of the ride.
    pub fn new(snapshot: &RideSnapshot) -> Self {
        Self {
            snapshot: snapshot.clone(),
        }
    }

    /// "171 W · 90 % FTP", or the two ends of a ramp.
    fn describe(&self, step: &Step) -> String {
        let StepTarget::Power { from, to } = step.target else {
            return "no target".to_owned();
        };
        let (from, to) = (
            self.snapshot.at_intensity(from),
            self.snapshot.at_intensity(to),
        );
        let percent = |watts: Watts| (watts.as_f64() / self.snapshot.ftp.as_f64() * 100.0).round();
        if from == to {
            format!("{} W · {} % FTP", from.0, percent(from))
        } else {
            format!(
                "{} → {} W · {} → {} % FTP",
                from.0,
                to.0,
                percent(from),
                percent(to)
            )
        }
    }
}

impl RenderOnce for StepHeader {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let position = self.snapshot.step;
        let step = self.snapshot.current_step();
        let name = step.map_or_else(|| "Workout complete".to_owned(), |s| s.name.to_string());
        let detail = step.map_or_else(String::new, |s| self.describe(s));
        let colour = step.map_or(theme.good, |s| {
            s.target.mean().map_or(theme.muted, |watts| {
                theme.zone_ink(Zone::of(watts, self.snapshot.ftp))
            })
        });
        let time_left =
            position.map_or_else(|| countdown(Default::default()), |p| countdown(p.remaining));
        let count = position.map_or_else(String::new, |p| {
            format!("Step {} of {}", p.index + 1, self.snapshot.steps.len())
        });
        let next = self.snapshot.next_step();
        let next_name = next.map_or_else(
            || "End of workout".to_owned(),
            |s| format!("{} · {}", s.name, clock(s.duration)),
        );
        let next_detail = next.map_or_else(String::new, |s| self.describe(s));

        div()
            .flex()
            .items_center()
            .justify_between()
            .gap(space::LG)
            .px(space::LG)
            .pt(space::MD)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .gap(space::XS)
                    .child(label(&count, cx))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(space::SM)
                            .child(div().w(extent::DOT).h(text::TITLE).bg(colour))
                            .child(
                                div()
                                    .text_size(text::TITLE)
                                    .font_weight(FontWeight::SEMIBOLD)
                                    .whitespace_nowrap()
                                    .child(name),
                            ),
                    )
                    .child(
                        div()
                            .text_size(text::TITLE)
                            .text_color(theme.muted)
                            .child(detail),
                    ),
            )
            .child(
                div()
                    .flex_none()
                    .text_size(text::DISPLAY)
                    .font_weight(FontWeight::MEDIUM)
                    .line_height(relative(1.0))
                    .child(time_left),
            )
            .child(
                div()
                    .flex()
                    .flex_col()
                    .flex_1()
                    .min_w_0()
                    .items_end()
                    .gap(space::XS)
                    .child(label("Next", cx))
                    .child(
                        div()
                            .text_size(text::TITLE)
                            .whitespace_nowrap()
                            .child(next_name),
                    )
                    .child(
                        div()
                            .text_size(text::TITLE)
                            .text_color(theme.muted)
                            .child(next_detail),
                    ),
            )
    }
}
