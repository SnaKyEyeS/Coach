//! Strava: rides are uploaded there, and nothing is read from there.
//!
//! The rider links the app to a Strava API application, his own or a friend's: its two
//! codes, and one sign-in in the browser ([`sign_in`]). What is asked for is
//! `activity:write` alone. Without a link he uploads the file himself on [`UPLOAD_PAGE`].
//!
//! - **An upload** is `POST /uploads`, which answers with a name under which Strava is asked,
//!   at most once a second, what became of the file ([`Pushed::Underway`]). A file that
//!   Strava has already is reported as an error that names the activity: it counts as sent.
//! - **Tokens** go in the `Authorization` header. The exceptions are those that the sign-in
//!   protocol has in a form: the client's secret and the refresh token to the token address,
//!   and the token that is revoked. Never in an address.
//! - **The refresh token** may change with any refresh, and the old one is void at once. The
//!   new one is handed to the [`TokenKeeper`], which writes it down; there is one refresh at
//!   a time.
//! - **Nothing Strava says** goes anywhere but to the rider's screen: its terms forbid use of
//!   its data with AI, and the coach is one.
//!
//! The stand-in of the tests is made from Strava's documentation. On the real service the
//! sign-in, an upload and a renewal were seen (2026-12-29); nothing else of it was tried.

pub mod sign_in;
mod wire;

use std::io;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use crate::http::{Http, Method, Payload};
use crate::platform::{
    PlatformError, Pushed, RemoteSession, RideUpload, SentRide, SessionRef, SessionUpload,
    SyncTarget,
};
use crate::secret::Secret;

/// The name under which its sync states are stored.
pub const NAME: &str = "Strava";

/// Where a file is uploaded by hand.
pub const UPLOAD_PAGE: &str = "https://www.strava.com/upload/select";

/// Where the codes of an application are found.
pub const APPLICATION_PAGE: &str = "https://www.strava.com/settings/api";

/// A token is renewed when it has less than this left, in seconds.
const RENEW_WITHIN_S: i64 = 300;

/// The page of a ride there, for the rider's browser. `id` is what Strava calls the ride;
/// `None` if it can be no such thing.
#[must_use]
pub fn activity_page(id: &str) -> Option<String> {
    wire::is_number(id).then(|| format!("https://www.strava.com/activities/{id}"))
}

/// The addresses of Strava's service: one place for all of them.
///
/// Strava has announced another base address for its interface, to be available from
/// 2027-01-04 and alone from 2027-06-01. Its own pages disagree on the new host
/// (`api-v3.strava.com` in the changelog, `www.api-v3.strava.com` in the announcement), so
/// nothing is guessed here: change [`Servers::real`] once that is settled. Whether the
/// sign-in's addresses move as well is not said.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Servers {
    /// The page the rider signs in on.
    pub authorize: String,
    /// Where codes and refresh tokens are exchanged.
    pub token: String,
    /// Where access is taken back.
    pub revoke: String,
    /// The base of the interface.
    pub api: String,
}

impl Servers {
    /// Strava's own.
    #[must_use]
    pub fn real() -> Self {
        Self {
            authorize: "https://www.strava.com/oauth/authorize".to_owned(),
            token: "https://www.strava.com/oauth/token".to_owned(),
            revoke: "https://www.strava.com/oauth/revoke".to_owned(),
            api: "https://www.strava.com/api/v3".to_owned(),
        }
    }

    /// Everything at one other address, for tests.
    #[must_use]
    pub fn at(base: &str) -> Self {
        Self {
            authorize: format!("{base}/oauth/authorize"),
            token: format!("{base}/oauth/token"),
            revoke: format!("{base}/oauth/revoke"),
            api: format!("{base}/api/v3"),
        }
    }

    /// Whether all of them are on this computer.
    fn are_local(&self) -> bool {
        [&self.authorize, &self.token, &self.revoke, &self.api]
            .iter()
            .all(|address| address.starts_with("http://127.0.0.1:"))
    }

