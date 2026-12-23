//! Power, target and heart rate over the last minutes, drawn on a canvas.
//!
//! Tessellating the curves is the costly part, so the paths are kept in a
//! [`ChartCache`] and rebuilt only when the history or the size changes.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use coach_core::units::Watts;
use coach_session::{HistorySample, RideSnapshot, Zone};
use gpui::{
    App, Bounds, Hsla, IntoElement, LineJoin, Path, PathBuilder, PathStyle, Pixels, StrokeOptions,
    Window, canvas, div, point, prelude::*, px, relative,
};

use super::label::label;
use crate::chart::{Frame, Point, decimate, round_up, runs};
use crate::theme::{AXIS_TINT, ActiveTheme, Theme, extent, space, stroke, text};

/// Time shown by the chart.
pub const WINDOW: std::time::Duration = std::time::Duration::from_secs(600);

const HEART_RATE_RANGE: (f32, f32) = (40.0, 180.0);
const POWER_STEP: f32 = 50.0;
const HEART_RATE_STEP: u16 = 40;

/// Paths built for one history and one size.
struct Built {
    history: Arc<[HistorySample]>,
    bounds: Bounds<Pixels>,
    theme: Theme,
    paths: Rc<[(Path, Hsla)]>,
}

/// Keeps the chart's paths between frames. Owned by the screen.
#[derive(Clone, Default)]
pub struct ChartCache(Rc<RefCell<Option<Built>>>);

/// The scales of the chart.
#[derive(Clone, Copy)]
struct Scales {
    power: Frame,
    heart_rate: Frame,
}

impl Scales {
    fn new(snapshot: &RideSnapshot) -> Self {
        let now = snapshot.history.last().map(|s| s.at).unwrap_or_default();
        let peak = snapshot
            .history
            .iter()
            .flat_map(|s| [s.power, s.target])
            .flatten()
            .map(|w| f32::from(w.0))
            .fold(f32::from(snapshot.ftp.0) * 1.25, f32::max);
        let frame = |low, high| Frame {
            now,
            window: WINDOW,
            low,
            high,
        };
        Self {
            power: frame(0.0, round_up(peak, POWER_STEP)),
            heart_rate: frame(HEART_RATE_RANGE.0, HEART_RATE_RANGE.1),
        }
    }
}

fn to_screen(bounds: Bounds<Pixels>, at: Point) -> gpui::Point<Pixels> {
    point(
        bounds.left() + bounds.size.width * at.x,
        bounds.bottom() - bounds.size.height * at.y,
    )
}

fn line(bounds: Bounds<Pixels>, points: &[Point], width: f32) -> Option<Path> {
    let (first, rest) = points.split_first()?;
    let mut path = PathBuilder::stroke(px(width)).with_style(PathStyle::Stroke(StrokeOptions {
        line_width: width,
        line_join: LineJoin::Round,
        ..Default::default()
    }));
    path.move_to(to_screen(bounds, *first));
    for &at in rest {
        path.line_to(to_screen(bounds, at));
    }
    path.build().ok()
}

fn area(bounds: Bounds<Pixels>, points: &[Point]) -> Option<Path> {
    let (first, last) = (points.first()?, points.last()?);
    let mut path = PathBuilder::fill();
    path.move_to(to_screen(bounds, Point { x: first.x, y: 0.0 }));
    for &at in points {
        path.line_to(to_screen(bounds, at));
    }
    path.line_to(to_screen(bounds, Point { x: last.x, y: 0.0 }));
    path.close();
    path.build().ok()
}

/// The curves, back to front.
fn build(
    history: &[HistorySample],
    ftp: Watts,
    scales: Scales,
    theme: &Theme,
    bounds: Bounds<Pixels>,
) -> Vec<(Path, Hsla)> {
    let width = f32::from(bounds.size.width);
    let columns = width.max(1.0) as usize;
    let reduced =
        |samples: &[HistorySample], frame: Frame, value: fn(&HistorySample) -> Option<f32>| {
            let points: Vec<Point> = samples
                .iter()
                .filter_map(|s| value(s).map(|v| frame.place(s.at, v)))
                .filter(|p| p.x >= 0.0)
                .collect();
            decimate(&points, columns)
        };
    let power = |s: &HistorySample| s.power.map(|w| f32::from(w.0));
    let target = |s: &HistorySample| s.target.map(|w| f32::from(w.0));
    let heart_rate = |s: &HistorySample| s.heart_rate.map(|b| f32::from(b.0));

    let mut paths = Vec::new();
    // The area takes the colour of the zone asked for, which is steady where
    // the measured power flickers across a zone boundary.
    let zone_of = |s: &HistorySample| {
        let watts = s.target.or(s.power).unwrap_or_default();
        Zone::of(watts.as_f64(), ftp)
    };
    // A run also ends where data is missing, so that no line bridges a gap.
    let power_key = |s: &HistorySample| (zone_of(s), s.power.is_some());
    for ((zone, _), samples) in runs(history, power_key) {
        let points = reduced(samples, scales.power, power);
        let fill = theme.zone_fill(zone).opacity(theme.area_alpha);
        paths.extend(area(bounds, &points).map(|p| (p, fill)));
        // Mid-toned on the light theme, so that the dark target line stands out.
        paths.extend(line(bounds, &points, stroke::LINE).map(|p| (p, theme.zone_fill(zone))));
    }
    for (_, samples) in runs(history, |s| s.target.is_some()) {
        let points = reduced(samples, scales.power, target);
        paths.extend(line(bounds, &points, stroke::LINE).map(|p| (p, theme.target)));
    }
    for (_, samples) in runs(history, |s| s.heart_rate.is_some()) {
        let points = reduced(samples, scales.heart_rate, heart_rate);
        paths.extend(line(bounds, &points, stroke::LINE).map(|p| (p, theme.heart_rate)));
    }
    paths
}

