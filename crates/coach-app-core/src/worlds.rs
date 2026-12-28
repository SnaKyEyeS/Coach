//! The virtual worlds as places to ride: what there is to choose from, and the road
//! of each as a course, so that the rider's speed follows its hills.
//!
//! # A world on disk
//!
//! A directory of the catalogue with a `world.json`:
//!
//! ```json
//! {
//!   "id": "larch_climb",
//!   "name": "The Larch Climb",
//!   "description": "Alpine forest",
//!   "route": "route.json",
//!   "length_m": 2982,
//!   "climb_m": 180
//! }
//! ```
//!
//! `route` is a file beside it. `length_m` and `climb_m` may be left out: what is
//! shown is what the route gives, and a figure that is far from it is reported.
//! Fields that are not known are ignored, as the rest is the renderer's business.
//!
//! `road_width_m` is how wide the road is drawn, in metres, where it is narrowest: races are
//! ridden on so much of it. Without it, or with null, it is an ordinary road of 6 m.
//!
//! `anchor` is the real place it is laid at, if it has one: `{"place", "lat", "lon"}`, where
//! the start of the route is. North is the top of its plan, where z gets smaller. Rides there
//! have positions, for a map of them elsewhere.
//!
//! `map` is a picture of its land from above, in two colourings: `{"dark", "light", "west",
//! "east", "south", "north", "paper": {"dark", "light"}}`, two files beside it, where their
//! edges are in the metres of the plan, and the colour around them. North is up on it, too.
//! Without it the road is drawn on the plain ground.
//!
//! The route has `points`, each `[x east, z south, elevation]` in metres, and `loop`,
//! which says that the last point leads to the first.
//!
//! # The same road as the renderer's
//!
//! What the rider feels at a distance must be what he sees there. So the road is
//! built from the points exactly as `core/route.gd` of the renderer does it: a spline
//! through them, a sample every 2 m measured on the flat, the elevation smoothed
//! twice over 42 m. Distances are those of the renderer, on the flat: on a slope of
//! 10 % that is half a percent less than along the road.
//!
//! A loop goes on without a jump. An open route starts again at its beginning, as the
//! renderer shows it.

use std::fs;
use std::path::{Path, PathBuf};

use coach_core::course::{AfterTheEnd, Course, CourseError, CoursePoint};
use coach_core::model::settings::{WORLDS_DIRECTORY, WORLDS_QUALITY};
use coach_core::race::lane::WIDEST_M;
use coach_core::units::Metres;
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use crate::anchor::Anchor;
use crate::app::{App, Core, lock};
use crate::course::{self, Frame, Loaded};
use crate::error::Result;
use crate::reply::{Reply, Watch};
use crate::route_preview::MapBackdrop;
use crate::view::format::{climbs_text, distance, height};

const DESCRIPTOR: &str = "world.json";
/// Metres between two samples of the road.
const STEP: f64 = 2.0;
/// Points taken from the spline between two points of the route.
const FINE: u32 = 80;
/// Samples to either side over which the elevation is smoothed, and how often.
const REACH: usize = 10;
const PASSES: usize = 2;
/// Points of the map, about.
const MAP_POINTS: usize = 400;
/// How far a figure of the descriptor may be from the route's.
const TOLERANCE: f64 = 0.02;
/// Shorter is no road.
const SHORTEST_M: f64 = 100.0;
/// More points than any route has.
const MOST_POINTS: usize = 100_000;

/// The worlds there are.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct WorldsState {
    /// Where they were looked for; none if nothing says where.
    pub directory: Option<String>,
    /// The same.
    pub directory_path: Option<String>,
    /// Why there; none if nothing says where.
    pub directory_from: Option<WorldsFrom>,
    /// That in a sentence: "Chosen in the settings."
    pub directory_text: String,
    /// How well they are to be drawn: a tier of the renderer, as the setting
    /// `worlds.quality` has it.
    pub quality: String,
    /// The worlds, by name.
    pub worlds: Vec<WorldCard>,
    /// What is wrong with those that are not among them, or not as they say.
    pub problems: Vec<String>,
}

/// What says where the worlds are.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WorldsFrom {
    /// The rider has chosen the folder in the settings.
    Settings,
    /// Whoever started the app has named it.
    Launch,
    /// It is the app's own, installed with it.
    App,
}

