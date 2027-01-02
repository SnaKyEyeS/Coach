//! One place for everything that goes over the network: timeouts, sizes, and what
//! each way of failing means.

use std::io;
use std::time::Duration;

use serde::Serialize;
use serde::de::DeserializeOwned;
use ureq::http::Response;
use ureq::{Agent, Body, Error, RequestBuilder, Timeout};

use crate::net;
use crate::platform::PlatformError;

/// To connect, encryption included.
const CONNECT: Duration = Duration::from_secs(10);
/// For a whole request; a file may take longer.
const REQUEST: Duration = Duration::from_secs(30);
const TRANSFER: Duration = Duration::from_secs(120);
/// Largest answer taken.
const LARGEST_ANSWER: u64 = 50 * 1024 * 1024;
/// Longest reason repeated to the rider.
const LONGEST_REASON: usize = 200;

/// Says nothing about who uses it.
const USER_AGENT: &str = concat!("coach/", env!("CARGO_PKG_VERSION"));

/// A client of one server, always with the same credentials.
#[derive(Clone)]
pub(crate) struct Http {
    agent: Agent,
    base: String,
    authorization: String,
}

/// What is sent.
pub(crate) enum Payload<'a> {
    Nothing,
    Json(serde_json::Value),
    /// A file in the form field `file`.
    File {
        name: &'a str,
        bytes: &'a [u8],
    },
    /// The fields of a form, written as in an address.
    Form(&'a [(&'a str, &'a str)]),
    /// A form with fields and a file in the field `file`.
    Upload {
        fields: &'a [(&'a str, &'a str)],
        name: &'a str,
        bytes: &'a [u8],
    },
}

#[derive(Clone, Copy)]
pub(crate) enum Method {
    Get,
    Post,
    Put,
    Delete,
}

/// An answer as it came, whatever it says.
pub(crate) struct Raw {
    pub(crate) status: u16,
    headers: ureq::http::HeaderMap,
    pub(crate) body: Vec<u8>,
}

impl Raw {
    /// A header, if it is there and is text.
    pub(crate) fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }
}

pub(crate) struct Answer {
    pub(crate) status: u16,
    body: Vec<u8>,
}

impl Http {
    /// A client for `base`, such as `https://example.org/api`. Anything but
    /// `https` is refused, except on this very machine (for tests).
    pub(crate) fn new(base: &str, authorization: String) -> Self {
        let is_local = base.starts_with("http://127.0.0.1:");
        let config = Agent::config_builder()
            .https_only(!is_local)
            .timeout_connect(Some(CONNECT))
            .timeout_global(Some(REQUEST))
            .http_status_as_error(false)
            // The servers used here do not redirect; if one did, it would be to
            // something this app does not know.
            .max_redirects(0)
            .max_redirects_will_error(false)
            .user_agent(USER_AGENT);
        Self {
            agent: net::agent(config),
            base: base.trim_end_matches('/').to_owned(),
            authorization,
        }
    }

    /// Sends a request and returns the answer, for a platform that reads statuses in a way
    /// of its own. `authorization` takes the place of the client's; none sends none.
    pub(crate) fn exchange(
        &self,
        method: Method,
        path: &str,
        authorization: Option<&str>,
        payload: &Payload<'_>,
    ) -> Result<Raw, PlatformError> {
        let client = Self {
            authorization: authorization.unwrap_or_default().to_owned(),
            ..self.clone()
        };
        let url = format!("{}{path}", self.base);
        raw(client.dispatch(method, &url, &[], payload)?)
    }

