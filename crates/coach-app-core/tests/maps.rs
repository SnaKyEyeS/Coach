//! The map under an imported route, while it is looked at: the line first, then the tiles,
//! from a server of our own. Nothing here talks to another one.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::io::{Read as _, Write as _};
use std::net::TcpListener;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::time::Duration;

use coach_app_core::command::Command;
use coach_core::model::settings::SettingValue;
use common::{Bench, make_worlds};
use serde_json::{Value, json};

/// Two kilometres through the centre of Brussels.
const GPX: &str = r#"<gpx version="1.1"><wpt lat="50.8600" lon="4.3700"><name>The end</name></wpt><trk><name>Centre</name><trkseg>
    <trkpt lat="50.8467" lon="4.3525"><ele>20</ele></trkpt>
    <trkpt lat="50.8530" lon="4.3600"><ele>25</ele></trkpt>
    <trkpt lat="50.8600" lon="4.3700"><ele>40</ele></trkpt></trkseg></trk></gpx>"#;

/// Gives the same picture for every tile, once it may.
struct Server {
    template: String,
    asked: Arc<AtomicUsize>,
    /// While this is so, no answer is given.
    is_held: Arc<AtomicBool>,
}

impl Server {
    fn new(status: &'static str) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let template = format!(
            "http://{}/{{z}}/{{x}}/{{y}}.png",
            listener.local_addr().unwrap()
        );
        let (asked, is_held) = (
            Arc::new(AtomicUsize::new(0)),
            Arc::new(AtomicBool::new(false)),
        );
        let (count, held) = (Arc::clone(&asked), Arc::clone(&is_held));
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let _ = stream.read(&mut [0; 4096]);
                count.fetch_add(1, Ordering::SeqCst);
                while held.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(1));
                }
                let body = b"\x89PNG....";
                let head = format!(
                    "HTTP/1.1 {status}\r\nCache-Control: max-age=86400\r\nConnection: close\r\n\
                     Content-Length: {}\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body].concat());
            }
        });
        Self {
            template,
            asked,
            is_held,
        }
    }

    fn asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

