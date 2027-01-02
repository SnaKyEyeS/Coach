//! Map tiles under a route, from OpenStreetMap or a server like it.
//!
//! The rules of <https://operations.osmfoundation.org/policies/tiles/> (read 2026-12-24)
//! are the design:
//!
//! - **Only what is looked at.** Whoever uses this asks for the tiles of one picture that
//!   is open, [`Frame::tiles`], and stops when it is closed. Nothing is fetched ahead, for
//!   other zooms or for later. There is no way here to ask for an area. A view that is
//!   zoomed or moved ([`Surroundings`]) is one such picture, and stays near its route.
//! - **A name of its own**, the same with every request and from version to version
//!   ([`CLIENT`]), without anything about who uses it. No `Referer`.
//! - **Kept on disk** as long as the server says, and a day at least; seven days if it does
//!   not say, or says a time that has passed. After that it is asked whether the tile has
//!   changed, and not for the tile.
//! - **Not without end**: [`trim`] removes those that were not looked at for longest.
//! - **The address is a setting**, so that it can be changed without a new version.
//! - **Left alone when it says no**: see [`Tiles::pause`].
//! - The words of [`ATTRIBUTION`] have to stand on every picture with these tiles.

use std::f64::consts::PI;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use coach_core::course::LatLon;
use jiff::{SignedDuration, Timestamp};
use serde::{Deserialize, Serialize};
use ureq::Agent;
use ureq::http::Response;

use crate::hash::hex_hash;
use crate::net::{self, Refused};

/// Where the tiles come from unless another server is chosen.
pub const SERVER: &str = "https://tile.openstreetmap.org/{z}/{x}/{y}.png";
/// To be shown on the map, always, and not behind anything.
pub const ATTRIBUTION: &str = "© OpenStreetMap contributors";
/// What the program calls itself. It stays the same: a server knows a client by it.
pub const CLIENT: &str = concat!("CoachIndoorCycling/", env!("CARGO_PKG_VERSION"));

/// Most tiles of a picture. What needs more is shown at a smaller scale.
const MOST_TILES: usize = 24;
/// Side of a tile in pixels, as it is drawn for.
const TILE_PX: f64 = 256.0;
/// Closer than this the picture of a whole route is not drawn, however short it is.
const CLOSEST: u8 = 16;
/// The closest that a route can be looked at: the zoom at which streets and their names are
/// read, about 0.75 m to a pixel at 50 degrees of latitude. A cyclist looks for no more.
pub const CLOSEST_LOOK: u8 = 17;
/// How far the middle of a view may go beyond the route's bounds, as a share of their longer
/// side: this is a map of a route, not of the world.
pub const AROUND: f64 = 0.2;
/// The line of a view is as near to the road as this, in pixels.
const TRUE_TO: f64 = 0.75;
/// Of the picture, left free around the route on each side.
const MARGIN: f64 = 0.08;
/// How long a tile is good if the server does not say, by its rules.
const KEPT: SignedDuration = SignedDuration::from_hours(7 * 24);
/// How long it is good at least, whatever the server says: looking at the same map twice in a
/// day asks for nothing.
const LEAST: SignedDuration = SignedDuration::from_hours(24);
/// Largest tile taken.
const LARGEST: u64 = 2 * 1024 * 1024;
const CONNECT: Duration = Duration::from_secs(10);
const REQUEST: Duration = Duration::from_secs(20);
/// How long a server is left alone after it has failed or refused: longer each time.
const PAUSES: [Duration; 4] = [
    Duration::from_secs(60),
    Duration::from_secs(5 * 60),
    Duration::from_secs(30 * 60),
    Duration::from_secs(4 * 3600),
];

/// A tile, by its zoom, column and row.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Tile {
    /// The zoom: the world is 2^z tiles wide.
    pub z: u8,
    /// Its column, from west to east.
    pub x: u32,
    /// Its row, from north to south.
    pub y: u32,
}

/// A place in a picture: from its left and its top edge, 1 being its width and its height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spot {
    /// From the left.
    pub x: f64,
    /// From the top.
    pub y: f64,
}

/// What a picture of a route shows, in the projection of the tiles (web Mercator).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Its edges, in widths of the world.
    west: f64,
    north: f64,
    width: f64,
    height: f64,
    zoom: u8,
    /// The size it was made for.
    width_px: u32,
    height_px: u32,
}