    /// Sends a request and returns a good answer.
    pub(crate) fn send(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, &str)],
        payload: &Payload<'_>,
    ) -> Result<Answer, PlatformError> {
        let url = format!("{}{path}", self.base);
        answer(self.dispatch(method, &url, query, payload)?)
    }

    fn dispatch(
        &self,
        method: Method,
        url: &str,
        query: &[(&str, &str)],
        payload: &Payload<'_>,
    ) -> Result<Response<Body>, PlatformError> {
        let response = match (method, payload) {
            (Method::Get, _) => self.prepare(self.agent.get(url), query).call(),
            (Method::Delete, _) => self.prepare(self.agent.delete(url), query).call(),
            (Method::Post, payload) => self.fill(self.agent.post(url), query, payload),
            (Method::Put, payload) => self.fill(self.agent.put(url), query, payload),
        };
        response.map_err(|error| failure(&error))
    }

    /// As [`send`](Self::send), for a request about one thing that may be closed to this
    /// account: there a 403 refuses that thing, and only a 401 is the key.
    pub(crate) fn send_about_one(
        &self,
        method: Method,
        path: &str,
        payload: &Payload<'_>,
    ) -> Result<Answer, PlatformError> {
        let url = format!("{}{path}", self.base);
        let response = self.dispatch(method, &url, &[], payload)?;
        if response.status().as_u16() == 403 {
            return Err(PlatformError::Refused("status 403".to_owned()));
        }
        answer(response)
    }

    pub(crate) fn get<T: DeserializeOwned>(
        &self,
        path: &str,
        query: &[(&str, &str)],
    ) -> Result<T, PlatformError> {
        self.send(Method::Get, path, query, &Payload::Nothing)?
            .json()
    }

    fn prepare<B>(&self, request: RequestBuilder<B>, query: &[(&str, &str)]) -> RequestBuilder<B> {
        let request = match self.authorization.is_empty() {
            true => request,
            false => request.header("Authorization", &self.authorization),
        };
        request
            .header("Accept", "application/json, */*")
            .query_pairs(query.iter().copied())
    }

    fn fill(
        &self,
        request: RequestBuilder<ureq::typestate::WithBody>,
        query: &[(&str, &str)],
        payload: &Payload<'_>,
    ) -> Result<Response<Body>, Error> {
        let request = self.prepare(request, query);
        match payload {
            Payload::Nothing => request.send_empty(),
            Payload::Json(value) => request
                .content_type("application/json")
                .send(value.to_string()),
            Payload::Form(fields) => request.send_form(fields.iter().copied()),
            Payload::File { name, bytes } => Self::upload(request, &[], name, bytes),
            Payload::Upload {
                fields,
                name,
                bytes,
            } => Self::upload(request, fields, name, bytes),
        }
    }

    fn upload(
        request: RequestBuilder<ureq::typestate::WithBody>,
        fields: &[(&str, &str)],
        name: &str,
        bytes: &[u8],
    ) -> Result<Response<Body>, Error> {
        let (boundary, body) = form(fields, name, bytes);
        request
            .config()
            .timeout_global(Some(TRANSFER))
            .build()
            .content_type(format!("multipart/form-data; boundary={boundary}"))
            .send(&body[..])
    }
}

/// A form with fields and one file. The boundary follows from the content, so that it
/// does not occur in it.
fn form(fields: &[(&str, &str)], name: &str, bytes: &[u8]) -> (String, Vec<u8>) {
    let mut content = Vec::new();
    for (field, value) in fields {
        content.extend_from_slice(field.as_bytes());
        content.extend_from_slice(value.as_bytes());
    }
    content.extend_from_slice(bytes);
    let boundary = format!("coach-{}", crate::hash::hex_hash(&content));
    let name: String = name
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || "-_.".contains(c) {
                c
            } else {
                '_'
            }
        })
        .collect();
    let mut body = String::new();
    for (field, value) in fields {
        body.push_str(&format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{field}\"\r\n\r\n{value}\r\n"
        ));
    }
    let mut body = body.into_bytes();
    body.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\n\
         Content-Type: application/octet-stream\r\n\r\n"
        )
        .as_bytes(),
    );
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    (boundary, body)
}

fn raw(mut response: Response<Body>) -> Result<Raw, PlatformError> {
    let status = response.status().as_u16();
    let headers = response.headers().clone();
    let body = response
        .body_mut()
        .with_config()
        .limit(LARGEST_ANSWER)
        .read_to_vec()
        // What was asked for may have been done.
        .map_err(|error| PlatformError::NoAnswer(describe(&error)))?;
    Ok(Raw {
        status,
        headers,
        body,
    })
}

fn answer(response: Response<Body>) -> Result<Answer, PlatformError> {
    let raw = raw(response)?;
    let retry_after = raw
        .header("retry-after")
        .and_then(|value| value.trim().parse().ok())
        .map(Duration::from_secs);
    let Raw { status, body, .. } = raw;
    match status {
        200..=299 => Ok(Answer { status, body }),
        401 | 403 => Err(PlatformError::Unauthorised),
        404 | 410 => Err(PlatformError::NotFound),
        408 => Err(PlatformError::NoAnswer(
            "the server gave up waiting".to_owned(),
        )),
        429 => Err(PlatformError::RateLimited { retry_after }),
        400..=499 => Err(PlatformError::Refused(reason(status, &body))),
        500..=599 => Err(PlatformError::ServerFault(status)),
        _ => Err(PlatformError::NotUnderstood(format!("status {status}"))),
    }
}