impl WorldsFrom {
    fn sentence(self) -> &'static str {
        match self {
            Self::Settings => "Chosen in the settings.",
            Self::Launch => "Given when the app was started.",
            Self::App => "The app's own, installed with it.",
        }
    }
}

/// Where the worlds are, and what says so.
fn place(core: &Core, reader: &Reader<'_>) -> Result<Option<(PathBuf, WorldsFrom)>> {
    let chosen = reader.setting(&WORLDS_DIRECTORY)?;
    Ok(match chosen.trim() {
        "" => {
            let given = core.options.worlds.clone();
            given.map(|directory| (directory, core.options.worlds_from))
        }
        chosen => Some((PathBuf::from(chosen), WorldsFrom::Settings)),
    })
}

/// The folder that is used while the setting is empty, in words; none if it is not.
pub(crate) fn in_use(core: &Core, reader: &Reader<'_>) -> Result<Option<String>> {
    Ok(match place(core, reader)? {
        Some((_, WorldsFrom::Settings)) => None,
        Some((directory, from)) => Some(format!("{}. {}", directory.display(), from.sentence())),
        None => Some(NOWHERE.to_owned()),
    })
}

const NOWHERE: &str = "No folder of worlds came with the app, and none is chosen.";

/// That the folder the rider has chosen holds no world, in words; none if it holds one,
/// or if he has chosen none.
pub(crate) fn none_found(core: &Core, reader: &Reader<'_>) -> Result<Option<&'static str>> {
    let state = load(core, reader, false)?;
    let is_chosen = state.directory_from == Some(WorldsFrom::Settings);
    Ok((is_chosen && state.worlds.is_empty()).then_some("No worlds found in this folder."))
}

/// A world to choose.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct WorldCard {
    /// What it is chosen by.
    pub id: String,
    /// Its name.
    pub name: String,
    /// It in a line.
    pub description: String,
    /// Length of its road, of one lap.
    pub length_m: f64,
    /// Metres climbed on it, in one lap.
    pub climb_m: f64,
    /// Whether it leads back to its start; otherwise it begins again there.
    pub is_loop: bool,
    /// The length in words: "11 km".
    pub length_text: String,
    /// Metres climbed on it, in one lap.
    pub ascent_m: f64,
    /// That in words: "166 m".
    pub ascent_text: String,
    /// How many climbs it has, in words: "7 climbs".
    pub climbs_text: String,
    /// The path of its route file.
    pub route: String,
    /// The same.
    pub route_path: String,
    /// The path of a still picture of it; none if it has none.
    pub picture: Option<String>,
    /// The real place it is laid at: "Lac de Roselend, Beaufortain"; none if it has none.
    pub place_text: Option<String>,
}

/// The worlds with their roads.
#[derive(Default)]
pub(crate) struct Catalogue {
    directory: Option<PathBuf>,
    worlds: Vec<(WorldCard, Loaded)>,
    problems: Vec<String>,
}

#[derive(Deserialize)]
struct Descriptor {
    id: String,
    name: String,
    description: String,
    route: String,
    length_m: Option<f64>,
    climb_m: Option<f64>,
    road_width_m: Option<f64>,
    /// The name of a file beside it.
    picture: Option<String>,
    /// What along its road has a name.
    #[serde(default)]
    landmarks: Vec<Named>,
    /// Read by itself: a world is worth more than its place.
    #[serde(default)]
    anchor: serde_json::Value,
    /// The same.
    #[serde(default)]
    map: serde_json::Value,
}

/// The map of a world, as its file has it.
#[derive(Deserialize)]
struct LandMap {
    dark: String,
    light: String,
    west: f64,
    east: f64,
    south: f64,
    north: f64,
    paper: Paper,
}

#[derive(Deserialize)]
struct Paper {
    dark: String,
    light: String,
}

