//! Routes from GPX files, as a [`Course`] that can be ridden.
//!
//! A track (`<trk>`, its segments joined) is taken, or else a route (`<rte>`).
//! Distance is measured on the WGS-84 ellipsoid between the points; how the
//! altitudes become a road is described at [`Smoothing`]. The distance of the
//! course is along the road, slope included, as [`Course`] wants it.
//!
//! The file itself is kept in the directory of courses and read again when the
//! course is ridden, so a change of the smoothing applies to every route.

mod folder;
mod geodesic;
mod named;
mod profile;

use std::fs;
use std::io::Write as _;

use coach_core::course::{Course, CourseError, CoursePoint, LatLon};
use coach_core::model::settings::ROUTE_SMOOTHING;
use coach_core::model::{CourseInfo, Record, Source};
use coach_core::problem::{Problem, Problems, Report};
use coach_core::units::Metres;
use coach_store::Store;
use roxmltree::Node;

use crate::hash::hex_hash;
use crate::xml::{child_text, parse, place};

pub use folder::{RouteFile, RouteFolder, Stamp};
pub(crate) use geodesic::distance;
pub(crate) use profile::Profile;
pub use profile::Smoothing;

/// Points closer to the last one than this are left out: a receiver that stands
/// still draws a knot.
const CLOSEST_M: f64 = 2.0;
/// A road does not jump this far from one point to the next.
const FURTHEST_M: f64 = 20_000.0;
/// Shortest and longest route.
const LENGTHS_M: std::ops::RangeInclusive<f64> = 20.0..=2_000_000.0;
/// Below and above any road there is.
const ALTITUDES_M: std::ops::RangeInclusive<f64> = -500.0..=7_000.0;

/// A route read from a file.
#[derive(Debug, Clone, PartialEq)]
pub struct Route {
    /// Its name, if the file has one.
    pub name: Option<String>,
    /// The road.
    pub course: Course,
    /// Whether the file has altitudes. Without, the road is flat.
    pub has_altitude: bool,
    /// The places named in it that lie on the road, in the order they come: a name, and metres
    /// from the start.
    pub named: Vec<(String, f64)>,
    /// What the file has and the route has not, with its place.
    pub left_out: Vec<Problem>,
}

struct Point {
    position: LatLon,
    altitude: Option<f64>,
}

/// So many wrong points are told; what comes after them is not looked at.
const MOST_WRONG: usize = 100;
/// Longest name of a place along a road, in characters.
const LONGEST_NAME: usize = 60;

