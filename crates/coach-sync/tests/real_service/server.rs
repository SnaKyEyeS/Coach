//! A service of our own to try the run against, with the habits the real one may have.

use std::io::Write as _;
use std::net::TcpListener;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use crate::gate::read_request;

pub const ATHLETE: &str = "i7";
pub const KEY: &str = "not-a-real-key";
/// "API_KEY:not-a-real-key" in base 64.
const LOGIN: &str = "Basic QVBJX0tFWTpub3QtYS1yZWFsLWtleQ==";

/// What it does otherwise than hoped.
#[derive(Debug, Clone, Default)]
pub struct Habits {
    /// Entries come back without the names the app gave them.
    pub forgets_names: bool,
    /// The same entry made again makes another one.
    pub makes_copies: bool,
    /// The same file sent again makes another ride.
    pub makes_second_rides: bool,
    /// Texts come back rewritten.
    pub rewrites: bool,
    /// A ride is listed only when it was asked for a few times.
    pub is_slow: bool,
    /// This write, counted from one, fails.
    pub breaks_at: Option<usize>,
    /// The same, but it is done, and the answer is a failure.
    pub breaks_after: Option<usize>,
}

#[derive(Default)]
pub struct Contents {
    pub entries: Vec<Value>,
    pub rides: Vec<Value>,
    files: Vec<Vec<u8>>,
    pub writes: usize,
    asked: usize,
}

pub struct Server {
    pub address: String,
    pub contents: Arc<Mutex<Contents>>,
}

impl Server {
    pub fn new(habits: Habits) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let contents = Arc::new(Mutex::new(Contents::default()));
        let kept = Arc::clone(&contents);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let mut stream = stream.unwrap();
                let Some((line, head, body)) = read_request(&mut stream) else {
                    continue;
                };
                assert!(head.contains(LOGIN), "the key of the account is missing");
                let (status, body) = answer(&mut kept.lock().unwrap(), &habits, &line, &body);
                let body = body.to_string();
                let head = format!(
                    "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Length: {}\r\n\r\n",
                    body.len()
                );
                let _ = stream.write_all(&[head.as_bytes(), body.as_bytes()].concat());
            }
        });
        Self { address, contents }
    }
}

fn answer(contents: &mut Contents, habits: &Habits, line: &str, body: &[u8]) -> (u16, Value) {
    let mut parts = line.split(' ');
    let (method, path) = (parts.next().unwrap(), parts.next().unwrap());
    let (path, query) = path.split_once('?').unwrap_or((path, ""));
    let path = path.strip_prefix("/api/v1").unwrap();
    if method != "GET" {
        contents.writes += 1;
        if habits.breaks_at == Some(contents.writes) {
            return (500, json!({}));
        }
    }
    let number = contents.writes;
    let answer = if let Some(id) = path.strip_prefix("/activity/") {
        ride(contents, method, id)
    } else if path == format!("/athlete/{ATHLETE}/activities") {
        rides(contents, habits, method, query, body)
    } else if let Some(id) = path.strip_prefix(&format!("/athlete/{ATHLETE}/events")) {
        let (status, found) = entry(contents, habits, method, id.trim_start_matches('/'), body);
        (status, within(found, query))
    } else {
        (404, json!({}))
    };
    if method != "GET" && habits.breaks_after == Some(number) {
        return (500, json!({}));
    }
    answer
}

/// Of a list, what lies on the days that are asked for.
fn within(mut found: Value, query: &str) -> Value {
    let asked = |name: &str| {
        let mut parts = query.split('&').filter_map(|part| part.split_once('='));
        parts.find(|(key, _)| *key == name).map(|(_, day)| day)
    };
    if let (Some(entries), Some(first), Some(last)) =
        (found.as_array_mut(), asked("oldest"), asked("newest"))
    {
        entries.retain(|entry| {
            let day = entry["start_date_local"]
                .as_str()
                .and_then(|at| at.get(..10));
            day.is_none_or(|day| (first..=last).contains(&day))
        });
    }
    found
}

fn entry(
    contents: &mut Contents,
    habits: &Habits,
    method: &str,
    id: &str,
    body: &[u8],
) -> (u16, Value) {
    let shown = |entry: &Value| {
        let mut entry = entry.clone();
        if habits.forgets_names {
            entry["uid"] = Value::Null;
            entry["external_id"] = Value::Null;
        }
        entry
    };
    let written = |entry: &mut Value, body: &[u8]| {
        let new: Value = serde_json::from_slice(body).unwrap();
        for (key, value) in new.as_object().unwrap() {
            entry[key] = value.clone();
        }
        if habits.rewrites {
            let text = entry["description"].as_str().unwrap().replace("- ", "-  ");
            entry["description"] = text.replace("-   ", "-  ").into();
        }
    };
    let entries = &mut contents.entries;
    let at = entries
        .iter()
        .position(|e| id.parse() == Ok(e["id"].as_u64().unwrap()));
    match (method, at) {
        ("GET", None) if id.is_empty() => (200, entries.iter().map(shown).collect()),
        ("POST", _) => {
            let new: Value = serde_json::from_slice(body).unwrap();
            let is_same = |e: &Value| e["external_id"] == new["external_id"];
            let same = entries.iter().position(is_same);
            let at = same.filter(|_| !habits.makes_copies).unwrap_or_else(|| {
                entries.push(json!({"id": 1000 + contents.writes}));
                entries.len() - 1
            });
            written(&mut entries[at], body);
            (200, shown(&entries[at]))
        }
        (_, None) => (404, json!({})),
        ("PUT", Some(at)) => {
            written(&mut entries[at], body);
            (200, shown(&entries[at]))
        }
        ("DELETE", Some(at)) => (200, entries.remove(at)),
        (_, Some(at)) => (200, shown(&entries[at])),
    }
}

fn rides(
    contents: &mut Contents,
    habits: &Habits,
    method: &str,
    query: &str,
    body: &[u8],
) -> (u16, Value) {
    if method == "GET" {
        contents.asked += 1;
        let is_ready = !habits.is_slow || contents.asked.is_multiple_of(3);
        let rides = if is_ready { &contents.rides[..] } else { &[] };
        return (200, rides.iter().cloned().collect());
    }
    // The file is what stands between the head and the end of its part of the form.
    let from = body.windows(4).position(|w| w == b"\r\n\r\n").unwrap() + 4;
    let to = body.windows(4).rposition(|w| w == b"\r\n--").unwrap();
    let file = body[from..to].to_vec();
    let known = contents.files.iter().position(|known| *known == file);
    if let Some(at) = known.filter(|_| !habits.makes_second_rides) {
        let id = &contents.rides[at]["id"];
        return (200, json!({"id": id, "activities": [{"id": id}]}));
    }
    let id = format!("i{}", 500 + contents.writes);
    let name = query.split('&').find_map(|part| part.strip_prefix("name="));
    let name = name.unwrap().replace("%20", " ").replace('+', " ");
    let name = name.replace("%28", "(").replace("%29", ")");
    contents.files.push(file);
    contents.rides.push(json!({
        "id": id, "name": name, "type": "Ride", "source": "UPLOAD",
        "start_date_local": "2026-12-20T03:00:00", "elapsed_time": 180
    }));
    (201, json!({"id": id, "activities": [{"id": id}]}))
}

fn ride(contents: &mut Contents, method: &str, id: &str) -> (u16, Value) {
    let Some(at) = contents.rides.iter().position(|ride| ride["id"] == id) else {
        return (404, json!({}));
    };
    if method == "DELETE" {
        contents.files.remove(at);
        return (200, contents.rides.remove(at));
    }
    (200, contents.rides[at].clone())
}
