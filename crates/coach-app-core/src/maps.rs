//! The map under an imported route, while that is looked at.
//!
//! The rider opens one route large: its line is there at once, and the tiles come under it as
//! they arrive. Only those of this picture are asked for, and none any more once it is closed
//! ([`coach_sync::tiles`] has the rules). Places are worked out here: an interface only draws.

use std::path::PathBuf;
use std::sync::{Arc, Weak};

use coach_core::course::{Course, LatLon};
use coach_core::model::settings::{MAPS_SERVER, MAPS_SHOWN};
use coach_core::model::{CourseInfo, Id};
use coach_core::units::Metres;
use coach_sync::tiles::{
    ATTRIBUTION, Frame, Spot, Surroundings, Tile, TileError, Tiles, View, trim,
};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::error::{AppError, Result};
use crate::prepare;
use crate::reply::{Reply, Watch};

/// Places of the line, at most.
const LINE: usize = 1000;
/// Tiles of the picture before, at most, that stay under a new one while it is filled.
const UNDER: usize = 48;
/// Sides of a picture, in pixels: what a screen has.
const SIDES: std::ops::RangeInclusive<u32> = 64..=8192;
/// Where mistakes in the map of OpenStreetMap are reported.
const REPORT: &str = "https://www.openstreetmap.org/fixthemap";
const OSM: &str = "openstreetmap.org";

/// The route that is open large; nothing without one.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct RouteMapState {
    /// Its map.
    pub map: Option<MappedRoute>,
}

/// What a picture shows, as the core tells it. An interface only hands it back.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapView {
    /// Its middle, from the west, in widths of the world.
    pub east: f64,
    /// Its middle, from the north.
    pub south: f64,
    /// Widths of the world to one of its pixels.
    pub scale: f64,
    /// Its width.
    pub width_px: u32,
    /// Its height.
    pub height_px: u32,
}

/// A view that is asked for, in terms of a picture that was told: what of that picture
/// is to be in the middle, and how much larger it is to be drawn.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapLook {
    /// The picture: the `view` of a `route_map`.
    pub of: MapView,
    /// The place of it that is to be in the middle, from its left edge, 1 being its width.
    pub x: f64,
    /// The same from its upper edge.
    pub y: f64,
    /// How many times as large as there: more than 1 is closer.
    pub zoom: f64,
}

/// How far one can go from a picture, in terms of that picture.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct MapReach {
    /// How many times as large it can be drawn.
    pub closer: f64,
    /// How small, as a share: at this the whole route is seen.
    pub wider: f64,
    /// The leftmost place of it that can be in the middle.
    pub left: f64,
    /// The highest.
    pub top: f64,
    /// The rightmost.
    pub right: f64,
    /// The lowest.
    pub bottom: f64,
    /// The middle of the picture of the whole route, from the left.
    pub home_left: f64,
    /// And from the top.
    pub home_top: f64,
}

/// A route over a map. Places are parts of the picture: from its left and its top edge, 1
/// being its width and its height.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MappedRoute {
    /// Which route.
    pub route_id: String,
    /// Its name.
    pub name: String,
    /// The width the picture was asked for.
    pub width_px: u32,
    /// Its height.
    pub height_px: u32,
    /// What it shows, to be handed back to ask for another view.
    pub view: MapView,
    /// The view that was asked for; none for the whole route.
    pub asked: Option<MapLook>,
    /// How far one can go from here.
    pub reach: MapReach,
    /// Whether it is the picture of the whole route.
    pub is_whole: bool,
    /// The route, from its start to its end.
    pub line: Vec<(f32, f32)>,
    /// The places along it that have a name.
    pub landmarks: Vec<MapLandmark>,
    /// The tiles that are there, to be drawn under it. Those at the edges reach beyond the
    /// picture.
    pub tiles: Vec<MapTile>,
    /// Tiles of the picture shown before this one, in their places here, to be drawn under
    /// `tiles` while those are on their way. Empty when they are there.
    pub under: Vec<MapTile>,
    /// A round distance, to be drawn as a scale: the share of the picture's width it takes.
    pub scale_share: f32,
    /// How far that is: "2 km".
    pub scale_text: String,
    /// Whether more of them are on their way.
    pub is_loading: bool,
    /// To be written on the picture, always and behind nothing: the map's licence asks for
    /// it. None as long as there are no tiles.
    pub attribution_text: Option<String>,
    /// Where to report a mistake in the map; none for another server.
    pub report_url: Option<String>,
    /// Why there is no map, or not all of it.
    pub problem_text: Option<String>,
}