/// What is in the middle of a picture, and how large it is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct View {
    /// The middle, from the west, in widths of the world.
    pub east: f64,
    /// The middle, from the north, in widths of the world.
    pub south: f64,
    /// Widths of the world to a pixel.
    pub scale: f64,
}

/// How far a view can go from where it is, in terms of its own picture: in parts of its
/// width and height.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Reach {
    /// How much larger it can be drawn, 1 or more.
    pub closer: f64,
    /// How much smaller, 1 or less: then the whole route is seen.
    pub wider: f64,
    /// Where its middle may be: the upper left of that.
    pub from: Spot,
    /// And the lower right.
    pub to: Spot,
    /// The middle of the picture of the whole route.
    pub home: Spot,
}

/// A place on the map, both from 0 to 1.
fn project(place: LatLon) -> (f64, f64) {
    // Nearer to the poles the map has no end.
    let latitude = place.latitude.clamp(-85.0, 85.0).to_radians();
    let x = (place.longitude + 180.0) / 360.0;
    let y = (1.0 - latitude.tan().asinh() / PI) / 2.0;
    (x, y)
}

impl Frame {
    /// The picture that shows all of these places in so many pixels. `None` without any.
    #[must_use]
    pub fn around(places: &[LatLon], width_px: u32, height_px: u32) -> Option<Self> {
        let (west, north, east, south) = bounds(places)?;
        let (width_px, height_px) = (width_px.max(1), height_px.max(1));
        let (wide, high) = (f64::from(width_px), f64::from(height_px));
        // Widths of the world to a pixel: as many as the longer way needs.
        let free = 1.0 - 2.0 * MARGIN;
        let scale = ((east - west) / (wide * free))
            .max((south - north) / (high * free))
            .max(scale_of(CLOSEST));
        let view = View {
            east: f64::midpoint(west, east),
            south: f64::midpoint(north, south),
            scale,
        };
        Some(Self::of_view(view, width_px, height_px, CLOSEST))
    }

    /// The picture of a view, with tiles of a zoom up to `closest`.
    fn of_view(view: View, width_px: u32, height_px: u32, closest: u8) -> Self {
        let (width, height) = (
            f64::from(width_px) * view.scale,
            f64::from(height_px) * view.scale,
        );
        let mut frame = Self {
            west: view.east - width / 2.0,
            north: view.south - height / 2.0,
            width,
            height,
            // The nearest one: tiles are drawn a little larger or smaller than they are.
            zoom: (1.0 / (TILE_PX * view.scale))
                .log2()
                .round()
                .clamp(0.0, f64::from(closest)) as u8,
            width_px,
            height_px,
        };
        while frame.zoom > 0 && frame.tiles().len() > MOST_TILES {
            frame.zoom -= 1;
        }
        frame
    }

    /// What is in its middle, and how large it is drawn.
    #[must_use]
    pub fn view(&self) -> View {
        View {
            east: self.west + self.width / 2.0,
            south: self.north + self.height / 2.0,
            scale: self.width / f64::from(self.width_px),
        }
    }

    /// Whether any of a tile, of whichever zoom, is seen in it.
    #[must_use]
    pub fn shows(&self, tile: Tile) -> bool {
        let (from, side) = self.place_of(tile);
        from.x < 1.0 && from.y < 1.0 && from.x + side.x > 0.0 && from.y + side.y > 0.0
    }

    /// The road through these places as it is drawn in this picture: every bend that can be
    /// seen is there. Far outside the picture only as much is kept as cannot be seen in it.
    #[must_use]
    pub fn line(&self, places: &[LatLon]) -> Vec<Spot> {
        let (wide, high) = (f64::from(self.width_px), f64::from(self.height_px));
        let spots: Vec<Spot> = places.iter().map(|place| self.spot(*place)).collect();
        let points: Vec<(f64, f64)> = spots.iter().map(|s| (s.x * wide, s.y * high)).collect();
        // Within a picture's width of it as true as it can be seen: that is what comes
        // into sight when it is dragged. Further off, a line that strays by half a picture
        // still does not reach in.
        let allowed: Vec<f64> = spots
            .iter()
            .map(|spot| {
                let near = |at: f64| (-1.0..=2.0).contains(&at);
                if near(spot.x) && near(spot.y) {
                    TRUE_TO
                } else {
                    wide.min(high) / 2.0
                }
            })
            .collect();
        let kept = simplified(&points, &allowed);
        spots
            .into_iter()
            .zip(kept)
            .filter_map(|(spot, kept)| kept.then_some(spot))
            .collect()
    }

