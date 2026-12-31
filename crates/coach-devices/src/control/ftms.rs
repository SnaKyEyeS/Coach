//! Trainer control through the Fitness Machine control point.
//!
//! The caller's wishes (the "intent") are kept apart from what the trainer has
//! been told. Whenever the two may differ (reconnection, permission lost, a
//! command that failed), a per-connection task puts the intent back, retrying
//! with backoff for as long as it stands and the link is up.
//!
//! # Another app
//!
//! The trainer has been taken when it says so, and just as well when it refuses control or a
//! command for the want of it: not every trainer says it, and none does to somebody who has just
//! come. From then on nothing is sent, all that is wanted is kept, and control is asked for at one
//! pace, whoever wants something: at once for the first time, then every five seconds at most.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::ftms::{
    ControlPointCommand, ControlPointResponse, FitnessMachineStatus, SimulationParameters,
    StopOrPause, SupportedPowerRange, SupportedResistanceRange,
};
use coach_core::gatt::{characteristic as ch, service as svc};
use coach_core::units::Watts;
use tokio::sync::{Notify, watch};
use tokio::time::Instant;

use super::{
    Asked, ControlError, ControlSettings, GattControl, NotRestored, ReleaseStep, Released,
    ResistanceLevel, TrainerControl,
};
use crate::event::{Notice, Reporter};
use crate::transport::{
    CharacteristicId, Connection, LinkState, Notifications, Service, TransportError, WriteKind,
};

/// How long to wait for the indication that answers a command.
pub const DEFAULT_COMMAND_TIMEOUT: Duration = Duration::from_secs(5);
/// How many times a command that failed or went unanswered is sent.
const ATTEMPTS: u32 = 4;
const RETRY_DELAY: Duration = Duration::from_millis(500);
/// In this time a setting that is sent is answered or given up, all attempts together. It may
/// have to wait for others before it: an earlier command, a request for control, the start of a
/// session, each of which is given up as late. So this is no bound on how long an answer can take,
/// but on how long a trainer can be silent before the first of them has failed.
pub const SETTING_ANSWERED_WITHIN: Duration = times(attempt_of(DEFAULT_COMMAND_TIMEOUT), ATTEMPTS);
/// The same for a release, which waits for nothing but a moment: control asked for as often as
/// it is refused, then every step of the ladder once.
pub const RELEASE_ANSWERED_WITHIN: Duration = OVERTAKE_GRACE
    .saturating_add(times(attempt_of(DEFAULT_COMMAND_TIMEOUT), RELEASE_ATTEMPTS))
    .saturating_add(times(
        DEFAULT_COMMAND_TIMEOUT,
        ReleaseStep::DEFAULT_ORDER.len() as u32,
    ));

const fn attempt_of(timeout: Duration) -> Duration {
    timeout.saturating_add(RETRY_DELAY)
}

const fn times(duration: Duration, count: u32) -> Duration {
    duration.saturating_mul(count)
}

/// How often a step of a release is tried when it cannot even be written. One
/// that is refused or goes unanswered is not repeated: the next may work.
const RELEASE_ATTEMPTS: u32 = 3;
/// How long a release waits for the answer to the command before it. Usually it
/// is there at once; if it was lost, the rider must not wait for the timeout.
const OVERTAKE_GRACE: Duration = Duration::from_millis(500);
/// Asked for as the lowest power when the trainer does not say what it accepts.
const LOWEST_POWER: Watts = Watts(25);
/// Shortest delay between two restorations, so that two apps fighting over a
/// trainer do not loop fast.
const RESTORE_INTERVAL: Duration = Duration::from_secs(5);
const FIRST_RESTORE_RETRY: Duration = Duration::from_secs(1);
const LAST_RESTORE_RETRY: Duration = Duration::from_secs(30);

const START: ControlPointCommand = ControlPointCommand::StartOrResume;

/// A load that was asked for. Counted, not told apart by its value: the same may be asked for
/// twice.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Setting {
    number: u64,
    command: ControlPointCommand,
}

/// Something to tell the trainer.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Task {
    /// Worth sending whatever comes after it.
    Plain(ControlPointCommand),
    /// Worth sending only while it is the newest.
    Set(Setting),
}

impl Task {
    fn command(self) -> ControlPointCommand {
        match self {
            Self::Plain(command) | Self::Set(Setting { command, .. }) => command,
        }
    }
}

