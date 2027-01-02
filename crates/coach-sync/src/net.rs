//! The one place every connection of the app to another computer passes.
//!
//! Every HTTP client is made by [`agent`]: the platforms, the map tiles, the download of the
//! coach's agent, and whatever comes after them. With [`LOOPBACK_ONLY`] set, such a client
//! reaches this computer and nothing else: any other address is refused before its name is
//! looked up, on the first request and on every redirect. The workspace's cargo configuration
//! and `./check` set the variable, so a test reaches no real service, whatever it forgets. In
//! the rider's app it is not set and nothing is held back. A test that asks a real service,
//! by hand, clears it in its command: `COACH_LOOPBACK_ONLY=0`.
//!
//! It is here, and not in `coach-core`, because this is the lowest crate that goes over the
//! network: all that make a client depend on it already, and the core reads no environment.
//!
//! The rule covers the app's own connections. A program the app starts, the coach's agent
//! above all, connects for itself.

use std::net::IpAddr;

use ureq::Agent;
use ureq::config::{Config, ConfigBuilder};
use ureq::http::Uri;
use ureq::typestate::AgentScope;
// ureq does not version these two; the lock file holds the release they are written for.
use ureq::unversioned::resolver::{DefaultResolver, ResolvedSocketAddrs, Resolver};
use ureq::unversioned::transport::{DefaultConnector, NextTimeout};

/// Set, and neither empty nor `0`: nothing but this computer is reached.
pub const LOOPBACK_ONLY: &str = "COACH_LOOPBACK_ONLY";

/// An address that was not asked, because only this computer may be reached.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("{host} is refused: only this computer may be reached (COACH_LOOPBACK_ONLY is set)")]
pub struct Refused {
    /// The host of the address.
    pub host: String,
}

/// Whether nothing but this computer is reached.
#[must_use]
pub fn is_loopback_only() -> bool {
    std::env::var_os(LOOPBACK_ONLY).is_some_and(|value| !value.is_empty() && value != "0")
}

/// A client with this configuration. Never through a proxy that the environment names: what
/// is sent goes to its server only.
#[must_use]
pub fn agent(config: ConfigBuilder<AgentScope>) -> Agent {
    Agent::with_parts(
        config.proxy(None).build(),
        DefaultConnector::default(),
        Guard::default(),
    )
}

/// The refusal, if that is why a request failed.
pub(crate) fn refusal(error: &ureq::Error) -> Option<&Refused> {
    match error {
        ureq::Error::Other(other) => other.downcast_ref(),
        _ => None,
    }
}

/// Looks no name up that the rule refuses.
#[derive(Debug, Default)]
struct Guard(DefaultResolver);

impl Resolver for Guard {
    fn resolve(
        &self,
        uri: &Uri,
        config: &Config,
        timeout: NextTimeout,
    ) -> Result<ResolvedSocketAddrs, ureq::Error> {
        let host = uri.host().unwrap_or_default();
        if is_loopback_only() && !is_this_computer(host) {
            let host = host.to_owned();
            return Err(ureq::Error::Other(Box::new(Refused { host })));
        }
        self.0.resolve(uri, config, timeout)
    }
}

/// A loopback address, or the name that stands for one.
fn is_this_computer(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    bare.eq_ignore_ascii_case("localhost")
        || bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
#[expect(clippy::unwrap_used, reason = "a test")]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::Duration;

    use super::*;

    /// Without this the tests of the clients would ask real servers: the cargo configuration
    /// of the workspace is what sets it for a plain `cargo test`.
    #[test]
    fn the_guard_is_on_in_a_test_run() {
        assert!(
            is_loopback_only(),
            "{LOOPBACK_ONLY} is not set: run the tests from the repository, where \
             .cargo/config.toml sets it"
        );
    }

    #[test]
    fn only_this_computer_is_itself() {
        for host in ["127.0.0.1", "127.8.9.1", "[::1]", "::1", "localhost"] {
            assert!(is_this_computer(host), "{host}");
        }
        for host in [
            "",
            "0.0.0.0",
            "192.0.2.1",
            "[2001:db8::1]",
            "127.0.0.1.example.invalid",
            "localhost.example.invalid",
        ] {
            assert!(!is_this_computer(host), "{host}");
        }
    }

    /// Documentation addresses and a name that nobody has: a request that left would not
    /// come back as refused.
    #[test]
    fn another_computer_is_refused_by_name() {
        assert!(is_loopback_only());
        let client = agent(Agent::config_builder().timeout_global(Some(Duration::from_secs(5))));
        for (url, host) in [
            ("http://192.0.2.1/", "192.0.2.1"),
            ("https://[2001:db8::1]/", "[2001:db8::1]"),
            ("https://nobody.invalid/", "nobody.invalid"),
            ("http://127.0.0.1:80@192.0.2.1/", "192.0.2.1"),
        ] {
            let error = client.get(url).call().unwrap_err();
            let refused = refusal(&error);
            assert_eq!(refused.map(|r| r.host.as_str()), Some(host), "{error}");
        }
    }

    /// A stand-in on this computer is reached, and may not send the client on elsewhere.
    #[test]
    fn a_redirect_does_not_lead_out() {
        use std::io::{Read as _, Write as _};
        assert!(is_loopback_only());
        let listener = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            let (mut stream, _) = listener.accept().unwrap();
            let _ = stream.read(&mut [0; 4096]);
            let _ = stream.write_all(
                b"HTTP/1.1 302 X\r\nLocation: http://192.0.2.1/\r\nContent-Length: 0\r\n\r\n",
            );
        });
        let client = agent(Agent::config_builder().timeout_global(Some(Duration::from_secs(5))));
        let error = client.get(&url).call().unwrap_err();
        assert_eq!(refusal(&error).map(|r| r.host.as_str()), Some("192.0.2.1"));
    }

    fn sources(directory: &Path, found: &mut Vec<PathBuf>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                sources(&path, found);
            } else if path.extension().is_some_and(|kind| kind == "rs") {
                found.push(path);
            }
        }
    }

    /// A client made in any other way would not pass the rule.
    #[test]
    fn no_client_is_made_anywhere_else() {
        let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
        let mut files = Vec::new();
        sources(&crates, &mut files);
        let this = Path::new("coach-sync/src/net.rs");
        let ways = [
            "build().into()",
            "new_with_config",
            "new_with_defaults",
            "with_parts",
            "Agent::from",
            "ureq::agent(",
            "ureq::get(",
            "ureq::post(",
            "ureq::put(",
            "ureq::delete(",
            "ureq::head(",
            "ureq::patch(",
            "ureq::run(",
        ];
        let mut looked = 0;
        for file in files.iter().filter(|file| !file.ends_with(this)) {
            let mut text = std::fs::read_to_string(file).unwrap();
            if !text.contains("ureq") {
                continue;
            }
            looked += 1;
            text.retain(|letter| !letter.is_whitespace());
            for way in ways {
                assert!(
                    !text.contains(way),
                    "{}: `{way}`: make the client with coach_sync::net::agent",
                    file.display()
                );
            }
        }
        assert!(looked >= 3, "the clients were not found");
    }
}