async fn ready(server: &Server) -> Bench {
    let bench = Bench::with(|root, options| {
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    let address = SettingValue::Text(server.template.clone());
    bench.app.set_setting("maps.server", address).await.unwrap();
    bench.app.import("centre.gpx", GPX.into()).await.unwrap();
    bench
}

async fn send(bench: &Bench, command: Value) -> Result<(), String> {
    let command: Command = serde_json::from_value(command).unwrap();
    let done = bench.app.dispatch(command).await;
    done.map(|_| ()).map_err(|error| error.to_string())
}

async fn open(bench: &Bench) -> Result<(), String> {
    let id = bench.app.library().latest().courses[0].id;
    let command = json!({"route_id": id, "width_px": 900, "height_px": 600});
    send(bench, json!({"open_route_map": command})).await
}

fn map(bench: &Bench) -> Value {
    serde_json::to_value(bench.app.route_map().latest()).unwrap()["map"].clone()
}

/// Waits, in real time, until this holds: the server's work is a thread's.
async fn until(bench: &Bench, holds: impl Fn(&Value) -> bool) -> Value {
    for _ in 0..1000 {
        let now = map(bench);
        if holds(&now) {
            return now;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    panic!("it does not come to that: {}", map(bench));
}

fn count(map: &Value) -> usize {
    map["tiles"].as_array().unwrap().len()
}

#[tokio::test]
async fn the_line_is_there_first_and_the_tiles_come_under_it() {
    let server = Server::new("200 OK");
    let bench = ready(&server).await;
    // The list of routes asks for nothing, however many there are.
    send(&bench, json!("open_routes")).await.unwrap();
    assert_eq!((map(&bench), server.asked()), (Value::Null, 0));

    server.is_held.store(true, Ordering::SeqCst);
    open(&bench).await.unwrap();
    let first = map(&bench);
    assert_eq!(
        (&first["name"], &first["is_loading"]),
        (&json!("Centre"), &json!(true))
    );
    assert_eq!(count(&first), 0);
    let line = first["line"].as_array().unwrap();
    // From the lower left to the upper right, within the picture.
    let at = |place: &Value| [place[0].as_f64().unwrap(), place[1].as_f64().unwrap()];
    let (from, to) = (at(&line[0]), at(line.last().unwrap()));
    assert!(
        from[0] < 0.5 && from[1] > 0.5 && to[0] > 0.5 && to[1] < 0.5,
        "{from:?} {to:?}"
    );
    // Its named place is at its end.
    let named = &first["landmarks"][0];
    assert_eq!(named["name"], "The end");
    for (side, expected) in [("left", to[0]), ("top", to[1])] {
        let is = named[side].as_f64().unwrap();
        assert!((is - expected).abs() < 1e-3, "{named} {to:?}");
    }
    // Without tiles there is nothing to credit.
    assert_eq!(first["attribution_text"], Value::Null);
    server.is_held.store(false, Ordering::SeqCst);

    let whole = until(&bench, |map| map["is_loading"] == false).await;
    assert_eq!(count(&whole), server.asked());
    assert!((4..=24).contains(&count(&whole)), "{}", count(&whole));
    assert_eq!(whole["attribution_text"], "© OpenStreetMap contributors");
    assert_eq!(whole["problem_text"], Value::Null);
    let tile = &whole["tiles"][0];
    assert!(std::path::Path::new(tile["path"].as_str().unwrap()).is_file());
    for side in ["left", "top", "width", "height"] {
        assert!(tile[side].is_number(), "{tile}");
    }

    // Closed it is gone. Opened again, nothing is asked for.
    send(&bench, json!("close_route_map")).await.unwrap();
    assert_eq!(map(&bench), Value::Null);
    let asked = server.asked();
    open(&bench).await.unwrap();
    let again = map(&bench);
    assert_eq!(
        (count(&again), &again["is_loading"]),
        (count(&whole), &json!(false))
    );
    assert_eq!(server.asked(), asked);
    // It has its measure: some 1.5 km on 900 pixels.
    let share = again["scale_share"].as_f64().unwrap();
    assert_eq!(again["scale_text"], "500 m");
    assert!((0.1..=0.22).contains(&share), "{share}");
    // It goes with the picker, unless its route is the one that is chosen: another page has it.
    let id = bench.app.library().latest().courses[0].id;
    send(
        &bench,
        json!({"choose_route": {"world_id": null, "route_id": id}}),
    )
    .await
    .unwrap();
    send(&bench, json!("close_routes")).await.unwrap();
    assert_eq!(count(&map(&bench)), count(&whole));
    send(
        &bench,
        json!({"choose_route": {"world_id": null, "route_id": "flat"}}),
    )
    .await
    .unwrap();
    send(&bench, json!("close_routes")).await.unwrap();
    assert_eq!(map(&bench), Value::Null);
    open(&bench).await.unwrap();
    bench.app.delete_course(id).await.unwrap();
    assert_eq!(map(&bench), Value::Null);
    bench.app.close().await;
}

#[tokio::test]
async fn old_tiles_make_room_for_those_of_a_new_map() {
    let server = Server::new("200 OK");
    let bench = ready(&server).await;
    // More than all may take, and not looked at since long ago. It has no content on disk.
    let old = bench.root.path().join("data/map-tiles/another-server/3/1");
    std::fs::create_dir_all(&old).unwrap();
    let old = old.join("2.png");
    let file = std::fs::File::create(&old).unwrap();
    file.set_len(101 * 1024 * 1024).unwrap();
    file.set_modified(std::time::SystemTime::UNIX_EPOCH)
        .unwrap();
    drop(file);
    open(&bench).await.unwrap();
    let map = until(&bench, |map| map["is_loading"] == false).await;
    until(&bench, |_| !old.exists()).await;
    for tile in map["tiles"].as_array().unwrap() {
        assert!(std::path::Path::new(tile["path"].as_str().unwrap()).is_file());
    }
    bench.app.close().await;
}

#[tokio::test]
async fn closed_nothing_more_is_asked_for() {
    let server = Server::new("200 OK");
    let bench = ready(&server).await;
    server.is_held.store(true, Ordering::SeqCst);
    open(&bench).await.unwrap();
    for _ in 0..1000 {
        if server.asked() == 1 {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
    }
    // Opened anew meanwhile, at another scale, it waits for its turn.
    let id = bench.app.library().latest().courses[0].id;
    let small = json!({"route_id": id, "width_px": 200, "height_px": 200});
    send(&bench, json!({"open_route_map": small}))
        .await
        .unwrap();
    send(&bench, json!("close_route_map")).await.unwrap();
    server.is_held.store(false, Ordering::SeqCst);
    tokio::time::sleep(Duration::from_millis(200)).await;
    // The one that was under way, and no other.
    assert_eq!((server.asked(), map(&bench)), (1, Value::Null));
    bench.app.close().await;
}

#[tokio::test]
async fn without_the_server_there_is_the_line_and_a_sentence() {
    let server = Server::new("403 Forbidden");
    let bench = ready(&server).await;
    open(&bench).await.unwrap();
    let there = until(&bench, |map| map["is_loading"] == false).await;
    assert_eq!(
        (count(&there), &there["attribution_text"]),
        (0, &Value::Null)
    );
    assert!(there["line"].as_array().unwrap().len() > 100);
    let why = there["problem_text"].as_str().unwrap();
    assert!(why.contains("refuses"), "{why}");
    // Asked once, and then left alone.
    assert_eq!(server.asked(), 1);
    open(&bench).await.unwrap();
    until(&bench, |map| map["is_loading"] == false).await;
    assert_eq!(server.asked(), 1);

    // An address that is none is said to be none.
    let address = SettingValue::Text("nonsense".to_owned());
    bench.app.set_setting("maps.server", address).await.unwrap();
    open(&bench).await.unwrap();
    let why = until(&bench, |map| map["is_loading"] == false).await["problem_text"].clone();
    assert!(why.as_str().unwrap().contains("https://"), "{why}");
    bench.app.close().await;
}

#[tokio::test]
async fn turned_off_nobody_is_asked_and_the_line_is_there() {
    let server = Server::new("200 OK");
    let bench = ready(&server).await;
    let off = SettingValue::Bool(false);
    bench.app.set_setting("maps.shown", off).await.unwrap();
    open(&bench).await.unwrap();
    let there = map(&bench);
    assert_eq!((count(&there), &there["is_loading"]), (0, &json!(false)));
    assert_eq!(there["problem_text"], Value::Null);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(server.asked(), 0);
    // A road that is nowhere has no map.
    for route in ["flat", "main"] {
        let command = json!({"route_id": route, "width_px": 900, "height_px": 600});
        let why = send(&bench, json!({"open_route_map": command}))
            .await
            .unwrap_err();
        assert!(why.contains("no place on a map"), "{why}");
    }
    bench.app.close().await;
}

/// Asks for a view of the picture that is there, and waits until it is whole.
async fn look(bench: &Bench, x: f64, y: f64, zoom: f64) -> Value {
    let id = bench.app.library().latest().courses[0].id;
    let view = json!({"of": map(bench)["view"], "x": x, "y": y, "zoom": zoom});
    let command = json!({"route_id": id, "width_px": 900, "height_px": 600, "view": view});
    send(bench, json!({"open_route_map": command}))
        .await
        .unwrap();
    until(bench, |map| map["is_loading"] == false).await
}

fn number(value: &Value) -> f64 {
    value.as_f64().unwrap()
}

#[tokio::test]
async fn a_view_is_closer_and_elsewhere_with_the_tiles_of_its_screen_alone() {
    let server = Server::new("200 OK");
    let bench = ready(&server).await;
    open(&bench).await.unwrap();
    let whole = until(&bench, |map| map["is_loading"] == false).await;
    assert_eq!(
        (&whole["is_whole"], &whole["asked"]),
        (&json!(true), &Value::Null)
    );
    assert!(number(&whole["reach"]["closer"]) > 2.0);
    assert_eq!(number(&whole["reach"]["wider"]), 1.0);
    let asked_before = server.asked();

    // Twice as large, with the start in the middle.
    let start = whole["line"][0].clone();
    server.is_held.store(true, Ordering::SeqCst);
    let id = bench.app.library().latest().courses[0].id;
    let view =
        json!({"of": whole["view"], "x": number(&start[0]), "y": number(&start[1]), "zoom": 2.0});
    let command = json!({"route_id": id, "width_px": 900, "height_px": 600, "view": view});
    send(&bench, json!({"open_route_map": command}))
        .await
        .unwrap();
    let filling = map(&bench);
    // Nothing goes blank: the tiles of the picture before are under it, and credited.
    assert_eq!(filling["is_loading"], true);
    assert!(!filling["under"].as_array().unwrap().is_empty());
    assert_eq!(filling["attribution_text"], "© OpenStreetMap contributors");
    server.is_held.store(false, Ordering::SeqCst);
    let near = until(&bench, |map| map["is_loading"] == false).await;
    assert_eq!(near["under"], json!([]));
    assert_eq!(near["is_whole"], false);
    assert_eq!(near["asked"], view);
    for (side, is) in [(0, &near["line"][0][0]), (1, &near["line"][0][1])] {
        assert!((number(is) - 0.5).abs() < 1e-3, "{side}: {is}");
    }
    assert!((number(&near["reach"]["wider"]) - 0.5).abs() < 1e-6);
    // Only the tiles of the screen: each is seen, no more than a picture has, and only
    // those were asked for.
    let tiles = near["tiles"].as_array().unwrap();
    assert!((1..=24).contains(&tiles.len()), "{}", tiles.len());
    for tile in tiles {
        let (left, top) = (number(&tile["left"]), number(&tile["top"]));
        assert!(left < 1.0 && top < 1.0, "{tile}");
        assert!(left + number(&tile["width"]) > 0.0, "{tile}");
        assert!(top + number(&tile["height"]) > 0.0, "{tile}");
    }
    assert!(server.asked() - asked_before <= tiles.len());
    assert_ne!(near["scale_text"], whole["scale_text"]);

    // The same view again, and the whole route again: all is on disk.
    let asked = server.asked();
    let again = look(&bench, 0.5, 0.5, 1.0).await;
    assert_eq!(server.asked(), asked);
    assert_eq!(count(&again), count(&near));
    open(&bench).await.unwrap();
    assert_eq!(server.asked(), asked);
    assert_eq!(map(&bench)["line"], whole["line"]);
    bench.app.close().await;
}

#[tokio::test]
async fn a_view_goes_no_further_than_the_route_s_surroundings_and_its_streets() {
    let server = Server::new("200 OK");
    let bench = ready(&server).await;
    open(&bench).await.unwrap();
    until(&bench, |map| map["is_loading"] == false).await;
    let far = look(&bench, 40.0, -40.0, 1e9).await;
    // As close as it goes, at the corner of where the middle may be.
    assert!((number(&far["reach"]["closer"]) - 1.0).abs() < 1e-9);
    assert!((number(&far["reach"]["right"]) - 0.5).abs() < 1e-6);
    assert!((number(&far["reach"]["top"]) - 0.5).abs() < 1e-6);
    // Tiles of 256 pixels drawn as they are or a little larger, never of a closer zoom.
    for tile in far["tiles"].as_array().unwrap() {
        assert!(number(&tile["width"]) * 900.0 > 255.0, "{tile}");
        assert!(!tile["path"].as_str().unwrap().contains("/18/"), "{tile}");
    }
    // Further out than the whole route is the whole route's size.
    let out = look(&bench, 0.5, 0.5, 1e-9).await;
    assert!((number(&out["reach"]["wider"]) - 1.0).abs() < 1e-9);
    bench.app.close().await;
}
