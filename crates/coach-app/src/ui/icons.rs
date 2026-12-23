//! Line icons, drawn by us as vector paths: one stroke width, round ends, no
//! fill, no detail.

use gpui::{
    App, Bounds, Hsla, IntoElement, LineCap, LineJoin, PathBuilder, PathStyle, Pixels, Rems,
    StrokeOptions, Window, canvas, point, prelude::*,
};

use crate::theme::Theme;

/// Stroke width as a share of the icon's size.
const WEIGHT: f32 = 0.105;

/// What an icon depicts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Icon {
    /// A lightning bolt.
    Power,
    /// A heart.
    HeartRate,
    /// An arrow going round.
    Cadence,
}

/// One piece of a stroke. Coordinates are in a unit box, `y` downwards.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Segment {
    Move(f32, f32),
    Line(f32, f32),
    /// Two control points, then the end.
    Cubic((f32, f32), (f32, f32), (f32, f32)),
    Close,
}

impl Icon {
    /// The icon's own colour, which says what it stands for.
    pub fn colour(self, theme: &Theme) -> Hsla {
        match self {
            Self::Power => theme.icon_power,
            Self::HeartRate => theme.icon_heart_rate,
            Self::Cadence => theme.icon_cadence,
        }
    }

    fn outline(self) -> &'static [Segment] {
        use Segment::{Close, Cubic, Line, Move};
        match self {
            Self::Power => &[
                Move(0.58, 0.06),
                Line(0.20, 0.57),
                Line(0.48, 0.57),
                Line(0.42, 0.94),
                Line(0.80, 0.43),
                Line(0.52, 0.43),
                Close,
            ],
            Self::HeartRate => &[
                Move(0.50, 0.88),
                Cubic((0.20, 0.68), (0.07, 0.52), (0.07, 0.34)),
                Cubic((0.07, 0.20), (0.18, 0.12), (0.29, 0.12)),
                Cubic((0.39, 0.12), (0.47, 0.19), (0.50, 0.28)),
                Cubic((0.53, 0.19), (0.61, 0.12), (0.71, 0.12)),
                Cubic((0.82, 0.12), (0.93, 0.20), (0.93, 0.34)),
                Cubic((0.93, 0.52), (0.80, 0.68), (0.50, 0.88)),
                Close,
            ],
            // Three quarters of a circle and a chevron at its end.
            Self::Cadence => &[
                Move(0.88, 0.50),
                Cubic((0.88, 0.71), (0.71, 0.88), (0.50, 0.88)),
                Cubic((0.29, 0.88), (0.12, 0.71), (0.12, 0.50)),
                Cubic((0.12, 0.29), (0.29, 0.12), (0.50, 0.12)),
                Cubic((0.64, 0.12), (0.76, 0.19), (0.83, 0.31)),
                Move(0.86, 0.08),
                Line(0.84, 0.33),
                Line(0.60, 0.30),
            ],
        }
    }
}

fn paint(icon: Icon, colour: Hsla, bounds: Bounds<Pixels>, window: &mut Window) {
    let side = bounds.size.width.min(bounds.size.height);
    let width = f32::from(side) * WEIGHT;
    let place = |(x, y): (f32, f32)| point(bounds.left() + side * x, bounds.top() + side * y);
    let mut path =
        PathBuilder::stroke(side * WEIGHT).with_style(PathStyle::Stroke(StrokeOptions {
            line_width: width,
            line_join: LineJoin::Round,
            line_cap: LineCap::Round,
            ..Default::default()
        }));
    for &segment in icon.outline() {
        match segment {
            Segment::Move(x, y) => path.move_to(place((x, y))),
            Segment::Line(x, y) => path.line_to(place((x, y))),
            Segment::Cubic(a, b, to) => path.cubic_bezier_to(place(to), place(a), place(b)),
            Segment::Close => path.close(),
        }
    }
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}

/// An element drawing the icon in a square of the given size.
pub fn icon(icon: Icon, size: Rems, colour: Hsla) -> impl IntoElement {
    canvas(
        |_, _, _: &mut App| {},
        move |bounds, (), window, _| paint(icon, colour, bounds, window),
    )
    .flex_none()
    .size(size)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icons_stay_inside_their_box() {
        let inside = |(x, y): (f32, f32)| {
            let range = WEIGHT / 2.0..=1.0 - WEIGHT / 2.0;
            range.contains(&x) && range.contains(&y)
        };
        for which in [Icon::Power, Icon::HeartRate, Icon::Cadence] {
            let outline = which.outline();
            assert!(
                matches!(outline.first(), Some(Segment::Move(..))),
                "{which:?}"
            );
            for &segment in outline {
                let fits = match segment {
                    Segment::Move(x, y) | Segment::Line(x, y) => inside((x, y)),
                    Segment::Cubic(a, b, to) => [a, b, to].into_iter().all(inside),
                    Segment::Close => true,
                };
                assert!(fits, "{which:?}: {segment:?}");
            }
        }
    }
}