    /// The tests are built with the feature `no-real-strava`: then nothing but a stand-in
    /// on this computer can be reached, whatever a test forgets to set. The one test that
    /// asks the real service, by hand, is let through by `COACH_REAL_STRAVA=1`, which
    /// `./check` unsets.
    fn allowed(&self) -> Result<(), PlatformError> {
        let is_by_hand = || std::env::var_os("COACH_REAL_STRAVA").is_some_and(|v| v == "1");
        if cfg!(feature = "no-real-strava") && !self.are_local() && !is_by_hand() {
            return Err(PlatformError::Offline(
                "tests do not reach Strava".to_owned(),
            ));
        }
        Ok(())
    }
}

/// How long things are waited for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Timing {
    /// Between two questions about an upload. Strava asks for no more than one a second.
    pub ask_every: Duration,
    /// So many questions, and the upload is left for later.
    pub asks: u32,
    /// The rider has so long to sign in.
    pub sign_in: Duration,
}

impl Default for Timing {
    fn default() -> Self {
        Self {
            ask_every: Duration::from_secs(1),
            asks: 10,
            sign_in: Duration::from_secs(300),
        }
    }
}

/// How Strava is reached.
#[derive(Debug, Clone)]
pub struct Setup {
    /// Where it is.
    pub servers: Servers,
    /// How long it is waited for.
    pub timing: Timing,
    /// Told the status and body of every answer about an upload, for a run by hand that
    /// shows them. No secret is in one.
    pub heard: Option<fn(u16, &str)>,
}

impl Default for Setup {
    fn default() -> Self {
        Self {
            servers: Servers::real(),
            timing: Timing::default(),
            heard: None,
        }
    }
}

/// The two codes of a Strava API application.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Application {
    client_id: String,
    client_secret: Secret,
}

/// A code cannot be one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InvalidApplication {
    /// No identifier.
    #[error("Type the Client ID.")]
    NoId,
    /// No secret.
    #[error("Type the Client Secret.")]
    NoSecret,
    /// The identifier.
    #[error("The Client ID is a number.")]
    Id,
    /// The secret.
    #[error("The Client Secret is one word of letters and numbers.")]
    Secret,
}

impl Application {
    /// The codes as the rider copies them from the application's page.
    ///
    /// # Errors
    /// [`InvalidApplication`].
    pub fn new(client_id: &str, client_secret: &Secret) -> Result<Self, InvalidApplication> {
        let (client_id, client_secret) = (client_id.trim(), client_secret.reveal().trim());
        if client_id.is_empty() {
            return Err(InvalidApplication::NoId);
        }
        if client_secret.is_empty() {
            return Err(InvalidApplication::NoSecret);
        }
        if !wire::is_number(client_id) {
            return Err(InvalidApplication::Id);
        }
        if !client_secret.bytes().all(|b| b.is_ascii_alphanumeric()) {
            return Err(InvalidApplication::Secret);
        }
        Ok(Self {
            client_id: client_id.to_owned(),
            client_secret: Secret::new(client_secret),
        })
    }

    /// The identifier, which is no secret.
    #[must_use]
    pub fn client_id(&self) -> &str {
        &self.client_id
    }

    /// The secret, to be kept.
    #[must_use]
    pub fn client_secret(&self) -> &Secret {
        &self.client_secret
    }
}

/// What a sign-in gives, and every refresh anew.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Tokens {
    /// Goes with each request.
    pub access: Secret,
    /// When that one is void, in seconds since 1970.
    pub expires_at: i64,
    /// Gives a new one.
    pub refresh: Secret,
}

/// Writes the tokens down.
pub trait TokenKeeper: Send + Sync {
    /// The tokens are others now. Called before anything is done with them; the old ones
    /// are to be overwritten only once the new ones are safe.
    ///
    /// # Errors
    /// If they could not be written: it is tried again before the next request.
    fn keep(&self, tokens: &Tokens) -> io::Result<()>;

    /// Strava no longer accepts the link: the rider has to sign in again.
    fn refused(&self);
}

/// The time now, in seconds since 1970.
pub type Clock = Arc<dyn Fn() -> i64 + Send + Sync>;

struct State {
    tokens: Tokens,
    /// The keeper has not got them yet.
    is_unkept: bool,
}

