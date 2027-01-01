//! The connection to intervals.icu: what goes there, and how that stands. The account
//! is in `account`, what is different there in `differences`.
//!
//! - What waits is the queue of [`coach_sync::queue`]. A task of its own carries it
//!   out whenever something was added, when a time to try again has come, and while
//!   there is no connection every few minutes. Network calls never keep a command
//!   waiting.
//! - Whoever connects an account is asked whether his planned sessions go there
//!   ([`SyncOverview::question`]). Before he has answered, nothing is sent by itself.
//! - Then rides go there always, or when he says so, as the setting has it. Planned
//!   sessions are mirrored whenever the calendar changes, if he wanted that; what was noted
//!   before he turned it off again is not sent any more. Both hold for the account he said
//!   it of (`account`), and are looked up again when something is sent.
//! - What the rider says of a ride follows it: with the ride when it is sent or found
//!   there, and whenever he says it later. What the platform has otherwise stays
//!   ([`coach_sync::queue::AnnotationStatus`]).
//! - A ride that is there already, however it came there, is neither asked about nor sent:
//!   that is noted whenever it is looked there, and looked at once more right before one is
//!   sent.
//! - What is different there is looked at before anything of the calendar is sent, and
//!   every hour. That only reads, and nothing here changes by it. A session that was
//!   changed or deleted there is not sent and not deleted before the rider has said so;
//!   one that is there as it was, and was deleted here, is deleted there.
//! - Whatever waits and whatever is known of an account is kept under it ([`SyncQueue::key`])
//!   and never reaches another.
//! - The key is in a file of its own beside the database, which only this user can
//!   read. It is in no state, no log and no message.

mod account;
mod differences;
mod settle;

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::time::Duration;

use coach_core::model::settings::{MIRROR_CALENDAR, SettingValue};
use coach_core::model::{
    EntityLink, Id, ProblemKind, Record, Ride, RideAnnotations, SyncProblem, SyncState, feel_word,
};
use coach_store::imports::ImportNote;
use coach_store::{Area, Reader};
use coach_sync::intervals_icu::{IntervalsIcu, NAME, activity_page};
use coach_sync::platform::PlatformError;
use coach_sync::queue::{AnnotationStatus, Halt, RunReport, SyncQueue, SyncStatus};
use jiff::civil::Date;
use jiff::{ToSpan as _, Zoned};
use serde::{Deserialize, Serialize};
use tokio::sync::Notify;
use tokio::task::{JoinError, spawn_blocking};
use tokio::time::Instant;

use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::reply::{Reply, Watch};
use crate::service_state;

use account::Wishes;
pub(crate) use account::{is_of_account, open, set_wish, wish, wish_unavailable};
pub use coach_sync::secret::Secret;
pub use differences::{
    DifferenceAction, DifferenceEffect, DifferenceKind, DifferenceSide, SyncDifference,
};
use differences::{NotCompared, Seen};
use settle::Choices;
pub use settle::{DifferenceAnswer, DifferenceResult, DifferencesFoot};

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
    /// How that stands, in words: "Connected · in sync". While differences wait, which
    /// `differences_text` tells, only "Connected", and how many were refused if any.
    pub account_text: String,
    /// How many differences there are, in words: "3 differences with intervals.icu". None
    /// if there are none.
    pub differences_text: Option<String>,
    /// Something is being sent now.
    pub is_busy: bool,
    /// How many things wait to be sent.
    pub waiting: u32,
    /// How many it has refused, of those that have no row among the differences, and of
    /// those whose replacement it refused, which have one.
    pub refused: u32,
    /// Why what waits has not been sent; none if it was not tried, or nothing waits.
    pub problem: Option<String>,
    /// The same.
    pub problem_text: Option<String>,
    /// All of it in a few words, for the status bar: "in sync", or "7 to settle" while
    /// differences wait.
    pub state_text: String,
    /// When something was sent last.
    pub last_sent_unix_ms: Option<i64>,
    /// That in words: "today 18:42".
    pub last_sent_text: Option<String>,
    /// When it was looked last what is different there, in words.
    pub compared_text: Option<String>,
    /// Why that could not be looked at; none if it could, or was not tried.
    pub compare_problem_text: Option<String>,
    /// How many planned sessions would be sent at once if the calendar were mirrored now;
    /// none if it is, or without an account.
    pub would_mirror: Option<u32>,
    /// To be asked as soon as an account is connected, and until it is answered: whether
    /// the calendar goes there. The answer is the setting `sync.calendar`.
    pub question: Option<MirrorQuestion>,
    /// When something was sent last.
    pub last_sync_unix_ms: Option<i64>,
    /// That in words: "today 18:42".
    pub last_sync: Option<String>,
    /// All of it in a few words, for the status bar: "in sync".
    pub status: String,
    /// What is different there and waits for the rider, and what can be done about each.
    /// Nothing of it changes anything by itself.
    pub differences: Vec<SyncDifference>,
    /// Reads the rider's figures there once and proposes those that differ; none without an
    /// account.
    pub take_profile: Option<Offer>,
    /// What is there that cannot be read, and so cannot be answered; none if nothing is.
    pub held_back_text: Option<String>,
    /// How many it has refused, as a sentence; none if none.
    pub refused_text: Option<String>,
    /// What settling would do, and the button that does it.
    pub foot: DifferencesFoot,
    /// What to say of a difference that was shown and is gone without his answer.
    pub gone_text: String,
    /// When that was looked at last.
    pub compared_unix_ms: Option<i64>,
    /// Why it could not be looked at; none if it could, or was not tried.
    pub compare_problem: Option<String>,
}