/// Reads a GPX file.
///
/// # Errors
/// Everything that is wrong with it, each with its line.
pub fn read_gpx(text: &str, smoothing: Smoothing) -> Result<Route, Problems> {
    let document = parse(text.trim_start_matches('\u{feff}'))?;
    let root = document.root_element();
    if root.tag_name().name() != "gpx" {
        return Err(Problems::one(
            place(root),
            "is not a GPX file: it must be <gpx>",
        ));
    }
    let children = |node: Node<'_, '_>, name: &'static str| -> Vec<_> {
        node.children()
            .filter(move |child| child.tag_name().name() == name)
            .map(|child| child.id())
            .collect()
    };
    let mut lines: Vec<(Node<'_, '_>, Vec<Node<'_, '_>>)> = Vec::new();
    for (line, point) in [("trk", "trkpt"), ("rte", "rtept")] {
        for id in children(root, line) {
            let Some(node) = document.get_node(id) else {
                continue;
            };
            let points: Vec<_> = node
                .descendants()
                .filter(|child| child.tag_name().name() == point)
                .collect();
            if points.len() >= 2 {
                lines.push((node, points));
            }
        }
    }
    let mut lines = lines.into_iter();
    let Some((line, nodes)) = lines.next() else {
        return Err(Problems::one(
            place(root),
            "has no track or route with two points",
        ));
    };
    let mut left_out: Vec<Problem> = lines
        .map(|(node, _)| Problem {
            path: place(node),
            message: "is left out: only the first track is taken".to_owned(),
        })
        .collect();

    let mut report = Report::default();
    let mut points = Vec::with_capacity(nodes.len());
    let mut wrong = 0;
    for node in nodes {
        let mut own = Report::default();
        points.extend(read_point(node, &mut own));
        if !own.is_clean() {
            // Finding the line takes a walk from the start of the file: only for a point
            // that needs it, and not for a file full of them.
            report.field(&place(node), |report| read_point(node, report));
            wrong += 1;
            if wrong == MOST_WRONG {
                break;
            }
        }
    }
    report.finish()?;
    let has_altitude = points.iter().any(|point| point.altitude.is_some());
    if !has_altitude {
        left_out.push(Problem {
            path: place(line),
            message: "has no altitudes: the road is taken as flat".to_owned(),
        });
    }
    let course = road(&points, smoothing).map_err(|message| Problems::one(place(line), message))?;
    let waypoints = root.children().filter(|n| n.tag_name().name() == "wpt");
    let mut named = Vec::new();
    for waypoint in waypoints {
        // Without a name there is nothing to show.
        let Some(name) = child_text(waypoint, "name") else {
            continue;
        };
        let found = match read_point(waypoint, &mut Report::default()) {
            Some(point) => named::along(&course, point.position),
            None => Err("its place cannot be read".to_owned()),
        };
        match found {
            Ok(at) => named.push((name.chars().take(LONGEST_NAME).collect(), at)),
            Err(why) if left_out.len() < MOST_WRONG => left_out.push(Problem {
                path: place(waypoint),
                message: format!("\"{name}\" is left out: {why}"),
            }),
            Err(_) => {}
        }
    }
    named.sort_by(|(_, a), (_, b)| a.total_cmp(b));
    let name = child_text(line, "name").or_else(|| {
        let metadata = root
            .children()
            .find(|n| n.tag_name().name() == "metadata")?;
        child_text(metadata, "name")
    });
    Ok(Route {
        name: name.map(str::to_owned),
        course,
        has_altitude,
        named,
        left_out,
    })
}

/// Reads a point; none if it has no place. What is wrong with it goes to `report`.
fn read_point(node: Node<'_, '_>, report: &mut Report) -> Option<Point> {
    let mut degrees = |name: &str, most: f64| {
        let text = node.attribute(name).unwrap_or_default();
        let value = text.trim().parse::<f64>().ok();
        let value = value.filter(|value| (-most..=most).contains(value));
        report.ensure(
            value.is_some(),
            name,
            format!("must be degrees from -{most} to {most}, not \"{text}\""),
        );
        value
    };
    let (latitude, longitude) = (degrees("lat", 90.0), degrees("lon", 180.0));
    let altitude = child_text(node, "ele").and_then(|text| {
        let value = text.parse::<f64>().ok();
        let value = value.filter(|value| ALTITUDES_M.contains(value));
        report.ensure(
            value.is_some(),
            "ele",
            format!("must be metres from -500 to 7000, not \"{text}\""),
        );
        value
    });
    Some(Point {
        position: LatLon {
            latitude: latitude?,
            longitude: longitude?,
        },
        altitude,
    })
}

/// Makes the road through the points.
fn road(points: &[Point], smoothing: Smoothing) -> Result<Course, String> {
    // Horizontal distance and position of the points that are kept.
    let mut line: Vec<(f64, LatLon)> = Vec::new();
    let mut heights: Vec<(f64, f64)> = Vec::new();
    for (index, point) in points.iter().enumerate() {
        let covered = match line.last() {
            None => 0.0,
            Some((covered, last)) => {
                let step = distance(*last, point.position);
                if step < CLOSEST_M {
                    continue;
                }
                if step > FURTHEST_M {
                    return Err(format!(
                        "jumps {:.0} km at point {}: that is no road",
                        step / 1000.0,
                        index + 1
                    ));
                }
                covered + step
            }
        };
        line.push((covered, point.position));
        heights.extend(point.altitude.map(|altitude| (covered, altitude)));
    }
    let length = line.last().map_or(0.0, |last| last.0);
    if !LENGTHS_M.contains(&length) {
        return Err(format!("is {length:.0} m long: must be 20 m to 2000 km"));
    }
    // Before the first known altitude and behind the last it stays the same.
    let first = heights.first().map_or(0.0, |first| first.1);
    let last = heights.last().map_or(0.0, |last| last.1);
    if heights.first().is_none_or(|first| first.0 > 0.0) {
        heights.insert(0, (0.0, first));
    }
    if heights.last().is_none_or(|last| last.0 < length) {
        heights.push((length, last));
    }
    let profile = Profile::new(&heights, smoothing);
    course(&line, &profile).map_err(|error| error.to_string())
}

