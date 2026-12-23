//! The seven zones side by side, with a needle at the power being ridden and a
//! small mark at the target.

use coach_core::units::Watts;
use coach_session::{RideSnapshot, Zone};
use gpui::{
    App, Bounds, FontWeight, IntoElement, PathBuilder, Pixels, Window, canvas, div, fill, point,
    prelude::*, px, relative, size,
};

use crate::theme::{ActiveTheme, Theme, extent, stroke, text};
use crate::zone_scale::{Segment, position, segments};

/// The bar with its labels.
#[derive(IntoElement)]
pub struct ZoneBar {
    ftp: Watts,
    current: Option<Zone>,
    target: Option<f32>,
    needle: Option<f32>,
}

impl ZoneBar {
    /// A bar for this moment; `needle` is where the current power is drawn,
    /// which trails the value itself while the needle glides.
    pub fn new(snapshot: &RideSnapshot, needle: f32) -> Self {
        Self {
            ftp: snapshot.ftp,
            current: snapshot.power_zone(),
            target: snapshot.target.map(|watts| position(watts, snapshot.ftp)),
            needle: snapshot.power_zone().map(|_| needle),
        }
    }
}

/// Sizes of the bar's parts in pixels, resolved from rems.
#[derive(Clone, Copy)]
struct Heights {
    current: Pixels,
    other: Pixels,
}

fn paint(
    bar: &ZoneBar,
    zones: &[Segment],
    theme: &Theme,
    heights: Heights,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let width = bounds.size.width;
    let x_of = |at: f32| bounds.left() + width * at;
    let middle = bounds.top() + bounds.size.height / 2.0;
    let gap = px(stroke::BLOCK_GAP / 2.0);
    for segment in zones {
        let here = bar.current == Some(segment.zone);
        let height = if here { heights.current } else { heights.other };
        let colour = theme.zone_fill(segment.zone);
        let colour = if here {
            colour
        } else {
            colour.opacity(theme.zone_dim_alpha)
        };
        let left = x_of(segment.start) + gap;
        window.paint_quad(fill(
            Bounds::new(
                point(left, middle - height / 2.0),
                size(x_of(segment.end) - gap - left, height),
            ),
            colour,
        ));
    }
    if let Some(target) = bar.target {
        // A wedge pointing down at the bar, above it.
        let (x, half) = (x_of(target), px(stroke::TARGET_MARK));
        let tip = middle - heights.other / 2.0;
        let mut wedge = PathBuilder::fill();
        wedge.move_to(point(x - half, bounds.top()));
        wedge.line_to(point(x + half, bounds.top()));
        wedge.line_to(point(x, tip));
        wedge.close();
        if let Ok(wedge) = wedge.build() {
            window.paint_path(wedge, theme.target);
        }
    }
    if let Some(needle) = bar.needle {
        let needle_width = px(stroke::NEEDLE);
        let left = (x_of(needle) - needle_width / 2.0)
            .max(bounds.left())
            .min(bounds.right() - needle_width);
        window.paint_quad(fill(
            Bounds::new(
                point(left, bounds.top()),
                size(needle_width, bounds.size.height),
            ),
            theme.text,
        ));
    }
}

/// Text centred on a point of the scale, under the bar.
fn label_at(at: f32, content: String) -> gpui::Div {
    div()
        .absolute()
        .left(relative(at))
        .w(extent::ZONE_LABEL)
        .ml(-extent::ZONE_LABEL / 2.0)
        .flex()
        .justify_center()
        .child(content)
}

impl RenderOnce for ZoneBar {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let zones = segments(self.ftp);
        let rem = window.rem_size();
        let heights = Heights {
            current: extent::ZONE_CURRENT.to_pixels(rem),
            other: extent::ZONE_OTHER.to_pixels(rem),
        };
        let current = self.current;
        let names = zones.map(|segment| {
            let here = current == Some(segment.zone);
            let middle = f32::midpoint(segment.start, segment.end);
            label_at(middle, segment.zone.label().to_owned())
                .text_color(if here {
                    theme.zone_ink(segment.zone)
                } else {
                    theme.faint
                })
                .when(here, |name| name.font_weight(FontWeight::SEMIBOLD))
        });
        let boundaries: Vec<_> = zones
            .iter()
            .filter_map(|segment| {
                segment
                    .upper
                    .map(|watts| label_at(segment.end, watts.0.to_string()).text_color(theme.faint))
            })
            .collect();
        div()
            .flex()
            .flex_col()
            .w_full()
            .text_size(text::BODY)
            .child(
                div()
                    .relative()
                    .w_full()
                    .h(extent::ZONE_LABELS)
                    .children(names)
                    .children(boundaries),
            )
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        paint(&self, &zones, &theme, heights, bounds, window);
                    },
                )
                .w_full()
                .h(extent::ZONE_BAR),
            )
    }
}
