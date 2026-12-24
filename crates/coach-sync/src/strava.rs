//! Strava: the place for it, and nothing that talks to it.
//!
//! The app publishes there only, one ride at a time, when the rider says so
//! (decisions 14 and 25). Uploading through the API needs a paid subscription, which
//! the owner does not have, so for now the app shows the FIT file and the rider
//! uploads it by hand. [`Strava`] is there so that the rest of the app can already
//! treat it as a target; everything it is asked for is refused with that reason.
//!
//! # What an implementation needs
//!
//! From earlier research and general knowledge, none of it tried:
//!
//! 1. An application registered by the owner (`strava.com/settings/api`), which gives
//!    a client id and a client secret. The secret belongs into the desktop's keyring,
//!    not into the program or the database.
//! 2. The authorisation-code flow: the app listens on a free port of 127.0.0.1, opens
//!    `https://www.strava.com/oauth/authorize` in the browser with
//!    `response_type=code`, that address as `redirect_uri`, the scope `activity:write`
//!    and a random `state`; the browser comes back with a code; the app checks `state`
//!    and exchanges the code at `/oauth/token`.
//! 3. Tokens: the access token lives for some hours. The refresh token may change with
//!    every refresh, and the new one must be stored before the old one is forgotten.
//! 4. The upload is asynchronous: `POST /api/v3/uploads` (multipart: `file`,
//!    `data_type=fit`, `name`, `external_id`) gives an upload id, which is asked about
//!    until it has an activity id or an error. A duplicate is reported as an error that
//!    names the activity: it counts as sent.
//! 5. Nothing is ever read from there: its terms forbid use of its data with AI, and
//!    the coach is one.

use crate::platform::{
    PlatformError, RemoteSession, RideUpload, SentRide, SessionRef, SessionUpload, SyncTarget,
};

/// The name under which its sync states are stored.
pub const NAME: &str = "Strava";

/// Why nothing can be published there, for the rider; `None` once it can. Nobody is
/// asked whether to publish before.
#[must_use]
pub fn unavailable() -> Option<&'static str> {
    Some("Publishing to Strava is not available yet. You can upload the FIT file on strava.com.")
}

/// Strava, not connected.
#[derive(Debug, Clone, Copy, Default)]
pub struct Strava;

impl SyncTarget for Strava {
    fn name(&self) -> &'static str {
        NAME
    }

    fn push_ride(&self, _ride: &RideUpload<'_>) -> Result<SentRide, PlatformError> {
        Err(PlatformError::NotSupported(
            "the app cannot upload to Strava yet: upload the FIT file on strava.com",
        ))
    }

    fn upsert_session(&self, _session: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        Err(PlatformError::NotSupported(
            "Strava has no calendar of planned sessions",
        ))
    }

    fn delete_session(&self, _session: &SessionRef<'_>) -> Result<(), PlatformError> {
        Err(PlatformError::NotSupported(
            "Strava has no calendar of planned sessions",
        ))
    }
}
