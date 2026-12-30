//! A course as it is drawn: its profile, its map, and what comes next.

use std::sync::{Arc, OnceLock};

use coach_core::course::{AfterTheEnd, Climb, Course};
use coach_core::units::{GradePercent, Metres};
use coach_sync::route::open_route;
use serde::{Deserialize, Serialize};

use crate::app::Core;
use crate::context::CourseChoice;
use crate::error::{AppError, Result};
use crate::route_preview::{self, MapBackdrop, RoutePreview};
use crate::view::format::road_length;

/// Slices of the profile: fine enough for a wide screen.
const SLICES: usize = 200;
/// The name of a course that has none.
const MADE_UP: &str = "Made-up course";
/// Points of the map.
const MAP_POINTS: usize = 400;
/// What is shown of the road ahead, and in which steps, in metres.
const AHEAD_M: f64 = 1000.0;
const AHEAD_STEP_M: f64 = 200.0;

/// How steep a piece of road is, in the classes the profile is coloured by.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Steepness {
    /// Below 0 %.
    Downhill,
    /// 0 to 3 %.
    Easy,
    /// 3 to 6 %.
    Moderate,
    /// 6 to 9 %.
    Hard,
    /// 9 % and more.
    Steep,
}

impl Steepness {
    pub(crate) fn of(gradient: f32) -> Self {
        match gradient {
            g if g < 0.0 => Self::Downhill,
            g if g < 3.0 => Self::Easy,
            g if g < 6.0 => Self::Moderate,
            g if g < 9.0 => Self::Hard,
            _ => Self::Steep,
        }
    }
}

/// A slice of the profile, from one height to another.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Slice {
    /// Height at its start, 0 at the lowest place of the course and 1 at the
    /// highest.
    pub from: f32,
    /// Height at its end.
    pub to: f32,
    /// How steep it is.
    pub steepness: Steepness,
}

/// A course as it is drawn.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CourseView {
    /// Its name.
    pub name: String,
    /// Its length in metres.
    pub length_m: f64,
    /// What it climbs, in metres.
    pub ascent_m: f64,
    /// Its lowest altitude in metres.
    pub lowest_m: f32,
    /// Its highest altitude in metres.
    pub highest_m: f32,
    /// Whether it begins again when it is over: a world. Its length is then that of
    /// one lap.
    pub is_repeating: bool,
    /// Whether its end is its start.
    pub is_loop: bool,
    /// The profile in slices of equal length.
    pub slices: Vec<Slice>,
    /// The road seen from above: x to the east and y to the north, both from 0 to 1
    /// in the same scale. Empty if the course has no places.
    pub map: Vec<(f32, f32)>,
}

/// A course that can be ridden and drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Loaded {
    pub(crate) course: Arc<Course>,
    pub(crate) view: Arc<CourseView>,
    pub(crate) climbs: Arc<[Climb]>,
    pub(crate) landmarks: Arc<[Landmark]>,
    /// How many metres one unit of its map is.
    pub(crate) map_unit_m: f64,
    /// What lies under that map.
    pub(crate) backdrop: Option<MapBackdrop>,
    /// It is not there where its positions say, or that is not for a map of the streets here:
    /// the road of a world, or one that was ridden.
    pub(crate) is_elsewhere: bool,
    /// Made when it is first looked at, once for all who have this road.
    preview: Arc<OnceLock<Arc<RoutePreview>>>,
}

/// Something along a road that has a name.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Landmark {
    /// Its name.
    pub name: String,
    /// Where it is, in metres from the start of the lap.
    pub at_m: f64,
    /// That in words: "7.9 km".
    pub at_text: String,
    /// The same as a share of the way, 0 to 1.
    pub position: f32,
    /// Where that is on the map: to the east, in the scale of the map.
    pub x: f32,
    /// To the north.
    pub y: f32,
}

