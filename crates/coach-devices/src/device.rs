//! One connected device and its supervisor: listens to it, turns what it says
//! into events, watches for silence, and reconnects when the link drops.
//!
//! [`Device`] is the implementation for GATT peripherals (Bluetooth, and
//! anything tunnelling GATT such as Wahoo's Wi-Fi protocol, which only needs a
//! [`Transport`]). A transport that is not GATT-shaped, such as ANT+, does not
//! go through [`Transport`]: it provides its own [`LiveDevice`], which feeds
//! [`Sample`](coach_core::sample::Sample)s and notices into the same
//! [`Events`] and optionally offers a [`TrainerControl`]. That is the seam
//! callers rely on.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::ftms::SupportedPowerRange;
use coach_core::sample::{Capability, SourceId};
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;
use tokio::time::MissedTickBehavior;

use crate::battery;
use crate::clock::SessionClock;
use crate::control::{
    ControlFactory, ControlSettings, GattControl, TrainerControl, standard_controls,
};
use crate::profile::{Arbiter, DriverFactory, ProfileDriver, capability_of, standard_drivers};
use crate::record::recorded;
use crate::staleness::Staleness;
use crate::transport::{Connection, DeviceId, LinkState, Notifications, Transport, TransportError};

pub use crate::event::{DeviceEvent, Direction, Events, Notice, Reporter};

/// Delay before a connection that failed is tried again; doubled each time.
pub(crate) const FIRST_RETRY: Duration = Duration::from_secs(1);
/// Longest such delay.
pub(crate) const LAST_RETRY: Duration = Duration::from_secs(30);
/// Time left to the stack to withdraw a connection attempt given up.
const WITHDRAWAL_GRACE: Duration = Duration::from_millis(500);

/// How to run a device.
#[derive(Clone)]
pub struct DeviceOptions {
    /// Its number in samples and events.
    pub source: SourceId,
    /// The session clock.
    pub clock: SessionClock,
    /// Profile drivers to try, the preferred first.
    pub drivers: Vec<DriverFactory>,
    /// Control protocols to try, the preferred first.
    pub controls: Vec<ControlFactory>,
    /// Settings of the control.
    pub control: ControlSettings,
    /// A quantity silent for this long is stale (longer for slow ones).
    pub stale_after: Duration,
    /// A device silent altogether for this long is reconnected.
    pub silent_after: Duration,
    /// It is known to be a trainer: a connection without its control is no good.
    pub is_trainer: bool,
    /// Has it tried at once instead of later, for whoever learns that it is around.
    pub wake: Arc<Notify>,
}

impl DeviceOptions {
    /// Standard profiles and timeouts.
    #[must_use]
    pub fn new(source: SourceId, clock: SessionClock) -> Self {
        Self {
            source,
            clock,
            drivers: standard_drivers(),
            controls: standard_controls(),
            control: ControlSettings::default(),
            stale_after: Duration::from_secs(5),
            silent_after: Duration::from_secs(30),
            is_trainer: false,
            wake: Arc::default(),
        }
    }
}

/// A device in use, however it is reached. What it measures and what happens
/// to it arrive on the [`Events`] given when it was opened.
#[async_trait]
pub trait LiveDevice: Send + Sync {
    /// Its number in samples and events.
    fn source(&self) -> SourceId;

    /// What it offers.
    fn capabilities(&self) -> &[Capability];

    /// Its trainer control, if it is a trainer.
    fn trainer(&self) -> Option<Arc<dyn TrainerControl>>;

    /// Disconnects and waits until it is done. Release the trainer first.
    async fn close(self: Box<Self>);
}

/// One live connection: what has to be rebuilt after a loss.
struct Session {
    connection: Arc<dyn Connection>,
    link: LinkState,
    drivers: Vec<Box<dyn ProfileDriver>>,
    /// Payloads, with the rank of the driver they are for.
    incoming: mpsc::UnboundedReceiver<(usize, Vec<u8>)>,
    control: Option<Arc<dyn GattControl>>,
    capabilities: Vec<Capability>,
}

/// Whether this is the first connection, or what a later one must offer.
enum Wanted {
    Anything,
    Again {
        capabilities: Vec<Capability>,
        control: Option<Arc<dyn GattControl>>,
    },
}

/// Returns once a shutdown is asked for, or nobody can ask any more.
pub(crate) async fn stopped(shutdown: &mut watch::Receiver<bool>) {
    let _ = shutdown.wait_for(|&stop| stop).await;
}

