//! What stands between the app's client and the service: every request of the test goes
//! through here, and this is where it is kept from doing harm.
//!
//! - Written is only what this run is about: entries of the calendar and rides that bear
//!   its name can be made, and nothing can be changed or deleted that it did not make.
//! - It counts. One write more than planned is refused, and the run ends.
//! - What was made is printed at once, so that it can be deleted by hand if all else fails.
//! - The key is known here and nowhere else in the test: the client has another one, which
//!   is replaced. It is never printed, and neither is any answer.

use std::collections::BTreeMap;
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use serde_json::Value;
use ureq::Agent;

use crate::NAME;

const MOST_READS: usize = 80;

/// How much a run may write.
#[derive(Debug, Clone, Copy)]
pub struct Limits {
    /// Writes in the whole run, the cleaning up included.
    pub writes: usize,
    /// Of those, all that do not delete: enough stay to delete whatever was made.
    pub without_deleting: usize,
    /// Of those, the ones that make something.
    pub made: usize,
    /// Of those, the ones that change something.
    pub changed: usize,
}

impl Limits {
    /// Of the first real write.
    pub const FIRST: Self = Self {
        writes: 12,
        without_deleting: 7,
        made: 5,
        changed: 7,
    };
    /// Of the trial in `trial.rs`: one is made, changed once and deleted. A second deletion
    /// is only for cleaning up.
    pub const TRIAL: Self = Self {
        writes: 4,
        without_deleting: 2,
        made: 1,
        changed: 1,
    };
}

/// A write that was let through, with what was sent and the status it was answered with.
#[derive(Debug, Clone)]
pub struct Seen {
    pub method: String,
    /// Without the address, which names the athlete.
    pub query: String,
    pub sent: Value,
    pub status: u16,
}

/// Something this run has made there.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord)]
pub enum Made {
    Entry(String),
    Ride(String),
}

impl Made {
    pub fn path(&self, athlete: &str) -> String {
        match self {
            Self::Entry(id) => format!("/athlete/{athlete}/events/{id}"),
            Self::Ride(id) => format!("/activity/{id}"),
        }
    }
}

impl std::fmt::Display for Made {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Entry(id) => write!(f, "calendar entry {id}"),
            Self::Ride(id) => write!(f, "ride https://intervals.icu/activities/{id}"),
        }
    }
}

#[derive(Default)]
struct State {
    reads: usize,
    /// Every write that was let through: "POST /athlete/.../events".
    writes: Vec<String>,
    /// With whether it is deleted again.
    made: BTreeMap<Made, bool>,
    refusals: Vec<String>,
    seen: Vec<Seen>,
    /// The next answer to something being made does not reach the client.
    loses_answer: bool,
}

struct Shared {
    server: String,
    athlete: String,
    authorization: String,
    agent: Agent,
    limits: Limits,
    /// Names nobody: neither the athlete nor what is made there.
    is_discreet: bool,
    state: Mutex<State>,
}

/// See the head of this file.
#[derive(Clone)]
pub struct Gate {
    /// Where the client is to go.
    pub address: String,
    shared: Arc<Shared>,
}

/// A status and a body.
pub type Answer = (u16, Vec<u8>);

pub fn say(text: &str) {
    println!("{text}");
    let _ = std::io::stdout().flush();
}

impl Gate {
    pub fn new(server: &str, athlete: &str, key: &str) -> Self {
        Self::with(server, athlete, key, Limits::FIRST, false)
    }

