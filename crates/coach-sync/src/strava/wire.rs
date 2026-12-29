//! What Strava answers, and what its ways of saying no mean.

use std::time::Duration;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;

use super::{Application, Tokens};
use crate::http::Raw;
use crate::platform::PlatformError;
use crate::secret::Secret;

/// Longest reason repeated to the rider.
const LONGEST_REASON: usize = 160;
/// Seconds of the window of Strava's short rate limit, and of a day.
const WINDOW_S: i64 = 900;
const DAY_S: i64 = 86_400;

/// The answer of the token address.
#[derive(Deserialize)]
struct Token {
    access_token: Secret,
    refresh_token: Secret,
    expires_at: i64,
    /// Told at a sign-in only.
    #[serde(default)]
    athlete: Option<Athlete>,
}

#[derive(Deserialize)]
struct Athlete {
    id: u64,
}

/// The tokens, and whose they are if that is told.
pub(super) fn tokens(answer: &Raw) -> Result<(Tokens, Option<String>), PlatformError> {
    // What is wrong is not said: the answer holds secrets.
    let token: Token = serde_json::from_slice(&answer.body)
        .map_err(|_| PlatformError::NotUnderstood("the sign-in's answer".to_owned()))?;
    let tokens = Tokens {
        access: token.access_token,
        expires_at: token.expires_at,
        refresh: token.refresh_token,
    };
    Ok((tokens, token.athlete.map(|athlete| athlete.id.to_string())))
}

/// What is told of an upload.
#[derive(Deserialize)]
pub(super) struct Upload {
    #[serde(default)]
    pub(super) id: Option<u64>,
    #[serde(default)]
    pub(super) id_str: Option<String>,
    #[serde(default)]
    pub(super) error: Option<String>,
    #[serde(default)]
    pub(super) activity_id: Option<u64>,
}

pub(super) fn is_number(text: &str) -> bool {
    !text.is_empty() && text.len() <= 24 && text.bytes().all(|b| b.is_ascii_digit())
}

/// The first number after `marker`.
fn number_after<'a>(text: &'a str, marker: &str) -> Option<&'a str> {
    let (_, after) = text.split_once(marker)?;
    let start = after.find(|c: char| c.is_ascii_digit())?;
    let digits = &after[start..];
    let end = digits.find(|c: char| !c.is_ascii_digit());
    Some(&digits[..end.unwrap_or(digits.len())])
}

/// Whether an error says that Strava has the file already, and of which activity, if it
/// says so. The one example documented is "x.gpx duplicate of activity 21234316"; a link to
/// the activity has been seen in its place.
pub(super) fn duplicate(error: &str) -> Option<Option<String>> {
    let (_, about) = error.split_once("duplicate of")?;
    let id = number_after(about, "activities/").or_else(|| number_after(about, ""));
    Some(id.filter(|id| is_number(id)).map(str::to_owned))
}

/// Strava's reason as one short line of plain text.
pub(super) fn reason(error: &str) -> String {
    let mut plain = String::new();
    let mut in_tag = false;
    for c in error.chars() {
        match c {
            '<' => in_tag = true,
            '>' => in_tag = false,
            c if !in_tag && !c.is_control() => plain.push(c),
            _ => {}
        }
    }
    let mut plain = plain.trim();
    // It begins with the name of the file, which says nothing to the rider.
    if let Some((first, rest)) = plain.split_once(' ')
        && first.trim_end_matches(':').ends_with(".fit")
    {
        plain = rest.trim_start();
    }
    let short: String = plain.chars().take(LONGEST_REASON).collect();
    if short.is_empty() {
        "no reason given".to_owned()
    } else {
        short
    }
}

#[derive(Deserialize, Default)]
struct Fault {
    #[serde(default)]
    message: Option<String>,
    #[serde(default)]
    errors: Vec<Detail>,
}

#[derive(Deserialize)]
struct Detail {
    #[serde(default)]
    resource: String,
    #[serde(default)]
    code: String,
}

/// What an answer that is not a good one means. A 401 is for the caller: it renews the
/// token first.
pub(super) fn fault(answer: &Raw, now: i64) -> PlatformError {
    let fault: Fault = serde_json::from_slice(&answer.body).unwrap_or_default();
    let is_inactive = fault.errors.iter().any(|detail| {
        detail.resource.eq_ignore_ascii_case("application")
            && detail.code.eq_ignore_ascii_case("inactive")
    });
    let status = answer.status;
    let text = || {
        fault
            .message
            .as_deref()
            .map_or_else(|| format!("status {status}"), reason)
    };
    match status {
        401 => PlatformError::Unauthorised,
        403 if is_inactive => PlatformError::Suspended,
        404 | 410 => PlatformError::NotFound,
        408 => PlatformError::NoAnswer("the server gave up waiting".to_owned()),
        429 => PlatformError::RateLimited {
            retry_after: Some(Duration::from_secs(wait_s(answer, now).unsigned_abs())),
        },
        400..=499 => PlatformError::Refused(text()),
        500..=599 => PlatformError::ServerFault(status),
        _ => PlatformError::NotUnderstood(format!("status {status}")),
    }
}

/// How long to wait after too many requests: what is said, or else until the window that
/// is full begins anew. Windows are the quarter hours and the day, by UTC.
fn wait_s(answer: &Raw, now: i64) -> i64 {
    let said = answer
        .header("retry-after")
        .and_then(|value| value.trim().parse().ok());
    if let Some(said) = said {
        return i64::max(said, 1);
    }
    // "200,2000": a quarter hour's and a day's.
    let second = |name: &str| -> Option<u64> {
        answer.header(name)?.split(',').nth(1)?.trim().parse().ok()
    };
    let is_day_full = ["x-ratelimit", "x-readratelimit"].iter().any(|kind| {
        let limit = second(&format!("{kind}-limit"));
        let usage = second(&format!("{kind}-usage"));
        limit.zip(usage).is_some_and(|(limit, used)| used >= limit)
    });
    let window = if is_day_full { DAY_S } else { WINDOW_S };
    window - now.rem_euclid(window)
}

/// The header of a request that the application makes in its own name.
pub(super) fn basic(application: &Application) -> String {
    let login = format!(
        "{}:{}",
        application.client_id,
        application.client_secret.reveal()
    );
    format!("Basic {}", STANDARD.encode(login))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duplicate_is_known_in_its_shapes() {
        let id = |error| duplicate(error).flatten();
        assert_eq!(
            id("Test_Walk.gpx duplicate of activity 21234316").as_deref(),
            Some("21234316")
        );
        assert_eq!(
            id("r.fit duplicate of <a href='/activities/77' target='_blank'>Ride 3</a>").as_deref(),
            Some("77")
        );
        assert_eq!(duplicate("r.fit duplicate of something"), Some(None));
        assert_eq!(duplicate("The file is empty"), None);
    }

    #[test]
    fn a_reason_is_plain_and_short() {
        assert_eq!(
            reason("ride-0192.fit: <b>The file is empty</b>\n"),
            "The file is empty"
        );
        assert_eq!(reason(&"x".repeat(900)).len(), LONGEST_REASON);
        assert_eq!(reason("<i></i>"), "no reason given");
    }
}
