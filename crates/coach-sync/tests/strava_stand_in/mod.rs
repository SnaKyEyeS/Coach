//! A stand-in for Strava on this computer, made from its documentation: the sign-in page's
//! redirect, tokens that rotate, uploads that take a while, and its ways of saying no. It
//! is also used by the tests of the app and of the coach's tools, which include this file.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
// Each test binary uses its own part of this.
#![allow(dead_code)]

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::io::{Read as _, Write as _};
use std::net::{TcpListener, TcpStream};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use coach_sync::secret::Secret;
use coach_sync::strava::{Servers, Setup, Timing};

pub const CLIENT_ID: &str = "41234";
pub const CLIENT_SECRET: &str = "PLANTEDclientsecret0123456789";
/// Every token the stand-in gives begins so: what must not show up anywhere.
pub const ACCESS: &str = "PLANTED-access-";
pub const REFRESH: &str = "PLANTED-refresh-";
pub const CODE: &str = "PLANTEDcode";

pub fn secret() -> Secret {
    Secret::new(CLIENT_SECRET)
}

#[derive(Debug, Clone)]
pub struct Request {
    pub method: String,
    pub path: String,
    pub query: String,
    pub headers: String,
    pub body: Vec<u8>,
}

impl Request {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    pub fn authorization(&self) -> String {
        self.header("authorization")
    }

    pub fn header(&self, name: &str) -> String {
        self.headers
            .lines()
            .find_map(|line| {
                let (field, value) = line.split_once(':')?;
                field
                    .eq_ignore_ascii_case(name)
                    .then(|| value.trim().to_owned())
            })
            .unwrap_or_default()
    }

    /// The value of a field of a multipart form; none if it has no such field.
    pub fn field(&self, name: &str) -> Option<String> {
        let text = self.text();
        let start = format!("Content-Disposition: form-data; name=\"{name}\"\r\n\r\n");
        let (_, after) = text.split_once(&start)?;
        Some(after.split("\r\n--coach-").next()?.to_owned())
    }

    /// The value of a field of a form written as in an address.
    pub fn form(&self, name: &str) -> Option<String> {
        value_of(&self.text(), name)
    }
}

pub fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => out.push(b' '),
            b'%' => {
                let pair = [bytes.next().unwrap(), bytes.next().unwrap()];
                let pair = std::str::from_utf8(&pair).unwrap();
                out.push(u8::from_str_radix(pair, 16).unwrap());
            }
            byte => out.push(byte),
        }
    }
    String::from_utf8(out).unwrap()
}

pub fn value_of(pairs: &str, name: &str) -> Option<String> {
    pairs
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .find(|(field, _)| decode(field) == name)
        .map(|(_, value)| decode(value))
}

/// An answer that is given instead of the usual one.
#[derive(Debug, Clone)]
pub enum Forced {
    Answer {
        status: u16,
        headers: String,
        body: String,
    },
    /// The request is read, and the connection closed without a word.
    Silence,
    /// The answer waits until [`Stand::release`].
    Held,
}

pub fn answer(status: u16, body: &str) -> Forced {
    Forced::Answer {
        status,
        headers: String::new(),
        body: body.to_owned(),
    }
}

/// The answer of an application whose owner has no subscription.
pub fn inactive() -> Forced {
    answer(
        403,
        r#"{"message":"Forbidden","errors":[{"resource":"Application","field":"Status","code":"Inactive"}]}"#,
    )
}

#[derive(Debug, Default)]
struct Upload {
    external_id: String,
    /// Questions still to be answered "being processed".
    slow: u32,
    error: Option<String>,
    activity: Option<u64>,
}

#[derive(Debug)]
struct Behaviour {
    requests: Vec<Request>,
    /// By the method and the path: what is answered next, in order.
    forced: BTreeMap<String, VecDeque<Forced>>,
    access: BTreeSet<String>,
    refresh: Option<String>,
    issued: u32,
    /// When the next tokens are void.
    expires_at: i64,
    /// Whether a refresh gives a new refresh token.
    rotates: bool,
    athlete: u64,
    uploads: Vec<Upload>,
    /// So many questions before an upload is done.
    slow: u32,
    /// Why the next file is not taken.
    rejects: Option<String>,
    /// What `scope` the redirect tells; none tells none.
    scope: Option<String>,
    /// The rider says no.
    denies: bool,
    released: bool,
}