/// Something along the route that has a name, in its place in the picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapLandmark {
    /// Its name.
    pub name: String,
    /// How far it is from the left edge.
    pub left: f32,
    /// How far from the upper edge.
    pub top: f32,
}

/// A tile of the map, in its place in the picture.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct MapTile {
    /// The path of its picture.
    pub path: String,
    /// Its left edge.
    pub left: f32,
    /// Its upper edge.
    pub top: f32,
    /// Its width.
    pub width: f32,
    /// Its height.
    pub height: f32,
}

/// What is looked at, and the server.
#[derive(Default)]
pub(crate) struct Maps {
    /// Counts what was opened and closed: work for an earlier picture stops.
    turn: u64,
    route: Option<Id<CourseInfo>>,
    /// The tiles of this route that are on the picture, those under it first.
    drawn: Vec<(Tile, PathBuf)>,
    /// Held while something is asked for: one thing at a time.
    server: Arc<std::sync::Mutex<Option<Tiles>>>,
}

fn places(course: &Course) -> Option<Vec<LatLon>> {
    let length = course.length().0;
    // The end of a road that begins again would be its start.
    let last = course.points().last()?.position?;
    let places = (0..LINE - 1)
        .map(|index| course.position_at(Metres(length * index as f64 / (LINE - 1) as f64)));
    places.chain([Some(last)]).collect()
}

/// A round distance that takes up to a fifth of the picture's width: that share, and the
/// distance in words.
fn scale(frame: &Frame, line: &[LatLon]) -> (f32, String) {
    const MOST: f64 = 0.22;
    const ROUND: [f64; 12] = [
        50.0, 100.0, 200.0, 500.0, 1e3, 2e3, 5e3, 10e3, 20e3, 50e3, 100e3, 200e3,
    ];
    let latitudes = line.iter().map(|place| place.latitude);
    let latitude = f64::midpoint(
        latitudes.clone().fold(f64::MAX, f64::min),
        latitudes.fold(f64::MIN, f64::max),
    );
    let at = |longitude| {
        let place = LatLon {
            latitude,
            longitude,
        };
        frame.spot(place).x
    };
    // Of a degree of longitude there.
    let metres = 111_320.0 * latitude.to_radians().cos();
    let of_metre = (at(1.0) - at(0.0)) / metres;
    let is_short = |metres: &f64| metres * of_metre <= MOST;
    let metres = ROUND.into_iter().rfind(is_short).unwrap_or(ROUND[0]);
    let text = match metres {
        metres if metres < 1000.0 => format!("{metres:.0} m"),
        metres => format!("{:.0} km", metres / 1000.0),
    };
    ((metres * of_metre) as f32, text)
}

fn placed(frame: &Frame, tile: Tile, path: &std::path::Path) -> MapTile {
    let (corner, size) = frame.place_of(tile);
    MapTile {
        path: path.display().to_string(),
        left: corner.x as f32,
        top: corner.y as f32,
        width: size.x as f32,
        height: size.y as f32,
    }
}

/// What a failure means for the rider: the line is there all the same.
fn problem(error: &TileError) -> String {
    match error {
        TileError::Paused => "No map: the map server is paused after a failure.".to_owned(),
        TileError::Disk(_) => "There is no map: it cannot be kept on disk.".to_owned(),
        TileError::Refused(_) => "There is no map: the map server refuses to answer.".to_owned(),
        // To the rider it is one that cannot be reached; the log of the host says why.
        TileError::Barred(_) => problem(&TileError::Offline),
        error => format!("There is no map: {error}."),
    }
}

impl MappedRoute {
    fn add(&mut self, tile: MapTile) {
        self.tiles.push(tile);
        self.credit();
    }

    fn credit(&mut self) {
        self.attribution_text = Some(ATTRIBUTION.to_owned());
    }
}

/// Puts the map away. What is still asked for it stops.
pub(crate) fn close(core: &Core) {
    let mut maps = lock(&core.maps);
    maps.turn += 1;
    maps.route = None;
    maps.drawn.clear();
    core.states.route_map.publish(RouteMapState::default());
}

/// Puts the map away, unless it is that of this route.
pub(crate) fn close_unless(core: &Core, route_id: Option<&str>) {
    let open = lock(&core.maps).route.map(|id| id.to_string());
    if open.as_deref() != route_id {
        close(core);
    }
}