/// What the caller asked for.
#[derive(Debug, Default)]
struct Intent {
    control: bool,
    started: bool,
    paused: bool,
    setpoint: Option<Setting>,
}

#[derive(Debug, Default)]
struct State {
    intent: Intent,
    /// Whether the trainer currently grants us control.
    granted: bool,
    /// Another app has taken control away, whether or not anything of ours was held then, and it
    /// has not been granted again since.
    is_taken: bool,
    /// Counts the events after which the intent must be put back; `applied`
    /// is how far that has been done.
    required: u64,
    applied: u64,
    /// The last release failed: the trainer may still hold what it was told.
    release_owed: bool,
    /// The value of `required` since the trainer last took control away. Until `applied` has
    /// come so far, the caller has not been told that control is back.
    lost: u64,
    /// How many settings were asked for, and the last one that the trainer took.
    settings: u64,
    taken: Option<Setting>,
    /// How many of them were asked for before the load was last taken off: those count no
    /// more, whatever becomes of them.
    over: u64,
    /// Counts connections, to end the tasks of earlier ones.
    connection: u64,
    /// When control was last asked for after it was gone.
    asked_again_at: Option<Instant>,
    power_range: Option<SupportedPowerRange>,
    resistance_range: Option<SupportedResistanceRange>,
    /// To whom the present connection tells what happens.
    reporter: Option<Reporter>,
}

impl State {
    fn is_granted(&mut self) {
        self.granted = true;
        self.is_taken = false;
    }

    /// When control may be asked for again after it was gone, whoever wants it.
    fn may_ask_again_at(&self) -> Option<Instant> {
        self.asked_again_at.map(|at| at + RESTORE_INTERVAL)
    }

    /// Whether it may be asked for right now. Then it is.
    fn asks_again(&mut self) -> bool {
        let now = Instant::now();
        let may_ask = self.may_ask_again_at().is_none_or(|at| at <= now);
        if may_ask {
            self.asked_again_at = Some(now);
        }
        may_ask
    }

    /// The trainer has taken this setting.
    fn took(&mut self, setting: Setting) {
        if setting.number > self.over {
            self.taken = Some(setting);
        }
    }

    /// No load is wanted any more.
    fn forget_settings(&mut self) {
        self.intent.setpoint = None;
        self.taken = None;
        self.over = self.settings;
    }
}

struct Link {
    connection: Arc<dyn Connection>,
    responses: Notifications,
}

/// FTMS control that survives reconnections.
pub struct FtmsControl {
    /// Also the queue: whoever holds it has the one command in flight.
    link: tokio::sync::Mutex<Option<Link>>,
    state: Mutex<State>,
    wake: Notify,
    /// Counts releases, to abandon what was under way before one.
    releases: watch::Sender<u64>,
    settings: ControlSettings,
}

fn control_point() -> CharacteristicId {
    CharacteristicId::standard(svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_CONTROL_POINT)
}

/// What a characteristic of the fitness machine holds, if it can be read.
async fn read(connection: &dyn Connection, characteristic: u16) -> Option<Vec<u8>> {
    let id = CharacteristicId::find(&connection.services(), svc::FITNESS_MACHINE, characteristic)?;
    connection.read(id).await.ok()
}

/// An FTMS control if the peripheral has a control point.
pub(super) fn factory(
    services: &[Service],
    settings: ControlSettings,
) -> Option<Arc<dyn GattControl>> {
    CharacteristicId::find(
        services,
        svc::FITNESS_MACHINE,
        ch::FITNESS_MACHINE_CONTROL_POINT,
    )
    .map(|_| Arc::new(FtmsControl::new(settings)) as _)
}

/// Whether sending the same command again may succeed.
fn transient(command: ControlPointCommand, error: &ControlError) -> bool {
    match error {
        ControlError::Timeout => true,
        ControlError::Transport(error) => !matches!(error, TransportError::NotSupported(_)),
        // To start and stop, "failed" also means "already so".
        ControlError::OperationFailed => !matches!(
            command,
            ControlPointCommand::StartOrResume | ControlPointCommand::StopOrPause(_)
        ),
        _ => false,
    }
}