impl LandMap {
    /// Reads it, or says what is wrong with it.
    fn of(said: &serde_json::Value, directory: &Path) -> std::result::Result<Self, String> {
        let map = Self::deserialize(said).map_err(|error| error.to_string())?;
        let edges = [map.west, map.east, map.south, map.north];
        let is_area = edges.iter().all(|edge| edge.is_finite())
            && map.west < map.east
            && map.south < map.north;
        if !is_area {
            return Err("its edges are not those of an area".to_owned());
        }
        let is_colour = |text: &String| {
            let digits = text.strip_prefix('#');
            digits.is_some_and(|d| d.len() == 6 && d.bytes().all(|b| b.is_ascii_hexdigit()))
        };
        if ![&map.paper.dark, &map.paper.light]
            .into_iter()
            .all(is_colour)
        {
            return Err("its paper is no colour like \"#23272b\"".to_owned());
        }
        for file in [&map.dark, &map.light] {
            if !(is_own(file) && directory.join(file).is_file()) {
                return Err(format!("it has no picture \"{file}\" of its own"));
            }
        }
        Ok(map)
    }

    /// Whether a place to the east and to the north is on it.
    fn holds(&self, (east, north): (f64, f64)) -> bool {
        (self.west..=self.east).contains(&east) && (self.south..=self.north).contains(&north)
    }

    /// In the scale of the road's map.
    fn under(self, frame: &Frame, directory: &Path) -> MapBackdrop {
        let (west, south) = frame.place((self.west, self.south));
        let (east, north) = frame.place((self.east, self.north));
        let path = |file: &str| directory.join(file).display().to_string();
        MapBackdrop {
            dark_path: path(&self.dark),
            light_path: path(&self.light),
            west,
            east,
            south,
            north,
            dark_paper: self.paper.dark,
            light_paper: self.paper.light,
        }
    }
}

#[derive(Deserialize)]
struct Route {
    points: Vec<[f64; 3]>,
    #[serde(default, rename = "loop")]
    is_loop: bool,
}

#[derive(Deserialize)]
struct Named {
    name: String,
    /// Metres from the start of the lap.
    at_m: f64,
}

/// The road of a world.
struct Road {
    course: Course,
    /// East and north of some of its samples.
    places: Vec<(f64, f64)>,
}

/// Godot's `cubic_interpolate`: a Catmull-Rom spline from `b` to `c`.
fn spline(a: f64, b: f64, c: f64, d: f64, t: f64) -> f64 {
    0.5 * (2.0 * b
        + (c - a) * t
        + (2.0 * a - 5.0 * b + 4.0 * c - d) * t * t
        + (3.0 * b - 3.0 * c + d - a) * t * t * t)
}

/// Builds the road as the renderer does (`Route._build`), and lays it at its place.
fn road(route: &Route, anchor: Option<&Anchor>) -> std::result::Result<Road, String> {
    let points = &route.points;
    let count = points.len();
    let least = if route.is_loop { 3 } else { 2 };
    if !(least..=MOST_POINTS).contains(&count) {
        return Err(format!("it has {count} points"));
    }
    if points.iter().flatten().any(|value| !value.is_finite()) {
        return Err("a point is not a number".to_owned());
    }
    let last = count - 1;
    let segments = if route.is_loop { count } else { last };
    let mut dense = Vec::with_capacity(segments * FINE as usize);
    for i in 0..segments {
        let [before, from, to, after] = if route.is_loop {
            [i + last, i, i + 1, i + 2].map(|index| points[index % count])
        } else {
            [i.saturating_sub(1), i, i + 1, i + 2].map(|index| points[index.min(last)])
        };
        for k in 0..FINE {
            let t = f64::from(k) / f64::from(FINE);
            let along = |axis: usize| spline(before[axis], from[axis], to[axis], after[axis], t);
            dense.push([along(0), along(1), from[2] + (to[2] - from[2]) * t]);
        }
    }
    let mut samples = even(&dense);
    for _ in 0..PASSES {
        smooth(&mut samples, route.is_loop);
    }
    let apart = |a: &[f64; 3], b: &[f64; 3]| {
        let squares = a.iter().zip(b).map(|(a, b)| (a - b).powi(2));
        squares.sum::<f64>().sqrt()
    };
    if route.is_loop
        && samples.len() > 2
        && apart(&samples[samples.len() - 1], &samples[0]) < STEP / 2.0
    {
        samples.pop();
    }
    let start = samples.first().copied().unwrap_or_default();
    let lay = |[x, z, _]: &[f64; 3]| anchor.map(|anchor| anchor.lay(x - start[0], z - start[1]));
    let mut road: Vec<CoursePoint> = (0..)
        .zip(&samples)
        .map(|(index, sample)| CoursePoint {
            distance: Metres(f64::from(index) * STEP),
            altitude: Metres(sample[2]),
            position: lay(sample),
        })
        .collect();
    if route.is_loop
        && let (Some(first), Some(last)) = (road.first(), road.last())
    {
        // The closing piece counts as one step.
        road.push(CoursePoint {
            distance: Metres(last.distance.0 + STEP),
            ..*first
        });
    }
    let course = Course::new(road).map_err(|error: CourseError| error.to_string())?;
    let length = course.length().0;
    if length < SHORTEST_M {
        return Err(format!("it is only {length} m long"));
    }
    Ok(Road {
        course: course.repeating(),
        places: samples
            .iter()
            .step_by((samples.len() / MAP_POINTS).max(1))
            .map(|[x, z, _]| (*x, -z))
            .collect(),
    })
}