/// Puts the map away if its route is not there any more.
pub(crate) fn refresh(core: &Core) {
    let route = lock(&core.maps).route;
    let is_gone = route.is_some_and(|id| {
        let found = core.store.read(|reader| reader.find(id));
        matches!(found, Ok(None))
    });
    if is_gone {
        close(core);
    }
}

/// What is left to ask for.
struct Errand {
    turn: u64,
    frame: Frame,
    tiles: Vec<Tile>,
    server: Arc<std::sync::Mutex<Option<Tiles>>>,
}

/// Most bytes of tiles on disk: some three thousand tiles, or two hundred maps.
const MOST_ON_DISK: u64 = 100 * 1024 * 1024;

impl MapView {
    fn of(frame: &Frame, width_px: u32, height_px: u32) -> Self {
        let View { east, south, scale } = frame.view();
        Self {
            east,
            south,
            scale,
            width_px,
            height_px,
        }
    }
}

impl MapLook {
    /// The view it asks for.
    fn view(&self) -> View {
        let Self { of, x, y, zoom } = *self;
        View {
            east: of.east + (x - 0.5) * f64::from(of.width_px) * of.scale,
            south: of.south + (y - 0.5) * f64::from(of.height_px) * of.scale,
            scale: of.scale / zoom,
        }
    }
}

fn reach(around: &Surroundings, frame: &Frame) -> MapReach {
    let reach = around.reach(frame);
    MapReach {
        closer: reach.closer,
        wider: reach.wider,
        left: reach.from.x,
        top: reach.from.y,
        right: reach.to.x,
        bottom: reach.to.y,
        home_left: reach.home.x,
        home_top: reach.home.y,
    }
}

/// Shows a view of a route, or all of it, with the tiles that are kept already.
fn open(
    core: &Core,
    route_id: &str,
    width_px: u32,
    height_px: u32,
    asked: Option<MapLook>,
) -> Result<Option<Errand>> {
    let nowhere = || AppError::Invalid("This road has no place on a map.".to_owned());
    let id: Id<CourseInfo> = route_id.parse().map_err(|_| nowhere())?;
    let (name, course, preview) = prepare::imported(core, id)?;
    let (width_px, height_px) = (
        width_px.clamp(*SIDES.start(), *SIDES.end()),
        height_px.clamp(*SIDES.start(), *SIDES.end()),
    );
    let line = places(&course).ok_or_else(nowhere)?;
    let around = Surroundings::of(&line, width_px, height_px).ok_or_else(nowhere)?;
    let frame = asked.map_or_else(|| around.whole(), |look| around.frame(look.view()));
    let is_whole = frame == around.whole();
    // The whole route is drawn with a line that is enough for it; closer up every bend of
    // the road is needed.
    let spots: Vec<Spot> = if is_whole {
        line.iter().map(|place| frame.spot(*place)).collect()
    } else {
        let road: Vec<LatLon> = course
            .points()
            .iter()
            .filter_map(|point| point.position)
            .collect();
        frame.line(&road)
    };
    let (is_shown, address) = core
        .store
        .read(|reader| Ok((reader.setting(&MAPS_SHOWN)?, reader.setting(&MAPS_SERVER)?)))?;
    let (scale_share, scale_text) = scale(&frame, &line);
    let mut map = MappedRoute {
        scale_share,
        scale_text,
        route_id: route_id.to_owned(),
        name,
        width_px,
        height_px,
        view: MapView::of(&frame, width_px, height_px),
        asked,
        reach: reach(&around, &frame),
        is_whole,
        line: spots
            .iter()
            .map(|spot| (spot.x as f32, spot.y as f32))
            .collect(),
        landmarks: preview
            .landmarks
            .iter()
            .filter_map(|landmark| {
                let spot = frame.spot(course.position_at(Metres(landmark.at_m))?);
                Some(MapLandmark {
                    name: landmark.name.clone(),
                    left: spot.x as f32,
                    top: spot.y as f32,
                })
            })
            .collect(),
        tiles: Vec::new(),
        under: Vec::new(),
        is_loading: false,
        attribution_text: None,
        report_url: address.contains(OSM).then(|| REPORT.to_owned()),
        problem_text: None,
    };
    let mut maps = lock(&core.maps);
    maps.turn += 1;
    let mut before = std::mem::take(&mut maps.drawn);
    if maps.route != Some(id) {
        before.clear();
    }
    maps.route = Some(id);
    let mut left = Vec::new();
    let mut drawn = Vec::new();
    if is_shown {
        match Tiles::new(&address, &core.store.data_dir().map_tiles()) {
            Ok(tiles) => {
                let now = core.now().timestamp();
                for tile in frame.tiles() {
                    match tiles.kept(tile, now) {
                        Some((path, true)) => {
                            map.add(placed(&frame, tile, &path));
                            drawn.push((tile, path));
                        }
                        _ => left.push(tile),
                    }
                }
                map.is_loading = !left.is_empty();
            }
            Err(error) => map.problem_text = Some(problem(&error)),
        }
    }
    // What is not there yet has the picture before under it, so that nothing goes blank.
    if map.is_loading {
        before.retain(|(tile, _)| frame.shows(*tile) && !drawn.iter().any(|(new, _)| new == tile));
        before.drain(..before.len().saturating_sub(UNDER));
        // The finer over the coarser.
        before.sort_by_key(|(tile, _)| tile.z);
        map.under = before
            .iter()
            .map(|(tile, path)| placed(&frame, *tile, path))
            .collect();
        if !before.is_empty() {
            map.credit();
        }
        before.extend(drawn);
        maps.drawn = before;
    } else {
        maps.drawn = drawn;
    }
    let errand = (!left.is_empty()).then(|| Errand {
        turn: maps.turn,
        frame,
        tiles: left,
        server: Arc::clone(&maps.server),
    });
    core.states
        .route_map
        .publish(RouteMapState { map: Some(map) });
    Ok(errand)
}