/// The reason a server gives, in the field `error` or `message` of its answer.
fn reason(status: u16, body: &[u8]) -> String {
    let json: serde_json::Value = serde_json::from_slice(body).unwrap_or_default();
    let text = ["error", "message"]
        .iter()
        .find_map(|name| json.get(name)?.as_str())
        .map(|text| {
            text.chars()
                .filter(|c| !c.is_control())
                .take(LONGEST_REASON)
        })
        .map(String::from_iter)
        .filter(|text| !text.trim().is_empty());
    text.unwrap_or_else(|| format!("status {status}"))
}

/// What a failure without an answer means. What matters is whether the request can
/// have arrived.
fn failure(error: &Error) -> PlatformError {
    use io::ErrorKind;
    let is_unsent = net::refusal(error).is_some()
        || match error {
            Error::HostNotFound
            | Error::ConnectionFailed
            | Error::Timeout(Timeout::Resolve | Timeout::Connect)
            | Error::Tls(_)
            | Error::Rustls(_)
            | Error::TlsRequired
            | Error::RequireHttpsOnly(_)
            | Error::BadUri(_)
            | Error::Http(_)
            | Error::InvalidProxyUrl
            | Error::ConnectProxyFailed(_) => true,
            Error::Io(error) => matches!(
                error.kind(),
                ErrorKind::ConnectionRefused
                    | ErrorKind::HostUnreachable
                    | ErrorKind::NetworkUnreachable
                    | ErrorKind::NetworkDown
                    | ErrorKind::AddrNotAvailable
            ),
            _ => false,
        };
    if is_unsent {
        PlatformError::Offline(describe(error))
    } else {
        PlatformError::NoAnswer(describe(error))
    }
}

/// In words that do not repeat the address or anything that was sent; but for a host that
/// was not asked at all, which is named.
fn describe(error: &Error) -> String {
    if let Some(refused) = net::refusal(error) {
        return refused.to_string();
    }
    match error {
        Error::HostNotFound => "the server was not found".to_owned(),
        Error::Timeout(_) => "it took too long".to_owned(),
        Error::Tls(_) | Error::Rustls(_) => "the encrypted connection could not be made".to_owned(),
        Error::Io(error) => error.kind().to_string(),
        Error::BodyExceedsLimit(_) => "the answer is too large".to_owned(),
        Error::ConnectionFailed => "the server could not be reached".to_owned(),
        _ => "the connection failed".to_owned(),
    }
}

impl Answer {
    /// The content as JSON. An error names the place and not the value.
    pub(crate) fn json<T: DeserializeOwned>(&self) -> Result<T, PlatformError> {
        let mut json = serde_json::Deserializer::from_slice(&self.body);
        serde_path_to_error::deserialize(&mut json).map_err(|error| {
            let path = error.path().to_string();
            PlatformError::NotUnderstood(match error.inner().classify() {
                serde_json::error::Category::Data => format!("\"{path}\" is not as expected"),
                _ => "it is not JSON".to_owned(),
            })
        })
    }

    pub(crate) fn into_body(self) -> Vec<u8> {
        self.body
    }
}

/// Makes a JSON value of something that always can be one.
pub(crate) fn to_json(value: &impl Serialize) -> serde_json::Value {
    serde_json::to_value(value).unwrap_or_default()
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a test")]
mod tests {
    use super::*;

    /// Set for the second run of the test below.
    const AGAIN: &str = "COACH_TEST_WITH_PROXY";

    #[test]
    fn a_proxy_of_the_environment_is_not_used() {
        if std::env::var_os(AGAIN).is_some() {
            let http = Http::new("https://example.org/api", String::new());
            assert!(http.agent.config().proxy().is_none());
            return;
        }
        // The environment of a running program is not to be changed: in one of its own.
        let test = "http::tests::a_proxy_of_the_environment_is_not_used";
        let status = std::process::Command::new(std::env::current_exe().unwrap())
            .args([test, "--exact"])
            .env(AGAIN, "1")
            .env("HTTPS_PROXY", "http://127.0.0.1:9")
            .env("ALL_PROXY", "http://127.0.0.1:9")
            .status();
        assert!(status.unwrap().success());
    }
}
