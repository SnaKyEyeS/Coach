//! A provider's key: a secret that cannot be printed, tied to the one address it is for.

use std::fmt;
use std::sync::Arc;

use ureq::http::Uri;

/// A key and the address of the service it opens. It is sent nowhere else: requests are
/// built on this address and redirects are not followed.
///
/// It has no way to be printed or stored: [`Debug`](fmt::Debug) and
/// [`Display`](fmt::Display) say "…".
#[derive(Clone)]
pub struct ApiKey {
    secret: Arc<str>,
    address: Arc<str>,
}

impl ApiKey {
    /// The key `secret` of the service at `address`, such as `https://api.anthropic.com`.
    /// Spaces around the key are taken off.
    ///
    /// None if the key is empty or holds what no key holds (a space or a control
    /// character), or if the address is not a plain `https` one: a name or a password, a
    /// question or a fragment in it are refused. Tests may use `http` on 127.0.0.1.
    #[must_use]
    pub fn new(secret: &str, address: &str) -> Option<Self> {
        let secret = secret.trim();
        let is_printable = secret.bytes().all(|byte| byte.is_ascii_graphic());
        if secret.is_empty() || !is_printable {
            return None;
        }
        let address = address.trim_end_matches('/');
        if !is_allowed(address, cfg!(feature = "test-stand-ins")) {
            return None;
        }
        Some(Self {
            secret: secret.into(),
            address: address.into(),
        })
    }

    /// The address it is for, without a slash at the end.
    #[must_use]
    pub fn address(&self) -> &str {
        &self.address
    }

    /// The secret itself: for the header of a request to [`address`](Self::address).
    pub(super) fn secret(&self) -> &str {
        &self.secret
    }
}

impl fmt::Debug for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ApiKey(…)")
    }
}

impl fmt::Display for ApiKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("…")
    }
}

fn is_allowed(address: &str, plain_loopback: bool) -> bool {
    if address.contains(['?', '#']) {
        return false;
    }
    let Ok(uri) = address.parse::<Uri>() else {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_encrypted_address_takes_a_key() {
        for address in [
            "https://api.anthropic.com",
            "https://example.org:8443/anthropic",
        ] {
            assert!(is_allowed(address, false), "{address}");
        }
        for address in [
            "http://api.anthropic.com",
            "http://127.0.0.1:80",
            "http://localhost:80",
            "https://user:word@example.org",
            "https://example.org/v1?key=1",
            "https://example.org/#x",
            "ftp://example.org",
            "api.anthropic.com",
            "",
        ] {
            assert!(!is_allowed(address, false), "{address}");
        }
        assert!(is_allowed("http://127.0.0.1:80", true));
        assert!(!is_allowed("http://example.org", true));
    }

    #[test]
    fn a_key_is_not_printed() {
        let key = ApiKey::new(" sk-test-not-a-key\n", "https://example.org/");
        let key = key.unwrap_or_else(|| unreachable!());
        assert_eq!(key.secret(), "sk-test-not-a-key");
        assert_eq!(key.address(), "https://example.org");
        assert_eq!(format!("{key} {key:?} {key:#?}"), "… ApiKey(…) ApiKey(…)");
        for wrong in ["", "  ", "two words", "line\nbreak", "é"] {
            assert!(
                ApiKey::new(wrong, "https://example.org").is_none(),
                "{wrong:?}"
            );
        }
    }
}