impl Loaded {
    pub(crate) fn new(course: Course, view: CourseView) -> Self {
        Self {
            climbs: course.climbs().into(),
            landmarks: Arc::default(),
            map_unit_m: Frame::around(&places(&course)).size,
            backdrop: None,
            is_elsewhere: false,
            preview: Arc::default(),
            course: Arc::new(course),
            view: Arc::new(view),
        }
    }

    /// What to show of it.
    pub(crate) fn preview(&self) -> Arc<RoutePreview> {
        let make = || Arc::new(route_preview::preview(self));
        Arc::clone(self.preview.get_or_init(make))
    }

    /// The same as the road of a world, whose map has this scale and lies on this.
    pub(crate) fn of_world(self, frame: &Frame, backdrop: Option<MapBackdrop>) -> Self {
        Self {
            map_unit_m: frame.size,
            backdrop,
            ..self.elsewhere()
        }
    }

    /// The same, not to be shown over a map of the streets.
    pub(crate) fn elsewhere(self) -> Self {
        Self {
            is_elsewhere: true,
            ..self
        }
    }

    /// The same road with these names along it, each with its metres from the start. What
    /// lies beyond the end is given back.
    pub(crate) fn with_landmarks(mut self, named: Vec<(String, f64)>) -> (Self, Vec<String>) {
        let (length, map) = (self.view.length_m, &self.view.map);
        let is_there = |at: f64| (0.0..=length).contains(&at);
        let place = |at: f64| {
            let last = map.len().saturating_sub(1);
            let index = (at / length * last as f64).round() as usize;
            map.get(index.min(last)).copied().unwrap_or_default()
        };
        let (known, beyond): (Vec<_>, Vec<_>) =
            named.into_iter().partition(|(_, at)| is_there(*at));
        let landmark = |(name, at_m)| {
            let (x, y) = place(at_m);
            Landmark {
                name,
                at_m,
                at_text: road_length(at_m),
                position: (at_m / length) as f32,
                x,
                y,
            }
        };
        self.landmarks = known.into_iter().map(landmark).collect();
        (self, beyond.into_iter().map(|(name, _)| name).collect())
    }
}

/// What comes at some distance.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Ahead {
    /// In how many metres.
    pub in_m: f64,
    /// The gradient of the 200 m from there.
    pub gradient_percent: f32,
    /// How steep that is.
    pub steepness: Steepness,
}

/// Mean gradient of a stretch of road.
pub(crate) fn gradient(course: &Course, from: f64, to: f64) -> GradePercent {
    course.gradient_at(Metres(f64::midpoint(from, to)), Metres(to - from))
}

/// The next kilometre from here, in steps of 200 m; less near the end of a course
/// that does not begin again.
pub(crate) fn ahead(course: &Course, here: f64) -> Vec<Ahead> {
    let end = course.length().0;
    let mut in_m = 0.0;
    let mut road = Vec::new();
    let is_repeating = course.after_the_end() != AfterTheEnd::Over;
    while in_m < AHEAD_M && (is_repeating || here + in_m < end) {
        let from = here + in_m;
        let to = from + AHEAD_STEP_M;
        let to = if is_repeating { to } else { to.min(end) };
        let gradient = gradient(course, from, to);
        road.push(Ahead {
            in_m,
            gradient_percent: gradient.0,
            steepness: Steepness::of(gradient.0),
        });
        in_m += AHEAD_STEP_M;
    }
    road
}

/// Where the course goes on Earth, in metres to the east and to the north; empty if it is
/// nowhere.
fn places(course: &Course) -> Vec<(f64, f64)> {
    /// Metres of a degree of latitude, on average.
    const DEGREE: f64 = 111_195.0;
    let length = course.length().0;
    let places: Option<Vec<(f64, f64)>> = (0..=MAP_POINTS)
        .map(|i| {
            let at = Metres(length * i as f64 / MAP_POINTS as f64);
            let place = course.position_at(at)?;
            Some((place.longitude, place.latitude))
        })
        .collect();
    let places = places.unwrap_or_default();
    let Some(&(_, latitude)) = places.first() else {
        return Vec::new();
    };
    // Meridians come closer towards the poles: good enough for a day's ride.
    let shrink = latitude.to_radians().cos();
    let places = places.into_iter();
    places
        .map(|(x, y)| (x * shrink * DEGREE, y * DEGREE))
        .collect()
}

