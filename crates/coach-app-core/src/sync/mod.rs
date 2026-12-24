//! The connection to intervals.icu: what goes there, and how that stands. The account
//! is in `account`, what is different there in `differences`.
//!
//! - What waits is the queue of [`coach_sync::queue`]. A task of its own carries it
//!   out whenever something was added, when a time to try again has come, and while
//!   there is no connection every few minutes. Network calls never keep a command
//!   waiting.
//! - Rides go there when the rider says so, or always, as the setting has it. Planned
//!   sessions are mirrored whenever the calendar changes, once he has turned that on;
//!   what was noted before he turned it off again is not sent any more.
//! - What is different there is looked at before anything of the calendar is sent, and
//!   every hour. That only reads, and nothing here changes by it. A session that is
//!   different, or was deleted on one side, is not sent and not deleted before the rider
//!   has said so.
//! - Whatever waits and whatever is known of an account is kept under it ([`SyncQueue::key`])
//!   and never reaches another.
//! - The key is in a file of its own beside the database, which only this user can
//!   read. It is in no state, no log and no message.

mod account;
mod differences;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use coach_core::model::settings::{MIRROR_CALENDAR, UPLOAD_RIDES};
use coach_core::model::{EntityLink, Id, Ride, SyncState};
use coach_store::{Area, Reader};
use coach_sync::intervals_icu::{IntervalsIcu, NAME, activity_page};
use coach_sync::platform::PlatformError;
use coach_sync::queue::{Halt, RunReport, SyncQueue, SyncStatus};
use jiff::{ToSpan as _, Zoned};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::task::spawn_blocking;
use tokio::time::Instant;

use crate::app::{App, Core, lock};
use crate::error::{AppError, Result};
use crate::reply::{Reply, Watch};

pub use account::Secret;
pub(crate) use account::open;
use differences::Seen;
pub use differences::{
    DifferenceAction, DifferenceChoice, DifferenceKind, Settled, SyncDifference,
};

/// Changes that come one after the other are sent together.
const SETTLE: Duration = Duration::from_secs(1);
/// How often it is tried again without a connection, or with a server that is down.
const OFFLINE_RETRY: Duration = Duration::from_secs(300);
/// How often it is looked what is different there.
const LOOK_EVERY: Duration = Duration::from_secs(3600);
/// How far ahead the calendar is mirrored.
const MIRRORED_DAYS: i64 = 400;

/// The connection to intervals.icu.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SyncOverview {
    /// The account.
    pub account: AccountState,
    /// How that stands, in words: "Connected · in sync".
    pub account_text: String,
    /// How many differences there are, in words: "3 differences with intervals.icu". None
    /// if there are none.
    pub differences_text: Option<String>,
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
    /// What is different there, and what can be done about each. Nothing of it changes
    /// anything by itself.
    pub differences: Vec<SyncDifference>,
    /// When that was looked at last.
    pub compared_unix_ms: Option<i64>,
    /// Why it could not be looked at; none if it could, or was not tried.
    pub compare_problem: Option<String>,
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

#[derive(Clone)]
struct Client {
    platform: IntervalsIcu,
    queue: SyncQueue,
    /// Which connection it belongs to: see [`Sync::is_current`].
    epoch: u64,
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
    /// Counts the connections there have been.
    epoch: AtomicU64,
    progress: Mutex<Progress>,
    /// What was found there when it was looked at.
    seen: Mutex<Seen>,
    /// The calendar has changed since it was compared with what was sent.
    calendar_changed: AtomicBool,
    /// Whether the calendar is mirrored, as the setting was last seen.
    is_mirrored: AtomicBool,
    wake: Arc<Notify>,
}

