//! Brings an archive to a file, hashing it as it comes.
//!
//! The request and the reading are on a thread of their own, which writes nothing: a server
//! that says nothing holds that thread, never the one that can be cancelled and that owns the
//! files.

use std::fmt::Write as _;
use std::fs::File;
use std::io::{Read, Write};
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::thread;
use std::time::{Duration, Instant};

use coach_sync::net;
use sha2::{Digest, Sha256};
use tokio_util::sync::CancellationToken;
use ureq::Agent;
use ureq::http::Uri;

use super::failure::{InstallErrorKind, Stop};

/// Says nothing about who uses it.
const USER_AGENT: &str = concat!("coach/", env!("CARGO_PKG_VERSION"));
const CONNECT: Duration = Duration::from_secs(20);
/// For a whole file; it only ends a thread that nobody waits for any more. Longer than the
/// slowest download that is let run takes.
const BODY: Duration = Duration::from_secs(12 * 3600);
/// Bytes a second that a download must bring, taken over [`Rules::stall`]: fewer is one that
/// has all but stopped.
const SLOWEST: u64 = 10_000;
const REDIRECTS: usize = 5;
const CHUNK: usize = 64 * 1024;
/// How often a cancel is looked for while nothing comes.
const LOOK: Duration = Duration::from_millis(50);

/// What a download is held to.
#[derive(Debug, Clone, Copy)]
pub(super) struct Rules {
    /// Plain http from this computer's own address, for the tests.
    pub(super) plain_loopback: bool,
    /// The time over which a download is measured.
    pub(super) stall: Duration,
}

/// What is to be fetched.
pub(super) struct Wanted<'a> {
    pub(super) url: &'a str,
    /// More than this is not the file.
    pub(super) most: u64,
    /// The size to report if the server says none.
    pub(super) expected: u64,
}

enum Part {
    Length(Option<u64>),
    Bytes(Vec<u8>),
    End,
}

/// Whether an address may be asked: https, without a name or password in it.
fn allowed(url: &str, plain_loopback: bool) -> bool {
    let Ok(uri) = url.parse::<Uri>() else {
        return false;
    };
    let Some(authority) = uri.authority() else {
        return false;
    };
    if authority.as_str().contains('@') {
        return false;
    }
    match uri.scheme_str() {
        Some("https") => true,
        Some("http") => plain_loopback && authority.host() == "127.0.0.1",
        _ => false,
    }
}

/// Where a `Location` leads from `from`. None for one that is relative to a path.
fn target(from: &str, location: &str) -> Option<String> {
    let base = from.parse::<Uri>().ok()?;
    if location.starts_with("//") {
        Some(format!("{}:{location}", base.scheme_str()?))
    } else if location.starts_with('/') {
        let (scheme, authority) = (base.scheme_str()?, base.authority()?);
        Some(format!("{scheme}://{authority}{location}"))
    } else {
        location.contains("://").then(|| location.to_owned())
    }
}

/// Fetches into `file`, which must not be there, and returns the SHA-256 of what came, in
/// hexadecimal. `progress` is told the bytes that are here and all there are.
pub(super) fn fetch(
    wanted: &Wanted<'_>,
    file: &Path,
    rules: Rules,
    cancel: &CancellationToken,
    mut progress: impl FnMut(u64, u64),
) -> Result<String, Stop> {
    let (sender, parts) = mpsc::sync_channel(4);
    let url = wanted.url.to_owned();
    thread::Builder::new()
        .name("agent-download".to_owned())
        .spawn(move || {
            if let Err(stop) = read(url, rules, &sender) {
                // Nobody may be listening any more.
                let _ = sender.send(Err(stop));
            }
        })
        .map_err(|error| Stop::disk(&error))?;

    let mut out = File::create_new(file).map_err(|error| Stop::disk(&error))?;
    let mut hash = Sha256::new();
    let (mut done, mut total, mut told) = (0u64, wanted.expected, 0u64);
    // When the stretch that is measured began, and what was here then.
    let (mut since, mut then) = (Instant::now(), 0u64);
    let least = u64::try_from(rules.stall.as_millis())
        .unwrap_or(u64::MAX)
        .saturating_mul(SLOWEST)
        / 1000;
    loop {
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        if since.elapsed() >= rules.stall {
            if done - then < least {
                return Err(Stop::new(InstallErrorKind::Stalled, "too little came"));
            }
            (since, then) = (Instant::now(), done);
        }
        let part = match parts.recv_timeout(LOOK) {
            Ok(part) => part?,
            Err(RecvTimeoutError::Timeout) => continue,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(Stop::new(InstallErrorKind::Download, "the reading ended"));
            }
        };
        match part {
            Part::Length(length) => {
                total = length.unwrap_or(total);
                if total > wanted.most {
                    return Err(Stop::new(InstallErrorKind::Damaged, "it is too large"));
                }
                progress(0, total);
            }
            Part::Bytes(bytes) => {
                done += bytes.len() as u64;
                if done > wanted.most {
                    return Err(Stop::new(InstallErrorKind::Damaged, "it is too large"));
                }
                hash.update(&bytes);
                out.write_all(&bytes).map_err(|error| Stop::disk(&error))?;
                if done - told >= total / 200 {
                    told = done;
                    progress(done, total.max(done));
                }
            }
            Part::End => break,
        }
    }
    if told != done {
        progress(done, done);
    }
    out.flush().map_err(|error| Stop::disk(&error))?;
    Ok(hash.finalize().iter().fold(String::new(), |mut hex, byte| {
        // Writing to a string does not fail.
        let _ = write!(hex, "{byte:02x}");
        hex
    }))
}

