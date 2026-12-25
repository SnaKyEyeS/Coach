//! A route as it is shown before a ride: its figures, its map and its profile, ready to draw.
//!
//! There is one shape for it, [`RoutePreview`], wherever a route is shown: every picker has
//! those of all there are, and the area `chosen_route` that of the one the next ride goes
//! along. That is an area of its own, and not a part of `preparation`: it is large, and
//! changes with the choice only, while `preparation` is told again for every device that
//! comes and goes.

use std::sync::Arc;

use coach_core::course::{AfterTheEnd, Climb, Course, LatLon};
use coach_core::units::Metres;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::course::{Landmark, Loaded, Slice, Steepness, gradient};
use crate::reply::Watch;
use crate::review::FigureLine;
use crate::ride::RoadClimb;
use crate::view::format::{climbs_text, distance, height, road_length};

/// Places of the track of an imported route, at most.
const TRACK: usize = 400;
/// Metres over which the gradient of a coloured piece is measured, at least; on a long route
/// so many steps go into its whole length. A climb has a few, however short it is.
const BAND_M: f64 = 100.0;
const BANDS_MOST: f64 = 400.0;
const BANDS_LEAST: f64 = 4.0;

/// A route as it is shown before a ride, wherever that is: in the pickers and on the page
/// before the ride. It is one lap of a road that has laps; whoever shows several, repeats it.
///
/// North is up, and nothing is turned. Shares of the way are from 0, its start, to 1.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RoutePreview {
    /// Its length.
    pub length_m: f64,
    /// That in words: "11 km".
    pub length_text: String,
    /// What it climbs.
    pub ascent_m: f64,
    /// That in words: "166 m".
    pub ascent_text: String,
    /// Its length and its climb in a line: "14 km · 429 m ↑".
    pub facts_text: String,
    /// Its lowest altitude.
    pub lowest_m: f64,
    /// That in words.
    pub lowest_text: String,
    /// Its highest altitude.
    pub highest_m: f64,
    /// That in words.
    pub highest_text: String,
    /// The gradient of its steepest 100 m.
    pub steepest_percent: f32,
    /// That in words: "14 % at its steepest".
    pub steepest_text: String,
    /// Its figures as they stand in a row, each with its name: "14.4 km", "distance a lap".
    pub figures: Vec<FigureLine>,
    /// What stands at the start of its profile: "0 km".
    pub start_text: String,
    /// What stands at its end: "14.4 km".
    pub end_text: String,
    /// How many climbs it has.
    pub climb_count: usize,
    /// That in words: "7 climbs".
    pub climbs_text: String,
    /// They themselves, in order.
    pub climbs: Vec<RoadClimb>,
    /// What along it has a name, to be written on its map.
    pub landmarks: Vec<Landmark>,
    /// Whether its end is its start.
    pub is_loop: bool,
    /// The coloured pieces of its profile: the climbs, by their gradient, in their order.
    /// Between them it has no colour.
    pub bands: Vec<ProfileBand>,
    /// Its profile in slices of equal length.
    pub slices: Vec<Slice>,
    /// The road seen from above, as in [`CourseView::map`](crate::course::CourseView::map).
    pub map: Vec<(f32, f32)>,
    /// How many metres one unit of that is, for a scale.
    pub map_unit_m: f64,
    /// The picture that lies under it; none without one. The line is then drawn on the plain
    /// ground.
    pub backdrop: Option<MapBackdrop>,
    /// Where on Earth it is; none for a road that is nowhere, or only laid somewhere. Such a
    /// route can be shown over a map of the streets: `open_route_map`.
    pub track: Option<Track>,
}

/// A coloured piece of a profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ProfileBand {
    /// Where it begins, as a share of the way.
    pub from: f32,
    /// Where it ends.
    pub to: f32,
    /// Its colour. A dip in a climb has that of an easy road.
    pub steepness: Steepness,
    /// Its mean gradient: "8 %".
    pub text: String,
}

/// The map of a world, drawn for it, in a dark and a light picture of the same land.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapBackdrop {
    /// The path of the dark one.
    pub dark_path: String,
    /// The path of the light one.
    pub light_path: String,
    /// Its left edge, in the scale of the route's map, as all four. They may lie beyond 0 and
    /// 1.
    pub west: f64,
    /// Its right edge.
    pub east: f64,
    /// Its lower edge.
    pub south: f64,
    /// Its upper edge.
    pub north: f64,
    /// The colour around the dark one, where the pane is larger: "#23272b".
    pub dark_paper: String,
    /// The colour around the light one.
    pub light_paper: String,
}

/// The route the next ride goes along, whether a picker is open or not.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ChosenRouteState {
    /// It; none if it is not there any more.
    pub route: Option<ShownRoute>,
}

/// The route that is chosen, with the world it goes through.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ShownRoute {
    /// The world; none for the plain screen.
    pub world_id: Option<String>,
    /// The route, within its world.
    pub route_id: String,
    /// Its title: the name of the world, or of the route without one.
    pub title: String,
    /// It in a line: "A high pass at first light: eight hairpins to the col".
    pub about_text: String,
    /// The path of the world's picture; none without one.
    pub picture_path: Option<String>,
    /// What to draw of it; none for the flat road, and for a file that cannot be read.
    pub preview: Option<Arc<RoutePreview>>,
    /// Why it cannot be shown, if so.
    pub problem_text: Option<String>,
}