/// The chart with its legend and axes.
#[derive(IntoElement)]
pub struct LiveChart {
    snapshot: RideSnapshot,
    cache: ChartCache,
}

impl LiveChart {
    /// A chart of the snapshot's history.
    pub fn new(snapshot: &RideSnapshot, cache: &ChartCache) -> Self {
        Self {
            snapshot: snapshot.clone(),
            cache: cache.clone(),
        }
    }
}

/// A legend entry; its swatch shows each colour the curve can take.
fn legend_item(name: &str, colours: &[Hsla], cx: &App) -> impl IntoElement {
    div()
        .flex()
        .items_center()
        .gap(space::SM)
        .child(
            div().flex().children(
                colours
                    .iter()
                    .map(|&colour| div().w(space::SM).h(space::XS).bg(colour)),
            ),
        )
        .child(label(name, cx))
}

/// Labels of one axis, placed at their heights beside the plot.
fn axis(values: impl Iterator<Item = (String, f32)>, colour: Hsla) -> gpui::Div {
    div()
        .relative()
        .flex_none()
        .w(extent::AXIS)
        .h_full()
        .text_size(text::LABEL)
        .text_color(colour)
        .children(values.map(|(content, height)| {
            div()
                .absolute()
                .w_full()
                .flex()
                .justify_center()
                .top(relative(1.0 - height))
                // Centre the text on its grid line.
                .mt(-space::SM)
                .child(content)
        }))
}

impl RenderOnce for LiveChart {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let scales = Scales::new(&self.snapshot);
        let ftp = self.snapshot.ftp;
        let ftp_height = scales.power.height_of(f32::from(ftp.0));
        let grid: Vec<u16> = (0..)
            .map(|i| i * POWER_STEP as u16)
            .take_while(|&w| f32::from(w) <= scales.power.high)
            .collect();
        let power_axis = grid
            .iter()
            .filter(|&&w| w > 0)
            .map(|&w| (w.to_string(), scales.power.height_of(f32::from(w))));
        let heart_axis = (1..)
            .map(|i| HEART_RATE_RANGE.0 as u16 + i * HEART_RATE_STEP)
            .take_while(|&b| f32::from(b) < HEART_RATE_RANGE.1)
            .map(|b| (b.to_string(), scales.heart_rate.height_of(f32::from(b))));

        let history = Arc::clone(&self.snapshot.history);
        let cache = self.cache;
        let paint_theme = theme.clone();
        let grid_heights: Vec<f32> = grid
            .iter()
            .map(|&w| scales.power.height_of(f32::from(w)))
            .collect();
        let plot = canvas(
            move |bounds, _, _| {
                let mut slot = cache.0.borrow_mut();
                let fresh = slot.as_ref().filter(|built| {
                    Arc::ptr_eq(&built.history, &history)
                        && built.bounds == bounds
                        && built.theme == paint_theme
                });
                if let Some(built) = fresh {
                    return Rc::clone(&built.paths);
                }
                let paths: Rc<[(Path, Hsla)]> =
                    build(&history, ftp, scales, &paint_theme, bounds).into();
                *slot = Some(Built {
                    history,
                    bounds,
                    theme: paint_theme,
                    paths: Rc::clone(&paths),
                });
                paths
            },
            {
                let theme = theme.clone();
                move |bounds, paths: Rc<[(Path, Hsla)]>, window, _| {
                    for &height in &grid_heights {
                        horizontal_line(bounds, height, theme.border, false, window);
                    }
                    for (path, colour) in paths.iter() {
                        window.paint_path(path.clone(), *colour);
                    }
                    horizontal_line(bounds, ftp_height, theme.faint, true, window);
                }
            },
        )
        .size_full();

        div()
            .flex()
            .flex_col()
            .flex_1()
            .min_h(extent::CHART_MIN)
            .px(space::LG)
            .pt(space::SM)
            .pb(space::MD)
            .gap(space::MD)
            .child(
                div()
                    .flex()
                    .justify_between()
                    .child(
                        div()
                            .flex()
                            .gap(space::LG)
                            .child(legend_item(
                                "Power W, by target zone",
                                &[
                                    theme.zone_fill(Zone::Z2),
                                    theme.zone_fill(Zone::Z3),
                                    theme.zone_fill(Zone::Z4),
                                ],
                                cx,
                            ))
                            .child(legend_item("Target", &[theme.target; 2], cx))
                            .child(legend_item("Heart rate bpm", &[theme.heart_rate; 2], cx)),
                    )
                    .child(label(
                        &format!("Last {} min · FTP dashed", WINDOW.as_secs() / 60),
                        cx,
                    )),
            )
            .child(
                div()
                    .flex()
                    .flex_1()
                    .min_h_0()
                    .child(axis(power_axis, theme.faint))
                    .child(div().flex_1().h_full().child(plot))
                    .child(axis(heart_axis, theme.heart_rate.opacity(AXIS_TINT))),
            )
    }
}

fn horizontal_line(
    bounds: Bounds<Pixels>,
    height: f32,
    colour: Hsla,
    dashed: bool,
    window: &mut Window,
) {
    let mut path = PathBuilder::stroke(px(stroke::HAIRLINE));
    if dashed {
        path = path.dash_array(&[px(stroke::DASH), px(stroke::DASH)]);
    }
    path.move_to(to_screen(bounds, Point { x: 0.0, y: height }));
    path.line_to(to_screen(bounds, Point { x: 1.0, y: height }));
    if let Ok(path) = path.build() {
        window.paint_path(path, colour);
    }
}