/// A sample every [`STEP`] metres, measured on the flat.
fn even(dense: &[[f64; 3]]) -> Vec<[f64; 3]> {
    let mut samples = Vec::new();
    samples.extend(dense.first().copied());
    let mut carried = 0.0;
    for pair in dense.windows(2) {
        let (mut from, to) = (pair[0], pair[1]);
        let mut left = (to[0] - from[0]).hypot(to[1] - from[1]);
        while carried + left >= STEP {
            let share = (STEP - carried) / left;
            for axis in 0..3 {
                from[axis] += (to[axis] - from[axis]) * share;
            }
            samples.push(from);
            left -= STEP - carried;
            carried = 0.0;
        }
        carried += left;
    }
    samples
}

/// The elevation of each sample becomes the mean of those around it.
fn smooth(samples: &mut [[f64; 3]], is_loop: bool) {
    let heights: Vec<f64> = samples.iter().map(|sample| sample[2]).collect();
    let count = heights.len();
    for (index, sample) in samples.iter_mut().enumerate() {
        sample[2] = if is_loop {
            let around = 0..=2 * REACH;
            // Large enough to stay above zero, whatever the number of samples.
            let base = index + count * REACH - REACH;
            let sum: f64 = around.map(|offset| heights[(base + offset) % count]).sum();
            sum / (2 * REACH + 1) as f64
        } else {
            let around = index.saturating_sub(REACH)..(index + REACH + 1).min(count);
            let length = around.len() as f64;
            heights[around].iter().sum::<f64>() / length
        };
    }
}

fn read<T: for<'de> Deserialize<'de>>(path: &Path) -> std::result::Result<T, String> {
    let text = fs::read_to_string(path).map_err(|error| error.to_string())?;
    serde_json::from_str(&text).map_err(|error| error.to_string())
}

/// Whether this is a plain name: a world does not read what is not its own.
fn is_own(file: &str) -> bool {
    let file = Path::new(file);
    file.components().count() == 1 && file.file_name().is_some()
}