    /// Where a place is in the picture.
    #[must_use]
    pub fn spot(&self, place: LatLon) -> Spot {
        let (x, y) = project(place);
        Spot {
            x: (x - self.west) / self.width,
            y: (y - self.north) / self.height,
        }
    }

    /// The tiles that are seen in it, from the middle outwards.
    #[must_use]
    pub fn tiles(&self) -> Vec<Tile> {
        let count = f64::from(self.zoom).exp2();
        let range = |from: f64, length: f64| {
            let last = count - 1.0;
            let first = (from * count).floor().clamp(0.0, last);
            // An edge that is that of a tile does not show the next one.
            let end = ((from + length) * count).ceil() - 1.0;
            first as u32..=end.clamp(first, last) as u32
        };
        let rows = range(self.north, self.height);
        let mut tiles: Vec<Tile> = rows
            .flat_map(|y| {
                let columns = range(self.west, self.width);
                columns.map(move |x| Tile { z: self.zoom, x, y })
            })
            .collect();
        let far = |tile: &Tile| {
            let (from, side) = self.place_of(*tile);
            let (x, y) = (from.x + side.x / 2.0 - 0.5, from.y + side.y / 2.0 - 0.5);
            x * x + y * y
        };
        tiles.sort_by(|a, b| far(a).total_cmp(&far(b)));
        tiles
    }

    /// Where a tile is in the picture: its upper left corner, and its width and height.
    #[must_use]
    pub fn place_of(&self, tile: Tile) -> (Spot, Spot) {
        let side = 1.0 / f64::from(tile.z).exp2();
        let corner = Spot {
            x: (f64::from(tile.x) * side - self.west) / self.width,
            y: (f64::from(tile.y) * side - self.north) / self.height,
        };
        let size = Spot {
            x: side / self.width,
            y: side / self.height,
        };
        (corner, size)
    }
}

/// Widths of the world to a pixel where a tile of this zoom is drawn as it is.
fn scale_of(zoom: u8) -> f64 {
    1.0 / (TILE_PX * f64::from(zoom).exp2())
}

/// The west, north, east and south of the places, in widths of the world.
fn bounds(places: &[LatLon]) -> Option<(f64, f64, f64, f64)> {
    let mut points = places.iter().map(|place| project(*place));
    let (x, y) = points.next()?;
    Some(points.fold((x, y, x, y), |edges, (x, y)| {
        (
            edges.0.min(x),
            edges.1.min(y),
            edges.2.max(x),
            edges.3.max(y),
        )
    }))
}

/// Which points of a line are needed so that each of the others is no further from it than
/// that one is allowed to be (Douglas and Peucker).
fn simplified(points: &[(f64, f64)], allowed: &[f64]) -> Vec<bool> {
    let mut kept = vec![false; points.len()];
    let last = points.len().saturating_sub(1);
    for end in [0, last] {
        if let Some(end) = kept.get_mut(end) {
            *end = true;
        }
    }
    let mut open = vec![(0, last)];
    while let Some((from, to)) = open.pop() {
        let (a, b) = match (points.get(from), points.get(to)) {
            (Some(a), Some(b)) => (*a, *b),
            _ => continue,
        };
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let length = dx * dx + dy * dy;
        let mut worst = (1.0, None);
        for at in from + 1..to {
            let (x, y) = points[at];
            let share = if length > 0.0 {
                (((x - a.0) * dx + (y - a.1) * dy) / length).clamp(0.0, 1.0)
            } else {
                0.0
            };
            let off = (x - a.0 - share * dx).hypot(y - a.1 - share * dy) / allowed[at];
            if off > worst.0 {
                worst = (off, Some(at));
            }
        }
        if let Some(at) = worst.1 {
            kept[at] = true;
            open.extend([(from, at), (at, to)]);
        }
    }
    kept
}

/// Where a route can be looked at in pictures of one size: from all of it down to its
/// streets ([`CLOSEST_LOOK`]), with the middle within [`AROUND`] of its bounds.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Surroundings {
    whole: Frame,
    /// Where the middle may go: its west, north, east and south.
    middle: (f64, f64, f64, f64),
}

