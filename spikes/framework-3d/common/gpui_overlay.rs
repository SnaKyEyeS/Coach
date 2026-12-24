//! The 2D overlay in GPUI, shared by the two GPUI prototypes.

use gpui::{prelude::*, *};

use super::live::{self, Live};

pub fn load_fonts(cx: &App) {
    let fonts = ["Regular", "Medium", "SemiBold"].map(|weight| {
        let path = format!(
            "{}/../../../crates/coach-app/assets/fonts/IBMPlexSans-{weight}.ttf",
            env!("CARGO_MANIFEST_DIR")
        );
        std::borrow::Cow::Owned(std::fs::read(path).expect("font"))
    });
    cx.text_system().add_fonts(fonts.into()).expect("fonts");
}

const BG: u32 = 0x1c1c1ecc;
const TEXT: u32 = 0xeceff4;
const MUTED: u32 = 0xa0a6b0;

fn metric(name: &'static str, value: String, unit: &'static str) -> Div {
    div()
        .flex()
        .flex_col()
        .gap_1()
        .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child(name))
        .child(
            div()
                .flex()
                .items_end()
                .gap_1p5()
                .child(div().text_size(px(40.)).line_height(px(40.)).child(value))
                .child(div().text_size(px(14.)).text_color(rgb(MUTED)).child(unit)),
        )
}

fn chart(history: Vec<f32>) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |bounds, _, window, _| {
            let at = |i: usize, value: f32| {
                let x = i as f32 / (history.len() - 1) as f32;
                let y = (value - live::CHART_MIN) / (live::CHART_MAX - live::CHART_MIN);
                point(
                    bounds.left() + bounds.size.width * x,
                    bounds.bottom() - bounds.size.height * y,
                )
            };
            let mut target = PathBuilder::stroke(px(1.)).dash_array(&[px(6.), px(5.)]);
            target.move_to(at(0, live::TARGET));
            target.line_to(at(history.len() - 1, live::TARGET));
            if let Ok(path) = target.build() {
                window.paint_path(path, rgb(MUTED));
            }
            let mut line = PathBuilder::stroke(px(2.));
            line.move_to(at(0, history[0]));
            for (i, &v) in history.iter().enumerate().skip(1) {
                line.line_to(at(i, v));
            }
            if let Ok(path) = line.build() {
                window.paint_path(path, rgb(0xebcb8b));
            }
        },
    )
    .size_full()
}

pub fn overlay(live: Live) -> Div {
    div()
        .absolute()
        .inset_0()
        .p_8()
        .flex()
        .flex_col()
        .justify_between()
        .font_family("IBM Plex Sans")
        .text_color(rgb(TEXT))
        .child(
            div()
                .w(px(520.))
                .p_6()
                .rounded(px(14.))
                .bg(rgba(BG))
                .flex()
                .flex_col()
                .gap_4()
                .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child("POWER 3 S · PEDALS"))
                .child(
                    div()
                        .flex()
                        .items_end()
                        .gap_3()
                        .child(
                            div()
                                .text_size(px(160.))
                                .line_height(px(160.))
                                .font_weight(FontWeight::SEMIBOLD)
                                .child(live.power.to_string()),
                        )
                        .child(div().text_size(px(24.)).pb_5().text_color(rgb(MUTED)).child("W")),
                )
                .child(
                    div()
                        .flex()
                        .justify_between()
                        .child(metric("HEART RATE", live.heart_rate.to_string(), "bpm"))
                        .child(metric("CADENCE", live.cadence.to_string(), "rpm"))
                        .child(metric("SPEED", format!("{:.1}", live.speed), "km/h")),
                ),
        )
        .child(
            div()
                .h(px(220.))
                .p_4()
                .rounded(px(14.))
                .bg(rgba(BG))
                .flex()
                .flex_col()
                .gap_2()
                .child(div().text_size(px(13.)).text_color(rgb(MUTED)).child("POWER W · LAST 60 S · TARGET DASHED"))
                .child(div().flex_1().child(chart(live.history))),
        )
}
