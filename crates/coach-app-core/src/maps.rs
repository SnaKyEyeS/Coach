//! The map under an imported route, while that is looked at.
//!
//! The rider opens one route large: its line is there at once, and the tiles come under it as
//! they arrive. Only those of this picture are asked for, and none any more once it is closed
//! ([`coach_sync::tiles`] has the rules). Places are worked out here: an interface only draws.

use std::sync::{Arc, Weak};

use coach_core::course::{Course, LatLon};
use coach_core::model::settings::{MAPS_SERVER, MAPS_SHOWN};
use coach_core::model::{CourseInfo, Id};
use coach_core::units::Metres;
use coach_sync::tiles::{ATTRIBUTION, Frame, Tile, TileError, Tiles, trim};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::error::{AppError, Result};
use crate::prepare;
use crate::reply::{Reply, Watch};

/// Places of the line, at most.
const LINE: usize = 1000;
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
    /// The route, from its start to its end.
    pub line: Vec<(f32, f32)>,
    /// The places along it that have a name.
    pub landmarks: Vec<MapLandmark>,
    /// The tiles that are there, to be drawn under it. Those at the edges reach beyond the
    /// picture.
    pub tiles: Vec<MapTile>,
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
    let what = match error {
        TileError::Paused => "the map server has refused or failed, and is left alone for a while",
        error => return format!("There is no map: {error}."),
    };
    format!("There is no map: {what}.")
}

impl MappedRoute {
    fn add(&mut self, tile: MapTile) {
        self.tiles.push(tile);
        self.attribution_text = Some(ATTRIBUTION.to_owned());
    }
}

/// Puts the map away. What is still asked for it stops.
pub(crate) fn close(core: &Core) {
    let mut maps = lock(&core.maps);
    maps.turn += 1;
    maps.route = None;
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

/// Shows a route, with the tiles that are kept already.
fn open(core: &Core, route_id: &str, width_px: u32, height_px: u32) -> Result<Option<Errand>> {
    let nowhere = || AppError::Invalid("This road has no place on a map.".to_owned());
    let id: Id<CourseInfo> = route_id.parse().map_err(|_| nowhere())?;
    let (name, course, preview) = prepare::imported(core, id)?;
    let (width_px, height_px) = (
        width_px.clamp(*SIDES.start(), *SIDES.end()),
        height_px.clamp(*SIDES.start(), *SIDES.end()),
    );
    let line = places(&course).ok_or_else(nowhere)?;
    let frame = Frame::around(&line, width_px, height_px).ok_or_else(nowhere)?;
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
        line: line
            .iter()
            .map(|place| frame.spot(*place))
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
        is_loading: false,
        attribution_text: None,
        report_url: address.contains(OSM).then(|| REPORT.to_owned()),
        problem_text: None,
    };
    let mut maps = lock(&core.maps);
    maps.turn += 1;
    maps.route = Some(id);
    let mut left = Vec::new();
    if is_shown {
        match Tiles::new(&address, &core.store.data_dir().map_tiles()) {
            Ok(tiles) => {
                let now = core.now().timestamp();
                for tile in frame.tiles() {
                    match tiles.kept(tile, now) {
                        Some((path, true)) => map.add(placed(&frame, tile, &path)),
                        _ => left.push(tile),
                    }
                }
                map.is_loading = !left.is_empty();
            }
            Err(error) => map.problem_text = Some(problem(&error)),
        }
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
        let maps = lock(&core.maps);
        if maps.turn != errand.turn {
            return;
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
    /// [`close_route_map`](Self::close_route_map). Its line is there when this is answered;
    /// the tiles of the map follow.
    pub fn open_route_map(&self, route_id: String, width_px: u32, height_px: u32) -> Reply<()> {
        let app = self.clone();
        self.spawn(async move {
            let opened = app.submit(move |core| open(core, &route_id, width_px, height_px));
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