/// What stands in the way, for the rider.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Trouble {
    /// The link is no longer accepted.
    Refused,
    /// Nothing is taken from the application, because its owner has no running
    /// subscription. The link stays.
    Suspended,
}

/// A linked account.
pub struct Strava {
    setup: Setup,
    application: Application,
    keeper: Arc<dyn TokenKeeper>,
    clock: Clock,
    /// Whose account it is, if Strava said.
    athlete: Option<String>,
    api: Http,
    token: Http,
    revoke: Http,
    /// Held while a token is renewed, so that only one refresh is ever under way.
    state: Mutex<State>,
    is_refused: AtomicBool,
    is_suspended: AtomicBool,
    /// Unlinked: nothing is asked any more.
    is_closed: AtomicBool,
    /// Too much was asked: nothing before this, in seconds since 1970.
    blocked_until: Mutex<i64>,
}

impl std::fmt::Debug for Strava {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Strava").finish_non_exhaustive()
    }
}

impl Strava {
    /// An account that is linked. `is_refused`: it was found before that Strava no longer
    /// accepts it.
    #[must_use]
    pub fn new(
        setup: Setup,
        application: Application,
        tokens: Tokens,
        is_refused: bool,
        keeper: Arc<dyn TokenKeeper>,
        clock: Clock,
    ) -> Self {
        Self {
            api: Http::new(&setup.servers.api, String::new()),
            token: Http::new(&setup.servers.token, String::new()),
            revoke: Http::new(&setup.servers.revoke, String::new()),
            setup,
            application,
            keeper,
            clock,
            athlete: None,
            state: Mutex::new(State {
                tokens,
                is_unkept: false,
            }),
            is_refused: AtomicBool::new(is_refused),
            is_suspended: AtomicBool::new(false),
            is_closed: AtomicBool::new(false),
            blocked_until: Mutex::new(0),
        }
    }

    /// The same, of this account: the athlete's number, as the sign-in told it. What is
    /// sent to one account is not counted as sent to another.
    #[must_use]
    pub fn of_athlete(mut self, athlete: Option<String>) -> Self {
        self.athlete = athlete;
        self
    }

    /// Waits for a renewal of the tokens that is under way, so that what it gives is kept
    /// before the program ends. Call [`close`](Self::close) first.
    pub fn settle(&self) {
        drop(self.state.lock().unwrap_or_else(PoisonError::into_inner));
    }

    /// The codes it was linked with.
    #[must_use]
    pub fn application(&self) -> &Application {
        &self.application
    }

    /// What stands in the way; none if nothing is known to.
    #[must_use]
    pub fn trouble(&self) -> Option<Trouble> {
        if self.is_refused.load(Ordering::Relaxed) {
            Some(Trouble::Refused)
        } else if self.is_suspended.load(Ordering::Relaxed) {
            Some(Trouble::Suspended)
        } else {
            None
        }
    }

    /// Stops asking anything. What is on its way is left to arrive.
    pub fn close(&self) {
        self.is_closed.store(true, Ordering::Relaxed);
    }

    /// Takes the access back at Strava, and stops asking anything. Waits for a refresh
    /// that is under way, so that the token that is revoked is the last one. One try:
    /// whoever calls this has forgotten the tokens already, or does so whatever comes of it.
    ///
    /// # Errors
    /// [`PlatformError`] if Strava did not answer that it is done.
    pub fn revoke(&self) -> Result<(), PlatformError> {
        self.close();
        let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        revoke(
            &self.setup.servers,
            &self.revoke,
            &self.application,
            &state.tokens,
        )
    }

    fn now(&self) -> i64 {
        (self.clock)()
    }

    /// Fails if nothing is to be asked now.
    fn may_ask(&self) -> Result<(), PlatformError> {
        self.setup.servers.allowed()?;
        if self.is_closed.load(Ordering::Relaxed) || self.is_refused.load(Ordering::Relaxed) {
            return Err(PlatformError::Unauthorised);
        }
        let blocked = *self
            .blocked_until
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        let left = blocked.saturating_sub(self.now());
        if left > 0 {
            return Err(PlatformError::RateLimited {
                retry_after: Some(Duration::from_secs(left.unsigned_abs())),
            });
        }
        Ok(())
    }