struct Supervisor {
    transport: Arc<dyn Transport>,
    id: DeviceId,
    options: DeviceOptions,
    reporter: Reporter,
}

/// Merges one driver's payloads into the device's single queue.
fn forward(rank: usize, mut from: Notifications, to: mpsc::UnboundedSender<(usize, Vec<u8>)>) {
    tokio::spawn(async move {
        loop {
            tokio::select! {
                () = to.closed() => break,
                payload = from.recv() => {
                    let Some(payload) = payload else { break };
                    if to.send((rank, payload)).is_err() {
                        break;
                    }
                }
            }
        }
    });
}

impl Supervisor {
    /// Sets up drivers and control. A sensor that fails is left out, unless nothing
    /// is left, or something the device had before is missing. A control that fails
    /// is never left out: a trainer taken for a power meter would be ridden without
    /// resistance, and nobody could free it.
    async fn prepare(
        &self,
        connection: &Arc<dyn Connection>,
        wanted: &Wanted,
    ) -> Result<Session, TransportError> {
        let services = connection.services();
        let (queue, incoming) = mpsc::unbounded_channel();
        let mut drivers = Vec::new();
        let mut capabilities = Vec::new();
        let mut failure = None;
        let mut is_power_missing = false;
        for factory in &self.options.drivers {
            let Some(mut driver) = factory(&services) else {
                continue;
            };
            match driver.connect(connection).await {
                Ok(payloads) => {
                    forward(drivers.len(), payloads, queue.clone());
                    for &capability in driver.capabilities() {
                        if !capabilities.contains(&capability) {
                            capabilities.push(capability);
                        }
                    }
                    drivers.push(driver);
                }
                Err(TransportError::NotConnected) => return Err(TransportError::NotConnected),
                Err(error) => {
                    self.reporter.notice(Notice::Unavailable {
                        characteristic: driver.characteristic(),
                        error: error.clone(),
                    });
                    is_power_missing |= driver.capabilities().contains(&Capability::Power);
                    failure = Some(error);
                }
            }
        }
        is_power_missing &= !capabilities.contains(&Capability::Power);

        let candidate = match wanted {
            Wanted::Anything => self
                .options
                .controls
                .iter()
                .find_map(|factory| factory(&services, self.options.control.clone())),
            Wanted::Again { control, .. } => control.clone(),
        };
        let mut control = None;
        if let Some(candidate) = candidate {
            let attached = Arc::clone(&candidate)
                .attach(Arc::clone(connection), self.reporter.clone())
                .await;
            match attached {
                Ok(()) => {
                    capabilities.push(Capability::TrainerControl);
                    control = Some(candidate);
                }
                Err(TransportError::NotConnected) => return Err(TransportError::NotConnected),
                Err(error) => return Err(self.without_control(error)),
            }
        } else if self.options.is_trainer {
            let error = "its services do not offer it".to_owned();
            return Err(self.without_control(TransportError::NotSupported(error)));
        }

        let missing = match wanted {
            // What is left out now stays out for as long as the device is in use. The
            // rest of a power meter is not worth that.
            Wanted::Anything => is_power_missing || (capabilities.is_empty() && failure.is_some()),
            Wanted::Again {
                capabilities: before,
                ..
            } => before.iter().any(|c| !capabilities.contains(c)),
        };
        if missing {
            return Err(failure.unwrap_or_else(|| {
                TransportError::NotSupported("the device no longer offers the same".into())
            }));
        }
        Ok(Session {
            link: connection.link(),
            connection: Arc::clone(connection),
            drivers,
            incoming,
            control,
            capabilities,
        })
    }

    fn without_control(&self, error: TransportError) -> TransportError {
        self.reporter
            .notice(Notice::ControlUnavailable(error.clone()));
        TransportError::ControlUnavailable(Box::new(error))
    }

    async fn close_connection(
        connection: &Arc<dyn Connection>,
        control: Option<&Arc<dyn GattControl>>,
    ) {
        // Best effort: the link may already be gone. Closing it first fails a
        // command waiting for an answer, so that detaching does not wait.
        let _ = connection.disconnect().await;
        if let Some(control) = control {
            control.detach().await;
        }
    }