/// Reads one world; what is not as it says goes to `problems`.
fn world(
    directory: &Path,
    problems: &mut Vec<String>,
) -> std::result::Result<(WorldCard, Loaded), String> {
    let descriptor: Descriptor =
        read(&directory.join(DESCRIPTOR)).map_err(|why| format!("{DESCRIPTOR}: {why}"))?;
    let is_blank = |text: &str| text.trim().is_empty();
    if is_blank(&descriptor.id) || is_blank(&descriptor.name) {
        return Err(format!("{DESCRIPTOR}: the id or the name is empty"));
    }
    let picture = descriptor.picture.and_then(|file| {
        let path = directory.join(&file);
        let is_there = is_own(&file) && path.is_file();
        if !is_there {
            let name = &descriptor.name;
            problems.push(format!("{name} has no picture \"{file}\" of its own."));
        }
        is_there.then(|| path.display().to_string())
    });
    let file = Path::new(&descriptor.route);
    if !is_own(&descriptor.route) {
        return Err(format!("{DESCRIPTOR}: the route is not the name of a file"));
    }
    let path = directory.join(file);
    let route: Route = read(&path).map_err(|why| format!("{}: {why}", descriptor.route))?;
    let anchor = match &descriptor.anchor {
        serde_json::Value::Null => None,
        said => {
            let anchor = Anchor::deserialize(said).ok().filter(Anchor::is_usable);
            if anchor.is_none() {
                problems.push(format!(
                    "{} is laid at a place that is none: rides there have no positions.",
                    descriptor.name
                ));
            }
            anchor
        }
    };
    let road =
        road(&route, anchor.as_ref()).map_err(|why| format!("{}: {why}", descriptor.route))?;
    let course = match descriptor.road_width_m {
        None => road.course,
        Some(width_m) if width_m > 0.0 && width_m <= WIDEST_M => {
            road.course.on_a_road_of(Metres(width_m))
        }
        Some(width_m) => {
            problems.push(format!(
                "{} says that its road is {width_m} m wide: it is taken for an ordinary one.",
                descriptor.name
            ));
            road.course
        }
    };
    let (length_m, climb_m) = (course.length().0, course.ascent().0);
    for (what, said, is) in [
        ("long", descriptor.length_m, length_m),
        ("of climbing", descriptor.climb_m, climb_m),
    ] {
        if let Some(said) = said.filter(|said| (said - is).abs() > (is * TOLERANCE).max(5.0)) {
            problems.push(format!(
                "{} says that it is {said:.0} m {what}, and its route is {is:.0} m.",
                descriptor.name
            ));
        }
    }
    let mut view = course::view(descriptor.name.clone(), &course);
    view.map = course::map_of(&road.places);
    let frame = Frame::around(&road.places);
    let backdrop = match &descriptor.map {
        serde_json::Value::Null => None,
        said => match LandMap::of(said, directory) {
            Ok(map) => {
                if !road.places.iter().all(|place| map.holds(*place)) {
                    problems.push(format!(
                        "The map of {} does not hold all of its road.",
                        descriptor.name
                    ));
                }
                Some(map.under(&frame, directory))
            }
            Err(why) => {
                problems.push(format!(
                    "The map of {} is not shown: {why}.",
                    descriptor.name
                ));
                None
            }
        },
    };
    let card = WorldCard {
        id: descriptor.id,
        name: descriptor.name,
        description: descriptor.description,
        length_m,
        climb_m,
        is_loop: course.after_the_end() == AfterTheEnd::Loop,
        length_text: distance(length_m),
        ascent_m: climb_m,
        ascent_text: height(climb_m),
        climbs_text: String::new(),
        route: path.display().to_string(),
        route_path: path.display().to_string(),
        picture,
        place_text: anchor.map(|anchor| anchor.place),
    };
    let named = descriptor
        .landmarks
        .into_iter()
        .map(|one| (one.name, one.at_m));
    let loaded = Loaded::new(course, view).of_world(&frame, backdrop);
    let (loaded, beyond) = loaded.with_landmarks(named.collect());
    problems.extend(beyond.iter().map(|name| {
        let world = &loaded.view.name;
        format!("{world}: \"{name}\" is beyond the end of its road and is not shown.")
    }));
    let climbs_text = climbs_text(loaded.climbs.len());
    Ok((
        WorldCard {
            climbs_text,
            ..card
        },
        loaded,
    ))
}

fn look_in(directory: PathBuf) -> Catalogue {
    let mut catalogue = Catalogue::default();
    match fs::read_dir(&directory) {
        Ok(entries) => {
            let mut places: Vec<PathBuf> = entries
                .filter_map(|entry| Some(entry.ok()?.path()))
                .filter(|path| path.join(DESCRIPTOR).is_file())
                .collect();
            places.sort();
            for place in places {
                match world(&place, &mut catalogue.problems) {
                    Ok((card, _)) if catalogue.find(&card.id).is_some() => {
                        let id = &card.id;
                        catalogue.problems.push(format!(
                            "{}: there is another world \"{id}\"",
                            place.display()
                        ));
                    }
                    Ok(world) => catalogue.worlds.push(world),
                    Err(why) => catalogue
                        .problems
                        .push(format!("{}: {why}", place.display())),
                }
            }
        }
        Err(error) => catalogue
            .problems
            .push(format!("{}: {error}", directory.display())),
    }
    catalogue
        .worlds
        .sort_by(|(a, _), (b, _)| a.name.cmp(&b.name));
    catalogue.directory = Some(directory);
    catalogue
}

impl Catalogue {
    /// The world with this identifier, or with this name.
    fn find(&self, world: &str) -> Option<&(WorldCard, Loaded)> {
        let is_it = |pick: fn(&WorldCard) -> &str| {
            self.worlds
                .iter()
                .find(|(card, _)| pick(card).eq_ignore_ascii_case(world))
        };
        is_it(|card| &card.id).or_else(|| is_it(|card| &card.name))
    }
}