/// Whether planned sessions go to an account that was just connected.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MirrorQuestion {
    /// The question, with what a yes does at once.
    pub text: String,
    /// The answer that turns it on, for a button.
    pub yes: String,
    /// The answer that leaves it off; the one to preselect.
    pub no: String,
    /// What becomes of rides, whatever he answers.
    pub rides: String,
    /// The answers. The one that leaves it off is advised.
    pub offers: Vec<Offer>,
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

/// How the exchange stands.
#[derive(Debug, Clone, Default)]
struct Progress {
    is_busy: bool,
    /// Why nothing goes there for now: see [`service_state`].
    hindrance: Option<SyncProblem>,
}

/// The app's side of the connection.
pub(crate) struct Sync {
    client: Mutex<Option<Client>>,
    /// Counts the connections there have been.
    epoch: AtomicU64,
    progress: Mutex<Progress>,
    /// What was found there when it was looked at.
    seen: Mutex<Seen>,
    /// What the rider has chosen to do about the differences.
    choices: Mutex<Choices>,
    /// The calendar is to be compared with what was sent.
    calendar_changed: AtomicBool,
    /// How often there was something here that may have to be sent.
    changes: AtomicU64,
    /// The same as far as a comparison has ended that began after it. Until the two are
    /// equal, what goes there for a change is not noted, and nothing is said to be in sync.
    compared: AtomicU64,
    /// What the rider wants sent to the account.
    wishes: Mutex<Wishes>,
    /// The rider's figures there are being read, at his press.
    pulling_profile: AtomicBool,
    wake: Arc<Notify>,
}

