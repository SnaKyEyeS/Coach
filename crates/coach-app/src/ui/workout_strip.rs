//! The whole workout as a row of blocks, with a cursor at "now".

use std::sync::Arc;
use std::time::Duration;

use coach_core::units::Watts;
use coach_session::{RideSnapshot, Step, total_duration};
use gpui::{
    App, Bounds, IntoElement, PathBuilder, Pixels, Window, canvas, fill, point, prelude::*, px,
    size,
};

use crate::profile::{Block, blocks};
use crate::theme::{ActiveTheme, Theme, extent, space, stroke};

/// The strip.
#[derive(IntoElement)]
pub struct WorkoutStrip {
    steps: Arc<[Step]>,
    ftp: Watts,
    current: Option<usize>,
    position: Duration,
}

impl WorkoutStrip {
    /// A strip for this moment of the ride.
    pub fn new(snapshot: &RideSnapshot) -> Self {
        Self {
            steps: Arc::clone(&snapshot.steps),
            ftp: snapshot.ftp,
            current: snapshot.step.map(|step| step.index),
            position: snapshot.position(),
        }
    }
}

/// Fills the part of a block between the horizontal fractions `from` and `to`.
fn paint_slice(
    block: &Block,
    (from, to): (f32, f32),
    colour: gpui::Hsla,
    bounds: Bounds<Pixels>,
    window: &mut Window,
) {
    let gap = stroke::BLOCK_GAP / 2.0;
    let x_of = |fraction: f32| bounds.left() + bounds.size.width * fraction;
    let left = x_of(block.left) + px(gap);
    let right = x_of(block.right) - px(gap);
    let start = x_of(from).max(left);
    let end = x_of(to).min(right);
    if end <= start {
        return;
    }
    let top_at = |x: Pixels| {
        let along = (x - left) / (right - left);
        let height = block.left_height + (block.right_height - block.left_height) * along;
        bounds.bottom() - bounds.size.height * height
    };
    let mut path = PathBuilder::fill();
    path.move_to(point(start, bounds.bottom()));
    path.line_to(point(start, top_at(start)));
    path.line_to(point(end, top_at(end)));
    path.line_to(point(end, bounds.bottom()));
    path.close();
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

fn paint(strip: &WorkoutStrip, theme: &Theme, bounds: Bounds<Pixels>, window: &mut Window) {
    let total = total_duration(&strip.steps).as_secs_f32();
    if total <= 0.0 {
        return;
    }
    let now = (strip.position.as_secs_f32() / total).min(1.0);
    for (index, block) in blocks(&strip.steps, strip.ftp).iter().enumerate() {
        let is_current = Some(index) == strip.current;
        let width = bounds.size.width;
        if is_current {
            let origin = point(bounds.left() + width * block.left, bounds.top());
            let extent = size(width * (block.right - block.left), bounds.size.height);
            window.paint_quad(fill(
                Bounds::new(origin, extent),
                theme.text.opacity(theme.highlight_alpha),
            ));
        }
        let colour = block.zone.map_or(theme.faint, |zone| theme.zone_fill(zone));
        let ahead = if is_current {
            colour
        } else {
            colour.opacity(theme.ahead_alpha)
        };
        paint_slice(
            block,
            (0.0, now),
            colour.opacity(theme.done_alpha),
            bounds,
            window,
        );
        paint_slice(block, (now, 1.0), ahead, bounds, window);
    }
    let cursor = bounds.left() + (bounds.size.width - px(stroke::CURSOR)) * now;
    window.paint_quad(fill(
        Bounds::new(
            point(cursor, bounds.top()),
            size(px(stroke::CURSOR), bounds.size.height),
        ),
        theme.text,
    ));
}

impl RenderOnce for WorkoutStrip {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        gpui::div()
            .px(space::LG)
            .py(space::MD)
            .border_b_1()
            .border_color(theme.border)
            .child(
                canvas(
                    |_, _, _| {},
                    move |bounds, (), window, _| {
                        paint(&self, &theme, bounds, window);
                    },
                )
                .w_full()
                .h(extent::STRIP),
            )
    }
}