    fn refuse(&self) -> PlatformError {
        if !self.is_refused.swap(true, Ordering::Relaxed) {
            self.keeper.refused();
        }
        PlatformError::Unauthorised
    }

    /// The token to send. `rejected` was just refused: unless there is a newer one by now,
    /// it is renewed, whatever its time says.
    fn access(&self, rejected: Option<&Secret>) -> Result<Secret, PlatformError> {
        let mut state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        self.may_ask()?;
        if state.is_unkept {
            state.is_unkept = self.keeper.keep(&state.tokens).is_err();
        }
        let is_rejected = rejected == Some(&state.tokens.access);
        let is_old = state.tokens.expires_at.saturating_sub(self.now()) < RENEW_WITHIN_S;
        if !is_rejected && !is_old {
            return Ok(state.tokens.access.clone());
        }
        let form = [
            ("client_id", self.application.client_id.as_str()),
            ("client_secret", self.application.client_secret.reveal()),
            ("grant_type", "refresh_token"),
            ("refresh_token", state.tokens.refresh.reveal()),
        ];
        let answer = self
            .token
            .exchange(Method::Post, "", None, &Payload::Form(&form))?;
        match answer.status {
            200 => {}
            400 | 401 => return Err(self.refuse()),
            status => return Err(unsaid(self.fault(&answer), status)),
        }
        let tokens = wire::tokens(&answer)?.0;
        // In memory whatever happens: the old refresh token may be void by now.
        state.is_unkept = self.keeper.keep(&tokens).is_err();
        state.tokens = tokens;
        Ok(state.tokens.access.clone())
    }

    /// Renews the tokens now, whatever the time says.
    ///
    /// # Errors
    /// [`PlatformError`].
    pub fn renew(&self) -> Result<(), PlatformError> {
        let current = {
            let state = self.state.lock().unwrap_or_else(PoisonError::into_inner);
            state.tokens.access.clone()
        };
        self.access(Some(&current)).map(drop)
    }

    /// A request to the interface, with the token renewed once if it is refused.
    fn ask(
        &self,
        method: Method,
        path: &str,
        payload: &Payload<'_>,
    ) -> Result<crate::http::Raw, PlatformError> {
        let send = |access: &Secret| {
            self.may_ask()?;
            let bearer = format!("Bearer {}", access.reveal());
            self.api.exchange(method, path, Some(&bearer), payload)
        };
        let access = self.access(None)?;
        let mut answer = send(&access)?;
        if answer.status == 401 {
            let renewed = self.access(Some(&access))?;
            answer = send(&renewed)?;
            if answer.status == 401 {
                return Err(self.refuse());
            }
        }
        if (200..300).contains(&answer.status) {
            self.is_suspended.store(false, Ordering::Relaxed);
        }
        Ok(answer)
    }

    /// What an answer that is not a good one means.
    fn fault(&self, answer: &crate::http::Raw) -> PlatformError {
        let error = wire::fault(answer, self.now());
        match &error {
            PlatformError::Suspended => self.is_suspended.store(true, Ordering::Relaxed),
            PlatformError::RateLimited {
                retry_after: Some(wait),
            } => {
                let until = self
                    .now()
                    .saturating_add(i64::try_from(wait.as_secs()).unwrap_or(i64::MAX));
                *self
                    .blocked_until
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner) = until;
            }
            _ => {}
        }
        error
    }

    /// What an answer about an upload says.
    fn upload(&self, answer: &crate::http::Raw) -> Result<Pushed, PlatformError> {
        if let Some(heard) = self.setup.heard {
            heard(answer.status, &String::from_utf8_lossy(&answer.body));
        }
        let upload: Option<wire::Upload> = serde_json::from_slice(&answer.body).ok();
        if let Some(error) = upload.as_ref().and_then(|upload| upload.error.as_deref())
            && !error.is_empty()
            && matches!(answer.status, 200..=299 | 400 | 409)
        {
            return match wire::duplicate(error) {
                Some(id) => Ok(Pushed::Arrived(SentRide {
                    id,
                    was_known: true,
                })),
                None => Err(PlatformError::Refused(wire::reason(error))),
            };
        }
        if !(200..300).contains(&answer.status) {
            return Err(self.fault(answer));
        }
        let not_understood =
            || PlatformError::NotUnderstood("the upload is not as expected".to_owned());
        let upload = upload.ok_or_else(not_understood)?;
        if let Some(id) = upload.activity_id {
            return Ok(Pushed::Arrived(SentRide {
                id: Some(id.to_string()),
                was_known: false,
            }));
        }
        let id = upload.id_str.filter(|id| wire::is_number(id));
        let id = id.or_else(|| upload.id.map(|id| id.to_string()));
        id.map(Pushed::Underway).ok_or_else(not_understood)
    }
}