    /// The same with other limits. A discreet one prints no identifier.
    pub fn with(server: &str, athlete: &str, key: &str, limits: Limits, is_discreet: bool) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let config = Agent::config_builder()
            .https_only(!server.starts_with("http://127.0.0.1:"))
            .http_status_as_error(false)
            .timeout_global(Some(Duration::from_secs(60)))
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent("coach-test")
            .proxy(None);
        let shared = Arc::new(Shared {
            server: server.to_owned(),
            athlete: athlete.to_owned(),
            authorization: format!("Basic {}", BASE64_STANDARD.encode(format!("API_KEY:{key}"))),
            agent: config.build().into(),
            limits,
            is_discreet,
            state: Mutex::default(),
        });
        let gate = Self { address, shared };
        let serving = gate.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                serving.serve(stream);
            }
        });
        gate
    }

    fn state(&self) -> MutexGuard<'_, State> {
        let state = self.shared.state.lock();
        state.unwrap_or_else(PoisonError::into_inner)
    }

    pub fn athlete(&self) -> &str {
        &self.shared.athlete
    }

    /// Every write with its answer's status.
    pub fn seen(&self) -> Vec<Seen> {
        self.state().seen.clone()
    }

    /// Prints it, without identifiers if this one is discreet.
    fn say(&self, text: &str) {
        let mut text = text.to_owned();
        if self.shared.is_discreet {
            text = text.replace(&self.shared.athlete, "<athlete>");
            for made in self.state().made.keys() {
                let (Made::Entry(id) | Made::Ride(id)) = made;
                text = text.replace(id.as_str(), "<entry>");
            }
        }
        say(&text);
    }

    /// The next answer to something being made is lost on its way back.
    pub fn lose_answer(&self) {
        self.state().loses_answer = true;
    }

    pub fn writes(&self) -> usize {
        self.state().writes.len()
    }

    /// How many of the writes begin so.
    pub fn writes_like(&self, beginning: &str) -> usize {
        let state = self.state();
        let like = |write: &&String| write.starts_with(beginning);
        state.writes.iter().filter(like).count()
    }

    pub fn list_writes(&self) -> String {
        self.state().writes.join("\n  ")
    }

    /// What this run has made and not deleted.
    pub fn left(&self) -> Vec<Made> {
        let state = self.state();
        let left = state.made.iter().filter(|(_, is_deleted)| !**is_deleted);
        left.map(|(made, _)| made.clone()).collect()
    }

    /// Takes something for this run's own, whose making was not seen here. Only for what
    /// bears its name, and after it was made sure that nothing did before.
    pub fn adopt(&self, made: Made) {
        let mut state = self.state();
        state.made.entry(made).or_insert_with_key(|made| {
            if !self.shared.is_discreet {
                say(&format!("  found: {made}"));
            }
            false
        });
    }

    /// Ends the run if anything was refused.
    pub fn check(&self) {
        let refusals = self.state().refusals.clone();
        assert!(refusals.is_empty(), "refused by the test: {refusals:?}");
    }

    /// A request of the test's own, under the same rules.
    pub fn ask(&self, method: &str, path: &str, body: Option<&Value>) -> Result<Answer, String> {
        let body = body.map(|body| ("application/json".to_owned(), body.to_string().into_bytes()));
        self.forward(method, path, body)
    }

    /// The JSON at a path; `None` if there is nothing.
    pub fn read(&self, path: &str) -> Result<Option<Value>, String> {
        match self.ask("GET", path, None)? {
            (200, body) => serde_json::from_slice(&body)
                .map(Some)
                .map_err(|_| "an answer is not JSON".to_owned()),
            (404 | 410, _) => Ok(None),
            (status, _) => Err(format!("reading was answered with status {status}")),
        }
    }

    /// Whether a write is one of those this run is about.
    fn is_allowed(&self, method: &str, path: &str, body: &[u8]) -> bool {
        let (path, query) = path.split_once('?').unwrap_or((path, ""));
        let athlete = &self.shared.athlete;
        let names_it = |bytes: &[u8]| bytes.windows(NAME.len()).any(|w| w == NAME.as_bytes());
        let is_mine = || {
            let state = self.state();
            state.made.keys().any(|made| made.path(athlete) == path)
        };
        match method {
            "POST" if path == format!("/athlete/{athlete}/events") => names_it(body),
            "POST" if path == format!("/athlete/{athlete}/activities") => {
                // In an address the blanks are written otherwise.
                names_it(query.replace("%20", " ").replace('+', " ").as_bytes())
            }
            "PUT" => path.contains("/events/") && is_mine(),
            "DELETE" => is_mine(),
            _ => false,
        }
    }

    /// Counts a write, or says why it is not to be.
    fn admit(&self, method: &str, path: &str, body: &[u8]) -> Result<(), String> {
        let short = path.split('?').next().unwrap_or_default();
        let is_allowed = method == "GET" || self.is_allowed(method, path, body);
        let limits = self.shared.limits;
        let mut state = self.state();
        let count = |method: &str| {
            let like = |write: &&String| write.starts_with(method);
            state.writes.iter().filter(like).count()
        };
        let why = if !is_allowed {
            Some("it is not about anything of this run")
        } else if method == "GET" {
            (state.reads >= MOST_READS).then_some("too many reads")
        } else if state.writes.len() >= limits.writes
            || (method != "DELETE"
                && state.writes.len() - count("DELETE") >= limits.without_deleting)
            || (method == "POST" && count("POST") >= limits.made)
            || (method == "PUT" && count("PUT") >= limits.changed)
        {
            Some("too many writes")
        } else {
            None
        };
        if let Some(why) = why {
            let refusal = format!("{method} {short}: {why}");
            state.refusals.push(refusal.clone());
            return Err(refusal);
        }
        if method == "GET" {
            state.reads += 1;
        } else {
            state.writes.push(format!("{method} {short}"));
            let count = state.writes.len();
            drop(state);
            self.say(&format!(
                "  write {count} of at most {}: {method} {short}",
                limits.writes
            ));
        }
        Ok(())
    }

    fn forward(
        &self,
        method: &str,
        path: &str,
        body: Option<(String, Vec<u8>)>,
    ) -> Result<Answer, String> {
        let bytes = body.as_ref().map_or(&[][..], |(_, bytes)| bytes);
        self.admit(method, path, bytes)?;
        let mut request = ureq::http::Request::builder()
            .method(method)
            .uri(format!("{}/api/v1{path}", self.shared.server))
            .header("Authorization", &self.shared.authorization)
            .header("Accept", "application/json, */*");
        if let Some((kind, _)) = &body {
            request = request.header("Content-Type", kind);
        }
        // An error of the library may repeat the address, and nothing else that matters.
        let said = |_| "the service did not answer".to_owned();
        let answer = match &body {
            Some((_, bytes)) => {
                let request = request.body(&bytes[..]).map_err(|_| "bad request")?;
                self.shared.agent.run(request)
            }
            None => {
                let request = request.body(()).map_err(|_| "bad request")?;
                self.shared.agent.run(request)
            }
        };
        let mut answer = answer.map_err(said)?;
        let status = answer.status().as_u16();
        let bytes = answer.body_mut().with_config().limit(50_000_000);
        let bytes = bytes.read_to_vec().map_err(said)?;
        if (200..300).contains(&status) {
            self.note(method, path, &bytes);
        }
        if method != "GET" {
            let sent = body.as_ref().map(|(_, sent)| serde_json::from_slice(sent));
            self.state().seen.push(Seen {
                method: method.to_owned(),
                query: path.split_once('?').map_or("", |(_, q)| q).to_owned(),
                sent: sent.and_then(Result::ok).unwrap_or_default(),
                status,
            });
        }
        Ok((status, bytes))
    }

    /// Remembers what was made or deleted, and says so at once.
    fn note(&self, method: &str, path: &str, answer: &[u8]) {
        let path = path.split('?').next().unwrap_or_default();
        if method == "DELETE" {
            let athlete = self.shared.athlete.clone();
            let mut state = self.state();
            for (made, is_deleted) in &mut state.made {
                *is_deleted |= made.path(&athlete) == path;
            }
        } else if method == "POST" {
            let answer: Value = serde_json::from_slice(answer).unwrap_or_default();
            let ids: Vec<String> = match answer["activities"].as_array() {
                Some(rides) => rides.iter().filter_map(id_of).collect(),
                None => id_of(&answer).into_iter().collect(),
            };
            for id in ids {
                let made = if path.ends_with("/events") {
                    Made::Entry(id)
                } else {
                    Made::Ride(id)
                };
                self.state().made.insert(made.clone(), false);
                self.say(&format!("  MADE THERE: {made}"));
            }
        }
    }

    /// Passes on one request of the client.
    fn serve(&self, mut stream: TcpStream) {
        let Some((line, head, body)) = read_request(&mut stream) else {
            return;
        };
        let mut parts = line.split(' ');
        let (method, path) = (
            parts.next().unwrap_or_default(),
            parts.next().unwrap_or_default(),
        );
        let path = path.strip_prefix("/api/v1").unwrap_or(path);
        let kind = header(&head, "content-type");
        let body = kind.map(|kind| (kind, body));
        let answer = self.forward(method, path, body);
        if method == "POST" && std::mem::take(&mut self.state().loses_answer) {
            say("  its answer is kept from the app, as if it were lost");
            return;
        }
        let Ok((status, body)) = answer else {
            // The app sees a server that does not answer.
            return;
        };
        let head = format!(
            "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n\r\n",
            body.len()
        );
        let _ = stream.write_all(&[head.as_bytes(), &body].concat());
    }
}

/// What the service calls something: a number or a text.
pub fn id_of(value: &Value) -> Option<String> {
    let id = &value["id"];
    let id = id
        .as_str()
        .map(str::to_owned)
        .or(id.as_i64().map(|id| id.to_string()))?;
    let is_plain = !id.is_empty() && id.bytes().all(|b| b.is_ascii_alphanumeric());
    is_plain.then_some(id)
}

fn header(head: &str, name: &str) -> Option<String> {
    head.lines().find_map(|line| {
        let (key, value) = line.split_once(':')?;
        key.eq_ignore_ascii_case(name)
            .then(|| value.trim().to_owned())
    })
}

/// The first line of a request, its head and its body.
pub fn read_request(stream: &mut TcpStream) -> Option<(String, String, Vec<u8>)> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 65536];
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return None,
            Ok(count) => bytes.extend_from_slice(&buffer[..count]),
        }
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let length = header(&head, "content-length").and_then(|length| length.parse().ok());
    let mut body = bytes[end + 4..].to_vec();
    while body.len() < length.unwrap_or(0) {
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return None,
            Ok(count) => body.extend_from_slice(&buffer[..count]),
        }
    }
    let line = head.lines().next()?.to_owned();
    Some((line, head, body))
}