/// Where on Earth a route is, to be drawn over a map. All in degrees.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Track {
    /// Latitude and longitude along it, from its start to its end.
    pub points: Vec<(f64, f64)>,
    /// Its southernmost latitude.
    pub south: f64,
    /// Its westernmost longitude.
    pub west: f64,
    /// Its northernmost latitude.
    pub north: f64,
    /// Its easternmost longitude.
    pub east: f64,
}

fn rounded(value: f64, decimals: i32) -> f64 {
    let scale = 10_f64.powi(decimals);
    (value * scale).round() / scale
}

fn track(course: &Course) -> Option<Track> {
    // The end of a road that begins again would be its start.
    let last = course.points().last()?.position?;
    let length = course.length().0;
    let places = (0..TRACK - 1)
        .map(|index| course.position_at(Metres(length * index as f64 / (TRACK - 1) as f64)));
    let places: Vec<_> = places.chain([Some(last)]).collect::<Option<_>>()?;
    // A metre is enough.
    let degrees = |value| rounded(value, 5);
    let least =
        |pick: fn(&LatLon) -> f64| degrees(places.iter().map(pick).fold(f64::MAX, f64::min));
    let most = |pick: fn(&LatLon) -> f64| degrees(places.iter().map(pick).fold(f64::MIN, f64::max));
    Some(Track {
        south: least(|place| place.latitude),
        west: least(|place| place.longitude),
        north: most(|place| place.latitude),
        east: most(|place| place.longitude),
        points: places
            .iter()
            .map(|place| (degrees(place.latitude), degrees(place.longitude)))
            .collect(),
    })
}

/// The coloured pieces: the climbs, in short steps of which neighbours of one colour are
/// joined. One that goes on in the next lap is continued at the start.
fn bands(course: &Course, climbs: &[Climb]) -> Vec<ProfileBand> {
    let length = course.length().0;
    let step = (length / BANDS_MOST).max(BAND_M);
    let mut bands = Vec::new();
    for climb in climbs {
        let (foot, top) = (climb.start.0, climb.end.0);
        let count = ((top - foot) / step).round().max(BANDS_LEAST);
        let at = |index: usize| foot + (top - foot) * index as f64 / count;
        let mut runs: Vec<(f64, f64, Steepness)> = Vec::new();
        for index in 0..count as usize {
            let (from, to) = (at(index), at(index + 1));
            // A dip is a part of the climb.
            let steepness = Steepness::of(gradient(course, from, to).0).max(Steepness::Easy);
            match runs.last_mut() {
                Some(run) if run.2 == steepness => run.1 = to,
                _ => runs.push((from, to, steepness)),
            }
        }
        for (from, to, steepness) in runs {
            let text = format!("{:.0} %", gradient(course, from, to).0 + 0.0);
            for lap in [0.0, 1.0] {
                let from = (from / length - lap).max(0.0);
                let to = (to / length - lap).min(1.0);
                // Less than a ten-thousandth of the way is not seen.
                if to - from >= 1e-4 {
                    bands.push(ProfileBand {
                        from: rounded(from, 4) as f32,
                        to: rounded(to, 4) as f32,
                        steepness,
                        text: text.clone(),
                    });
                }
            }
        }
    }
    bands.sort_by(|a, b| a.from.total_cmp(&b.from));
    bands
}

/// The figures, in the order they are shown.
fn figures(loaded: &Loaded, steepest: f32) -> Vec<FigureLine> {
    let view = &loaded.view;
    let climbs = loaded.climbs.len();
    let has_laps = loaded.course.after_the_end() != AfterTheEnd::Over;
    let of_lap = |name: &str| match has_laps {
        true => format!("{name} a lap"),
        false => name.to_owned(),
    };
    let highest = f64::from(view.highest_m);
    [
        (
            "distance",
            of_lap("distance"),
            view.length_m,
            road_length(view.length_m),
        ),
        (
            "climbing",
            of_lap("climbing"),
            view.ascent_m,
            height(view.ascent_m),
        ),
        (
            "highest",
            "highest point".to_owned(),
            highest,
            height(highest),
        ),
        (
            "steepest",
            "steepest 100 m".to_owned(),
            f64::from(steepest),
            format!("{steepest:.0} %"),
        ),
        (
            "climbs",
            if climbs == 1 { "climb" } else { "climbs" }.to_owned(),
            climbs as f64,
            climbs.to_string(),
        ),
    ]
    .map(|(key, name, value, text)| FigureLine {
        key: key.to_owned(),
        name,
        value: Some(value),
        text,
    })
    .into()
}

