//! Fetching and keeping map tiles, against a server of our own. Nothing here talks to
//! another one, but for the last test, which is run by hand and never by itself, and clears in
//! its command the rule that a test run reaches this computer only (`coach_sync::net`):
//!
//! ```text
//! COACH_LOOPBACK_ONLY=0 COACH_REAL_TILES=1 cargo test -p coach-sync --test tiles -- \
//!     --ignored --exact the_centre_of_brussels --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use coach_core::course::LatLon;
use coach_sync::tiles::{Frame, SERVER, Tile, TileError, Tiles, trim};
use jiff::{Timestamp, ToSpan as _};

const PICTURE: &[u8] = b"\x89PNG\r\n\x1a\nnot really";
const TILE: Tile = Tile {
    z: 14,
    x: 8390,
    y: 5494,
};

/// Gives these answers one after the other, `(status and headers, body)`, and keeps the head
/// of every request.
struct Server {
    template: String,
    heads: Arc<Mutex<Vec<String>>>,
}

impl Server {
    fn new(answers: &[(&str, &[u8])]) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let template = format!(
            "http://{}/{{z}}/{{x}}/{{y}}.png",
            listener.local_addr().unwrap()
        );
        let heads = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&heads);
        let answers: Vec<_> = answers
            .iter()
            .map(|(h, b)| ((*h).to_owned(), b.to_vec()))
            .collect();
        std::thread::spawn(move || {
            for (head, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let mut request = Vec::new();
                let mut buffer = [0; 4096];
                while !request.windows(4).any(|w| w == b"\r\n\r\n") {
                    let count = stream.read(&mut buffer).unwrap();
                    request.extend_from_slice(&buffer[..count]);
                }
                kept.lock()
                    .unwrap()
                    .push(String::from_utf8(request).unwrap().to_lowercase());
                let head = format!(
                    "HTTP/1.1 {head}\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    body.len()
                );
                stream
                    .write_all(&[head.as_bytes(), &body].concat())
                    .unwrap();
            }
        });
        Self { template, heads }
    }

    fn heads(&self) -> Vec<String> {
        self.heads.lock().unwrap().clone()
    }
}

fn start() -> Timestamp {
    "2026-12-24T18:00:00Z".parse().unwrap()
}

#[test]
fn a_tile_is_asked_for_once_with_a_name_and_nothing_about_the_rider() {
    let server = Server::new(&[(
        "200 OK\r\nCache-Control: max-age=172800\r\nETag: \"a1\"",
        PICTURE,
    )]);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let path = tiles.get(TILE, start()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), PICTURE);
    assert_eq!(path.extension().unwrap(), "png");
    // Another run of the app has it still.
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    assert_eq!(tiles.get(TILE, start() + 47.hours()).unwrap(), path);
    let [head] = &server.heads()[..] else {
        panic!("{:?}", server.heads());
    };
    assert!(head.starts_with("get /14/8390/5494.png http/1.1"), "{head}");
    assert!(
        head.contains("\r\nuser-agent: coachindoorcycling/"),
        "{head}"
    );
    for never in [
        "referer",
        "authorization",
        "cookie",
        "no-cache",
        "from:",
        "if-",
    ] {
        assert!(!head.contains(never), "{never}: {head}");
    }
}

#[test]
fn one_that_has_expired_is_asked_about_and_not_fetched_again() {
    let dated = "200 OK\r\nCache-Control: max-age=172800\r\nAge: 7200\r\nETag: \"a1\"\r\n\
                 Last-Modified: Wed, 23 Dec 2026 10:00:00 GMT";
    let server = Server::new(&[
        (dated, PICTURE),
        ("304 Not Modified\r\nCache-Control: max-age=259200", b""),
        ("200 OK", b"\xff\xd8\xff another"),
    ]);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let path = tiles.get(TILE, start()).unwrap();
    // Two hours of its two days had passed at the server.
    let later = start() + 47.hours();
    assert_eq!(tiles.kept(TILE, later), Some((path.clone(), false)));
    assert_eq!(tiles.get(TILE, later).unwrap(), path);
    let head = &server.heads()[1];
    assert!(head.contains("if-none-match: \"a1\""), "{head}");
    assert!(
        head.contains("if-modified-since: wed, 23 dec 2026"),
        "{head}"
    );
    // It counts from then, as the server said.
    let good = later + 71.hours();
    assert_eq!(tiles.kept(TILE, good), Some((path.clone(), true)));
    // Changed at last. Without a word about how long it is good, seven days.
    let changed = later + 73.hours();
    let new = tiles.get(TILE, changed).unwrap();
    assert_eq!(new.extension().unwrap(), "jpg");
    assert_eq!(
        tiles.kept(TILE, changed + (7 * 24 - 1).hours()),
        Some((new.clone(), true))
    );
    assert_eq!(
        tiles.kept(TILE, changed + (7 * 24 + 1).hours()),
        Some((new, false))
    );
}

