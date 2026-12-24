//! Fetching and keeping map tiles, against a server of our own. Nothing here talks to
//! another one, but for the last test, which is run by hand and never by itself:
//!
//! ```text
//! COACH_REAL_TILES=1 cargo test -p coach-sync --test tiles -- \
//!     --ignored --exact the_centre_of_brussels --nocapture
//! ```

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use coach_core::course::LatLon;
use coach_sync::tiles::{Frame, SERVER, Tile, TileError, Tiles};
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
        "200 OK\r\nCache-Control: max-age=3600\r\nETag: \"a1\"",
        PICTURE,
    )]);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let path = tiles.get(TILE, start()).unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), PICTURE);
    assert_eq!(path.extension().unwrap(), "png");
    // Another run of the app has it still.
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    assert_eq!(tiles.get(TILE, start() + 59.minutes()).unwrap(), path);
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
    let dated = "200 OK\r\nCache-Control: max-age=3600\r\nAge: 600\r\nETag: \"a1\"\r\n\
                 Last-Modified: Wed, 23 Dec 2026 10:00:00 GMT";
    let server = Server::new(&[
        (dated, PICTURE),
        ("304 Not Modified\r\nCache-Control: max-age=7200", b""),
        ("200 OK", b"\xff\xd8\xff another"),
    ]);
    let root = tempfile::tempdir().unwrap();
    let mut tiles = Tiles::new(&server.template, root.path()).unwrap();
    let path = tiles.get(TILE, start()).unwrap();
    // Ten minutes of its hour had passed at the server.
    let later = start() + 51.minutes();
    assert_eq!(tiles.kept(TILE, later), Some((path.clone(), false)));
    assert_eq!(tiles.get(TILE, later).unwrap(), path);
    let head = &server.heads()[1];
    assert!(head.contains("if-none-match: \"a1\""), "{head}");
    assert!(
        head.contains("if-modified-since: wed, 23 dec 2026"),
        "{head}"
    );
    // It counts from then, as the server said.
    let good = later + 119.minutes();
    assert_eq!(tiles.kept(TILE, good), Some((path.clone(), true)));
    // Changed at last. Without a word about how long it is good, seven days.
    let changed = later + 121.minutes();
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
    let now = start() + 5.minutes();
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
    for tile in &wanted {
        let path = tiles.get(*tile, now).unwrap();
        let note = std::fs::read_to_string(path.with_extension("json")).unwrap();
        let size = std::fs::metadata(&path).unwrap().len();
        println!("{size} bytes, {}", note);
        let (_, is_good) = tiles.kept(*tile, now).unwrap();
        assert!(is_good, "it has expired already");
    }
}