impl FtmsControl {
    /// A control not yet attached to a connection.
    #[must_use]
    pub fn new(settings: ControlSettings) -> Self {
        Self {
            link: tokio::sync::Mutex::new(None),
            state: Mutex::default(),
            wake: Notify::new(),
            releases: watch::Sender::new(0),
            settings,
        }
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Another app has the trainer: it has said so, or refused something for the want of control.
    /// Told once until it is ours again.
    fn is_lost(&self) {
        let reporter = {
            let mut state = self.state();
            state.granted = false;
            if core::mem::replace(&mut state.is_taken, true) {
                return;
            }
            state.required += 1;
            state.lost = state.required;
            state.reporter.clone()
        };
        if let Some(reporter) = reporter {
            reporter.notice(Notice::ControlLost);
        }
        self.wake.notify_one();
    }

    /// Has the restoring task put the intent back.
    fn require_restore(&self) {
        self.state().required += 1;
        self.wake.notify_one();
    }

    /// Writes one command once and waits for its response.
    async fn exchange(
        &self,
        link: &mut Link,
        command: ControlPointCommand,
    ) -> Result<(), ControlError> {
        // Drop late answers to earlier commands that timed out.
        while link.responses.try_recv().is_ok() {}
        let exchange = async {
            link.connection
                .write(control_point(), &command.encode(), WriteKind::WithResponse)
                .await?;
            loop {
                let payload = link
                    .responses
                    .recv()
                    .await
                    .ok_or(ControlError::NotConnected)?;
                match ControlPointResponse::parse(&payload) {
                    Ok(response) if response.request == command.op_code() => {
                        return ControlError::from_result(response.result);
                    }
                    // Not the answer to this command.
                    _ => {}
                }
            }
        };
        match tokio::time::timeout(self.settings.command_timeout, exchange).await {
            Ok(Err(ControlError::Transport(TransportError::NotConnected))) => {
                Err(ControlError::NotConnected)
            }
            Ok(result) => result,
            Err(_) => Err(ControlError::Timeout),
        }
    }

    /// Returns once a release has been asked for that `releases` does not know
    /// of, and the command under way has had a moment to be answered.
    async fn overtaken(&self, releases: u64) {
        let mut count = self.releases.subscribe();
        // The sender lives as long as `self`.
        let _ = count.wait_for(|&now| now != releases).await;
        tokio::time::sleep(OVERTAKE_GRACE).await;
    }

    /// Whether it is no longer worth sending.
    fn superseded(&self, task: Task, releases: u64) -> bool {
        let state = self.state();
        let is_outdated = match task {
            Task::Plain(_) => false,
            Task::Set(setting) => state.intent.paused || state.intent.setpoint != Some(setting),
        };
        is_outdated || *self.releases.borrow() != releases
    }

    /// Sends a command, again if it fails or goes unanswered. Given up when a
    /// release is asked for that `releases` does not know of, and not begun when a
    /// newer setting has come while it waited: of those that wait only the newest
    /// is sent.
    async fn execute(
        &self,
        link: &mut Link,
        task: Task,
        releases: u64,
    ) -> Result<(), ControlError> {
        let command = task.command();
        let mut attempt = 1;
        loop {
            if self.superseded(task, releases) {
                return Err(ControlError::Overtaken);
            }
            let result = tokio::select! {
                result = self.exchange(link, command) => result,
                () = self.overtaken(releases) => return Err(ControlError::Overtaken),
            };
            match &result {
                Err(ControlError::ControlNotPermitted) => {
                    self.is_lost();
                    return Err(ControlError::Taken);
                }
                Err(error) if attempt < ATTEMPTS && transient(command, error) => {}
                _ => return result,
            }
            tokio::time::sleep(RETRY_DELAY).await;
            if link.responses.is_closed() {
                return Err(ControlError::NotConnected);
            }
            if self.superseded(task, releases) {
                return result;
            }
            attempt += 1;
        }
    }

    async fn acquire(&self, link: &mut Link, releases: u64) -> Result<(), ControlError> {
        self.execute(
            link,
            Task::Plain(ControlPointCommand::RequestControl),
            releases,
        )
        .await?;
        self.state().is_granted();
        Ok(())
    }

    /// Runs a command, requesting control first when it is not held.
    async fn controlled(
        &self,
        link: &mut Link,
        task: Task,
        releases: u64,
    ) -> Result<(), ControlError> {
        let (is_granted, is_taken) = {
            let state = self.state();
            (state.granted, state.is_taken)
        };
        if is_taken {
            return Err(ControlError::Taken);
        }
        if !is_granted {
            self.acquire(link, releases).await?;
        }
        self.execute(link, task, releases).await
    }

    /// One command on the current link.
    async fn command(&self, task: Task) -> Result<(), ControlError> {
        // Before queueing: a release that comes while this waits overtakes it.
        let releases = *self.releases.borrow();
        let mut link = self.link.lock().await;
        let link = link.as_mut().ok_or(ControlError::NotConnected)?;
        let result = self.controlled(link, task, releases).await;
        if result == Err(ControlError::Taken) {
            // It is kept until control is back, and nobody may have wanted that before now.
            self.require_restore();
        }
        result
    }

    /// What this step of a release tells the trainer.
    fn release_command(&self, step: ReleaseStep) -> ControlPointCommand {
        match step {
            ReleaseStep::Reset => ControlPointCommand::Reset,
            ReleaseStep::Stop => ControlPointCommand::StopOrPause(StopOrPause::Stop),
            ReleaseStep::LowestPower => {
                let lowest = self.state().power_range.map(|range| range.minimum);
                ControlPointCommand::SetTargetPower(lowest.unwrap_or(LOWEST_POWER).max(Watts(0)))
            }
            ReleaseStep::LevelRoad => {
                ControlPointCommand::SetSimulation(SimulationParameters::default())
            }
        }
    }

    /// Takes the load off by the first step the trainer accepts.
    async fn take_load_off(&self, link: &mut Link) -> Result<ReleaseStep, ControlError> {
        self.control_for_release(link).await?;
        let mut failure = ControlError::NotSupported;
        for &step in &self.settings.release_order {
            let command = self.release_command(step);
            for attempt in 1..=RELEASE_ATTEMPTS {
                let error = match self.release_exchange(link, command).await {
                    Ok(()) => {
                        let mut state = self.state();
                        // The intent is left alone: a new setting may have come
                        // in the meantime.
                        state.release_owed = false;
                        state.granted = false;
                        return Ok(step);
                    }
                    Err(error) => error,
                };
                if error == ControlError::NotConnected || link.responses.is_closed() {
                    return Err(ControlError::NotConnected);
                }
                if error == ControlError::Taken {
                    return Err(error);
                }
                let is_unwritten = matches!(error, ControlError::Transport(_));
                failure = error;
                if !is_unwritten || attempt == RELEASE_ATTEMPTS {
                    break;
                }
                tokio::time::sleep(RETRY_DELAY).await;
            }
        }
        Err(failure)
    }

    /// One attempt at one step of a release. If the trainer says that control is
    /// not held after all, it is asked for once more, unless that was only just done.
    async fn release_exchange(
        &self,
        link: &mut Link,
        command: ControlPointCommand,
    ) -> Result<(), ControlError> {
        let result = self.exchange(link, command).await;
        if result != Err(ControlError::ControlNotPermitted) {
            return result;
        }
        self.is_lost();
        if !self.state().asks_again() {
            return Err(ControlError::Taken);
        }
        self.control_for_release(link).await?;
        match self.exchange(link, command).await {
            Err(ControlError::ControlNotPermitted) => Err(ControlError::Taken),
            result => result,
        }
    }

    /// Asks for the control that a release needs, a few times if the request fails:
    /// without it every step would be refused as well, and none be to blame.
    async fn control_for_release(&self, link: &mut Link) -> Result<(), ControlError> {
        let mut attempt = 1;
        while !self.state().granted {
            match self
                .exchange(link, ControlPointCommand::RequestControl)
                .await
            {
                Ok(()) => self.state().is_granted(),
                Err(ControlError::NotConnected) => return Err(ControlError::NotConnected),
                // Another app has it, and gives it up no sooner for being asked faster.
                Err(ControlError::ControlNotPermitted) => {
                    self.is_lost();
                    return Err(ControlError::Taken);
                }
                Err(error) if attempt == RELEASE_ATTEMPTS => return Err(error),
                // An answer may have been lost, and the control be held.
                Err(ControlError::Timeout) => return Ok(()),
                Err(_) => tokio::time::sleep(RETRY_DELAY).await,
            }
            attempt += 1;
        }
        Ok(())
    }

    /// Remembers a setting before sending it, so that one chosen while the
    /// link is down or paused is the one applied. A rejected value is
    /// forgotten.
    async fn setpoint(&self, command: ControlPointCommand) -> Result<(), ControlError> {
        let setting = {
            let mut state = self.state();
            state.intent.control = true;
            // The new setting takes the place of whatever was to be released.
            state.release_owed = false;
            state.settings += 1;
            let setting = Setting {
                number: state.settings,
                command,
            };
            state.intent.setpoint = Some(setting);
            if state.intent.paused {
                return Ok(());
            }
            setting
        };
        self.send(setting).await
    }

    /// Sends a setting that is remembered, unless a newer one has taken its place.
    async fn send(&self, setting: Setting) -> Result<(), ControlError> {
        let required = self.state().required;
        let result = self.command(Task::Set(setting)).await;
        match &result {
            Ok(()) => {
                let mut state = self.state();
                state.took(setting);
                // Control that was taken away is put back, and told to be, by the
                // restoring task: whoever gave this order may not know of the loss yet.
                if state.lost <= state.applied {
                    state.applied = state.applied.max(required);
                }
            }
            Err(ControlError::InvalidParameter | ControlError::NotSupported) => {
                self.refused(setting);
            }
            // Restored anyway, on reconnection or when control is back, or no longer wanted.
            Err(ControlError::NotConnected | ControlError::Taken | ControlError::Overtaken) => {}
            Err(_) => self.require_restore(),
        }
        result
    }

    /// The trainer does not take this setting. If there is no newer one, the last that it did
    /// take is wanted again; one that was never sent is not.
    fn refused(&self, setting: Setting) {
        let mut state = self.state();
        if state.taken == Some(setting) {
            // It took it once, and does no more.
            state.taken = None;
        }
        if state.intent.setpoint == Some(setting) {
            state.intent.setpoint = state.taken;
        }
    }

    fn needs_restore(&self) -> bool {
        let state = self.state();
        (state.intent.control || state.release_owed) && state.required > state.applied
    }

    /// What to restore next, as wanted at this moment. `done` holds what this
    /// restoration has already sent.
    fn next_to_restore(&self, done: &[Task]) -> Option<Task> {
        let state = self.state();
        // While paused, nothing that loads the rider.
        if !state.intent.control || state.intent.paused {
            return None;
        }
        let start = state.intent.started.then_some(Task::Plain(START));
        [start, state.intent.setpoint.map(Task::Set)]
            .into_iter()
            .flatten()
            .find(|task| !done.contains(task))
    }

    /// Puts the intent back once. Returns what to tell about it, if there was
    /// anything to do.
    ///
    /// The intent may change while the trainer is asked for control or takes its
    /// time to answer, so it is looked at again before every command: a target
    /// that is no longer wanted is never sent.
    async fn restore(&self) -> Result<Option<Notice>, NotRestored> {
        let mut link = self.link.lock().await;
        // Read under the lock: a release may have come first.
        let releases = *self.releases.borrow();
        let (required, asked) = {
            let mut state = self.state();
            if !(state.intent.control || state.release_owed) || state.required <= state.applied {
                return Ok(None);
            }
            if !state.asks_again() {
                // Somebody was faster: a release has just asked.
                return Ok(None);
            }
            let asked = if state.release_owed {
                Asked::Release
            } else {
                Asked::Load
            };
            (state.required, asked)
        };
        let failed = |error| NotRestored { asked, error };
        let link = link
            .as_mut()
            .ok_or_else(|| failed(ControlError::NotConnected))?;
        let notice = match asked {
            Asked::Release => Notice::Released(self.take_load_off(link).await.map_err(failed)?),
            Asked::Load => {
                self.put_back(link, releases).await.map_err(failed)?;
                Notice::ControlRestored
            }
        };
        let mut state = self.state();
        // Control may have been taken away again meanwhile: then this is not all.
        state.applied = state.applied.max(required);
        Ok(Some(notice))
    }

    /// Asks for control and tells the trainer what is wanted at this moment.
    async fn put_back(&self, link: &mut Link, releases: u64) -> Result<(), ControlError> {
        self.acquire(link, releases).await?;
        let mut done = Vec::new();
        let mut refusal = None;
        while let Some(task) = self.next_to_restore(&done) {
            match (self.execute(link, task, releases).await, task) {
                (Ok(()), Task::Set(setting)) => self.state().took(setting),
                (Ok(()), Task::Plain(_)) => {}
                // What an already started machine answers.
                (Err(ControlError::OperationFailed), Task::Plain(_)) => {}
                // The one before it may do.
                (
                    Err(error @ (ControlError::InvalidParameter | ControlError::NotSupported)),
                    Task::Set(setting),
                ) => {
                    self.refused(setting);
                    refusal = Some(error);
                }
                (Err(error), _) => return Err(error),
            }
            done.push(task);
        }
        refusal.map_or(Ok(()), Err)
    }

    /// The restoring task of one connection.
    async fn keep_restored(
        self: Arc<Self>,
        connection: u64,
        mut link: LinkState,
        reporter: Reporter,
    ) {
        let mut delay = FIRST_RESTORE_RETRY;
        while self.state().connection == connection && *link.borrow() {
            if !self.needs_restore() {
                delay = FIRST_RESTORE_RETRY;
                tokio::select! {
                    () = self.wake.notified() => {}
                    _ = link.wait_for(|&up| !up) => break,
                }
                continue;
            }
            let earliest = self.state().may_ask_again_at();
            if let Some(earliest) = earliest {
                tokio::time::sleep_until(earliest).await;
            }
            match self.restore().await {
                Ok(Some(notice)) => reporter.notice(notice),
                Ok(None) => {}
                Err(failed) if failed.error == ControlError::NotConnected => break,
                // There is something else to do, or nothing.
                Err(failed) if failed.error == ControlError::Overtaken => {}
                Err(failed) => {
                    let is_rejected = matches!(
                        failed.error,
                        ControlError::InvalidParameter | ControlError::NotSupported
                    );
                    reporter.notice(Notice::ControlNotRestored(failed));
                    if is_rejected {
                        let mut state = self.state();
                        state.applied = state.required;
                        continue;
                    }
                    tokio::select! {
                        () = tokio::time::sleep(delay) => {}
                        _ = link.wait_for(|&up| !up) => break,
                    }
                    delay = (delay * 2).min(LAST_RESTORE_RETRY);
                }
            }
        }
    }

    /// Follows what the machine says about control.
    async fn watch_status(
        self: Arc<Self>,
        connection: u64,
        mut statuses: Notifications,
        reporter: Reporter,
    ) {
        while let Some(payload) = statuses.recv().await {
            if self.state().connection != connection {
                break;
            }
            match FitnessMachineStatus::parse(&payload) {
                Ok(FitnessMachineStatus::ControlPermissionLost) => {
                    self.is_lost();
                }
                Ok(_) => {}
                Err(error) => reporter.notice(Notice::Malformed {
                    characteristic: CharacteristicId::standard(
                        svc::FITNESS_MACHINE,
                        ch::FITNESS_MACHINE_STATUS,
                    ),
                    error: error.to_string(),
                }),
            }
        }
    }
}

#[async_trait]
impl GattControl for FtmsControl {
    async fn attach(
        self: Arc<Self>,
        connection: Arc<dyn Connection>,
        reporter: Reporter,
    ) -> Result<(), TransportError> {
        let services = connection.services();
        // Indications must be on before the first write.
        let responses = connection.subscribe(control_point()).await?;
        let status =
            CharacteristicId::find(&services, svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_STATUS);
        // Without the status, losses of control only show as refusals.
        let statuses = match status {
            Some(id) => match connection.subscribe(id).await {
                Ok(statuses) => Some(statuses),
                Err(TransportError::NotConnected) => return Err(TransportError::NotConnected),
                Err(error) => {
                    reporter.notice(Notice::Unavailable {
                        characteristic: id,
                        error,
                    });
                    None
                }
            },
            None => None,
        };
        // Informative only: a trainer that will not say is still usable.
        let power_range = read(&*connection, ch::SUPPORTED_POWER_RANGE)
            .await
            .and_then(|data| SupportedPowerRange::parse(&data).ok());
        let resistance_range = read(&*connection, ch::SUPPORTED_RESISTANCE_LEVEL_RANGE)
            .await
            .and_then(|data| SupportedResistanceRange::parse(&data).ok());

        let mut link = self.link.lock().await;
        let number = {
            let mut state = self.state();
            state.is_taken = false;
            state.connection += 1;
            state.granted = false;
            state.asked_again_at = None;
            state.reporter = Some(reporter.clone());
            if state.intent.control || state.release_owed {
                state.required += 1;
            } else {
                state.applied = state.required;
            }
            state.power_range = power_range.or(state.power_range);
            state.resistance_range = resistance_range.or(state.resistance_range);
            state.connection
        };
        let link_state = connection.link();
        *link = Some(Link {
            connection,
            responses,
        });
        drop(link);
        if let Some(statuses) = statuses {
            tokio::spawn(Arc::clone(&self).watch_status(number, statuses, reporter.clone()));
        }
        tokio::spawn(self.keep_restored(number, link_state, reporter));
        Ok(())
    }