/// Asks for one tile after the other, as long as the picture is open, and shows each.
fn fetch(core: &Weak<Core>, errand: Errand) {
    let mut server = lock(&errand.server);
    let last = errand.tiles.len();
    for (count, tile) in (1..).zip(errand.tiles) {
        let Some(core) = core.upgrade() else { return };
        // As it is now: it may have been changed since, and it knows of its pause.
        let Ok(address) = core.store.read(|reader| reader.setting(&MAPS_SERVER)) else {
            return;
        };
        if server
            .as_ref()
            .is_none_or(|known| known.template() != address.trim())
        {
            *server = Tiles::new(&address, &core.store.data_dir().map_tiles()).ok();
        }
        if lock(&core.maps).turn != errand.turn {
            return;
        }
        let Some(tiles) = server.as_mut() else { return };
        let found = tiles.get(tile, core.now().timestamp());
        let mut maps = lock(&core.maps);
        if maps.turn != errand.turn {
            return;
        }
        if let Ok(path) = &found {
            maps.drawn.push((tile, path.clone()));
        }
        core.states.route_map.change(|state| {
            let Some(map) = &mut state.map else { return };
            match &found {
                Ok(path) => map.add(placed(&errand.frame, tile, path)),
                // The first one says it: what follows from it is the same.
                Err(error) if map.problem_text.is_none() => map.problem_text = Some(problem(error)),
                Err(_) => {}
            }
            map.is_loading = count < last;
            // All of its own are there: what was under them is not needed. Where some are
            // missing it stays.
            if !map.is_loading && map.problem_text.is_none() {
                map.under.clear();
                let own = map.tiles.len();
                let under = maps.drawn.len().saturating_sub(own);
                maps.drawn.drain(..under);
            }
        });
    }
}

impl App {
    /// The route that is open large, over its map.
    #[must_use]
    pub fn route_map(&self) -> Watch<RouteMapState> {
        self.core().states.route_map.watch()
    }

    /// Opens an imported route large, in a picture of so many pixels, until
    /// [`close_route_map`](Self::close_route_map): all of it, or the `view` that is asked
    /// for, within the route's surroundings. Its line is there when this is answered; the
    /// tiles of the map follow.
    pub fn open_route_map(
        &self,
        route_id: String,
        width_px: u32,
        height_px: u32,
        view: Option<MapLook>,
    ) -> Reply<()> {
        let app = self.clone();
        self.spawn(async move {
            let opened = app.submit(move |core| open(core, &route_id, width_px, height_px, view));
            if let Some(errand) = opened.await? {
                let core = Arc::downgrade(app.core());
                tokio::task::spawn_blocking(move || {
                    fetch(&core, errand);
                    // Only what was fetched makes them more.
                    if let Some(core) = core.upgrade() {
                        // What cannot be removed now is tried again after the next map.
                        let _ = trim(&core.store.data_dir().map_tiles(), MOST_ON_DISK);
                    }
                });
            }
            Ok(())
        })
    }

    /// Puts it away. Nothing more is asked for it.
    pub fn close_route_map(&self) -> Reply<()> {
        self.submit(|core| {
            close(core);
            Ok(())
        })
    }
}