#[derive(Clone)]
pub struct Stand {
    pub address: String,
    behaviour: Arc<Mutex<Behaviour>>,
}

impl Stand {
    pub fn new() -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = format!("http://{}", listener.local_addr().unwrap());
        let behaviour = Arc::new(Mutex::new(Behaviour {
            requests: Vec::new(),
            forced: BTreeMap::new(),
            access: BTreeSet::new(),
            refresh: None,
            issued: 0,
            expires_at: 4_000_000_000,
            rotates: true,
            athlete: 900,
            uploads: Vec::new(),
            slow: 1,
            rejects: None,
            scope: Some("read,activity:write".to_owned()),
            denies: false,
            released: false,
        }));
        let stand = Self { address, behaviour };
        let theirs = stand.clone();
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let stand = theirs.clone();
                std::thread::spawn(move || stand.serve(stream.unwrap()));
            }
        });
        stand
    }

    fn lock(&self) -> MutexGuard<'_, Behaviour> {
        self.behaviour
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    pub fn setup(&self) -> Setup {
        Setup {
            servers: Servers::at(&self.address),
            timing: Timing {
                ask_every: Duration::from_millis(5),
                asks: 4,
                sign_in: Duration::from_secs(30),
            },
            heard: None,
        }
    }

    pub fn force(&self, line: &str, forced: Forced) {
        self.lock()
            .forced
            .entry(line.to_owned())
            .or_default()
            .push_back(forced);
    }

    /// Gives this answer from now on, until [`Stand::relents`].
    pub fn insists(&self, line: &str, forced: &Forced) {
        for _ in 0..1000 {
            self.force(line, forced.clone());
        }
    }

    /// Answers as usual again.
    pub fn relents(&self) {
        self.lock().forced.clear();
    }

    /// Lets an answer that is held go.
    pub fn release(&self) {
        self.lock().released = true;
    }

    pub fn expires_at(&self, at: i64) {
        self.lock().expires_at = at;
    }

    pub fn does_not_rotate(&self) {
        self.lock().rotates = false;
    }

    pub fn athlete(&self, id: u64) {
        self.lock().athlete = id;
    }

    pub fn slow(&self, questions: u32) {
        self.lock().slow = questions;
    }

    pub fn rejects(&self, reason: &str) {
        self.lock().rejects = Some(reason.to_owned());
    }

    pub fn grants(&self, scope: Option<&str>) {
        self.lock().scope = scope.map(str::to_owned);
    }

    pub fn denies(&self) {
        self.lock().denies = true;
    }

    /// Voids the access tokens, as time does.
    pub fn voids_access(&self) {
        self.lock().access.clear();
    }

    /// Voids everything, as the rider can on Strava's page.
    pub fn voids_all(&self) {
        let mut behaviour = self.lock();
        behaviour.access.clear();
        behaviour.refresh = None;
    }

    pub fn refresh_token(&self) -> Option<String> {
        self.lock().refresh.clone()
    }

    pub fn requests(&self) -> Vec<Request> {
        self.lock().requests.clone()
    }

    /// The requests whose line begins so: "POST /api/v3/uploads".
    pub fn asked(&self, beginning: &str) -> Vec<Request> {
        self.requests()
            .into_iter()
            .filter(|r| format!("{} {}", r.method, r.path).starts_with(beginning))
            .collect()
    }

    /// How many rides there are.
    pub fn activities(&self) -> usize {
        self.lock()
            .uploads
            .iter()
            .filter(|upload| upload.error.is_none())
            .count()
    }

    fn serve(&self, mut stream: TcpStream) {
        let Some(request) = read(&mut stream) else {
            return;
        };
        let line = format!("{} {}", request.method, request.path);
        let forced = {
            let mut behaviour = self.lock();
            behaviour.requests.push(request.clone());
            behaviour
                .forced
                .get_mut(&line)
                .and_then(VecDeque::pop_front)
        };
        let (status, headers, body) = match forced {
            Some(Forced::Silence) => return,
            Some(Forced::Answer {
                status,
                headers,
                body,
            }) => (status, headers, body),
            Some(Forced::Held) => {
                while !self.lock().released {
                    std::thread::sleep(Duration::from_millis(2));
                }
                self.usual(&request)
            }
            None => self.usual(&request),
        };
        let answer = format!(
            "HTTP/1.1 {status} X\r\nConnection: close\r\nContent-Type: application/json\r\n\
             Content-Length: {}\r\n{headers}\r\n{body}",
            body.len()
        );
        let _ = stream.write_all(answer.as_bytes());
    }

    fn usual(&self, request: &Request) -> (u16, String, String) {
        let none = String::new;
        let mut behaviour = self.lock();
        let path = request.path.as_str();
        match (request.method.as_str(), path) {
            ("GET", "/oauth/authorize") => {
                let value = |name| value_of(&request.query, name).unwrap();
                let mut to = format!("{}?state={}", value("redirect_uri"), value("state"));
                if behaviour.denies {
                    to.push_str("&error=access_denied");
                } else {
                    to.push_str(&format!("&code={CODE}"));
                    if let Some(scope) = &behaviour.scope {
                        let scope = scope.replace(',', "%2C").replace(':', "%3A");
                        to.push_str(&format!("&scope={scope}"));
                    }
                }
                (302, format!("Location: {to}\r\n"), none())
            }
            ("POST", "/oauth/token") => {
                let is_known = request.form("client_id").as_deref() == Some(CLIENT_ID)
                    && request.form("client_secret").as_deref() == Some(CLIENT_SECRET);
                let grant = request.form("grant_type");
                let is_good = match grant.as_deref() {
                    Some("authorization_code") => request.form("code").as_deref() == Some(CODE),
                    Some("refresh_token") => request.form("refresh_token") == behaviour.refresh,
                    _ => false,
                };
                if !is_known || !is_good {
                    return (400, none(), r#"{"message":"Bad Request"}"#.to_owned());
                }
                behaviour.issued += 1;
                let number = behaviour.issued;
                let access = format!("{ACCESS}{number}");
                behaviour.access.insert(access.clone());
                let is_sign_in = grant.as_deref() == Some("authorization_code");
                if behaviour.rotates || is_sign_in {
                    behaviour.refresh = Some(format!("{REFRESH}{number}"));
                }
                let athlete = match is_sign_in {
                    true => format!(r#","athlete":{{"id":{}}}"#, behaviour.athlete),
                    false => none(),
                };
                let body = format!(
                    r#"{{"token_type":"Bearer","access_token":"{access}","refresh_token":"{}","expires_at":{}{athlete}}}"#,
                    behaviour.refresh.as_deref().unwrap(),
                    behaviour.expires_at,
                );
                (200, none(), body)
            }
            ("POST", "/oauth/revoke") => {
                behaviour.access.clear();
                behaviour.refresh = None;
                (200, none(), "{}".to_owned())
            }
            _ => {
                let token = request.authorization().replace("Bearer ", "");
                if !behaviour.access.contains(&token) {
                    let body = r#"{"message":"Authorization Error","errors":[{"resource":"Athlete","field":"access_token","code":"invalid"}]}"#;
                    return (401, none(), body.to_owned());
                }
                if request.method == "POST" && path == "/api/v3/uploads" {
                    let external_id = request.field("external_id").unwrap();
                    let slow = behaviour.slow;
                    let known = behaviour
                        .uploads
                        .iter()
                        .find(|u| u.external_id == external_id && u.error.is_none())
                        .and_then(|u| u.activity);
                    let error = match known {
                        Some(activity) => Some(format!(
                            "{external_id}.fit duplicate of activity {activity}"
                        )),
                        None => behaviour.rejects.take(),
                    };
                    let number = behaviour.uploads.len() as u64 + 1;
                    let activity = error.is_none().then_some(990_000_007_000 + number);
                    behaviour.uploads.push(Upload {
                        external_id,
                        slow,
                        error,
                        activity,
                    });
                    return (201, none(), upload(number, None, None));
                }
                let number: Option<usize> = path
                    .strip_prefix("/api/v3/uploads/")
                    .and_then(|id| id.parse().ok());
                match number.and_then(|n| behaviour.uploads.get_mut(n.wrapping_sub(1))) {
                    Some(found) if found.slow > 0 => {
                        found.slow -= 1;
                        (200, none(), upload(number.unwrap() as u64, None, None))
                    }
                    Some(found) => {
                        let error = found.error.as_deref();
                        let activity = found.activity.filter(|_| error.is_none());
                        (200, none(), upload(number.unwrap() as u64, error, activity))
                    }
                    None => (404, none(), r#"{"message":"Record Not Found"}"#.to_owned()),
                }
            }
        }
    }
}

/// An upload as Strava tells of it.
fn upload(id: u64, error: Option<&str>, activity: Option<u64>) -> String {
    let status = match (error, activity) {
        (Some(_), _) => "There was an error processing your activity.",
        (None, Some(_)) => "Your activity is ready.",
        (None, None) => "Your activity is still being processed.",
    };
    serde_json::json!({
        "id": id, "id_str": id.to_string(), "external_id": null,
        "error": error, "status": status, "activity_id": activity,
    })
    .to_string()
}

fn read(stream: &mut TcpStream) -> Option<Request> {
    let mut bytes = Vec::new();
    let mut buffer = [0; 65536];
    let end = loop {
        if let Some(end) = bytes.windows(4).position(|w| w == b"\r\n\r\n") {
            break end;
        }
        let count = stream.read(&mut buffer).ok().filter(|count| *count > 0)?;
        bytes.extend_from_slice(&buffer[..count]);
    };
    let head = String::from_utf8_lossy(&bytes[..end]).into_owned();
    let (line, headers) = head.split_once("\r\n")?;
    let mut words = line.split(' ');
    let (method, target) = (words.next()?, words.next()?);
    let (path, query) = target.split_once('?').unwrap_or((target, ""));
    let mut request = Request {
        method: method.to_owned(),
        path: path.to_owned(),
        query: query.to_owned(),
        headers: headers.to_owned(),
        body: bytes[end + 4..].to_vec(),
    };
    let length: usize = request.header("content-length").parse().unwrap_or(0);
    while request.body.len() < length {
        let count = stream.read(&mut buffer).ok().filter(|count| *count > 0)?;
        request.body.extend_from_slice(&buffer[..count]);
    }
    Some(request)
}

/// One request of a browser, to this computer only. Returns the status, headers and body.
pub fn browse(url: &str) -> (u16, String, String) {
    let rest = url.strip_prefix("http://").expect("not on this computer");
    let (host, path) = rest.split_once('/').unwrap();
    let (name, _) = host.rsplit_once(':').unwrap();
    assert!(
        ["127.0.0.1", "localhost", "[::1]"].contains(&name),
        "{url} is not on this computer"
    );
    let mut stream = TcpStream::connect(host).unwrap();
    write!(
        stream,
        "GET /{path} HTTP/1.1\r\nHost: {host}\r\nConnection: close\r\n\r\n"
    )
    .unwrap();
    let mut answer = String::new();
    stream.read_to_string(&mut answer).unwrap();
    let (head, body) = answer.split_once("\r\n\r\n").unwrap();
    let status = head.split(' ').nth(1).unwrap().parse().unwrap();
    (status, head.to_owned(), body.to_owned())
}

/// The rider agrees (or not) on the sign-in page that `url` names, and his browser comes
/// back. Returns what his browser then shows.
pub fn agree(url: &str) -> (u16, String) {
    let (status, head, _) = browse(url);
    assert_eq!(status, 302);
    let to = head
        .lines()
        .find_map(|line| line.strip_prefix("Location: "))
        .unwrap();
    let (status, _, body) = browse(to);
    (status, body)
}