    async fn detach(&self) {
        let mut link = self.link.lock().await;
        let mut state = self.state();
        state.connection += 1;
        state.granted = false;
        state.reporter = None;
        *link = None;
    }
}

#[async_trait]
impl TrainerControl for FtmsControl {
    async fn request_control(&self) -> Result<(), ControlError> {
        let releases = *self.releases.borrow();
        // First: the trainer may give it, and the answer be lost.
        self.assume_held();
        let mut link = self.link.lock().await;
        let link = link.as_mut().ok_or(ControlError::NotConnected)?;
        self.acquire(link, releases).await
    }

    fn assume_held(&self) {
        self.state().intent.control = true;
    }

    async fn set_target_power(&self, power: Watts) -> Result<(), ControlError> {
        self.setpoint(ControlPointCommand::SetTargetPower(power))
            .await
    }

    async fn set_simulation(&self, parameters: SimulationParameters) -> Result<(), ControlError> {
        self.setpoint(ControlPointCommand::SetSimulation(parameters))
            .await
    }

    async fn set_resistance(&self, level: ResistanceLevel) -> Result<(), ControlError> {
        let range = self.state().resistance_range.unwrap_or_default();
        let target = range.at(level.as_percent() / 100.0);
        self.setpoint(ControlPointCommand::SetTargetResistance(target))
            .await
    }

