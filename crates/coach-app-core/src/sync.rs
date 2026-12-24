//! The connection to intervals.icu: the account, what goes there, and what comes
//! from there as a proposal.
//!
//! - What waits is the queue of [`coach_sync::queue`]. A task of its own carries it
//!   out whenever something was added, when a time to try again has come, and while
//!   there is no connection every few minutes. Network calls never keep a command
//!   waiting.
//! - Rides go there when the rider says so, or always, as the setting has it. Planned
//!   sessions are mirrored whenever the calendar changes, unless he switched that off.
//! - The key is in a file of its own beside the database, which only this user can
//!   read. It is in no state, no log and no message.

use std::fmt;
use std::fs;
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use coach_core::model::settings::{MIRROR_CALENDAR, UPLOAD_RIDES};
use coach_core::model::{
    Change, Draft, EntityLink, Id, ProfileEntry, ProposalStatus, Ride, Source, SyncState,
};
use coach_core::problem::Validate as _;
use coach_store::{Area, Reader};
use coach_sync::intervals_icu::{Account, IntervalsIcu, NAME};
use coach_sync::platform::{PlatformError, RiderSource as _};
use coach_sync::queue::{Halt, RunReport, SyncQueue, SyncStatus};
use jiff::{ToSpan as _, Zoned};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::task::spawn_blocking;
use tokio::time::Instant;

use crate::app::{App, Core, lock};
use crate::error::{AppError, Result};
use crate::proposals::Proposed;
use crate::reply::{Reply, Watch};

/// The file with the account, in the data directory.
const ACCOUNT_FILE: &str = "intervals-icu.json";
/// Changes that come one after the other are sent together.
const SETTLE: Duration = Duration::from_secs(1);
/// How often it is tried again without a connection, or with a server that is down.
const OFFLINE_RETRY: Duration = Duration::from_secs(300);
/// How far ahead the calendar is mirrored.
const MIRRORED_DAYS: i64 = 400;

/// A text that must not be shown: a key.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Secret(String);

impl<'de> Deserialize<'de> for Secret {
    /// Says what is wrong without repeating it, as the usual message would: that
    /// message ends in logs.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Given {
            Text(String),
            Other(serde::de::IgnoredAny),
        }
        match Given::deserialize(deserializer)? {
            Given::Text(text) => Ok(Self(text)),
            Given::Other(_) => Err(serde::de::Error::custom("a secret is a text")),
        }
    }
}

impl Secret {
    /// Keeps a text from being shown.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

/// The connection to intervals.icu.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SyncOverview {
    /// The account.
    pub account: AccountState,
    /// Something is being sent now.
    pub is_busy: bool,
    /// How many things wait to be sent.
    pub waiting: u32,
    /// How many it has refused.
    pub refused: u32,
    /// Why what waits has not been sent; none if it was not tried, or nothing waits.
    pub problem: Option<String>,
    /// When something was sent last.
    pub last_sync_unix_ms: Option<i64>,
    /// That in words: "today 18:42".
    pub last_sync: Option<String>,
    /// All of it in a few words, for the status bar: "in sync".
    pub status: String,
}

/// The account at intervals.icu.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AccountState {
    /// None: the app works without.
    #[default]
    NotConnected,
    /// There is one.
    Connected,
    /// There is one, and its key is no longer accepted.
    KeyRefused,
}

/// The account as it is kept.
#[derive(Serialize, Deserialize)]
struct Kept {
    athlete_id: String,
    api_key: Secret,
}

#[derive(Clone)]
struct Client {
    platform: IntervalsIcu,
    queue: SyncQueue,
}

/// What came of the last run.
#[derive(Debug, Clone, Default)]
struct Progress {
    is_busy: bool,
    halt: Option<Halt>,
}

/// The app's side of the connection.
pub(crate) struct Sync {
    client: Mutex<Option<Client>>,
    progress: Mutex<Progress>,
    /// The calendar has changed since it was compared with what was sent.
    calendar_changed: AtomicBool,
    wake: Arc<Notify>,
}