/// Seen on the real server (2026-12-24): a tile out of its cache arrived thirteen seconds
/// after it had expired. It would have been asked for at every look at the map.
#[test]
fn a_tile_that_was_just_fetched_is_good_for_a_while_whatever_is_said_of_it() {
    let past = "200 OK\r\nETag: \"a\"\r\nExpires: Thu, 24 Dec 2026 17:59:47 GMT";
    let spent = "200 OK\r\nCache-Control: max-age=600\r\nAge: 613";
    let short = "200 OK\r\nCache-Control: max-age=60";
    let never = "200 OK\r\nCache-Control: no-cache";
    let long = "200 OK\r\nExpires: Sun, 03 Jan 2027 18:00:00 GMT";
    let answers = [past, spent, short, never, long].map(|head| (head, PICTURE));
    let server = Server::new(&answers);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let days = |days: i64| (days * 24).hours();
    // Of what had expired nothing is known: seven days. What is good for a moment is kept
    // for a day. What is good for longer, as long as is said.
    for (x, kept) in [(0, 7), (1, 7), (2, 1), (3, 1), (4, 10)] {
        let tile = Tile { x, ..TILE };
        tiles.get(tile, start()).unwrap();
        let is_good = |at: Timestamp| tiles.kept(tile, at).unwrap().1;
        assert!(is_good(start() + days(kept) - 1.minute()), "{x}");
        assert!(!is_good(start() + days(kept) + 1.minute()), "{x}");
    }
}

#[test]
fn the_tiles_that_were_not_looked_at_for_longest_go_first() {
    let answer = ("200 OK\r\nCache-Control: max-age=864000", PICTURE);
    let server = Server::new(&[answer; 4]);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let tile = |x| Tile { x, ..TILE };
    for x in 0..4 {
        let at = start() + i64::from(x).minutes();
        tiles.get(tile(x), at).unwrap();
        tiles.kept(tile(x), at).unwrap();
    }
    // The oldest is looked at once more.
    let later = start() + 1.hour();
    tiles.get(tile(0), later).unwrap();
    let size = PICTURE.len() as u64;
    let there = |tiles: &Tiles| [0, 1, 2, 3].map(|x| tiles.kept(tile(x), later).is_some());
    trim(root.path(), 2 * size).unwrap();
    assert_eq!(there(&tiles), [true, false, false, true]);
    trim(root.path(), 0).unwrap();
    assert_eq!(there(&tiles), [false; 4]);
    trim(&root.path().join("nowhere"), 0).unwrap();
}

#[test]
fn a_server_that_says_no_is_left_alone_longer_each_time() {
    let server = Server::new(&[
        ("200 OK\r\nCache-Control: max-age=60", PICTURE),
        ("503 Busy", b""),
        ("429 Slow down\r\nRetry-After: 900", b""),
        ("200 OK", b"<html>blocked</html>"),
    ]);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let old = tiles.get(TILE, start()).unwrap();
    let other = Tile { x: 8391, ..TILE };
    // An old one does until then; of one that was never there it is said why.
    let now = start() + 25.hours();
    assert_eq!(tiles.get(TILE, now).unwrap(), old);
    assert_eq!(tiles.get(other, now + 30.seconds()), Err(TileError::Paused));
    assert_eq!(server.heads().len(), 2);
    let now = now + 61.seconds();
    assert_eq!(tiles.get(other, now), Err(TileError::Refused(429)));
    // As long as it says, which is more than it would be by itself.
    assert_eq!(tiles.get(other, now + 14.minutes()), Err(TileError::Paused));
    // What is no picture is not kept.
    assert_eq!(
        tiles.get(other, now + 16.minutes()),
        Err(TileError::NoPicture)
    );
    assert_eq!(tiles.kept(other, now), None);
    // Nobody there.
    drop(server);
    let gone = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let gone = format!("http://{gone}/{{z}}/{{x}}/{{y}}.png");
    let mut tiles = Tiles::new(&gone, root.path()).unwrap();
    assert_eq!(tiles.get(TILE, start()), Err(TileError::Offline));
}

/// A few tiles of a public place, once, to see that the real server answers as is thought.
/// Never a route of the rider's.
/// It was done on 2026-12-24 and went as it should: not again without a reason.
#[test]
fn another_computer_is_refused_by_name() {
    assert!(coach_sync::net::is_loopback_only());
    // A documentation address: nothing is there.
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new("https://192.0.2.1/{z}/{x}/{y}.png", root.path()).unwrap();
    let asked = tiles.get(TILE, start());
    let Err(TileError::Barred(refused)) = asked else {
        panic!("{asked:?}");
    };
    assert_eq!(refused.host, "192.0.2.1");
}

#[test]
#[ignore = "asks the real map server for a few tiles: see the head of this file"]
fn the_centre_of_brussels() {
    let is_meant = std::env::var("COACH_REAL_TILES").is_ok_and(|said| said == "1");
    assert!(is_meant, "say so with COACH_REAL_TILES=1");
    let place = |latitude, longitude| LatLon {
        latitude,
        longitude,
    };
    let square = [place(50.8445, 4.3490), place(50.8490, 4.3560)];
    let frame = Frame::around(&square, 300, 300).unwrap();
    let wanted = frame.tiles();
    println!("{} tiles at zoom {}", wanted.len(), wanted[0].z);
    assert!(wanted.len() <= 9);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(SERVER, root.path()).unwrap();
    let now = Timestamp::now();
    // Nine at most: at the nearest zoom a tile is drawn 181 to 362 pixels wide.
    for tile in &wanted {
        let path = tiles.get(*tile, now).unwrap();
        assert!(std::fs::read(&path).unwrap().starts_with(b"\x89PNG"));
        let note = std::fs::read_to_string(path.with_extension("json")).unwrap();
        println!("{} bytes, {note}", std::fs::metadata(&path).unwrap().len());
        let note: serde_json::Value = serde_json::from_str(&note).unwrap();
        // What it takes to ask later whether it has changed.
        assert!(note["etag"].is_string() || note["last_modified"].is_string());
        // By our rule, whatever the server says of it.
        assert!(tiles.kept(*tile, now + 23.hours()).unwrap().1);
    }
}