/// The worlds with their roads, by name.
pub(crate) fn all(core: &Core) -> Vec<(WorldCard, Loaded)> {
    lock(&core.worlds).worlds.clone()
}

/// A world with its road, by its identifier or its name; `None` if it is not in the
/// catalogue.
pub(crate) fn find(core: &Core, world: &str) -> Option<(WorldCard, Loaded)> {
    lock(&core.worlds).find(world).cloned()
}

/// A world, by its identifier or its name; `None` if it is not in the catalogue.
pub(crate) fn card_of(core: &Core, world: &str) -> Option<WorldCard> {
    let catalogue = lock(&core.worlds);
    catalogue.find(world).map(|(card, _)| card.clone())
}

/// The road of a world; `None` if it is not in the catalogue.
pub(crate) fn road_of(core: &Core, world: &str) -> Option<Loaded> {
    let catalogue = lock(&core.worlds);
    catalogue.find(world).map(|(_, loaded)| loaded.clone())
}

/// Looks for the worlds, unless that was done in this directory already.
pub(crate) fn load(core: &Core, reader: &Reader<'_>, is_forced: bool) -> Result<WorldsState> {
    let (directory, directory_from) = place(core, reader)?.unzip();
    let quality = reader.setting(&WORLDS_QUALITY)?;
    let mut catalogue = lock(&core.worlds);
    if is_forced || catalogue.directory != directory {
        *catalogue = directory.map(look_in).unwrap_or_default();
    }
    let directory_path = catalogue.directory.as_ref();
    Ok(WorldsState {
        directory_path: directory_path.map(|directory| directory.display().to_string()),
        directory_from,
        directory_text: directory_from
            .map_or(NOWHERE, WorldsFrom::sentence)
            .to_owned(),
        quality,
        directory: catalogue
            .directory
            .as_ref()
            .map(|directory| directory.display().to_string()),
        worlds: catalogue
            .worlds
            .iter()
            .map(|(card, _)| card.clone())
            .collect(),
        problems: catalogue.problems.clone(),
    })
}

impl App {
    /// The worlds to choose from.
    #[must_use]
    pub fn worlds(&self) -> Watch<WorldsState> {
        self.core().states.worlds.watch()
    }