    /// Connects and sets up. `Ok(None)` if asked to stop meanwhile, which
    /// gives the attempt up without leaving a link behind.
    async fn establish(
        &self,
        wanted: &Wanted,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Result<Option<Session>, TransportError> {
        let connection = tokio::select! {
            connected = self.transport.connect(&self.id) => connected?,
            () = stopped(shutdown) => {
                tokio::time::sleep(WITHDRAWAL_GRACE).await;
                return Ok(None);
            }
        };
        let connection = recorded(connection, self.reporter.clone());
        let control = match wanted {
            Wanted::Anything => None,
            Wanted::Again { control, .. } => control.as_ref(),
        };
        let prepared = tokio::select! {
            prepared = self.prepare(&connection, wanted) => Some(prepared),
            () = stopped(shutdown) => None,
        };
        match prepared {
            Some(Ok(session)) => Ok(Some(session)),
            Some(Err(error)) => {
                // The first error is the one worth reporting.
                Self::close_connection(&connection, control).await;
                Err(error)
            }
            None => {
                Self::close_connection(&connection, control).await;
                Ok(None)
            }
        }
    }

    /// Serves one connection until it drops or falls silent (`false`), or
    /// until shutdown (`true`).
    async fn serve(&self, mut session: Session, shutdown: &mut watch::Receiver<bool>) -> bool {
        let mut arbiter = Arbiter::default();
        let mut staleness = Staleness::default();
        let start = self.reporter.now();
        for driver in &session.drivers {
            let limit = self.options.stale_after.max(driver.interval() * 3);
            for &capability in driver.capabilities() {
                let expected = driver.expected().contains(&capability);
                staleness.declare(capability, limit, expected, start);
            }
        }
        tokio::spawn(battery::report(
            Arc::clone(&session.connection),
            self.reporter.clone(),
        ));
        let mut heard = start;
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        let stopping = loop {
            tokio::select! {
                // What has arrived is handled before the loss of the link.
                biased;
                () = stopped(shutdown) => break true,
                Some((rank, payload)) = session.incoming.recv() => {
                    heard = self.reporter.now();
                    if let Some(driver) = session.drivers.get_mut(rank) {
                        self.decode(rank, driver, &payload, &mut arbiter, &mut staleness);
                    }
                }
                _ = session.link.wait_for(|&up| !up) => break false,
                _ = tick.tick() => {
                    let now = self.reporter.now();
                    for capability in staleness.expire(now) {
                        self.reporter.notice(Notice::Stale(capability));
                    }
                    let silence = Duration::from_millis(now.millis_since(heard));
                    if !session.drivers.is_empty() && silence > self.options.silent_after {
                        self.reporter.notice(Notice::Silent);
                        break false;
                    }
                }
            }
        };
        Self::close_connection(&session.connection, session.control.as_ref()).await;
        stopping
    }

    fn decode(
        &self,
        rank: usize,
        driver: &mut Box<dyn ProfileDriver>,
        payload: &[u8],
        arbiter: &mut Arbiter,
        staleness: &mut Staleness,
    ) {
        let at = self.reporter.now();
        match driver.decode(payload, at) {
            Ok(readings) => {
                for reading in readings {
                    if !arbiter.admit(rank, &reading, at) {
                        continue;
                    }
                    let capability = capability_of(&reading);
                    if staleness.seen(capability, at) {
                        self.reporter.notice(Notice::Resumed(capability));
                    }
                    self.reporter.sample(at, reading);
                }
            }
            Err(error) => self.reporter.notice(Notice::Malformed {
                characteristic: driver.characteristic(),
                error: error.to_string(),
            }),
        }
    }

    /// Retries until connected, or `None` on shutdown.
    async fn reconnect(
        &self,
        wanted: &Wanted,
        shutdown: &mut watch::Receiver<bool>,
    ) -> Option<Session> {
        let mut delay = FIRST_RETRY;
        let mut attempt = 0;
        loop {
            tokio::select! {
                () = stopped(shutdown) => return None,
                () = self.options.wake.notified() => delay = FIRST_RETRY,
                () = tokio::time::sleep(delay) => {}
            }
            match self.establish(wanted, shutdown).await {
                Ok(session) => return session,
                Err(error) => {
                    attempt += 1;
                    self.reporter
                        .notice(Notice::ReconnectFailed { attempt, error });
                    delay = (delay * 2).min(LAST_RETRY);
                }
            }
        }
    }

    async fn run(self, first: Session, wanted: Wanted, mut shutdown: watch::Receiver<bool>) {
        let mut session = first;
        self.reporter.notice(Notice::Connected);
        loop {
            if self.serve(session, &mut shutdown).await {
                return;
            }
            self.reporter.notice(Notice::Lost);
            let Some(next) = self.reconnect(&wanted, &mut shutdown).await else {
                return;
            };
            session = next;
            self.reporter.notice(Notice::Reconnected);
        }
    }
}

/// A GATT device being listened to. Dropping it disconnects in the background;
/// [`close`](Self::close) waits for that.
pub struct Device {
    source: SourceId,
    capabilities: Vec<Capability>,
    trainer: Option<Arc<dyn GattControl>>,
    shutdown: watch::Sender<bool>,
    task: JoinHandle<()>,
}

/// A device that is connected and set up but not listened to yet: what it can do
/// is known before it says anything.
pub(crate) struct Opened {
    supervisor: Supervisor,
    session: Session,
}

impl Opened {
    /// What it offers.
    pub(crate) fn capabilities(&self) -> &[Capability] {
        &self.session.capabilities
    }