impl Surroundings {
    /// Those of a route through these places. `None` without any.
    #[must_use]
    pub fn of(places: &[LatLon], width_px: u32, height_px: u32) -> Option<Self> {
        let whole = Frame::around(places, width_px, height_px)?;
        let (west, north, east, south) = bounds(places)?;
        // A route that is all but a point has a street or two around it.
        let longer = (east - west)
            .max(south - north)
            .max(TILE_PX * scale_of(CLOSEST_LOOK));
        let by = AROUND * longer;
        Some(Self {
            whole,
            middle: (west - by, north - by, east + by, south + by),
        })
    }

    /// The picture of the whole route: [`Frame::around`].
    #[must_use]
    pub fn whole(&self) -> Frame {
        self.whole
    }

    /// The picture of a view, brought within these surroundings.
    #[must_use]
    pub fn frame(&self, view: View) -> Frame {
        let whole = self.whole.view();
        let is_one = [view.east, view.south, view.scale]
            .iter()
            .all(|number| number.is_finite());
        if !is_one || view.scale <= 0.0 {
            return self.whole;
        }
        let (west, north, east, south) = self.middle;
        let view = View {
            east: view.east.clamp(west, east),
            south: view.south.clamp(north, south),
            scale: view
                .scale
                .clamp(scale_of(CLOSEST_LOOK).min(whole.scale), whole.scale),
        };
        // The same but for rounding is the same.
        let same = |a: f64, b: f64| (a - b).abs() < whole.scale * 1e-3;
        if same(view.east, whole.east)
            && same(view.south, whole.south)
            && view.scale > whole.scale * (1.0 - 1e-6)
        {
            return self.whole;
        }
        Frame::of_view(
            view,
            self.whole.width_px,
            self.whole.height_px,
            CLOSEST_LOOK,
        )
    }

    /// How far one can go from the picture `frame`, which is one of these.
    #[must_use]
    pub fn reach(&self, frame: &Frame) -> Reach {
        let (view, whole) = (frame.view(), self.whole.view());
        let spot = |east: f64, south: f64| Spot {
            x: (east - frame.west) / frame.width,
            y: (south - frame.north) / frame.height,
        };
        let (west, north, east, south) = self.middle;
        Reach {
            closer: (view.scale / scale_of(CLOSEST_LOOK).min(whole.scale)).max(1.0),
            wider: (view.scale / whole.scale).min(1.0),
            from: spot(west, north),
            to: spot(east, south),
            home: spot(whole.east, whole.south),
        }
    }
}

/// Why there is no tile.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TileError {
    /// The address of the server is none.
    #[error(
        "the address of the map server must begin with https:// and have {{z}}, {{x}} and {{y}} in it"
    )]
    Address,
    /// It cannot be reached.
    #[error("the map server cannot be reached")]
    Offline,
    /// It was not asked: only this computer may be reached.
    #[error("the map server cannot be reached: {0}")]
    Barred(Refused),
    /// It does not want to be asked, or has failed. It is left alone for a while.
    #[error("the map server refuses to answer (status {0})")]
    Refused(u16),
    /// It is left alone.
    #[error("the map server is left alone for a while")]
    Paused,
    /// It has sent something else.
    #[error("the map server sent no picture")]
    NoPicture,
    /// It cannot be kept.
    #[error("the map cannot be kept on disk: {0}")]
    Disk(String),
}

/// What is known of a tile that is kept.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct Note {
    /// Until when it need not be asked for.
    expires_ms: i64,
    etag: Option<String>,
    last_modified: Option<String>,
    /// The file beside it.
    file: String,
}

/// The tiles of one server, and those of it that are kept.
pub struct Tiles {
    agent: Agent,
    template: String,
    directory: PathBuf,
    /// How often it has failed in a row, and until when it is left alone.
    failures: usize,
    pause: Option<Timestamp>,
}

impl std::fmt::Debug for Tiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Tiles")
            .field("template", &self.template)
            .finish_non_exhaustive()
    }
}