    async fn start(&self) -> Result<(), ControlError> {
        let (resuming, setting) = {
            let mut state = self.state();
            state.intent.control = true;
            state.intent.started = true;
            let resuming = std::mem::take(&mut state.intent.paused);
            (resuming, state.intent.setpoint)
        };
        let result = self.command(Task::Plain(START)).await;
        match (&result, setting) {
            // What was held back during the pause.
            (Ok(()) | Err(ControlError::OperationFailed), Some(setting)) if resuming => {
                match self.send(setting).await {
                    // A newer one is on its way.
                    Err(ControlError::Overtaken) => Ok(()),
                    result => result,
                }
            }
            (
                Ok(())
                | Err(
                    ControlError::OperationFailed
                    | ControlError::NotConnected
                    | ControlError::Taken,
                ),
                _,
            ) => result,
            (Err(_), _) => {
                self.require_restore();
                result
            }
        }
    }

    async fn stop(&self) -> Result<(), ControlError> {
        {
            let mut state = self.state();
            state.intent.started = false;
            state.intent.paused = false;
            state.forget_settings();
        }
        self.command(Task::Plain(ControlPointCommand::StopOrPause(
            StopOrPause::Stop,
        )))
        .await
    }

    async fn pause(&self) -> Result<(), ControlError> {
        {
            let mut state = self.state();
            state.intent.started = false;
            state.intent.paused = true;
        }
        self.command(Task::Plain(ControlPointCommand::StopOrPause(
            StopOrPause::Pause,
        )))
        .await
    }

