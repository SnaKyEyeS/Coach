//! The 2D overlay in egui, shared by the eframe and Bevy prototypes.

use egui::{Align2, Color32, Context, CornerRadius, FontData, FontDefinitions, FontFamily, FontId, Frame, Margin, RichText};

use super::live::{self, Live};

const TEXT: Color32 = Color32::from_rgb(0xec, 0xef, 0xf4);
const MUTED: Color32 = Color32::from_rgb(0xa0, 0xa6, 0xb0);

fn family(name: &str) -> FontFamily {
    FontFamily::Name(name.into())
}

pub fn fonts(ctx: &Context) {
    let mut fonts = FontDefinitions::default();
    for weight in ["Regular", "SemiBold"] {
        let path = format!("{}/../../../crates/coach-app/assets/fonts/IBMPlexSans-{weight}.ttf", env!("CARGO_MANIFEST_DIR"));
        let Ok(bytes) = std::fs::read(path) else { continue };
        fonts.font_data.insert(weight.into(), FontData::from_owned(bytes).into());
        fonts.families.insert(family(weight), vec![weight.into()]);
    }
    fonts.families.entry(FontFamily::Proportional).or_default().insert(0, "Regular".into());
    ctx.set_fonts(fonts);
}

fn text(s: impl Into<String>, size: f32, color: Color32) -> RichText {
    RichText::new(s).font(FontId::new(size, family("Regular"))).color(color)
}

fn panel() -> Frame {
    Frame::new()
        .fill(Color32::from_rgba_unmultiplied(0x1c, 0x1c, 0x1e, 0xcc))
        .corner_radius(CornerRadius::same(14))
        .inner_margin(Margin::same(24))
}

/// `screen`: size of the window in points.
pub fn draw(ctx: &Context, live: &Live, screen: egui::Vec2) {
    egui::Area::new(egui::Id::new("power")).anchor(Align2::LEFT_TOP, [32.0, 32.0]).show(ctx, |ui| {
        panel().show(ui, |ui| {
            ui.set_width(472.0);
            ui.label(text("POWER 3 S · PEDALS", 13.0, MUTED));
            ui.horizontal_top(|ui| {
                ui.label(RichText::new(live.power.to_string()).font(FontId::new(160.0, family("SemiBold"))).color(TEXT));
                // egui has no baseline alignment: place the unit from the font's ascent.
                ui.vertical(|ui| {
                    ui.add_space(1.025 * (160.0 - 24.0));
                    ui.label(text("W", 24.0, MUTED));
                });
            });
            ui.columns(3, |columns| {
                let metrics = [
                    ("HEART RATE", live.heart_rate.to_string(), "bpm"),
                    ("CADENCE", live.cadence.to_string(), "rpm"),
                    ("SPEED", format!("{:.1}", live.speed), "km/h"),
                ];
                for (ui, (name, value, unit)) in columns.iter_mut().zip(metrics) {
                    ui.label(text(name, 13.0, MUTED));
                    ui.horizontal_top(|ui| {
                        ui.label(text(value, 40.0, TEXT));
                        ui.vertical(|ui| {
                            ui.add_space(1.025 * (40.0 - 14.0));
                            ui.label(text(unit, 14.0, MUTED));
                        });
                    });
                }
            });
        });
    });
    egui::Area::new(egui::Id::new("chart")).anchor(Align2::LEFT_BOTTOM, [32.0, -32.0]).show(ctx, |ui| {
        panel().inner_margin(Margin::same(16)).show(ui, |ui| {
            ui.set_width(screen.x - 96.0);
            ui.label(text("POWER W · LAST 60 S · TARGET DASHED", 13.0, MUTED));
            let (rect, _) = ui.allocate_exact_size(egui::vec2(screen.x - 96.0, 162.0), egui::Sense::hover());
            let n = live.history.len();
            let at = |i: usize, v: f32| {
                egui::pos2(
                    rect.left() + rect.width() * i as f32 / (n - 1) as f32,
                    rect.bottom() - rect.height() * (v - live::CHART_MIN) / (live::CHART_MAX - live::CHART_MIN),
                )
            };
            let painter = ui.painter();
            painter.extend(egui::Shape::dashed_line(&[at(0, live::TARGET), at(n - 1, live::TARGET)], egui::Stroke::new(1.0, MUTED), 6.0, 5.0));
            let points = live.history.iter().enumerate().map(|(i, &v)| at(i, v)).collect();
            painter.add(egui::Shape::line(points, egui::Stroke::new(2.0, Color32::from_rgb(0xeb, 0xcb, 0x8b))));
        });
    });
}