/// Removes tiles below the directory given to [`Tiles::new`], of whichever server, until they
/// take no more than so many bytes. Those that were not looked at for longest go first.
///
/// # Errors
/// If the directory cannot be read. One that is not there has nothing to remove.
pub fn trim(directory: &Path, most_bytes: u64) -> std::io::Result<()> {
    let mut pictures = Vec::new();
    let mut open = vec![directory.to_owned()];
    while let Some(directory) = open.pop() {
        let entries = match fs::read_dir(&directory) {
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => continue,
            entries => entries?,
        };
        for entry in entries {
            let entry = entry?;
            let (path, data) = (entry.path(), entry.metadata()?);
            if data.is_dir() {
                open.push(path);
            } else if path.extension().is_some_and(|kind| kind != "json") {
                pictures.push((data.modified()?, data.len(), path));
            }
        }
    }
    let mut bytes: u64 = pictures.iter().map(|(_, size, _)| size).sum();
    pictures.sort();
    for (_, size, path) in pictures {
        if bytes <= most_bytes {
            break;
        }
        // The note first: a picture without one is fetched anew.
        let _ = fs::remove_file(path.with_extension("json"));
        fs::remove_file(&path)?;
        bytes -= size;
    }
    Ok(())
}

impl Tiles {
    /// The server at an address with `{z}`, `{x}` and `{y}` in it; its tiles are kept below
    /// this directory.
    ///
    /// # Errors
    /// [`TileError::Address`].
    pub fn new(template: &str, directory: &Path) -> Result<Self, TileError> {
        let template = template.trim();
        // On this very machine for tests.
        let is_local = template.starts_with("http://127.0.0.1:");
        let is_whole = ["{z}", "{x}", "{y}"]
            .iter()
            .all(|part| template.contains(part));
        if !(is_local || template.starts_with("https://")) || !is_whole {
            return Err(TileError::Address);
        }
        let config = Agent::config_builder()
            .https_only(!is_local)
            .timeout_connect(Some(CONNECT))
            .timeout_global(Some(REQUEST))
            .http_status_as_error(false)
            .user_agent(CLIENT);
        Ok(Self {
            agent: net::agent(config),
            // Tiles of different servers do not mix.
            directory: directory.join(&hex_hash(template.as_bytes())[..16]),
            template: template.to_owned(),
            failures: 0,
            pause: None,
        })
    }

    /// The address this goes to.
    #[must_use]
    pub fn template(&self) -> &str {
        &self.template
    }

    fn note_path(&self, tile: Tile) -> PathBuf {
        let Tile { z, x, y } = tile;
        self.directory.join(format!("{z}/{x}/{y}.json"))
    }

    fn note(&self, tile: Tile) -> Option<Note> {
        serde_json::from_slice(&fs::read(self.note_path(tile)).ok()?).ok()
    }

    /// The tile as it is kept, and whether it is as good as asked for now. It counts as looked
    /// at, for [`trim`].
    #[must_use]
    pub fn kept(&self, tile: Tile, now: Timestamp) -> Option<(PathBuf, bool)> {
        let note = self.note(tile)?;
        let path = self.note_path(tile).with_file_name(&note.file);
        let file = fs::File::options().append(true).open(&path).ok()?;
        // A tile that cannot be marked only goes sooner.
        let _ = file.set_modified(now.into());
        Some((path, note.expires_ms > now.as_millisecond()))
    }

    /// Until when the server is left alone, if it is.
    #[must_use]
    pub fn pause(&self, now: Timestamp) -> Option<Timestamp> {
        self.pause.filter(|until| *until > now)
    }

    /// The path of a tile: the one that is kept, or a new one. One that has expired is asked
    /// for, and stays if the server cannot be reached. To be called only for a tile that is
    /// looked at now.
    ///
    /// # Errors
    /// [`TileError`], if there is none.
    pub fn get(&mut self, tile: Tile, now: Timestamp) -> Result<PathBuf, TileError> {
        let kept = match self.kept(tile, now) {
            Some((path, true)) => return Ok(path),
            Some((path, false)) => Some(path),
            None => None,
        };
        let fetched = if self.pause(now).is_some() {
            Err(TileError::Paused)
        } else {
            self.fetch(tile, kept.as_deref(), now)
        };
        match (fetched, kept) {
            (Ok(path), _) => Ok(path),
            // An old map is better than none.
            (Err(_), Some(path)) => Ok(path),
            (Err(error), None) => Err(error),
        }
    }

