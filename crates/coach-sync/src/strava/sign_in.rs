//! Signing in: the authorisation-code flow, with a listener on this computer for as long as
//! it takes.
//!
//! The rider's browser opens Strava's page, he agrees there, and Strava sends the browser to
//! `http://localhost:<port>/strava` with a code. That address is listened on at both
//! addresses `localhost` can mean. The first answer that has this sign-in's `state` counts;
//! whatever else arrives gets "not found" and changes nothing.

use std::io::{self, Read as _, Write as _};
use std::net::{Ipv4Addr, Ipv6Addr, SocketAddr, TcpListener, TcpStream};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use uuid::Uuid;

use super::{Application, Setup, Tokens, wire};
use crate::http::{Http, Method, Payload};
use crate::platform::PlatformError;

/// The path the browser comes back to.
const PATH: &str = "/strava";
const SCOPE: &str = "activity:write";
/// How often it is looked whether something has come.
const LOOK: Duration = Duration::from_millis(20);
/// A browser that says nothing is not listened to longer.
const HEARD: Duration = Duration::from_secs(5);
/// Longest request read.
const LONGEST: usize = 16 * 1024;
/// Ports tried until one is free at both addresses.
const TRIES: u32 = 20;
/// Two plain lines, and no name.
const PAGE: &str = "<!DOCTYPE html><meta charset=\"utf-8\"><title>Done</title>\
    <p>You can close this page.</p><p>Go back to the app to see how it went.</p>";

/// Why a sign-in gave no link.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInError {
    /// It was called off.
    Cancelled,
    /// The rider did not come back in time.
    TimedOut,
    /// He said no.
    Denied,
    /// He did not allow uploading.
    ScopeMissing,
    /// Strava did not give the tokens.
    Platform(PlatformError),
}

/// What a sign-in gave.
#[derive(Debug)]
pub struct SignedIn {
    /// The tokens.
    pub tokens: Tokens,
    /// Whose account they are for, if that is told.
    pub athlete_id: Option<String>,
    /// What was allowed, as the redirect tells it.
    pub scope: Option<String>,
}

/// A sign-in that is under way. Dropping it stops listening.
pub struct SignIn {
    listeners: Vec<TcpListener>,
    /// Dropped after `listeners`, which tells whoever waits that nothing listens.
    closing: Option<mpsc::Sender<()>>,
    setup: Setup,
    application: Application,
    state: String,
    url: String,
}

/// Listeners on one port at both addresses of `localhost`; at one only on a computer that
/// has one only.
fn listen() -> io::Result<(Vec<TcpListener>, u16)> {
    let mut last = io::Error::from(io::ErrorKind::AddrInUse);
    for _ in 0..TRIES {
        let first = TcpListener::bind((Ipv4Addr::LOCALHOST, 0))?;
        let port = first.local_addr()?.port();
        let mut listeners = vec![first];
        match TcpListener::bind((Ipv6Addr::LOCALHOST, port)) {
            Ok(second) => listeners.push(second),
            Err(error) if error.kind() == io::ErrorKind::AddrInUse => {
                last = error;
                continue;
            }
            // No IPv6 here: `localhost` is the other one.
            Err(_) => {}
        }
        for listener in &listeners {
            listener.set_nonblocking(true)?;
        }
        return Ok((listeners, port));
    }
    Err(last)
}