    /// Its trainer control, if it is a trainer.
    pub(crate) fn trainer(&self) -> Option<Arc<dyn TrainerControl>> {
        self.session.control.clone().map(|control| control as _)
    }

    /// Starts listening to it, which reports it as connected.
    pub(crate) fn start(self) -> Device {
        let Self {
            supervisor,
            session,
        } = self;
        let source = supervisor.options.source;
        let capabilities = session.capabilities.clone();
        let trainer = session.control.clone();
        let wanted = Wanted::Again {
            capabilities: capabilities.clone(),
            control: trainer.clone(),
        };
        let (shutdown, stop) = watch::channel(false);
        let task = tokio::spawn(supervisor.run(session, wanted, stop));
        Device {
            source,
            capabilities,
            trainer,
            shutdown,
            task,
        }
    }
}

impl Device {
    /// Connects, subscribes and starts supervising.
    ///
    /// # Errors
    ///
    /// If the first connection fails; later losses are retried.
    pub async fn open(
        transport: Arc<dyn Transport>,
        id: DeviceId,
        options: DeviceOptions,
        events: Events,
    ) -> Result<Self, TransportError> {
        let (_shutdown, mut stop) = watch::channel(false);
        Self::connect(transport, id, options, events, &mut stop)
            .await?
            .map(Opened::start)
            // Nobody asks it to stop.
            .ok_or(TransportError::NotConnected)
    }

    /// Connects and subscribes. `Ok(None)` if asked to stop meanwhile, which
    /// leaves no link behind.
    pub(crate) async fn connect(
        transport: Arc<dyn Transport>,
        id: DeviceId,
        options: DeviceOptions,
        events: Events,
        stop: &mut watch::Receiver<bool>,
    ) -> Result<Option<Opened>, TransportError> {
        let reporter = Reporter::new(options.source, options.clock.clone(), events);
        let supervisor = Supervisor {
            transport,
            id,
            options,
            reporter,
        };
        let session = supervisor.establish(&Wanted::Anything, stop).await?;
        Ok(session.map(|session| Opened {
            supervisor,
            session,
        }))
    }

    /// Its number in samples and events.
    #[must_use]
    pub fn source(&self) -> SourceId {
        self.source
    }

    /// What it offered when first connected.
    #[must_use]
    pub fn capabilities(&self) -> &[Capability] {
        &self.capabilities
    }

    /// Its trainer control, if it is a trainer.
    #[must_use]
    pub fn trainer(&self) -> Option<Arc<dyn TrainerControl>> {
        self.trainer
            .clone()
            .map(|control| control as Arc<dyn TrainerControl>)
    }

    /// The target powers a trainer accepts.
    #[must_use]
    pub fn power_range(&self) -> Option<SupportedPowerRange> {
        self.trainer.as_ref().and_then(|t| t.power_range())
    }

    /// Disconnects and waits until it is done. Release the trainer first.
    pub async fn close(self) {
        self.shutdown.send_replace(true);
        // A join error means the task panicked; there is nothing left to close.
        let _ = self.task.await;
    }
}

#[async_trait]
impl LiveDevice for Device {
    fn source(&self) -> SourceId {
        Device::source(self)
    }

    fn capabilities(&self) -> &[Capability] {
        Device::capabilities(self)
    }

    fn trainer(&self) -> Option<Arc<dyn TrainerControl>> {
        Device::trainer(self)
    }

    async fn close(self: Box<Self>) {
        Device::close(*self).await;
    }
}