    fn fetch(
        &mut self,
        tile: Tile,
        kept: Option<&Path>,
        now: Timestamp,
    ) -> Result<PathBuf, TileError> {
        let url = self
            .template
            .replace("{z}", &tile.z.to_string())
            .replace("{x}", &tile.x.to_string())
            .replace("{y}", &tile.y.to_string());
        let mut note = self
            .note(tile)
            .filter(|_| kept.is_some())
            .unwrap_or_default();
        let mut request = self.agent.get(&url).header("Accept", "image/*");
        if let Some(etag) = &note.etag {
            request = request.header("If-None-Match", etag);
        }
        if let Some(date) = &note.last_modified {
            request = request.header("If-Modified-Since", date);
        }
        let mut response = match request.call() {
            Ok(response) => response,
            Err(error) => {
                self.leave_alone(now, None);
                let refused = net::refusal(&error).cloned();
                return Err(refused.map_or(TileError::Offline, TileError::Barred));
            }
        };
        let status = response.status().as_u16();
        note.expires_ms = expiry(&response, now).as_millisecond();
        if let (304, Some(kept)) = (status, kept) {
            self.failures = 0;
            self.keep(tile, &note)?;
            return Ok(kept.to_owned());
        }
        if status != 200 {
            // A tile that is not there says nothing about the server.
            if status != 404 {
                self.leave_alone(now, wait(&response));
            }
            return Err(TileError::Refused(status));
        }
        let header = |name| Some(response.headers().get(name)?.to_str().ok()?.to_owned());
        (note.etag, note.last_modified) = (header("etag"), header("last-modified"));
        let body = response
            .body_mut()
            .with_config()
            .limit(LARGEST)
            .read_to_vec();
        let Ok(body) = body else {
            self.leave_alone(now, None);
            return Err(TileError::Offline);
        };
        let kind = kind(&body).ok_or(TileError::NoPicture)?;
        self.failures = 0;
        note.file = format!("{}.{kind}", tile.y);
        let path = self.note_path(tile).with_file_name(&note.file);
        let write = || -> std::io::Result<()> {
            fs::create_dir_all(path.parent().unwrap_or(&self.directory))?;
            // Whole or not at all: it may be drawn meanwhile.
            let unfinished = path.with_extension("unfinished");
            fs::write(&unfinished, &body)?;
            fs::rename(unfinished, &path)
        };
        write().map_err(|error| TileError::Disk(error.kind().to_string()))?;
        self.keep(tile, &note)?;
        Ok(path)
    }

    fn keep(&self, tile: Tile, note: &Note) -> Result<(), TileError> {
        let disk = |error: std::io::Error| TileError::Disk(error.kind().to_string());
        let note = serde_json::to_vec(note).unwrap_or_default();
        fs::write(self.note_path(tile), note).map_err(disk)
    }

    /// Asks nothing for a while: as long as the server says, or longer with each failure.
    fn leave_alone(&mut self, now: Timestamp, said: Option<Duration>) {
        let usual = PAUSES[self.failures.min(PAUSES.len() - 1)];
        self.failures += 1;
        let pause = said.map_or(usual, |said| said.max(usual));
        self.pause = now.checked_add(pause).ok();
    }
}

/// How long the server wants to be left alone.
fn wait<B>(response: &Response<B>) -> Option<Duration> {
    let value = response.headers().get("retry-after")?.to_str().ok()?;
    value.trim().parse().ok().map(Duration::from_secs)
}

/// Until when a tile that was just answered for is good: as long as the server says, but a
/// day at least. If it says nothing, or something that has passed already, as a copy out of
/// its cache may, then as long as its rules name for that case.
fn expiry<B>(response: &Response<B>, now: Timestamp) -> Timestamp {
    let header = |name| response.headers().get(name)?.to_str().ok();
    let control = header("cache-control").unwrap_or_default().to_lowercase();
    let mut parts = control.split(',').map(str::trim);
    let after = |time| now.checked_add(time).unwrap_or(now);
    // It may have lain in a cache of theirs for a while.
    let spent = header("age").and_then(|age| age.trim().parse::<i64>().ok());
    let is_never = parts
        .clone()
        .any(|part| part == "no-cache" || part == "no-store");
    let age = parts.find_map(|part| part.strip_prefix("max-age=")?.parse::<i64>().ok());
    let said = match age {
        _ if is_never => return after(LEAST),
        Some(age) => {
            let left = (age - spent.unwrap_or(0)).clamp(0, 366 * 24 * 3600);
            Some(after(SignedDuration::from_secs(left)))
        }
        None => header("expires")
            .and_then(|date| jiff::fmt::rfc2822::parse(date).ok())
            .map(|until| until.timestamp()),
    };
    match said.filter(|until| *until > now) {
        Some(until) => until.max(after(LEAST)),
        None => after(KEPT),
    }
}