impl Default for Sync {
    fn default() -> Self {
        Self {
            client: Mutex::default(),
            epoch: AtomicU64::default(),
            progress: Mutex::default(),
            seen: Mutex::default(),
            calendar_changed: AtomicBool::new(true),
            is_mirrored: AtomicBool::new(false),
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

    /// Takes note of the setting: turned on, the calendar goes there now and not with
    /// its next change.
    fn mirrors(&self, is_mirrored: bool) {
        if self.is_mirrored.swap(is_mirrored, Ordering::Relaxed) != is_mirrored {
            lock(&self.seen).forget_sessions();
            self.calendar_has_changed();
        }
    }

    /// Looks there again, soon.
    fn look_again(&self) {
        lock(&self.seen).is_out_of_date();
        self.calendar_has_changed();
    }

    /// Goes on with another account, or none.
    fn use_client(&self, client: Option<Client>) {
        let epoch = self.epoch.fetch_add(1, Ordering::Relaxed) + 1;
        *lock(&self.client) = client.map(|client| Client { epoch, ..client });
        *lock(&self.progress) = Progress::default();
        *lock(&self.seen) = Seen::default();
        self.calendar_has_changed();
    }

    fn client(&self) -> Option<Client> {
        lock(&self.client).clone()
    }

    /// Ends the exchange for good, before its next item if it is under way: the app
    /// closes, and another one may work with the same data.
    pub(crate) fn stop(&self) {
        *lock(&self.client) = None;
        self.wake.notify_one();
    }

    /// Whether this is still the connection. What was begun with an earlier one is to
    /// stop, and what it finds is of no use.
    fn is_current(&self, client: &Client) -> bool {
        lock(&self.client).as_ref().map(|now| now.epoch) == Some(client.epoch)
    }

    /// What the states of the account are stored under; none without one.
    pub(crate) fn key(&self) -> Option<String> {
        let client = lock(&self.client);
        client.as_ref().map(|client| client.queue.key().to_owned())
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

// ---- The background work -----------------------------------------------------------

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

/// Looks what is different there, if it is time to, and sends what waits. Returns when
/// to do it again, if not before something new comes.
async fn run(core: &Arc<Core>, client: Client) -> Option<Instant> {
    lock(&core.sync.progress).is_busy = true;
    show(core);
    let working = Arc::clone(core);
    let is_due = lock(&core.sync.seen).is_due(Instant::now(), LOOK_EVERY);
    let used = client.clone();
    let result = spawn_blocking(move || exchange(&working, &used, is_due)).await;
    if !core.sync.is_current(&client) {
        // The next one has been told to begin.
        return None;
    }
    let report = match result {
        Ok(Ok(report)) => report,
        Ok(Err(error)) => {
            core.notice(format!("Nothing could be sent to intervals.icu: {error}"));
            RunReport::default()
        }
        Err(_) => RunReport::default(),
    };
    let wait_for = |next: jiff::Timestamp| {
        let wait = next.duration_since(core.now().timestamp());
        Duration::try_from(wait).unwrap_or(SETTLE).max(SETTLE)
    };
    let next = match report.halt {
        // Only the rider can do something about it.
        Some(Halt::Unauthorised) => None,
        Some(Halt::Offline | Halt::ServerDown) => Some(OFFLINE_RETRY),
        Some(Halt::RateLimited) => Some(report.next.map_or(OFFLINE_RETRY, wait_for)),
        None => Some(report.next.map_or(LOOK_EVERY, wait_for).min(LOOK_EVERY)),
    };
    *lock(&core.sync.progress) = Progress {
        is_busy: false,
        halt: report.halt,
    };
    show(core);
    next.map(|wait| Instant::now() + wait)
}

/// Everything that talks to the platform by itself, on a thread that may wait.
fn exchange(core: &Core, client: &Client, is_due: bool) -> Result<RunReport> {
    let mirrors = core.store.read(|reader| reader.setting(&MIRROR_CALENDAR))?;
    let today = core.today();
    let (first, last) = (today, today.saturating_add(MIRRORED_DAYS.days()));
    let has_changed = core.sync.calendar_changed.swap(false, Ordering::Relaxed);
    let mut problem = is_due
        .then(|| differences::look(core, client))
        .and_then(std::result::Result::err);
    // Nothing of the calendar goes there before it is known what is different.
    let mut is_compared = false;
    if mirrors && (is_due || has_changed || client.queue.has_waiting_sessions()?) {
        match differences::compare(core, client, first, last) {
            Ok(found) => {
                client.queue.send_calendar_but(first, last, &found)?;
                is_compared = true;
            }
            Err(error) => {
                core.sync.calendar_changed.store(true, Ordering::Relaxed);
                problem = Some(error);
            }
        }
    }
    let is_wanted = |entity| {
        let is_session = matches!(entity, EntityLink::Session(_));
        let is_mirrored = is_compared && core.sync.is_mirrored.load(Ordering::Relaxed);
        core.sync.is_current(client) && (!is_session || is_mirrored)
    };
    let mut report = client.queue.run_only(is_wanted)?;
    if report.held > 0 {
        // Changed there since: compared again, it is a difference.
        core.sync.calendar_has_changed();
    }
    report.halt = report.halt.or_else(|| halt(&problem?));
    Ok(report)
}

/// Whether there is no use in going on after this.
fn halt(error: &PlatformError) -> Option<Halt> {
    match error {
        PlatformError::Offline(_) => Some(Halt::Offline),
        PlatformError::Unauthorised => Some(Halt::Unauthorised),
        PlatformError::RateLimited { .. } => Some(Halt::RateLimited),
        PlatformError::NoAnswer(_) | PlatformError::ServerFault(_) => Some(Halt::ServerDown),
        PlatformError::NotFound
        | PlatformError::Refused(_)
        | PlatformError::NotUnderstood(_)
        | PlatformError::NotSupported(_) => None,
    }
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

/// The page of a ride there; none before it is there.
pub(crate) fn page_of(state: &SyncState) -> Option<String> {
    state.last_sync?;
    activity_page(state.remote_id.as_deref()?)
}

/// A thing that a platform has never heard of.
pub(crate) fn new_state(platform: &str, entity: EntityLink) -> SyncState {
    SyncState {
        target: platform.to_owned(),
        entity,
        remote_id: None,
        content_hash: None,
        last_sync: None,
        pending: None,
        last_error: None,
    }
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<SyncOverview> {
    let mirrors = reader.setting(&MIRROR_CALENDAR)?;
    core.sync.mirrors(mirrors);
    let progress = lock(&core.sync.progress).clone();
    let seen = lock(&core.sync.seen).clone();
    let account = match (core.sync.is_connected(), &progress.halt) {
        (false, _) => AccountState::NotConnected,
        (true, Some(Halt::Unauthorised)) => AccountState::KeyRefused,
        (true, _) => AccountState::Connected,
    };
    let key = core.sync.key();
    let mut states: Vec<SyncState> = reader
        .all::<SyncState>()?
        .into_iter()
        .map(|record| record.data)
        .filter(|state| Some(&state.target) == key.as_ref())
        .collect();
    states.sort_by_key(|state| state.pending.as_ref().map(|pending| pending.since));
    // What was noted of a calendar that is not mirrored any more is not sent.
    let is_wanted = |entity| mirrors || !matches!(entity, EntityLink::Session(_));
    let waiting: Vec<_> = states
        .iter()
        .filter(|state| state.pending.is_some() && is_wanted(state.entity))
        .collect();
    let is_refused = |state: &&SyncState| state.pending.is_none() && state.last_error.is_some();
    let last = states.iter().filter_map(|state| state.last_sync).max();
    let now = core.now();
    let count = u32::try_from(waiting.len()).unwrap_or(u32::MAX);
    let refused = states.iter().filter(is_refused).count();
    let refused = u32::try_from(refused).unwrap_or(u32::MAX);
    let status = match (account, &progress.halt) {
        (AccountState::NotConnected, _) => "not connected".to_owned(),
        (AccountState::KeyRefused, _) => "the key is no longer accepted".to_owned(),
        _ if progress.is_busy && count > 0 => format!("sending {count}"),
        (_, Some(Halt::Offline)) if count == 0 => "no connection".to_owned(),
        _ if count == 0 && seen.session_problem.is_some() => "could not be compared".to_owned(),
        _ if count == 0 && refused > 0 => format!("{refused} refused"),
        _ if count == 0 => "in sync".to_owned(),
        (_, Some(Halt::Offline)) => format!("{count} waiting for a connection"),
        _ => format!("{count} waiting"),
    };
    let differences = differences::list(core, reader, &seen)?;
    Ok(SyncOverview {
        account,
        account_text: match account {
            AccountState::NotConnected => "Not connected".to_owned(),
            AccountState::KeyRefused => "The key is no longer accepted".to_owned(),
            AccountState::Connected => format!("Connected · {status}"),
        },
        differences_text: match differences.len() {
            0 => None,
            1 => Some(format!("1 difference with {NAME}")),
            count => Some(format!("{count} differences with {NAME}")),
        },
        differences,
        compared_unix_ms: seen.compared_at.map(|at| at.as_millisecond()),
        compare_problem: seen.session_problem.or(seen.problem),
        is_busy: progress.is_busy,
        waiting: count,
        refused,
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
    let Some(key) = core.sync.key() else {
        return Ok(false);
    };
    let is_open = reader.sync_state(&key, EntityLink::Ride(ride))?.is_none();
    Ok(is_open && reader.setting(&UPLOAD_RIDES)? == "ask")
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

    /// Looks now what is different there, and sends what waits.
    pub fn sync_now(&self) -> Reply<()> {
        self.submit(|core| {
            if !core.sync.is_connected() {
                return Err(NO_ACCOUNT);
            }
            core.sync.look_again();
            Ok(())
        })
    }

    /// The rider's answer to "send to intervals.icu?", for one ride.
    pub fn answer_upload(&self, id: Id<Ride>, send: bool) -> Reply<()> {
        self.submit(move |core| {
            let client = core.sync.client().ok_or(NO_ACCOUNT)?;
            if send {
                client.queue.send_ride(id)?;
                core.sync.wake.notify_one();
                return Ok(());
            }
            let (entity, key) = (EntityLink::Ride(id), client.queue.key());
            core.store.write(|writer| {
                writer.get(id)?;
                let known = writer.sync_state(key, entity)?.map(|known| known.data);
                // What is there already is not taken back: the rider does that there.
                let state = SyncState {
                    pending: None,
                    ..known.unwrap_or_else(|| new_state(key, entity))
                };
                writer.set_sync_state(state)
            })?;
            Ok(())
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