pub(crate) fn preview(loaded: &Loaded) -> RoutePreview {
    let view = &loaded.view;
    let (lowest_m, highest_m) = (f64::from(view.lowest_m), f64::from(view.highest_m));
    // Downhill all the way it is none, and no "-0 %".
    let steepest = loaded.course.steepest().0.max(0.0);
    let climbs: Vec<_> = loaded.climbs.iter().map(RoadClimb::from).collect();
    let climb_count = loaded.climbs.len();
    // A card is some hundred pixels wide.
    let short = |value: f32| rounded(f64::from(value), 3) as f32;
    RoutePreview {
        length_m: view.length_m,
        length_text: distance(view.length_m),
        ascent_m: view.ascent_m,
        ascent_text: height(view.ascent_m),
        facts_text: format!("{} · {} ↑", distance(view.length_m), height(view.ascent_m)),
        lowest_m,
        lowest_text: height(lowest_m),
        highest_m,
        highest_text: height(highest_m),
        steepest_percent: steepest,
        steepest_text: format!("{:.0} % at its steepest", steepest),
        climb_count,
        climbs_text: climbs_text(climb_count),
        landmarks: loaded.landmarks.to_vec(),
        figures: figures(loaded, steepest),
        start_text: "0 km".to_owned(),
        end_text: road_length(view.length_m),
        bands: bands(&loaded.course, &loaded.climbs),
        climbs,
        is_loop: view.is_loop,
        slices: view
            .slices
            .iter()
            .map(|slice| Slice {
                from: short(slice.from),
                to: short(slice.to),
                ..*slice
            })
            .collect(),
        map: view
            .map
            .iter()
            .map(|&(x, y)| (short(x), short(y)))
            .collect(),
        map_unit_m: rounded(loaded.map_unit_m, 1),
        backdrop: loaded.backdrop.clone(),
        // Where a world is laid, no map of the streets shows its road.
        track: (!loaded.is_elsewhere)
            .then(|| track(&loaded.course))
            .flatten(),
    }
}

impl App {
    /// The route the next ride goes along, with what to draw of it.
    #[must_use]
    pub fn chosen_route(&self) -> Watch<ChosenRouteState> {
        self.core().states.chosen_route.watch()
    }
}

#[cfg(test)]
mod tests {
    use coach_core::course::{CourseError, CoursePoint};
    use coach_core::units::GradePercent;

    use super::*;

    fn seen(bands: &[ProfileBand]) -> Vec<(f32, f32, Steepness, &str)> {
        let bands = bands.iter();
        bands
            .map(|b| (b.from, b.to, b.steepness, b.text.as_str()))
            .collect()
    }

    /// A climb, for as far as the course goes.
    fn from(start: f64, end: f64) -> Climb {
        Climb {
            start: Metres(start),
            end: Metres(end),
            gain: Metres(0.0),
            average: GradePercent(0.0),
            steepest: GradePercent(0.0),
            stretches: Vec::new(),
        }
    }

    #[test]
    fn a_climb_is_coloured_ramp_by_ramp() -> Result<(), CourseError> {
        let road = [
            (1000.0, 0.0),
            (300.0, 10.0),
            (100.0, -1.0),
            (600.0, 7.0),
            (8000.0, -0.5),
        ];
        let road = road.map(|(m, g)| (Metres(m), GradePercent(g)));
        let course = Course::from_gradients(&road)?;
        assert_eq!(
            seen(&bands(&course, &[from(1000.0, 2000.0)])),
            [
                (0.1, 0.13, Steepness::Steep, "10 %"),
                // Down a little, and still the climb.
                (0.13, 0.14, Steepness::Easy, "-1 %"),
                (0.14, 0.2, Steepness::Hard, "7 %"),
            ]
        );
        Ok(())
    }

    #[test]
    fn the_shortest_climb_of_a_long_route_has_its_colour() -> Result<(), CourseError> {
        let road = [
            (80_000.0, 0.0),
            (200.0, 12.0),
            (200.0, 5.0),
            (79_600.0, 0.0),
        ];
        let road = road.map(|(m, g)| (Metres(m), GradePercent(g)));
        let course = Course::from_gradients(&road)?;
        let bands = bands(&course, &[from(80_000.0, 80_400.0)]);
        assert_eq!(
            seen(&bands),
            [
                (0.5, 0.5013, Steepness::Steep, "12 %"),
                (0.5013, 0.5025, Steepness::Moderate, "5 %"),
            ]
        );
        Ok(())
    }

    #[test]
    fn a_climb_over_the_end_of_a_lap_is_coloured_at_both_ends() -> Result<(), CourseError> {
        let heights = [
            (0.0, 10.0),
            (200.0, 30.0),
            (600.0, 0.0),
            (800.0, 0.0),
            (1000.0, 10.0),
        ];
        let points = heights.map(|(distance, altitude)| CoursePoint {
            distance: Metres(distance),
            altitude: Metres(altitude),
            position: None,
        });
        let course = Course::new(points.into())?.repeating();
        assert_eq!(
            seen(&bands(&course, &[from(800.0, 1200.0)])),
            [
                (0.0, 0.2, Steepness::Steep, "10 %"),
                (0.8, 1.0, Steepness::Moderate, "5 %"),
            ]
        );
        Ok(())
    }
}