    async fn release(&self) -> Result<Released, ControlError> {
        // Before queueing, so that whatever is under way gives up.
        let is_held = {
            let mut state = self.state();
            state.applied = state.required;
            state.intent.started = false;
            state.intent.paused = false;
            state.forget_settings();
            let is_held = state.intent.control || state.granted || state.release_owed;
            // Until it has succeeded; also if the caller gives up waiting.
            state.release_owed = is_held;
            state.intent.control = false;
            is_held
        };
        if !is_held {
            return Ok(Released::NotHeld);
        }
        self.releases.send_modify(|count| *count += 1);
        let mut link = self.link.lock().await;
        if !self.state().release_owed {
            // Something else did it first, or a newer setting took its place.
            return Ok(Released::NotHeld);
        }
        // Without a link the trainer cannot be told: the caller must not believe
        // it was.
        let link = link.as_mut().ok_or(ControlError::NotConnected)?;
        let may_try = {
            let mut state = self.state();
            !state.is_taken || state.asks_again()
        };
        let result = if may_try {
            self.take_load_off(link).await
        } else {
            Err(ControlError::Taken)
        };
        if result == Err(ControlError::Taken) {
            // It is done as soon as the trainer is ours again.
            self.require_restore();
        }
        result.map(Released::By)
    }

    fn power_range(&self) -> Option<SupportedPowerRange> {
        self.state().power_range
    }
}