fn course(line: &[(f64, LatLon)], profile: &Profile) -> Result<Course, CourseError> {
    let mut next = 1;
    let mut along = 0.0;
    let mut previous: Option<f64> = None;
    let points = profile
        .altitudes
        .iter()
        .enumerate()
        .map(|(index, &altitude)| {
            let horizontal = index as f64 * profile.step;
            while next + 1 < line.len() && line[next].0 < horizontal {
                next += 1;
            }
            let ((from, a), (to, b)) = (line[next - 1], line[next]);
            let share = ((horizontal - from) / (to - from)).clamp(0.0, 1.0);
            if let Some(previous) = previous.replace(altitude) {
                along += profile.step.hypot(altitude - previous);
            }
            CoursePoint {
                distance: Metres(along),
                altitude: Metres(altitude),
                position: Some(LatLon {
                    latitude: a.latitude + (b.latitude - a.latitude) * share,
                    longitude: a.longitude + (b.longitude - a.longitude) * share,
                }),
            }
        });
    Course::new(points.collect())
}

/// Why a route could not be taken in or read again.
#[derive(Debug, thiserror::Error)]
pub enum RouteError {
    /// The file is not a route that can be ridden.
    #[error("{0}")]
    File(#[from] Problems),
    /// It is not text.
    #[error("the file is not UTF-8 text")]
    NotText,
    /// Its copy cannot be written or read.
    #[error("the route could not be kept or read: {0}")]
    Io(#[from] std::io::Error),
    /// The store refused.
    #[error(transparent)]
    Store(#[from] coach_store::Error),
}

/// The smoothing the rider has chosen.
///
/// # Errors
/// [`coach_store::Error`].
pub fn smoothing(store: &Store) -> Result<Smoothing, coach_store::Error> {
    let reach = store.read(|reader| reader.setting(&ROUTE_SMOOTHING))?;
    Ok(Smoothing {
        reach_m: reach as f64,
        ..Smoothing::default()
    })
}

/// Takes a GPX file into the library: keeps it as it is among the courses and
/// notes its name, length and climbing. `name` is used if the file has none.
/// A file that is there already is not taken twice: its entry is returned.
///
/// # Errors
/// [`RouteError`].
pub fn import_route(
    store: &Store,
    bytes: &[u8],
    name: &str,
) -> Result<(Record<CourseInfo>, Route), RouteError> {
    let text = std::str::from_utf8(bytes).map_err(|_| RouteError::NotText)?;
    let route = read_gpx(text, smoothing(store)?)?;
    let file = format!("{}.gpx", hex_hash(bytes));
    let known = store.read(|reader| reader.all::<CourseInfo>())?;
    if let Some(known) = known.into_iter().find(|course| course.data.file == file) {
        return Ok((known, route));
    }
    let directory = store.data_dir().courses();
    fs::create_dir_all(&directory)?;
    let temporary = directory.join(format!("{file}.tmp"));
    let mut copy = fs::File::create(&temporary)?;
    copy.write_all(bytes)?;
    copy.sync_all()?;
    fs::rename(&temporary, directory.join(&file))?;
    let name = route.name.as_deref().unwrap_or(name);
    let info = CourseInfo {
        name: name.chars().take(200).collect(),
        file,
        length_m: route.course.length().0,
        ascent_m: route.course.ascent().0,
        note: String::new(),
    };
    let record = store.write(|writer| writer.insert(Source::Import, info))?;
    Ok((record, route))
}

/// Reads a course of the library, to ride it.
///
/// # Errors
/// [`RouteError`].
pub fn open_route(store: &Store, course: &CourseInfo) -> Result<Route, RouteError> {
    let text = fs::read_to_string(store.data_dir().courses().join(&course.file))?;
    Ok(read_gpx(&text, smoothing(store)?)?)
}