/// What kind of picture it is, by its beginning.
fn kind(bytes: &[u8]) -> Option<&'static str> {
    match bytes {
        [0x89, b'P', b'N', b'G', ..] => Some("png"),
        [0xff, 0xd8, 0xff, ..] => Some("jpg"),
        [
            b'R',
            b'I',
            b'F',
            b'F',
            _,
            _,
            _,
            _,
            b'W',
            b'E',
            b'B',
            b'P',
            ..,
        ] => Some("webp"),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn at(latitude: f64, longitude: f64) -> LatLon {
        LatLon {
            latitude,
            longitude,
        }
    }

    #[test]
    fn a_place_is_on_the_tile_the_maps_have_it_on() {
        // Worked out apart from this, with the formula of the OpenStreetMap wiki.
        for (place, zoom, x, y) in [
            (at(50.8467, 4.3525), 14, 8390, 5496),
            (at(51.512_02, 0.024_35), 17, 65_544, 43_582),
            (at(-33.8568, 151.2153), 12, 3768, 2457),
        ] {
            let (east, south) = project(place);
            let count = f64::from(zoom).exp2();
            assert_eq!(((east * count) as u32, (south * count) as u32), (x, y));
        }
    }

    #[test]
    fn a_picture_shows_the_whole_route_with_few_tiles() {
        let routes = [
            // The centre of Brussels, a day's ride, a country, and a point.
            vec![at(50.840, 4.340), at(50.853, 4.365)],
            vec![at(50.70, 3.40), at(50.95, 3.90)],
            vec![at(49.5, 2.5), at(51.5, 6.4)],
            vec![at(50.85, 4.35)],
        ];
        for (route, size) in routes
            .iter()
            .flat_map(|r| [(r, (900, 600)), (r, (300, 1200))])
        {
            let Some(frame) = Frame::around(route, size.0, size.1) else {
                unreachable!("there are places");
            };
            for place in route {
                let spot = frame.spot(*place);
                let is_in = |at: f64| (MARGIN - 1e-9..=1.0 - MARGIN + 1e-9).contains(&at);
                assert!(is_in(spot.x) && is_in(spot.y), "{spot:?}");
            }
            let tiles = frame.tiles();
            assert!((1..=MOST_TILES).contains(&tiles.len()), "{}", tiles.len());
            // They cover it: no corner is bare, and none is out of sight.
            for corner in [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)] {
                let covers = |tile: &Tile| {
                    let (from, side) = frame.place_of(*tile);
                    let is_in = |at: f64, from: f64, side: f64| {
                        (from - 1e-9..=from + side + 1e-9).contains(&at)
                    };
                    is_in(corner.0, from.x, side.x) && is_in(corner.1, from.y, side.y)
                };
                assert!(tiles.iter().any(covers), "{corner:?}");
            }
            for tile in tiles {
                let (from, side) = frame.place_of(tile);
                assert!(
                    from.x < 1.0 && from.y < 1.0 && from.x + side.x > 0.0 && from.y + side.y > 0.0
                );
            }
        }
        assert_eq!(Frame::around(&[], 900, 600), None);
    }

    #[test]
    fn a_square_on_the_ground_is_one_in_the_picture() {
        // A degree of longitude is shorter in the north, on the map and on the ground.
        let place = |north: f64, east: f64| {
            let latitude = 50.85 + north / 111_320.0;
            let shrink = 50.85_f64.to_radians().cos();
            at(latitude, 4.35 + east / (111_320.0 * shrink))
        };
        let route = [place(0.0, 0.0), place(1000.0, 1000.0)];
        let Some(frame) = Frame::around(&route, 900, 600) else {
            unreachable!("there are places");
        };
        let (a, b) = (frame.spot(route[0]), frame.spot(route[1]));
        let (wide, high) = ((b.x - a.x) * 900.0, (a.y - b.y) * 600.0);
        assert!((wide / high - 1.0).abs() < 0.01, "{wide} {high}");
    }

    fn brussels() -> (Vec<LatLon>, Surroundings) {
        let route = vec![at(50.80, 4.30), at(50.85, 4.35), at(50.90, 4.45)];
        let Some(around) = Surroundings::of(&route, 900, 600) else {
            unreachable!("there are places");
        };
        (route, around)
    }

    #[test]
    fn a_view_has_the_tiles_of_its_screen_and_no_more() {
        let (route, around) = brussels();
        assert_eq!(Some(around.whole()), Frame::around(&route, 900, 600));
        let whole = around.whole().view();
        assert_eq!(around.frame(whole), around.whole());
        for halvings in 0..12 {
            for (width, height) in [(900, 600), (1900, 1000), (320, 200)] {
                let Some(around) = Surroundings::of(&route, width, height) else {
                    unreachable!("there are places");
                };
                let mut view = around.whole().view();
                view.scale /= f64::from(halvings).exp2();
                view.east += view.scale * 37.0;
                let frame = around.frame(view);
                let tiles = frame.tiles();
                assert!((1..=MOST_TILES).contains(&tiles.len()), "{}", tiles.len());
                for tile in tiles {
                    assert!(tile.z <= CLOSEST_LOOK && frame.shows(tile), "{tile:?}");
                }
            }
        }
    }

    #[test]
    fn a_view_stays_near_its_route_and_no_closer_than_its_streets() {
        let (_, around) = brussels();
        let whole = around.whole().view();
        let far = View {
            east: 0.1,
            south: 0.9,
            scale: 1e-20,
        };
        let frame = around.frame(far);
        let view = frame.view();
        assert!((view.scale / scale_of(CLOSEST_LOOK) - 1.0).abs() < 1e-9);
        // The middle has gone to the corner it may go to and no further.
        let reach = around.reach(&frame);
        for (is, limit) in [(0.5, reach.from.x), (0.5, reach.to.y)] {
            assert!((is - limit).abs() < 1e-6, "{reach:?}");
        }
        assert!((reach.closer - 1.0).abs() < 1e-9);
        assert!((reach.wider - view.scale / whole.scale).abs() < 1e-12);
        // Further out than the whole route is the whole route's size.
        let out = View {
            scale: 1.0,
            ..whole
        };
        assert_eq!(around.frame(out), around.whole());
        let broken = View {
            east: f64::NAN,
            ..whole
        };
        assert_eq!(around.frame(broken), around.whole());
        let reach = around.reach(&around.whole());
        assert!((reach.home.x - 0.5).abs() < 1e-9 && (reach.wider - 1.0).abs() < 1e-12);
        assert!(reach.from.x < 0.5 && reach.to.x > 0.5);
    }

    #[test]
    fn the_line_of_a_view_keeps_the_bends_that_are_seen() {
        // A road east with a bend of some 10 m to the north every 50 m, over 10 km.
        let road: Vec<LatLon> = (0..2000)
            .map(|i| {
                at(
                    50.85 + if i % 10 == 5 { 1e-4 } else { 0.0 },
                    4.30 + f64::from(i) * 7e-5,
                )
            })
            .collect();
        let Some(around) = Surroundings::of(&road, 900, 600) else {
            unreachable!("there are places");
        };
        let mut view = around.whole().view();
        view.scale = scale_of(CLOSEST_LOOK);
        let frame = around.frame(view);
        let line = frame.line(&road);
        let bends = road
            .iter()
            .map(|place| frame.spot(*place))
            .filter(|spot| (0.0..=1.0).contains(&spot.x) && (0.0..=1.0).contains(&spot.y));
        let mut seen = 0;
        for bend in bends {
            seen += 1;
            // No point of the road in sight is off the line by more than a pixel.
            let off = line
                .windows(2)
                .map(|pair| {
                    let (a, b) = (pair[0], pair[1]);
                    let (dx, dy) = ((b.x - a.x) * 900.0, (b.y - a.y) * 600.0);
                    let (x, y) = ((bend.x - a.x) * 900.0, (bend.y - a.y) * 600.0);
                    let share = ((x * dx + y * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                    (x - share * dx).hypot(y - share * dy)
                })
                .fold(f64::MAX, f64::min);
            assert!(off <= 1.0, "{off}");
        }
        assert!(seen > 50, "{seen}");
        assert!(line.len() < road.len(), "far off it is coarse");
    }

    #[test]
    fn only_the_address_of_a_server_is_taken() {
        let here = Path::new("/nowhere");
        for wrong in [
            "",
            "http://tile.example.org/{z}/{x}/{y}.png",
            "https://tile.example.org/{z}/{x}.png",
            "file:///{z}/{x}/{y}",
        ] {
            assert_eq!(
                Tiles::new(wrong, here).err(),
                Some(TileError::Address),
                "{wrong}"
            );
        }
        assert!(Tiles::new(SERVER, here).is_ok());
        assert!(CLIENT.starts_with("CoachIndoorCycling/"));
    }
}