/// The square a map is drawn in: its corner in the south-west and its side. North is up.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Frame {
    west: f64,
    south: f64,
    size: f64,
}

impl Frame {
    /// Around places to the east and to the north, in any one unit; around none it is
    /// nothing.
    pub(crate) fn around(places: &[(f64, f64)]) -> Self {
        let least = |pick: fn(&(f64, f64)) -> f64| places.iter().map(pick).reduce(f64::min);
        let most = |pick: fn(&(f64, f64)) -> f64| places.iter().map(pick).reduce(f64::max);
        let (Some(west), Some(south), Some(east), Some(north)) =
            (least(|p| p.0), least(|p| p.1), most(|p| p.0), most(|p| p.1))
        else {
            return Self {
                west: 0.0,
                south: 0.0,
                size: 0.0,
            };
        };
        Self {
            west,
            south,
            size: (east - west).max(north - south).max(1e-9),
        }
    }

    /// Where a place is in it.
    pub(crate) fn place(&self, (east, north): (f64, f64)) -> (f64, f64) {
        (
            (east - self.west) / self.size,
            (north - self.south) / self.size,
        )
    }
}

/// Places in any one unit, east and north, as a map.
pub(crate) fn map_of(places: &[(f64, f64)]) -> Vec<(f32, f32)> {
    let frame = Frame::around(places);
    places
        .iter()
        .map(|place| frame.place(*place))
        .map(|(x, y)| (x as f32, y as f32))
        .collect()
}

/// The altitude so far along a course, up to its end: there, that of the end itself, and
/// not of the start of the next lap.
pub(crate) fn altitude_until_end(course: &Course, at: f64) -> f64 {
    match course.points().last() {
        Some(last) if at >= last.distance.0 => last.altitude.0,
        _ => course.altitude_at(Metres(at)).0,
    }
}

pub(crate) fn view(name: String, course: &Course) -> CourseView {
    let length = course.length().0;
    let at = |slice: usize| length * slice as f64 / SLICES as f64;
    let altitudes: Vec<f32> = (0..=SLICES)
        .map(|slice| altitude_until_end(course, at(slice)) as f32)
        .collect();
    let lowest_m = altitudes.iter().copied().fold(f32::MAX, f32::min);
    let highest_m = altitudes.iter().copied().fold(f32::MIN, f32::max);
    // A flat road lies at the bottom.
    let height = |altitude: f32| (altitude - lowest_m) / (highest_m - lowest_m).max(1.0);
    let slices = (0..SLICES)
        .map(|slice| Slice {
            from: height(altitudes[slice]),
            to: height(altitudes[slice + 1]),
            steepness: Steepness::of(gradient(course, at(slice), at(slice + 1)).0),
        })
        .collect();
    CourseView {
        name,
        length_m: length,
        ascent_m: course.ascent().0,
        lowest_m,
        highest_m,
        map: map_of(&places(course)),
        is_repeating: course.after_the_end() != AfterTheEnd::Over,
        is_loop: course.after_the_end() == AfterTheEnd::Loop,
        slices,
    }
}

/// What a course is called; `None` if it is not there any more.
pub(crate) fn name_of(core: &Core, choice: &CourseChoice) -> Result<Option<String>> {
    Ok(match choice {
        CourseChoice::Library(id) => {
            let info = core.store.read(|reader| reader.find(*id))?;
            info.map(|info| info.data.name)
        }
        CourseChoice::MadeUp(_) => Some(MADE_UP.to_owned()),
    })
}

/// Said wherever a route is spoken of whose file cannot be read.
pub(crate) const UNREADABLE: &str = "The file of this route cannot be read.";

