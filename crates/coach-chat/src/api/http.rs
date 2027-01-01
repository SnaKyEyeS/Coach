//! The requests themselves: the workspace's HTTP client on a thread of its own, which
//! hands over what comes as it comes. Each request has a client of its own, so that it can
//! be closed by closing the client.

use std::io::{BufRead as _, BufReader, Read as _};
use std::thread;
use std::time::Duration;

use tokio::sync::mpsc;
use ureq::Agent;
use ureq::http::{HeaderMap, HeaderValue};
use ureq::unversioned::resolver::DefaultResolver;
use ureq::unversioned::transport::{Connector as _, RustlsConnector, TcpConnector};

use super::ApiKey;
use super::dialect::Request;
use super::keyed::{self, WritesKey};

/// Longest line of a stream, and most of a stream, in bytes.
const LINE: u64 = 4 << 20;
const STREAM: u64 = 32 << 20;
/// Most of the body of a refusal that is read.
const REFUSAL: u64 = 64 << 10;
const CONNECT: Duration = Duration::from_secs(30);
/// What this client waits beyond the limit that the caller holds it to, so that it is the
/// caller that says why a request ended.
const SPARE: Duration = Duration::from_secs(5);

/// What a request brings.
pub(super) enum Got {
    /// The service took the request; its stream follows.
    Taken,
    /// One line of the stream.
    Line(String),
    /// The stream ended, or broke off.
    Over,
    /// The service did not take the request.
    Refused {
        status: u16,
        headers: Box<HeaderMap>,
        body: String,
    },
    /// The service was not reached.
    Unreached,
}

/// A request that is under way. Dropping it closes the connection at once, whatever the
/// request is doing: nothing more is sent, nothing more is read, and its thread ends.
pub(super) struct Sent {
    got: mpsc::Receiver<Got>,
    _closes: Closes,
}

impl Sent {
    /// What comes next; none once the request is over.
    pub async fn next(&mut self) -> Option<Got> {
        self.got.recv().await
    }
}

/// Shuts the request's client down, which interrupts a read or a write that blocks on its
/// connection. A name lookup or a connect in progress is not interrupted; it ends within
/// [`CONNECT`] and then fails, so that nothing is posted.
struct Closes(Agent);

impl Drop for Closes {
    fn drop(&mut self) {
        self.0.clone().shutdown();
    }
}

/// Sends `request` to the key's address. A connection that says nothing is given up after
/// `longest`.
pub(super) fn send(
    key: &ApiKey,
    key_header: (&'static str, &'static str),
    request: Request,
    longest: Duration,
) -> Sent {
    let (sender, receiver) = mpsc::channel(64);
    let url = format!("{}{}", key.address(), request.path);
    let agent = agent(key, key_header, url.starts_with("http://"), longest);
    let closes = Closes(agent.clone());
    let length = key.secret().len();
    // No task of the runtime: a read that blocks would hold up its shutdown.
    let spawned = thread::Builder::new()
        .name("coach-api".to_owned())
        .spawn(move || fetch(&agent, &url, key_header, length, &request, &sender));
    // Without a thread the sender is gone, which the caller reads as a broken request.
    drop(spawned);
    Sent {
        got: receiver,
        _closes: closes,
    }
}

fn agent(
    key: &ApiKey,
    (header, before): (&'static str, &'static str),
    is_plain: bool,
    longest: Duration,
) -> Agent {
    let longest = longest.saturating_add(SPARE);
    let config = Agent::config_builder()
        // Plain only for what [`ApiKey::new`] let through: a stand-in of a test.
        .https_only(!is_plain)
        .timeout_resolve(Some(CONNECT))
        .timeout_connect(Some(CONNECT))
        .timeout_send_request(Some(longest))
        .timeout_send_body(Some(longest))
        .timeout_recv_response(Some(longest))
        .timeout_recv_body(Some(longest))
        .http_status_as_error(false)
        // The key is for one address and is not carried to another.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(concat!("coach/", env!("CARGO_PKG_VERSION")))
        .proxy(None)
        .build();
    let connector =
        ().chain(TcpConnector::default())
            .chain(RustlsConnector::default())
            .chain(WritesKey::new(key.clone(), header, before));
    Agent::with_parts(config, connector, DefaultResolver::default())
}

fn fetch(
    agent: &Agent,
    url: &str,
    (header, before): (&'static str, &'static str),
    key_length: usize,
    request: &Request,
    sender: &mpsc::Sender<Got>,
) {
    // The client is given a stand-in of the key; the key itself is put in its place just
    // before the bytes leave ([`keyed`]).
    let stand_in = format!("{before}{}", keyed::stand_in(key_length));
    let Ok(mut secret) = HeaderValue::from_str(&stand_in) else {
        return;
    };
    secret.set_sensitive(true);
    let response = match &request.body {
        Some(body) => {
            let mut builder = agent.post(url).header(header, secret);
            for (name, value) in &request.headers {
                builder = builder.header(*name, value.as_str());
            }
            builder
                .header("content-type", "application/json")
                .send(body.to_string())
        }
        None => {
            let mut builder = agent.get(url).header(header, secret);
            for (name, value) in &request.headers {
                builder = builder.header(*name, value.as_str());
            }
            builder.call()
        }
    };
    // What went wrong is not passed on: a client's error may quote what it was sending.
    let Ok(mut response) = response else {
        let _ = sender.blocking_send(Got::Unreached);
        return;
    };
    let status = response.status().as_u16();
    if !(200..300).contains(&status) {
        let mut body = Vec::new();
        let reader = response.body_mut().as_reader();
        let _ = reader.take(REFUSAL).read_to_end(&mut body);
        let _ = sender.blocking_send(Got::Refused {
            status,
            headers: Box::new(response.headers().clone()),
            body: String::from_utf8_lossy(&body).into_owned(),
        });
        return;
    }
    if sender.blocking_send(Got::Taken).is_err() {
        return;
    }
    let mut stream = BufReader::new(response.body_mut().as_reader().take(STREAM));
    let mut line = Vec::new();
    loop {
        line.clear();
        let read = (&mut stream).take(LINE).read_until(b'\n', &mut line);
        // A line without its end is a stream that broke off.
        if read.is_err() || line.last() != Some(&b'\n') {
            break;
        }
        let text = String::from_utf8_lossy(&line)
            .trim_end_matches(['\r', '\n'])
            .to_owned();
        if sender.blocking_send(Got::Line(text)).is_err() {
            return;
        }
    }
    let _ = sender.blocking_send(Got::Over);
}