/// A value as it is written in an address.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~".contains(&byte) {
            out.push(char::from(byte));
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn decode(text: &str) -> String {
    let mut out = Vec::new();
    let mut bytes = text.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            b'+' => out.push(b' '),
            b'%' => {
                let two = [bytes.next(), bytes.next()];
                let hex = |b: Option<u8>| char::from(b?).to_digit(16);
                if let (Some(high), Some(low)) = (hex(two[0]), hex(two[1])) {
                    out.push((high * 16 + low) as u8);
                }
            }
            byte => out.push(byte),
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The values of the address the browser came back to; none if this is not it, or not the
/// answer to the sign-in with this `state`.
fn answer_in(request: &str, state: &str) -> Option<Vec<(String, String)>> {
    let mut words = request.lines().next()?.split(' ');
    let (method, target) = (words.next()?, words.next()?);
    let (path, query) = target.split_once('?')?;
    if method != "GET" || path != PATH {
        return None;
    }
    let values: Vec<_> = query
        .split('&')
        .filter_map(|pair| pair.split_once('='))
        .map(|(name, value)| (decode(name), decode(value)))
        .collect();
    let has = |wanted: &str| values.iter().any(|(name, _)| name == wanted);
    let is_ours = values
        .iter()
        .any(|(n, value)| n == "state" && value == state);
    (is_ours && (has("code") || has("error"))).then_some(values)
}

/// Reads one request and says something back. Gives the answer of the sign-in, if it is one.
fn hear(mut stream: TcpStream, state: &str, answers: &mpsc::Sender<Vec<(String, String)>>) {
    let _ = stream.set_nonblocking(false);
    let _ = stream.set_read_timeout(Some(HEARD));
    let _ = stream.set_write_timeout(Some(HEARD));
    let mut request = Vec::new();
    let mut buffer = [0; 2048];
    // For the whole request: a byte now and then does not keep the thread.
    let end = Instant::now() + HEARD;
    while !request.windows(4).any(|w| w == b"\r\n\r\n") && request.len() < LONGEST {
        if Instant::now() >= end {
            return;
        }
        match stream.read(&mut buffer) {
            Ok(0) | Err(_) => return,
            Ok(count) => request.extend_from_slice(&buffer[..count]),
        }
    }
    let answer = answer_in(&String::from_utf8_lossy(&request), state);
    let (status, body) = match &answer {
        Some(_) => ("200 OK", PAGE),
        None => ("404 Not Found", ""),
    };
    let response = format!(
        "HTTP/1.1 {status}\r\nConnection: close\r\nContent-Type: text/html; charset=utf-8\r\n\
         Cache-Control: no-store\r\nContent-Length: {}\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes());
    if let Some(answer) = answer {
        let _ = answers.send(answer);
    }
}

impl SignIn {
    /// Begins to listen, and makes the address to open in the browser.
    ///
    /// # Errors
    /// If this computer cannot be listened on.
    pub fn begin(setup: Setup, application: Application) -> io::Result<Self> {
        let (listeners, port) = listen()?;
        let state = Uuid::new_v4().simple().to_string();
        let redirect = format!("http://localhost:{port}{PATH}");
        let url = format!(
            "{}?client_id={}&redirect_uri={}&response_type=code&approval_prompt=auto&scope={}&state={state}",
            setup.servers.authorize,
            encode(application.client_id()),
            encode(&redirect),
            encode(SCOPE),
        );
        Ok(Self {
            listeners,
            closing: None,
            setup,
            application,
            state,
            url,
        })
    }

    /// The page to open in the rider's browser.
    #[must_use]
    pub fn url(&self) -> &str {
        &self.url
    }

    /// What to wait on for the listeners to be closed: its `recv` returns, with an
    /// error, once nothing listens any more.
    pub fn closed(&mut self) -> mpsc::Receiver<()> {
        let (closing, closed) = mpsc::channel();
        self.closing = Some(closing);
        closed
    }

    /// Waits for the browser to come back, and exchanges its code for tokens. Blocks, at
    /// most for the time set; `cancel` ends it sooner. Nothing listens after it returns.
    ///
    /// # Errors
    /// [`SignInError`].
    pub fn finish(self, cancel: &AtomicBool) -> Result<SignedIn, SignInError> {
        let answer = self.wait(cancel)?;
        let Self {
            listeners,
            closing,
            setup,
            application,
            ..
        } = self;
        drop(listeners);
        drop(closing);
        let value = |wanted: &str| {
            answer
                .iter()
                .find(|(name, _)| name == wanted)
                .map(|(_, value)| value.as_str())
        };
        if value("error").is_some() {
            return Err(SignInError::Denied);
        }
        // What was granted is told. Were it not, a lack would show at the first upload.
        if value("scope").is_some_and(|scope| !scope.split(',').any(|one| one == SCOPE)) {
            return Err(SignInError::ScopeMissing);
        }
        let code = value("code").ok_or(SignInError::Denied)?;
        // One that is called off while Strava answers still gives its tokens: the caller
        // knows that it has called, and whether another link would go with them.
        let (tokens, athlete_id) =
            exchange(&setup, &application, code).map_err(SignInError::Platform)?;
        Ok(SignedIn {
            tokens,
            athlete_id,
            scope: value("scope").map(str::to_owned),
        })
    }

    /// The values of the first answer.
    fn wait(&self, cancel: &AtomicBool) -> Result<Vec<(String, String)>, SignInError> {
        let (sender, answers) = mpsc::channel();
        let end = Instant::now() + self.setup.timing.sign_in;
        loop {
            if cancel.load(Ordering::Relaxed) {
                return Err(SignInError::Cancelled);
            }
            if Instant::now() >= end {
                return Err(SignInError::TimedOut);
            }
            for listener in &self.listeners {
                // Each in a thread of its own: a browser opens connections it says nothing on.
                while let Ok((stream, peer)) = listener.accept() {
                    if !SocketAddr::ip(&peer).is_loopback() {
                        continue;
                    }
                    let sender = sender.clone();
                    let state = self.state.clone();
                    std::thread::spawn(move || hear(stream, &state, &sender));
                }
            }
            if let Ok(answer) = answers.recv_timeout(LOOK) {
                return Ok(answer);
            }
        }
    }
}

/// The code for the tokens.
fn exchange(
    setup: &Setup,
    application: &Application,
    code: &str,
) -> Result<(Tokens, Option<String>), PlatformError> {
    setup.servers.allowed()?;
    let http = Http::new(&setup.servers.token, String::new());
    let form = [
        ("client_id", application.client_id()),
        ("client_secret", application.client_secret().reveal()),
        ("grant_type", "authorization_code"),
        ("code", code),
    ];
    let answer = http.exchange(Method::Post, "", None, &Payload::Form(&form))?;
    match answer.status {
        200 => wire::tokens(&answer),
        _ => Err(wire::fault(&answer, 0)),
    }
}