impl Default for Sync {
    fn default() -> Self {
        Self {
            client: Mutex::default(),
            progress: Mutex::default(),
            calendar_changed: AtomicBool::new(true),
            wake: Arc::default(),
        }
    }
}

impl Drop for Sync {
    fn drop(&mut self) {
        // The task finds that there is nothing left to do.
        self.wake.notify_one();
    }
}

impl Sync {
    pub(crate) fn calendar_has_changed(&self) {
        self.calendar_changed.store(true, Ordering::Relaxed);
        self.wake.notify_one();
    }

    fn client(&self) -> Option<Client> {
        lock(&self.client).clone()
    }

    pub(crate) fn is_connected(&self) -> bool {
        lock(&self.client).is_some()
    }
}

/// What the platform said, without anything of the request.
impl From<PlatformError> for AppError {
    fn from(error: PlatformError) -> Self {
        Self::Platform(error)
    }
}

// ---- The account on disk -----------------------------------------------------------

fn account_path(core: &Core) -> PathBuf {
    core.store.data_dir().root().join(ACCOUNT_FILE)
}

fn failed(source: io::Error) -> AppError {
    AppError::Io {
        name: "the account of intervals.icu".to_owned(),
        source,
    }
}

/// Keeps the account where only this user can read it, from the first byte on.
fn keep(core: &Core, kept: &Kept) -> Result<()> {
    let path = account_path(core);
    let next = path.with_extension("tmp");
    let write = || -> io::Result<()> {
        // One left by a crash may have other permissions.
        match fs::remove_file(&next) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
        let mut file = fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&next)?;
        file.write_all(&serde_json::to_vec(kept)?)?;
        file.sync_all()?;
        fs::rename(&next, &path)
    };
    write().map_err(failed)
}

fn kept(core: &Core) -> Result<Option<Kept>> {
    let path = account_path(core);
    let bytes = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(failed(error)),
    };
    let mode = fs::metadata(&path).map_err(failed)?.permissions().mode();
    if mode & 0o077 != 0 {
        fs::set_permissions(&path, fs::Permissions::from_mode(0o600)).map_err(failed)?;
    }
    // What is wrong with it is not repeated: it may be the key.
    let unreadable = |_| failed(io::Error::new(io::ErrorKind::InvalidData, "it is damaged"));
    serde_json::from_slice(&bytes).map(Some).map_err(unreadable)
}

fn client(core: &Core, kept: &Kept) -> Result<Client> {
    let account = Account::new(&kept.athlete_id, &kept.api_key.0)
        .map_err(|error| AppError::Account(error.to_string()))?;
    let platform = match &core.options.intervals_server {
        Some(server) => IntervalsIcu::at(server, &account),
        None => IntervalsIcu::new(&account),
    };
    Ok(Client {
        queue: SyncQueue::new(core.store.clone(), Arc::new(platform.clone())),
        platform,
    })
}

// ---- The background work -----------------------------------------------------------

/// Takes the account up again.
pub(crate) fn open(core: &Core) {
    match kept(core).and_then(|kept| kept.map(|kept| client(core, &kept)).transpose()) {
        Ok(client) => *lock(&core.sync.client) = client,
        Err(error) => core.notice(error.to_string()),
    }
}

/// Starts to carry out what waits.
pub(crate) fn start(app: &App) {
    let core = app.core();
    let wake = Arc::clone(&core.sync.wake);
    if core.sync.is_connected() {
        wake.notify_one();
    }
    tokio::spawn(work(Arc::downgrade(core), wake));
}

async fn work(core: Weak<Core>, wake: Arc<Notify>) {
    let mut due: Option<Instant> = None;
    loop {
        let waited = async {
            match due {
                Some(due) => tokio::time::sleep_until(due).await,
                None => std::future::pending().await,
            }
        };
        tokio::select! {
            () = wake.notified() => tokio::time::sleep(SETTLE).await,
            () = waited => {}
        }
        let Some(core) = core.upgrade() else { break };
        due = match core.sync.client() {
            Some(client) => run(&core, client).await,
            None => None,
        };
    }
}