/// Notes for the log why a course cannot be read. What the rider is told of it.
pub(crate) fn unreadable(core: &Core, choice: &CourseChoice, cause: &AppError) -> String {
    match choice {
        CourseChoice::Library(id) => {
            let cause = cause.detail();
            (core.options.log)(&format!("the route {id} cannot be read: {cause}"));
            UNREADABLE.to_owned()
        }
        // Only for development tools, whose user wants to know.
        CourseChoice::MadeUp(_) => cause.to_string(),
    }
}

/// Reads or makes a course.
pub(crate) fn load(core: &Core, choice: &CourseChoice) -> Result<Loaded> {
    let (name, course, named) = match choice {
        CourseChoice::Library(id) => {
            let info = core.store.read(|reader| reader.get(*id))?.data;
            let route = open_route(&core.store, &info)?;
            (info.name, route.course, route.named)
        }
        CourseChoice::MadeUp(stretches) => {
            let stretches: Vec<_> = stretches
                .iter()
                .map(|&(length, gradient)| (Metres(length), GradePercent(gradient)))
                .collect();
            let course = Course::from_gradients(&stretches).map_err(|error| {
                AppError::Invalid(format!("This road cannot be made: {error}."))
            })?;
            (MADE_UP.to_owned(), course, Vec::new())
        }
    };
    let view = view(name, &course);
    Ok(Loaded::new(course, view).with_landmarks(named).0)
}

#[cfg(test)]
mod tests {
    use coach_core::course::{CourseError, CoursePoint, LatLon};

    use super::*;

    #[test]
    fn a_course_is_drawn_by_its_steepness() -> std::result::Result<(), CourseError> {
        let stretches = [(1000.0, 0.0), (1000.0, 10.0), (2000.0, -5.0)];
        let stretches = stretches.map(|(m, g)| (Metres(m), GradePercent(g)));
        let course = Course::from_gradients(&stretches)?;
        let view = view("Hill".to_owned(), &course);
        assert_eq!(view.slices.len(), SLICES);
        let at = |share: f64| view.slices[(share * SLICES as f64) as usize].steepness;
        assert_eq!(
            [at(0.1), at(0.4), at(0.9)],
            [Steepness::Easy, Steepness::Steep, Steepness::Downhill]
        );
        assert!((view.highest_m - 99.5).abs() < 0.1, "{}", view.highest_m);
        // The descent ends a little below the start.
        assert!(view.slices[0].from < 0.01 && view.slices[199].to == 0.0);
        assert_eq!(view.slices[99].to, 1.0);
        assert!(view.map.is_empty());

        let road = ahead(&course, 700.0);
        assert_eq!(road.len(), 5);
        assert_eq!(road[0].steepness, Steepness::Easy);
        // Half of the second 200 m climbs.
        assert!((road[1].gradient_percent - 5.0).abs() < 0.1, "{road:?}");
        assert_eq!(road[2].steepness, Steepness::Steep);
        assert_eq!(ahead(&course, 3900.0).len(), 1);
        assert!(ahead(&course, 4000.0).is_empty());
        Ok(())
    }

    #[test]
    fn a_map_keeps_its_proportions() -> std::result::Result<(), CourseError> {
        // North, then as far east: at 60° a degree of longitude is half as long.
        let point = |distance: f64, latitude: f64, longitude: f64| CoursePoint {
            distance: Metres(distance),
            altitude: Metres(0.0),
            position: Some(LatLon {
                latitude,
                longitude,
            }),
        };
        let course = Course::new(vec![
            point(0.0, 60.0, 5.0),
            point(1000.0, 60.01, 5.0),
            point(2000.0, 60.01, 5.02),
        ])?;
        let map = view("Corner".to_owned(), &course).map;
        let close =
            |(x, y): (f32, f32), at: (f32, f32)| (x - at.0).abs() < 0.01 && (y - at.1).abs() < 0.01;
        assert!(close(map[0], (0.0, 0.0)));
        assert!(close(map[MAP_POINTS / 2], (0.0, 1.0)));
        assert!(close(map[MAP_POINTS], (1.0, 1.0)), "{:?}", map[MAP_POINTS]);
        Ok(())
    }
}