/// Asks, follows where it is sent, and hands over what comes. Each request is a new one: it
/// carries nothing of an answer before it.
fn read(
    mut url: String,
    rules: Rules,
    sender: &SyncSender<Result<Part, Stop>>,
) -> Result<(), Stop> {
    let failed = |seen: &dyn std::fmt::Display| Stop::new(InstallErrorKind::Download, seen);
    let agent = Agent::config_builder()
        .https_only(!rules.plain_loopback)
        .timeout_connect(Some(CONNECT))
        .timeout_recv_response(Some(CONNECT))
        .timeout_recv_body(Some(BODY))
        .http_status_as_error(false)
        // Followed here, where each address is looked at.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .user_agent(USER_AGENT);
    let agent = net::agent(agent);
    for _ in 0..=REDIRECTS {
        if !allowed(&url, rules.plain_loopback) {
            return Err(Stop::new(
                InstallErrorKind::Insecure,
                "an address is refused",
            ));
        }
        let response = agent.get(&url).call().map_err(|error| failed(&error))?;
        let status = response.status().as_u16();
        if matches!(status, 301 | 302 | 303 | 307 | 308) {
            url = response
                .headers()
                .get("location")
                .and_then(|value| value.to_str().ok())
                .and_then(|location| target(&url, location))
                .ok_or_else(|| failed(&"a redirect to nowhere"))?;
            continue;
        }
        if status != 200 {
            return Err(failed(&format_args!("status {status}")));
        }
        let mut body = response.into_body();
        let length = body.content_length();
        let mut reader = body.as_reader();
        let send = |part| sender.send(Ok(part)).is_ok();
        if !send(Part::Length(length)) {
            return Ok(());
        }
        let mut buffer = vec![0; CHUNK];
        loop {
            let read = reader.read(&mut buffer).map_err(|error| failed(&error))?;
            let part = match read {
                0 => Part::End,
                read => Part::Bytes(buffer[..read].to_vec()),
            };
            if !send(part) || read == 0 {
                return Ok(());
            }
        }
    }
    Err(failed(&"too many redirects"))
}

#[cfg(test)]
#[expect(clippy::unwrap_used, clippy::panic, reason = "a test")]
mod tests {
    use super::*;

    #[test]
    fn only_https_is_asked() {
        for url in [
            "http://example.invalid/a",
            "http://127.0.0.1:80/a",
            "ftp://example.invalid/a",
            "file:///etc/passwd",
            "https://name:word@example.invalid/a",
            "/a",
            "example.invalid",
        ] {
            assert!(!allowed(url, false), "{url}");
        }
        assert!(allowed("https://example.invalid/a?b=c", false));
    }

    #[test]
    fn a_stand_in_is_on_this_computer() {
        assert!(allowed("http://127.0.0.1:80/a", true));
        assert!(!allowed("http://example.invalid/a", true));
        assert!(!allowed("http://name@127.0.0.1:80/a", true));
    }

    /// A documentation address: nothing is sent there, also not to see that it cannot be
    /// reached.
    #[test]
    fn another_computer_is_not_asked_in_a_test() {
        assert!(net::is_loopback_only());
        let folder = tempfile::tempdir().unwrap();
        let wanted = Wanted {
            url: "https://192.0.2.1/agent.tar.gz",
            most: 100,
            expected: 100,
        };
        let rules = Rules {
            plain_loopback: false,
            stall: Duration::from_secs(30),
        };
        let stopped = fetch(
            &wanted,
            &folder.path().join("file"),
            rules,
            &CancellationToken::new(),
            |_, _| {},
        );
        let Err(Stop::Failed(InstallErrorKind::Download, seen)) = stopped else {
            panic!("{stopped:?}");
        };
        assert!(seen.contains("192.0.2.1 is refused"), "{seen}");
    }

    #[test]
    fn where_a_redirect_leads() {
        let from = "https://a.invalid/x/y";
        for (location, to) in [
            ("https://b.invalid/z", Some("https://b.invalid/z")),
            ("http://b.invalid/z", Some("http://b.invalid/z")),
            ("//b.invalid/z", Some("https://b.invalid/z")),
            ("/z?q=1", Some("https://a.invalid/z?q=1")),
            ("z", None),
        ] {
            assert_eq!(target(from, location).as_deref(), to, "{location}");
        }
    }
}