/// Sends what waits. Returns when to try again, if not before something new comes.
async fn run(core: &Arc<Core>, client: Client) -> Option<Instant> {
    lock(&core.sync.progress).is_busy = true;
    show(core);
    let working = Arc::clone(core);
    let result = spawn_blocking(move || -> Result<RunReport> {
        let mirrors = working
            .store
            .read(|reader| reader.setting(&MIRROR_CALENDAR))?;
        if working.sync.calendar_changed.swap(false, Ordering::Relaxed) && mirrors {
            let today = working.today();
            let last = today.saturating_add(MIRRORED_DAYS.days());
            client.queue.send_calendar(today, last)?;
        }
        Ok(client.queue.run()?)
    })
    .await;
    let report = match result {
        Ok(Ok(report)) => report,
        Ok(Err(error)) => {
            core.notice(format!("Nothing could be sent to intervals.icu: {error}"));
            RunReport::default()
        }
        Err(_) => RunReport::default(),
    };
    let next = match report.halt {
        // Only the rider can do something about it.
        Some(Halt::Unauthorised) => None,
        Some(Halt::Offline | Halt::ServerDown) => Some(OFFLINE_RETRY),
        _ => report.next.map(|next| {
            let wait = next.duration_since(core.now().timestamp());
            Duration::try_from(wait).unwrap_or(SETTLE).max(SETTLE)
        }),
    };
    *lock(&core.sync.progress) = Progress {
        is_busy: false,
        halt: report.halt,
    };
    show(core);
    next.map(|wait| Instant::now() + wait)
}

/// Has the state made again.
fn show(core: &Arc<Core>) {
    core.touch(&[Area::Sync]);
    App::of(core).submit(|_| Ok(())).forget();
}

// ---- What is shown -----------------------------------------------------------------

/// A moment in words: the time, with the day if that is not today.
pub(crate) fn moment(at: jiff::Timestamp, now: &Zoned) -> String {
    let at = at.to_zoned(now.time_zone().clone());
    if at.date() == now.date() {
        at.strftime("%H:%M").to_string()
    } else {
        at.strftime("%a %-d %b %H:%M").to_string()
    }
}