/// What the token address says of a refusal is not repeated: what was sent there is all
/// secrets, and it might say them back. The status is told instead.
fn unsaid(error: PlatformError, status: u16) -> PlatformError {
    match error {
        PlatformError::Refused(_) => PlatformError::Refused(format!("status {status}")),
        error => error,
    }
}

/// Takes access back.
fn revoke(
    servers: &Servers,
    http: &Http,
    application: &Application,
    tokens: &Tokens,
) -> Result<(), PlatformError> {
    servers.allowed()?;
    let login = wire::basic(application);
    let form = [("token", tokens.refresh.reveal())];
    let answer = http.exchange(Method::Post, "", Some(&login), &Payload::Form(&form))?;
    match answer.status {
        200..=299 => Ok(()),
        status => Err(PlatformError::Refused(format!("status {status}"))),
    }
}

/// Takes back the access of tokens that are not kept: those of a sign-in that was given up.
///
/// # Errors
/// [`PlatformError`].
pub fn discard(
    servers: &Servers,
    application: &Application,
    tokens: &Tokens,
) -> Result<(), PlatformError> {
    let http = Http::new(&servers.revoke, String::new());
    revoke(servers, &http, application, tokens)
}

const NO_CALENDAR: &str = "Strava has no calendar of planned sessions";

impl SyncTarget for Strava {
    fn name(&self) -> &'static str {
        NAME
    }

    fn account(&self) -> Option<&str> {
        self.athlete.as_deref()
    }

    fn push_ride(&self, ride: &RideUpload<'_>) -> Result<Pushed, PlatformError> {
        let mut fields = vec![
            ("data_type", "fit"),
            ("name", ride.name),
            ("external_id", ride.external_id),
        ];
        if !ride.description.is_empty() {
            fields.push(("description", ride.description));
        }
        // The kind is read from the file too; this says it where that is not enough. No
        // `trainer`: it would take the map away, and a file without places is marked anyway.
        // Who sees the ride is the rider's own settings on Strava: the service ignores a word
        // about it here (seen on the real service).
        if ride.is_virtual {
            fields.push(("sport_type", "VirtualRide"));
        }
        let file = format!("{}.fit", ride.external_id);
        let payload = Payload::Upload {
            fields: &fields,
            name: &file,
            bytes: ride.file,
        };
        let answer = self.ask(Method::Post, "/uploads", &payload)?;
        self.upload(&answer)
    }

    fn ride_underway(&self, upload: &str) -> Result<Pushed, PlatformError> {
        if !wire::is_number(upload) {
            return Err(PlatformError::NotFound);
        }
        let path = format!("/uploads/{upload}");
        for _ in 0..self.setup.timing.asks {
            std::thread::sleep(self.setup.timing.ask_every);
            if self.is_closed.load(Ordering::Relaxed) {
                break;
            }
            let answer = self.ask(Method::Get, &path, &Payload::Nothing)?;
            if let Pushed::Arrived(sent) = self.upload(&answer)? {
                return Ok(Pushed::Arrived(sent));
            }
        }
        Ok(Pushed::Underway(upload.to_owned()))
    }

    fn upsert_session(&self, _session: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError> {
        Err(PlatformError::NotSupported(NO_CALENDAR))
    }

    fn delete_session(&self, _session: &SessionRef<'_>) -> Result<(), PlatformError> {
        Err(PlatformError::NotSupported(NO_CALENDAR))
    }
}