    /// Looks for the worlds again, after some were added or changed.
    pub fn reload_worlds(&self) -> Reply<()> {
        self.submit(|core| {
            let worlds = core
                .store
                .read(|reader| Ok(load(core, reader, true)))
                .map_err(crate::AppError::from)??;
            core.states.worlds.publish(worlds);
            // Its line under the folder goes by what was found.
            let settings = core
                .store
                .read(|reader| Ok(crate::settings::load(core, reader)))
                .map_err(crate::AppError::from)??;
            core.states.settings.publish(settings);
            crate::prepare::refresh(core);
            crate::home::refresh(core);
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Metres of a degree of latitude and of longitude, by the usual series: another way than
    /// that of the code.
    fn degrees(latitude: f64) -> (f64, f64) {
        let l = latitude.to_radians();
        (
            111_132.954 - 559.822 * (2.0 * l).cos() + 1.175 * (4.0 * l).cos(),
            111_412.84 * l.cos() - 93.5 * (3.0 * l).cos() + 0.118 * (5.0 * l).cos(),
        )
    }

    /// The owner: north is up everywhere. So a ride goes the way on Earth that it goes on the
    /// map of the world.
    #[test]
    fn every_world_lies_where_it_says_with_north_up() -> std::result::Result<(), String> {
        let worlds = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/world/worlds");
        let mut count = 0;
        for entry in fs::read_dir(worlds).map_err(|error| error.to_string())? {
            let directory = entry.map_err(|error| error.to_string())?.path();
            let said: serde_json::Value = read(&directory.join(DESCRIPTOR))?;
            let id = &said["id"];
            let mut problems = Vec::new();
            let (_, loaded) = world(&directory, &mut problems)?;
            assert!(problems.is_empty(), "{problems:?}");
            let anchor = &said["anchor"];
            let (Some(lat), Some(lon)) = (anchor["lat"].as_f64(), anchor["lon"].as_f64()) else {
                return Err(format!("{id} is nowhere"));
            };
            assert_eq!(
                anchor.as_object().map(|anchor| anchor.len()),
                Some(3),
                "{id}"
            );
            let points = loaded.course.points();
            let places = points.iter().map(|point| point.position);
            let places: Vec<_> = places.collect::<Option<_>>().ok_or("no positions")?;
            // The ride begins at the anchor.
            assert!((places[0].latitude - lat).abs() < 1e-9, "{id}");
            assert!((places[0].longitude - lon).abs() < 1e-9, "{id}");

            // Every place of the plan is as far to the north and to the east as on Earth.
            let route: Route = read(&directory.join("route.json"))?;
            let plan = road(&route, None)?.places;
            let every = (places.len() - 1) / MAP_POINTS;
            for (index, (x, up)) in plan.iter().enumerate() {
                let place = places[index * every.max(1)];
                let (north, east) = (up - plan[0].1, x - plan[0].0);
                let (of_north, _) = degrees(f64::midpoint(lat, place.latitude));
                let (_, of_east) = degrees(f64::midpoint(lat, place.latitude));
                let off_north = (place.latitude - lat) * of_north - north;
                let off_east = (place.longitude - lon) * of_east - east;
                // A thousandth of the way there, and a hand's breadth.
                let most = 0.1 + north.hypot(east) / 1000.0;
                assert!(
                    off_north.abs() < most,
                    "{id} {index}: {off_north} of {north}"
                );
                assert!(off_east.abs() < most, "{id} {index}: {off_east} of {east}");
            }
            count += 1;
        }
        assert_eq!(count, 9);
        Ok(())
    }

    fn circle(radius: f64, rise: f64) -> Route {
        let points = (0..36).map(|i| {
            let turn = f64::from(i) * std::f64::consts::TAU / 36.0;
            [
                radius * turn.cos(),
                radius * turn.sin(),
                rise / 2.0 * (1.0 - turn.cos()),
            ]
        });
        Route {
            points: points.collect(),
            is_loop: true,
        }
    }

    #[test]
    fn a_loop_is_as_long_as_it_is_and_closes() -> std::result::Result<(), String> {
        let road = road(&circle(200.0, 30.0), None)?;
        let around = std::f64::consts::TAU * 200.0;
        let length = road.course.length().0;
        assert!((length - around).abs() < 5.0, "{length} {around}");
        assert_eq!(length % STEP, 0.0);
        assert_eq!(road.course.after_the_end(), AfterTheEnd::Loop);
        // Smoothing takes a little off the top.
        assert!((29.0..=30.0).contains(&road.course.ascent().0));
        // The seam is as smooth as the rest.
        let gradient = |at: f64| road.course.gradient_at(Metres(at), Metres(20.0)).0;
        assert!((gradient(length - 1.0) - gradient(1.0)).abs() < 0.2);
        Ok(())
    }

    #[test]
    fn an_open_road_begins_again() -> std::result::Result<(), String> {
        let climb = Route {
            points: (0..11)
                .map(|i| [0.0, f64::from(i) * -100.0, f64::from(i) * 5.0])
                .collect(),
            is_loop: false,
        };
        let road = road(&climb, None)?;
        // The renderer's last sample lies before the last point.
        assert_eq!(road.course.length(), Metres(998.0));
        assert_eq!(road.course.after_the_end(), AfterTheEnd::Again);
        let gradient = road.course.gradient_at(Metres(500.0), Metres(20.0)).0;
        assert!((gradient - 5.0).abs() < 0.05, "{gradient}");
        // North is up on the map.
        assert_eq!(road.places.first(), Some(&(0.0, 0.0)));
        assert!(road.places.last().is_some_and(|(_, north)| *north > 980.0));
        Ok(())
    }

    #[test]
    fn what_is_no_road_is_refused() {
        let route = |points: Vec<[f64; 3]>, is_loop| Route { points, is_loop };
        assert!(road(&route(vec![[0.0; 3]], false), None).is_err());
        assert!(road(&route(vec![[0.0; 3], [f64::NAN, 0.0, 0.0]], false), None).is_err());
        // All in one place.
        assert!(road(&route(vec![[1.0; 3]; 5], true), None).is_err());
    }
}