/// Where a ride stands with intervals.icu, in words; none if there is nothing to say.
pub(crate) fn upload_text(status: &SyncStatus, now: &Zoned) -> Option<String> {
    let offline = PlatformError::Offline(String::new()).to_string();
    Some(match status {
        SyncStatus::NotSent => return None,
        SyncStatus::Done { at } => format!("Uploaded to {NAME} · {}", moment(*at, now)),
        SyncStatus::Waiting { problem: None, .. } => format!("Waiting to be sent to {NAME}"),
        SyncStatus::Waiting {
            problem: Some(problem),
            ..
        } if problem.starts_with(&offline) => {
            "Waiting for a connection: the ride stays here and is sent later".to_owned()
        }
        // Not tried again by itself: the rider has to do something about it.
        SyncStatus::Waiting {
            problem: Some(problem),
            ..
        } if *problem == PlatformError::Unauthorised.to_string() => {
            format!("Waiting to be sent to {NAME}: the key is no longer accepted")
        }
        SyncStatus::Waiting {
            problem: Some(problem),
            ..
        } => format!("Waiting to be sent to {NAME}, tried again later: {problem}"),
        SyncStatus::Refused { reason } => format!("Refused by {NAME}: {reason}"),
    })
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<SyncOverview> {
    let progress = lock(&core.sync.progress).clone();
    let account = match (core.sync.is_connected(), &progress.halt) {
        (false, _) => AccountState::NotConnected,
        (true, Some(Halt::Unauthorised)) => AccountState::KeyRefused,
        (true, _) => AccountState::Connected,
    };
    let mut states: Vec<SyncState> = reader
        .all::<SyncState>()?
        .into_iter()
        .map(|record| record.data)
        .filter(|state| state.target == NAME)
        .collect();
    states.sort_by_key(|state| state.pending.as_ref().map(|pending| pending.since));
    let waiting: Vec<_> = states.iter().filter(|s| s.pending.is_some()).collect();
    let is_refused = |state: &&SyncState| state.pending.is_none() && state.last_error.is_some();
    let last = states.iter().filter_map(|state| state.last_sync).max();
    let now = core.now();
    let count = u32::try_from(waiting.len()).unwrap_or(u32::MAX);
    let status = match (account, &progress.halt) {
        (AccountState::NotConnected, _) => "not connected".to_owned(),
        (AccountState::KeyRefused, _) => "the key is no longer accepted".to_owned(),
        _ if progress.is_busy && count > 0 => format!("sending {count}"),
        _ if count == 0 => "in sync".to_owned(),
        (_, Some(Halt::Offline)) => format!("{count} waiting for a connection"),
        _ => format!("{count} waiting"),
    };
    Ok(SyncOverview {
        account,
        is_busy: progress.is_busy,
        waiting: count,
        refused: u32::try_from(states.iter().filter(is_refused).count()).unwrap_or(u32::MAX),
        problem: waiting.iter().find_map(|state| state.last_error.clone()),
        last_sync_unix_ms: last.map(|at| at.as_millisecond()),
        last_sync: last.map(|at| {
            let text = moment(at, &now);
            if text.contains(' ') {
                text
            } else {
                format!("today {text}")
            }
        }),
        status,
    })
}

// ---- Rides ------------------------------------------------------------------------

/// Whether the rider is to be asked about a ride: an account is connected, he wants
/// to be asked, and has not answered.
pub(crate) fn asks(core: &Core, reader: &Reader<'_>, ride: Id<Ride>) -> Result<bool> {
    let is_open = reader.sync_state(NAME, EntityLink::Ride(ride))?.is_none();
    Ok(is_open && core.sync.is_connected() && reader.setting(&UPLOAD_RIDES)? == "ask")
}

/// Queues a ride that was just saved, if the rider wants that of every ride.
pub(crate) fn ride_saved(core: &Core, ride: Id<Ride>) -> Result<()> {
    let Some(client) = core.sync.client() else {
        return Ok(());
    };
    if core.store.read(|reader| reader.setting(&UPLOAD_RIDES))? == "always" {
        client.queue.send_ride(ride)?;
        core.sync.wake.notify_one();
    }
    Ok(())
}

const NO_ACCOUNT: AppError = AppError::NotNow("No account of intervals.icu is connected.");

impl App {
    /// The connection to intervals.icu.
    #[must_use]
    pub fn sync(&self) -> Watch<SyncOverview> {
        self.core().states.sync.watch()
    }

    /// Connects an account: the athlete's identifier and the API key, both from the
    /// settings page of intervals.icu. They are tried first, and only kept if they
    /// are accepted. From then on the calendar is mirrored, unless that is switched
    /// off.
    pub fn connect_intervals(&self, athlete_id: impl Into<String>, api_key: Secret) -> Reply<()> {
        let app = self.clone();
        let kept = Kept {
            athlete_id: athlete_id.into().trim().to_owned(),
            api_key,
        };
        self.spawn(async move {
            let client = client(app.core(), &kept)?;
            let platform = client.platform.clone();
            ask(move || platform.rider()).await?;
            app.submit(move |core| {
                keep(core, &kept)?;
                *lock(&core.sync.client) = Some(client);
                *lock(&core.sync.progress) = Progress::default();
                core.sync.calendar_has_changed();
                core.touch(&[Area::Sync]);
                Ok(())
            })
            .await
        })
    }

    /// Forgets the account and its key. What was sent stays there, and what waits
    /// goes on waiting for an account.
    pub fn disconnect_intervals(&self) -> Reply<()> {
        self.submit(|core| {
            match fs::remove_file(account_path(core)) {
                Err(error) if error.kind() != io::ErrorKind::NotFound => {
                    return Err(failed(error));
                }
                _ => {}
            }
            *lock(&core.sync.client) = None;
            *lock(&core.sync.progress) = Progress::default();
            core.touch(&[Area::Sync]);
            Ok(())
        })
    }

    /// Sends what waits now, and compares the calendar with what was sent.
    pub fn sync_now(&self) -> Reply<()> {
        self.submit(|core| {
            if !core.sync.is_connected() {
                return Err(NO_ACCOUNT);
            }
            core.sync.calendar_has_changed();
            Ok(())
        })
    }

    /// The rider's answer to "send to intervals.icu?", for one ride.
    pub fn answer_upload(&self, id: Id<Ride>, send: bool) -> Reply<()> {
        self.submit(move |core| {
            if send {
                let client = core.sync.client().ok_or(NO_ACCOUNT)?;
                client.queue.send_ride(id)?;
                core.sync.wake.notify_one();
                return Ok(());
            }
            let entity = EntityLink::Ride(id);
            core.store.write(|writer| {
                writer.get(id)?;
                let known = writer.sync_state(NAME, entity)?.map(|known| known.data);
                // What is there already is not taken back: the rider does that there.
                let state = SyncState {
                    pending: None,
                    ..known.unwrap_or_else(|| crate::review::new_state(NAME, entity))
                };
                writer.set_sync_state(state)
            })?;
            Ok(())
        })
    }

    /// Reads the rider's figures from intervals.icu and proposes those that are
    /// different here. None if there is no difference. Nothing changes until the
    /// rider accepts.
    pub fn pull_profile(&self) -> Reply<Option<Proposed>> {
        let app = self.clone();
        self.spawn(async move {
            let client = app.core().sync.client().ok_or(NO_ACCOUNT)?;
            let remote = ask(move || client.platform.rider()).await?;
            app.submit(move |core| {
                let today = core.today();
                let own = core.store.read(|reader| reader.profile())?.on(today);
                let changes: Vec<Change> = remote
                    .differences(&own)
                    .into_iter()
                    // A figure the app would not take is none to propose.
                    .filter(|value| value.validate().is_ok())
                    .map(|value| {
                        Change::SetProfile(ProfileEntry {
                            from: today,
                            value,
                            note: format!("from {NAME}"),
                        })
                    })
                    .collect();
                let earlier = |writer: &Reader<'_>| -> std::result::Result<_, coach_store::Error> {
                    let pending = writer.proposals(ProposalStatus::Pending)?;
                    Ok(pending.into_iter().filter(|p| p.source == Source::Sync))
                };
                let made = core.store.write(|writer| {
                    // What it said before is out of date with what it says now.
                    for proposal in earlier(writer)? {
                        writer.decline(proposal.id, format!("Read from {NAME} again."))?;
                    }
                    if changes.is_empty() {
                        return Ok(None);
                    }
                    let draft = Draft {
                        changes,
                        reason: format!("Your profile at {NAME} has other figures."),
                        evidence: Vec::new(),
                        about: None,
                        expires_at: None,
                    };
                    writer.propose(Source::Sync, draft).map(Some)
                })?;
                Ok(made.map(|made| Proposed {
                    id: made.id,
                    status: made.data.status,
                }))
            })
            .await
        })
    }
}

/// Asks the platform something, on a thread that may wait for the answer.
async fn ask<T: Send + 'static>(
    question: impl FnOnce() -> std::result::Result<T, PlatformError> + Send + 'static,
) -> Result<T> {
    let answer = spawn_blocking(question).await;
    Ok(answer.map_err(|_| AppError::Closed)??)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_not_repeated() -> std::result::Result<(), serde_json::Error> {
        let secret: Secret = serde_json::from_str("\"12345\"")?;
        assert_eq!(secret, Secret::new("12345"));
        assert_eq!(format!("{secret:?}"), "Secret");
        for wrong in ["12345", "[\"12345\"]", "{\"key\": \"12345\"}", "null"] {
            let error = serde_json::from_str::<Secret>(wrong).map_err(|error| error.to_string());
            assert!(
                error.is_err_and(|error| !error.contains("12345")),
                "{wrong}"
            );
        }
        Ok(())
    }
}