impl Default for Sync {
    fn default() -> Self {
        Self {
            client: Mutex::default(),
            epoch: AtomicU64::default(),
            progress: Mutex::default(),
            seen: Mutex::default(),
            choices: Mutex::default(),
            calendar_changed: AtomicBool::new(true),
            changes: AtomicU64::new(1),
            compared: AtomicU64::default(),
            wishes: Mutex::default(),
            pulling_profile: AtomicBool::default(),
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
        self.changes.fetch_add(1, Ordering::Relaxed);
        self.compare_soon();
    }

    fn compare_soon(&self) {
        self.calendar_changed.store(true, Ordering::Relaxed);
        self.wake.notify_one();
    }

    /// Whether a change here has not been held against what is there yet.
    fn is_uncompared(&self) -> bool {
        self.compared.load(Ordering::Relaxed) != self.changes.load(Ordering::Relaxed)
    }

    /// What the rider wants sent to the account.
    fn wishes(&self) -> Wishes {
        lock(&self.wishes).clone()
    }

    /// Goes by other wishes. Turned on, the calendar goes there now and not with its next
    /// change.
    fn use_wishes(&self, wishes: Wishes) {
        let before = std::mem::replace(&mut *lock(&self.wishes), wishes);
        if before.mirrors() != lock(&self.wishes).mirrors() {
            lock(&self.seen).forget_sessions();
            self.calendar_has_changed();
        }
    }

    /// Looks there again, soon.
    fn look_again(&self) {
        lock(&self.seen).is_out_of_date();
        self.compare_soon();
    }

    /// Goes on with another account, or none.
    fn use_client(&self, client: Option<Client>, wishes: Wishes) {
        *lock(&self.wishes) = wishes;
        let epoch = self.epoch.fetch_add(1, Ordering::Relaxed) + 1;
        *lock(&self.client) = client.map(|client| Client { epoch, ..client });
        *lock(&self.progress) = Progress::default();
        *lock(&self.seen) = Seen::default();
        lock(&self.choices).forget();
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

    /// Why nothing goes to the account for now; none if nothing is in the way. All that is
    /// said of it is read from here.
    fn hindrance(&self) -> Option<SyncProblem> {
        lock(&self.progress).hindrance.clone()
    }

    /// Whether the rider has said that rides never go to the account.
    pub(crate) fn never_sends_rides(&self) -> bool {
        !self.wishes().asks_about_rides()
    }

    /// Whether the calendar goes to an account.
    pub(crate) fn mirrors(&self) -> bool {
        self.is_connected() && self.wishes().mirrors()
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
    let (report, notice) = report_of("intervals.icu", result, ToString::to_string);
    if let Some(notice) = notice {
        core.notice(notice);
    }
    log_unnoted(core, &report);
    let wait_for = |next: jiff::Timestamp| {
        let wait = next.duration_since(core.now().timestamp());
        Duration::try_from(wait).unwrap_or(SETTLE).max(SETTLE)
    };
    let next = match report.halt {
        // Only the rider can do something about it.
        Some(Halt::Unauthorised) => None,
        Some(Halt::Offline | Halt::ServerDown | Halt::Suspended) => Some(OFFLINE_RETRY),
        Some(Halt::RateLimited) => Some(report.next.map_or(OFFLINE_RETRY, wait_for)),
        None => Some(report.next.map_or(LOOK_EVERY, wait_for).min(LOOK_EVERY)),
    };
    {
        let mut progress = lock(&core.sync.progress);
        progress.is_busy = false;
        progress.hindrance = service_state::after(progress.hindrance.take(), &report);
    }
    show(core);
    next.map(|wait| Instant::now() + wait)
}

/// What a run that sends came to, and what the rider is told if it did not get to its end.
pub(crate) fn report_of<E>(
    to: &str,
    run: std::result::Result<std::result::Result<RunReport, E>, JoinError>,
    why: impl FnOnce(&E) -> String,
) -> (RunReport, Option<String>) {
    let why = match run {
        Ok(Ok(report)) => return (report, None),
        Ok(Err(error)) => why(&error),
        // The panic itself has said where it happened.
        Err(_) => "Something went wrong in the app.".to_owned(),
    };
    let said = format!("Nothing could be sent to {to}. {why}");
    (RunReport::default(), Some(said))
}

/// Says in the log which sent rides could not be noted in their own files.
pub(crate) fn log_unnoted(core: &Core, report: &RunReport) {
    for ride in &report.unnoted {
        (core.options.log)(&format!(
            "sent, but not noted in the ride's own files: {ride}"
        ));
    }
}

/// Everything that talks to the platform by itself, on a thread that may wait.
fn exchange(core: &Core, client: &Client, is_due: bool) -> Result<RunReport> {
    let mirrors = core.sync.wishes().mirrors();
    let (first, last) = mirrored_days(core);
    // Read before the flag: what changes from here on is not covered by this comparison.
    let changes = core.sync.changes.load(Ordering::Relaxed);
    let has_changed = core.sync.calendar_changed.swap(false, Ordering::Relaxed);
    let mut is_answered = false;
    let mut problem = if is_due {
        let problem = differences::look(core, client).inspect_err(|_| {
            core.sync.calendar_changed.store(true, Ordering::Relaxed);
        })?;
        is_answered = problem.is_none();
        problem
    } else {
        None
    };
    // Nothing of the calendar goes there before it is known what is different.
    let mut is_compared = false;
    if mirrors && (is_due || has_changed || client.queue.has_waiting_sessions()?) {
        match differences::compare(core, client, first, last) {
            Ok(()) => {
                is_compared = true;
                is_answered = true;
                core.sync.compared.store(changes, Ordering::Relaxed);
            }
            Err(error) => {
                core.sync.calendar_changed.store(true, Ordering::Relaxed);
                if let NotCompared::Platform(error) = error {
                    problem = Some(error);
                }
            }
        }
    }
    // Asked again before each item: he may have changed his mind, or the account.
    let is_wanted = |entity| {
        let wishes = core.sync.wishes();
        let is_wished = match entity {
            EntityLink::Session(_) => is_compared && wishes.mirrors(),
            // One that is there waits to be told what he says of it.
            EntityLink::Ride(id) => match client.queue.status(entity) {
                Ok(SyncStatus::Done { .. }) => true,
                Ok(SyncStatus::Found) => wishes.tells_of_found(),
                _ => wishes.sends_rides() || !wishes.by_rule.contains(&id),
            },
            _ => true,
        };
        core.sync.is_current(client) && is_wished
    };
    let mut report = client.queue.run_only(is_wanted)?;
    if report.held > 0 || report.refused > 0 {
        // Changed there since, or refused: compared again, it is a difference.
        core.sync.calendar_has_changed();
    }
    report.is_answered |= is_answered;
    if report.halt.is_none()
        && let Some(problem) = problem
    {
        report.halt = halt(&problem);
        report.halted_by = report.halt.as_ref().map(|_| SyncProblem::from(&problem));
    }
    Ok(report)
}

/// Whether there is no use in going on after this.
fn halt(error: &PlatformError) -> Option<Halt> {
    match error {
        PlatformError::Offline(_) => Some(Halt::Offline),
        PlatformError::Unauthorised => Some(Halt::Unauthorised),
        PlatformError::RateLimited { .. } => Some(Halt::RateLimited),
        PlatformError::Suspended => Some(Halt::Suspended),
        PlatformError::NoAnswer(_) | PlatformError::ServerFault(_) => Some(Halt::ServerDown),
        PlatformError::NotFound
        | PlatformError::Refused(_)
        | PlatformError::NotUnderstood(_)
        | PlatformError::NotSupported(_)
        | PlatformError::UnwritableWorkout(_) => None,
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

/// How a ride stands with the account, as it is shown; none without an account, or if nothing
/// is known of it there.
pub(crate) fn state_of(
    core: &Core,
    reader: &Reader<'_>,
    ride: Id<Ride>,
) -> std::result::Result<Option<SyncState>, coach_store::Error> {
    let Some(key) = core.sync.key() else {
        return Ok(None);
    };
    let state = reader.sync_state(&key, EntityLink::Ride(ride))?;
    let (hindrance, now) = (core.sync.hindrance(), core.now().timestamp());
    Ok(state.map(|state| service_state::as_shown(state.data, hindrance.as_ref(), now)))
}

/// Where a ride stands with intervals.icu, in words; none if there is nothing to say.
pub(crate) fn upload_text(status: &SyncStatus, now: &Zoned) -> Option<String> {
    Some(match status {
        SyncStatus::NotSent => return None,
        SyncStatus::Done { at } => format!("Uploaded to {NAME} · {}", moment(*at, now)),
        // Not when: only that it is there is known.
        SyncStatus::Found => format!("Already on {NAME}"),
        SyncStatus::Waiting { problem: None, .. } => format!("Waiting to be sent to {NAME}"),
        SyncStatus::Waiting {
            problem: Some(problem),
            ..
        } => match problem.kind {
            ProblemKind::Offline => "Offline: the ride is sent later".to_owned(),
            // Not tried again by itself: the rider has to do something about it.
            ProblemKind::Unauthorised => {
                format!("Waiting to be sent to {NAME}: the key is no longer accepted")
            }
            _ => format!(
                "Waiting to be sent to {NAME}, tried again later: {}",
                plain::attempt(problem)
            ),
        },
        SyncStatus::Refused { reason } => {
            let by = match reason.kind {
                ProblemKind::Unsendable => "to",
                _ => "by",
            };
            format!(
                "{} {by} {NAME}: {}",
                plain::given_up(reason),
                plain::attempt(reason)
            )
        }
    })
}

/// Where what the rider says of a ride stands, as it is shown: nothing of one that was
/// found there while the rider's word keeps it from going.
pub(crate) fn annotation_status(
    core: &Core,
    state: Option<&SyncState>,
    annotations: &RideAnnotations,
) -> AnnotationStatus {
    let status = AnnotationStatus::of(state, annotations);
    let is_held_back =
        matches!(SyncStatus::of(state), SyncStatus::Found) && !core.sync.wishes().tells_of_found();
    match status {
        AnnotationStatus::Waiting { .. } if is_held_back => AnnotationStatus::Nothing,
        status => status,
    }
}

/// That in words; none if there is nothing to say.
pub(crate) fn annotation_text(status: &AnnotationStatus) -> Option<String> {
    Some(match status {
        AnnotationStatus::Nothing => return None,
        AnnotationStatus::Waiting { problem: None } => {
            format!("Your notes are waiting to go to {NAME}")
        }
        AnnotationStatus::Waiting {
            problem: Some(problem),
        } => format!(
            "Your notes are waiting to go to {NAME}: {}",
            plain::attempt(problem)
        ),
        AnnotationStatus::Told(there) => {
            let felt = there.feel.is_some() || there.exertion.is_some();
            match (felt, there.description.is_some()) {
                (true, true) => format!("How it felt and your note are on {NAME}"),
                (false, true) => format!("Your note is on {NAME}"),
                _ => format!("How it felt is on {NAME}"),
            }
        }
        AnnotationStatus::Kept(theirs) => {
            let feel = theirs.feel.map(|feel| match feel_word(feel) {
                Some(word) => format!("feel ({word})"),
                None => "feel".to_owned(),
            });
            let effort = theirs.exertion.map(|rpe| format!("effort ({rpe} of 10)"));
            let note = theirs
                .description
                .as_ref()
                .map(|_| "description".to_owned());
            let other: Vec<String> = [feel, effort, note].into_iter().flatten().collect();
            let listed = match other.split_last() {
                Some((last, rest)) if !rest.is_empty() => {
                    format!("{} and {last}", rest.join(", "))
                }
                _ => other.join(""),
            };
            format!("{NAME} has another {listed} for this ride, kept there")
        }
        AnnotationStatus::Refused { reason } => {
            let reason = plain::attempt(reason);
            format!("What you say of this ride was not taken by {NAME}: {reason}")
        }
    })
}

/// The page of a ride there; none before it is there.
pub(crate) fn page_of(state: &SyncState) -> Option<String> {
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
        told: None,
        pending: None,
        upload: None,
        last_error: None,
    }
}

/// What an attempt met, as a sentence of its own.
fn said(problem: &SyncProblem) -> String {
    plain::sentence(&plain::attempt(problem))
}

/// Whether something was given up. What was of what is said of a ride is noted with it.
fn is_refused(state: &SyncState) -> bool {
    let was_told = state
        .told
        .as_ref()
        .is_some_and(|told| told.refused.is_some());
    state.pending.is_none() && (state.last_error.is_some() || was_told)
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<SyncOverview> {
    let wishes = core.sync.wishes();
    let mirrors = wishes.mirrors();
    let progress = lock(&core.sync.progress).clone();
    let seen = lock(&core.sync.seen).clone();
    let hindrance = progress.hindrance.as_ref().map(|problem| problem.kind);
    let account = match (core.sync.is_connected(), hindrance) {
        (false, _) => AccountState::NotConnected,
        (true, Some(ProblemKind::Unauthorised)) => AccountState::KeyRefused,
        (true, _) => AccountState::Connected,
    };
    let key = core.sync.key();
    let records = match &key {
        Some(key) => reader.sync_states_for(key)?,
        None => Vec::new(),
    };
    let last = records
        .iter()
        .filter_map(|record| record.data.last_sync)
        .max();
    let mut states = Vec::with_capacity(records.len());
    for state in records.into_iter().map(|record| record.data) {
        // What is known of a ride that was deleted here is kept so that no comparison offers
        // it back. Nothing of it waits, and nothing was refused.
        let is_deleted = matches!(state.entity, EntityLink::Ride(_))
            && (state.pending.is_some() || is_refused(&state))
            && !reader.exists(&state.entity)?;
        if !is_deleted {
            states.push(state);
        }
    }
    states.sort_by_key(|state| state.pending.as_ref().map(|pending| pending.since));
    // What was noted of a calendar that is not mirrored any more is not sent.
    let is_wanted = |state: &SyncState| {
        let is_held_back =
            matches!(SyncStatus::of(Some(state)), SyncStatus::Found) && !wishes.tells_of_found();
        (mirrors || !matches!(state.entity, EntityLink::Session(_))) && !is_held_back
    };
    let waiting: Vec<_> = states
        .iter()
        .filter(|state| state.pending.is_some() && is_wanted(state))
        .collect();
    let now = core.now();
    let count = u32::try_from(waiting.len()).unwrap_or(u32::MAX);
    let mut differences = differences::list(core, reader, &seen)?;
    let all_deleted = differences::still_deleted(reader, &seen.sessions)?.len();
    let mut foot = settle::show(core, &mut differences, all_deleted);
    // One that has a row is told there, where it can be answered.
    let rows = differences::with_a_row(&differences, &seen);
    let has_no_row = |state: &&SyncState| match state.entity {
        EntityLink::Session(id) => !rows.contains(&id),
        _ => true,
    };
    // What the service was never handed it has not refused.
    let was_handed = |state: &&SyncState| {
        let why = state.last_error.as_ref();
        why.is_none_or(|why| why.kind != ProblemKind::Unsendable)
    };
    let refused = states
        .iter()
        .filter(|state| is_refused(state))
        .filter(was_handed)
        .filter(has_no_row)
        .count();
    let refused = u32::try_from(refused).unwrap_or(u32::MAX);
    let refused_text = (refused > 0).then(|| format!("{refused} refused by {NAME}."));
    // With nothing to answer, that is not all there is to say.
    if let Some(text) = refused_text.as_ref().filter(|_| differences.is_empty()) {
        foot.line.clone_from(text);
    }
    let held_back_text = differences::held_back(core, reader, &seen)?;
    let status = match (account, hindrance) {
        (AccountState::NotConnected, _) => "not connected".to_owned(),
        (AccountState::KeyRefused, _) => "the key is no longer accepted".to_owned(),
        _ if !differences.is_empty() => format!("{} to settle", differences.len()),
        _ if progress.is_busy && count > 0 => format!("sending {count}"),
        (_, Some(ProblemKind::Offline)) if count == 0 => "no connection".to_owned(),
        _ if count == 0 && seen.session_problem.is_some() => "could not be compared".to_owned(),
        _ if count == 0 && refused > 0 => format!("{refused} refused"),
        // Changed here since it was compared: what goes there for it is not noted yet.
        _ if count == 0 && mirrors && core.sync.is_uncompared() => "sending".to_owned(),
        _ if count == 0 => "in sync".to_owned(),
        (_, Some(ProblemKind::Offline)) => format!("{count} waiting for a connection"),
        _ => format!("{count} waiting"),
    };
    let in_words = |at: jiff::Timestamp| {
        let text = moment(at, &now);
        if text.contains(' ') {
            text
        } else {
            format!("today {text}")
        }
    };
    let compare_problem = seen.session_problem.or(seen.problem);
    let problem = service_state::why_all_wait(
        waiting.iter().copied(),
        progress.hindrance.as_ref(),
        now.timestamp(),
    );
    Ok(SyncOverview {
        problem_text: problem.as_ref().map(said),
        state_text: status.clone(),
        last_sent_unix_ms: last.map(|at| at.as_millisecond()),
        last_sent_text: last.map(in_words),
        compared_text: seen.compared_at.map(in_words),
        compare_problem_text: compare_problem.as_ref().map(said),
        account,
        account_text: match account {
            AccountState::NotConnected => "Not connected".to_owned(),
            AccountState::KeyRefused => "The key is no longer accepted".to_owned(),
            // What waits for him is told beside it; what was refused is told nowhere else.
            AccountState::Connected if !differences.is_empty() && refused > 0 => {
                format!("Connected · {refused} refused")
            }
            AccountState::Connected if !differences.is_empty() => "Connected".to_owned(),
            AccountState::Connected => format!("Connected · {status}"),
        },
        differences_text: match differences.len() {
            0 => None,
            1 => Some(format!("1 difference with {NAME}")),
            count => Some(format!("{count} differences with {NAME}")),
        },
        differences,
        take_profile: (account != AccountState::NotConnected).then(|| take_profile(core)),
        held_back_text,
        refused_text,
        foot,
        gone_text: settle::GONE_TEXT.to_owned(),
        compared_unix_ms: seen.compared_at.map(|at| at.as_millisecond()),
        compare_problem: compare_problem.as_ref().map(plain::attempt),
        is_busy: progress.is_busy,
        waiting: count,
        refused,
        would_mirror: would_mirror(core, reader)?.map(|(sent, _)| sent),
        question: question(core, reader)?,
        problem: problem.as_ref().map(plain::attempt),
        last_sync_unix_ms: last.map(|at| at.as_millisecond()),
        last_sync: last.map(in_words),
        status,
    })
}

/// The press that reads the figures there, or says that they are being read.
fn take_profile(core: &Core) -> Offer {
    let is_reading = core.sync.pulling_profile.load(Ordering::Relaxed);
    let label = if is_reading {
        format!("Reading {NAME}…")
    } else {
        format!("Take from {NAME}")
    };
    Offer::new(Action::TakeProfile, label, Command::PullProfile)
        .unless(is_reading.then_some("Being read now."))
}

/// How many planned sessions would be sent at once if the calendar were mirrored now, and
/// how many that were deleted here since may be deleted there.
fn would_mirror(core: &Core, reader: &Reader<'_>) -> Result<Option<(u32, u32)>> {
    let is_off = !core.sync.wishes().mirrors();
    let Some(client) = core.sync.client().filter(|_| is_off) else {
        return Ok(None);
    };
    let (first, last) = mirrored_days(core);
    let count = |count: usize| u32::try_from(count).unwrap_or(u32::MAX);
    let sent = client.queue.count_calendar(reader, first, last)?;
    let deleted = client.queue.count_deleted(reader)?;
    Ok(Some((count(sent), count(deleted))))
}

/// What to ask before the calendar is mirrored: what that does now, and from now on. None
/// if it is mirrored, or without an account.
pub(crate) fn confirm_mirror(core: &Core, reader: &Reader<'_>) -> Result<Option<String>> {
    let Some((sent, deleted)) = would_mirror(core, reader)? else {
        return Ok(None);
    };
    // Of those moved into the past only the platform knows whether they are sent.
    let moved_back = match core.sync.client() {
        Some(client) => client.queue.count_moved_back(reader, core.today())?,
        None => 0,
    };
    let up_to = if moved_back > 0 { "up to " } else { "" };
    let now = match sent {
        0 => format!("Send planned sessions to {NAME}? None are new yet"),
        1 => format!("Send {up_to}1 planned session to your {NAME} calendar now"),
        sent => format!("Send {up_to}{sent} planned sessions to your {NAME} calendar now"),
    };
    let after = "every change from now on";
    let mut text = if sent == 0 {
        format!("{now}; {after} is sent.")
    } else {
        format!("{now}, and {after}?")
    };
    text.push_str(" Deleting here deletes there too, unless changed there");
    text.push_str(&match deleted {
        0 => ".".to_owned(),
        1 => ": including the one already deleted.".to_owned(),
        deleted => format!(": including the {deleted} already deleted."),
    });
    Ok(Some(text))
}

/// What the rider is still to be asked about the account.
fn question(core: &Core, reader: &Reader<'_>) -> Result<Option<MirrorQuestion>> {
    let wishes = core.sync.wishes();
    let text = confirm_mirror(core, reader)?.filter(|_| wishes.is_mirror_open());
    let rides = if !wishes.asks_about_rides() {
        "Your rides stay here (see Settings)."
    } else if wishes.has_rule_for_rides() && !wishes.sends_rides() {
        "You are asked about each ride (see Settings)."
    } else {
        "After you answer, rides are sent automatically. Change this in Settings."
    };
    let answer = |action, label: &str, mirrors: bool| {
        let key = MIRROR_CALENDAR.spec.key.to_owned();
        let value = SettingValue::Bool(mirrors);
        Offer::new(action, label, Command::SetSetting { key, value })
    };
    Ok(text.map(|text| MirrorQuestion {
        text,
        offers: vec![
            answer(Action::Yes, "Send them", true),
            Offer {
                is_advised: true,
                ..answer(Action::No, "Not the sessions", false)
            },
        ],
        yes: "Send them".to_owned(),
        no: "Not the sessions".to_owned(),
        rides: rides.to_owned(),
    }))
}

/// The days whose sessions are mirrored.
fn mirrored_days(core: &Core) -> (Date, Date) {
    let today = core.today();
    (today, today.saturating_add(MIRRORED_DAYS.days()))
}

// ---- Rides ------------------------------------------------------------------------

/// Whether the rider is to be asked about a ride: an account is connected, he has not
/// answered, and the ride did not go by itself. It did not if it is from before the
/// account. One that came from there is never asked about.
pub(crate) fn asks(core: &Core, reader: &Reader<'_>, ride: &Record<Ride>) -> Result<bool> {
    let Some(key) = core.sync.key() else {
        return Ok(false);
    };
    let is_open = reader
        .sync_state(&key, EntityLink::Ride(ride.id))?
        .is_none();
    Ok(is_open && core.sync.wishes().asks_about_rides() && !came_from_there(core, &ride.data))
}

/// Whether a ride was imported from intervals.icu, with an account or without.
pub(crate) fn came_from_there(core: &Core, ride: &Ride) -> bool {
    ImportNote::of(&core.store.ride_dir(ride)).is_some_and(|note| note.is_from(NAME))
}

/// Whether a ride is known to be on intervals.icu, with whatever account: also with one that
/// is not connected any more.
pub(crate) fn is_there(
    reader: &Reader<'_>,
    ride: Id<Ride>,
) -> std::result::Result<bool, coach_store::Error> {
    let states = reader.sync_states_of(EntityLink::Ride(ride))?;
    Ok(states.iter().any(|state| {
        let account = state.data.target.strip_prefix(NAME);
        account.is_some_and(|account| account.starts_with('/'))
            && matches!(
                SyncStatus::of(Some(&state.data)),
                SyncStatus::Done { .. } | SyncStatus::Found
            )
    }))
}

/// Said of such a ride where others say how far their upload is.
pub(crate) fn taken_in_text() -> String {
    format!("Taken in from {NAME}")
}

/// Notes that the rider has said something of a ride: a ride that is there is told.
pub(crate) fn ride_annotated(core: &Core, ride: Id<Ride>) -> Result<()> {
    if let Some(client) = core.sync.client()
        && client.queue.send_annotations(ride)?
    {
        core.sync.wake.notify_one();
    }
    Ok(())
}

/// Queues a ride that was just saved, if the rider wants that of every ride.
pub(crate) fn ride_saved(core: &Core, ride: Id<Ride>) -> Result<()> {
    let Some(client) = core.sync.client() else {
        return Ok(());
    };
    let mut wishes = core.sync.wishes();
    if wishes.sends_rides() {
        client.queue.send_ride(ride)?;
        // Those that are there are not to be thought better of any more.
        let is_waiting = |ride: &Id<Ride>| {
            let status = client.queue.status(EntityLink::Ride(*ride));
            matches!(status, Ok(SyncStatus::Waiting { .. }))
        };
        wishes.by_rule.insert(ride);
        wishes.by_rule.retain(is_waiting);
        account::keep_wishes(core, wishes)?;
        core.sync.wake.notify_one();
    }
    Ok(())
}

const NO_ACCOUNT: AppError = AppError::NotNow("No account of intervals.icu is connected.");

const CAME_FROM_THERE: AppError =
    AppError::NotNow("This ride came from intervals.icu: it is there already.");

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
                if !client.queue.send_ride(id)? {
                    return Err(CAME_FROM_THERE);
                }
                let mut wishes = core.sync.wishes();
                if wishes.by_rule.remove(&id) {
                    account::keep_wishes(core, wishes)?;
                }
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

#[cfg(test)]
#[allow(clippy::panic)]
mod run_tests {
    use super::*;

    #[tokio::test]
    async fn a_run_that_breaks_is_told_like_one_the_store_stopped() {
        let run: std::result::Result<Result<RunReport>, JoinError> =
            spawn_blocking(|| panic!("a defect")).await;
        let (report, notice) = report_of("Strava", run, ToString::to_string);
        assert_eq!(report.done, 0);
        assert_eq!(
            notice.as_deref(),
            Some("Nothing could be sent to Strava. Something went wrong in the app.")
        );
    }
}
