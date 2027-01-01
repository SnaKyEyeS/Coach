//! The devices of the app, for as long as it runs.
//!
//! ```text
//!              ┌ keeper ─ Device ┐
//!  DeviceHub ──┼ keeper ─ Device ┼─ events ─▶ board ─┬▶ states (watch)
//!              └ keeper ─ Device ┘                   ├▶ listener
//!                                                    └▶ listener ...
//! ```
//!
//! - **Remembered devices** ([`KnownDevice`]) are given to the hub as plain data
//!   and can be read back at any time to be kept. Each is kept connected: tried
//!   again and again with a growing delay, at once when a scan hears it, until it
//!   is [disconnected](DeviceHub::disconnect).
//! - **States** ([`DeviceHub::states`]) are for displays: links, batteries, last
//!   values. **Listeners** ([`DeviceHub::listen`]) get every event, a ride for
//!   example, or a capture.
//! - **The control of a trainer** is lent to one holder at a time
//!   ([`DeviceHub::lease`]). It comes back with the trainer released and still
//!   connected. A device is not disconnected while it is lent.
//! - **[Debts]** are the trainers whose release nothing has confirmed. They are all
//!   the hub stores, if it is given a file for them.
//!
//! All events are stamped by the hub's one clock.
//!
//! **Everything runs in the runtime that the hub was made in**, whoever calls it from where:
//! the links, the drivers, a trainer's orders and their answers, its release. So whoever makes
//! the hub decides which threads the devices depend on ([`DeviceHub::runtime`]).

mod board;
mod debts;
mod keeper;
mod lease;
mod state;

use std::sync::Arc;

use coach_core::sample::SourceId;
use tokio::runtime::Handle;
use tokio::sync::{mpsc, watch};

use crate::clock::SessionClock;
use crate::control::ControlSettings;
use crate::event::{DeviceEvent, Events, Notice};
use crate::shared::Shared;
use crate::transport::{Discovery, Scan, Transport, TransportError};
use crate::vendors;
use board::{Board, Entry, Keeper};

pub use coach_core::model::{Device as KnownDevice, DeviceRole};
pub use debts::{Debt, Debts};
pub use lease::ControlLease;
use lease::Free;
pub use state::{DeviceState, LeaseState, Link, Readings, Timed};

/// The record of a device just found, without a role.
#[must_use]
pub fn found(discovery: &Discovery) -> KnownDevice {
    KnownDevice {
        address: discovery.id.0.clone(),
        name: vendors::name(discovery)
            .unwrap_or(discovery.label())
            .to_owned(),
        label: None,
        capabilities: Vec::new(),
        roles: Vec::new(),
        last_seen: None,
        battery_percent: None,
    }
}

/// How the hub treats its devices.
#[derive(Debug, Clone, Default)]
pub struct HubOptions {
    /// How trainers are commanded and released.
    pub control: ControlSettings,
    /// The trainers that may still hold a load. Default: only those of this run.
    pub debts: Arc<Debts>,
}

/// Why something cannot be done with a device.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum HubError {
    /// The hub does not have it.
    #[error("the device is not known")]
    Unknown,
    /// Its control is lent.
    #[error("the trainer is in use")]
    InUse,
    /// It is not connected now.
    #[error("the trainer is not connected")]
    NotConnected,
    /// It cannot be commanded.
    #[error("the device offers no trainer control")]
    NotATrainer,
    /// It was never seen to do what the role takes.
    #[error("the device cannot be used for that")]
    Incapable,
}

/// Every event of every device from now on; first the present state of each, as
/// a connected or lost notice and what else is known. Events are never dropped:
/// whoever listens must keep up, or let go of it.
pub type Listener = mpsc::UnboundedReceiver<DeviceEvent>;

struct Core {
    /// Where all of its tasks run.
    runtime: Handle,
    transport: Arc<dyn Transport>,
    clock: SessionClock,
    options: HubOptions,
    events: Events,
    board: Arc<Board>,
    /// What the drivers of its devices have in common.
    shared: Shared,
}

impl Drop for Core {
    fn drop(&mut self) {
        self.stop_all();
    }
}

impl Core {
    /// Has every device disconnected, a trainer once it is released.
    fn stop_all(&self) {
        self.board.change(|inner| {
            inner.is_closed = true;
            for entry in &mut inner.entries {
                stop(entry);
            }
        });
    }

    fn start(&self, entry: &mut Entry) {
        entry.state.is_wanted = true;
        let previous = entry.keeper.take().map(|keeper| keeper.task);
        entry.keeper = Some(Keeper::start(self, &entry.state, previous));
    }
}

fn stop(entry: &mut Entry) {
    entry.state.is_wanted = false;
    if let Some(keeper) = &entry.keeper {
        keeper.stop.send_replace(true);
    }
}

/// The devices of the app. Clones are the same hub; when the last one is
/// dropped every device is disconnected in the background, a trainer that is
/// lent only once it has come back. [`close`](Self::close) waits for that.
#[derive(Clone)]
pub struct DeviceHub {
    core: Arc<Core>,
}

impl DeviceHub {
    /// A hub without devices. Must be called inside a tokio runtime, which is the one that
    /// everything of its devices runs in from then on.
    #[must_use]
    pub fn new(transport: Arc<dyn Transport>, options: HubOptions) -> Self {
        options.debts.clear_leftover();
        let (events, mut incoming) = mpsc::unbounded_channel();
        let board = Arc::new(Board::new());
        let (taking, debts) = (Arc::clone(&board), Arc::clone(&options.debts));
        let runtime = Handle::current();
        // Ends when the hub and its last device are gone; so do the listeners.
        runtime.spawn(async move {
            while let Some(event) = incoming.recv().await {
                taking.take(&event);
                if let DeviceEvent::Notice {
                    source,
                    notice: Notice::Released(_),
                    ..
                } = event
                {
                    taking.released_late(source, &debts);
                }
            }
        });
        Self {
            core: Arc::new(Core {
                runtime,
                transport,
                clock: SessionClock::start(),
                options,
                events,
                board,
                shared: Shared::default(),
            }),
        }
    }

    /// The runtime of the devices. What has to go on for as long as a trainer is commanded
    /// runs there too.
    #[must_use]
    pub fn runtime(&self) -> &Handle {
        &self.core.runtime
    }

    /// The clock that stamps every event.
    #[must_use]
    pub fn clock(&self) -> &SessionClock {
        &self.core.clock
    }

    /// Looks for peripherals around, until the stream is dropped.
    ///
    /// # Errors
    ///
    /// If scanning cannot start.
    pub async fn scan(&self) -> Result<Scan, TransportError> {
        // Not in the caller's runtime: the first to need the system's Bluetooth decides where
        // its connection lives, for the devices too.
        let transport = Arc::clone(&self.core.transport);
        let scan = self
            .core
            .runtime
            .spawn(async move { transport.scan().await });
        let mut found = scan
            .await
            .map_err(|error| TransportError::Backend(error.to_string()))??;
        let (sender, receiver) = mpsc::unbounded_channel();
        let board = Arc::clone(&self.core.board);
        self.core.runtime.spawn(async move {
            loop {
                let discovery = tokio::select! {
                    () = sender.closed() => break,
                    discovery = found.recv() => discovery,
                };
                let Some(discovery) = discovery else { break };
                if discovery.rssi.is_some() {
                    board.heard(&discovery);
                }
                if sender.send(discovery).is_err() {
                    break;
                }
            }
        });
        Ok(receiver)
    }

    // ---- Devices ------------------------------------------------------------

    /// Adds a device and keeps it connected from now on; one that is there
    /// already gets the new names and roles. Roles are taken away from whoever
    /// had them. Returns the number its events carry.
    pub fn remember(&self, device: KnownDevice) -> SourceId {
        self.core.board.change(|inner| {
            for entry in &mut inner.entries {
                entry
                    .state
                    .known
                    .roles
                    .retain(|role| !device.roles.contains(role));
            }
            let index = match inner
                .entries
                .iter()
                .position(|entry| entry.state.known.address == device.address)
            {
                Some(index) => {
                    let known = &mut inner.entries[index].state.known;
                    known.name = device.name;
                    known.label = device.label;
                    known.roles = device.roles;
                    index
                }
                None => {
                    let source = SourceId(inner.devices_so_far);
                    inner.devices_so_far += 1;
                    inner.entries.push(Entry {
                        state: DeviceState::new(source, device),
                        control: None,
                        keeper: None,
                    });
                    inner.entries.len() - 1
                }
            };
            let is_closed = inner.is_closed;
            let entry = &mut inner.entries[index];
            if is_closed {
                entry.state.is_wanted = false;
                entry.state.link = Link::Off;
            } else if entry.keeper.is_none() || !entry.state.is_wanted {
                self.core.start(entry);
            }
            entry.state.source
        })
    }

    /// Disconnects a device and removes it.
    ///
    /// # Errors
    ///
    /// [`HubError::Unknown`], or [`HubError::InUse`] during a ride and until its
    /// trainer is released.
    pub fn forget(&self, source: SourceId) -> Result<(), HubError> {
        self.core.board.change(|inner| {
            let entry = inner.entry(source).ok_or(HubError::Unknown)?;
            if entry.state.lease != LeaseState::Free {
                return Err(HubError::InUse);
            }
            stop(entry);
            inner.entries.retain(|e| e.state.source != source);
            Ok(())
        })
    }

    /// Keeps a device connected again after [`disconnect`](Self::disconnect).
    ///
    /// # Errors
    ///
    /// [`HubError::Unknown`].
    pub fn connect(&self, source: SourceId) -> Result<(), HubError> {
        self.core.board.change(|inner| {
            let is_closed = inner.is_closed;
            let entry = inner.entry(source).ok_or(HubError::Unknown)?;
            if !entry.state.is_wanted && !is_closed {
                self.core.start(entry);
            }
            Ok(())
        })
    }

    /// Has every device that is not connected tried now, not after its delay: for
    /// when the rider shows that he is waiting for them.
    pub fn try_now(&self) {
        self.core.board.wake_all();
    }

    /// Lets go of a device, which stays known.
    ///
    /// # Errors
    ///
    /// [`HubError::Unknown`], or [`HubError::InUse`] during a ride.
    pub fn disconnect(&self, source: SourceId) -> Result<(), HubError> {
        self.core.board.change(|inner| {
            let entry = inner.entry(source).ok_or(HubError::Unknown)?;
            if entry.state.lease == LeaseState::Held {
                return Err(HubError::InUse);
            }
            stop(entry);
            Ok(())
        })
    }

    /// Gives a role to one device, or to none.
    ///
    /// # Errors
    ///
    /// [`HubError::Unknown`], or [`HubError::Incapable`].
    pub fn assign(&self, role: DeviceRole, to: Option<SourceId>) -> Result<(), HubError> {
        self.core.board.change(|inner| {
            if let Some(source) = to {
                let entry = inner.entry(source).ok_or(HubError::Unknown)?;
                if !entry.state.can(role.capability()) {
                    return Err(HubError::Incapable);
                }
            }
            for entry in &mut inner.entries {
                let roles = &mut entry.state.known.roles;
                roles.retain(|&other| other != role);
                if Some(entry.state.source) == to {
                    roles.push(role);
                }
            }
            Ok(())
        })
    }

    // ---- What they say ------------------------------------------------------

    /// Every device as it is, in the order they were added, whenever something
    /// changes: several times a second. Copy what is borrowed and let go of it at once: the
    /// devices wait for whoever holds it.
    #[must_use]
    pub fn states(&self) -> watch::Receiver<Arc<[DeviceState]>> {
        self.core.board.states()
    }

    /// The devices as they are worth remembering now.
    #[must_use]
    pub fn known(&self) -> Vec<KnownDevice> {
        let states = self.states();
        states.borrow().iter().map(|s| s.known.clone()).collect()
    }

    /// Listens to every device, those added later included.
    #[must_use]
    pub fn listen(&self) -> Listener {
        self.core.board.listen(self.core.clock.now())
    }

    // ---- Control ------------------------------------------------------------

    /// The trainers that may still hold a load. One is struck out when a
    /// [lease](Self::lease) of it ends in a release, or when it could be released
    /// later on.
    #[must_use]
    pub fn debts(&self) -> &Debts {
        &self.core.options.debts
    }

    /// Borrows the control of a trainer. If it is just being released, waits for
    /// the end of that. That it has to be released is [written down](Debts) first; if
    /// it was owed from before, the end of the lease makes up for it, whether or not
    /// the holder commands anything.
    ///
    /// # Errors
    ///
    /// [`HubError`]: only one can have it, and only of a trainer that is
    /// connected now.
    pub async fn lease(&self, source: SourceId) -> Result<ControlLease, HubError> {
        let board = &self.core.board;
        let debts = &self.core.options.debts;
        loop {
            let lease = board.change(|inner| {
                let entry = inner.entry(source).ok_or(HubError::Unknown)?;
                match entry.state.lease {
                    LeaseState::Held => return Err(HubError::InUse),
                    LeaseState::Releasing => return Ok(None),
                    LeaseState::Free => {}
                }
                if !entry.state.is_wanted || entry.state.link != Link::Connected {
                    return Err(HubError::NotConnected);
                }
                let control = entry.control.clone().ok_or(HubError::NotATrainer)?;
                let known = &entry.state.known;
                if debts.has(&known.address) {
                    control.assume_held();
                }
                debts.owe(&known.address, &known.name);
                let free = Free::new(
                    source,
                    known.address.clone(),
                    Arc::clone(board),
                    Arc::clone(debts),
                );
                entry.state.lease = LeaseState::Held;
                Ok(Some(ControlLease::new(control, free, &self.core.runtime)))
            })?;
            match lease {
                Some(lease) => {
                    debts.written().await;
                    return Ok(lease);
                }
                None => {
                    board
                        .wait_until(source, |state| state.lease != LeaseState::Releasing)
                        .await;
                }
            }
        }
    }

    // ---- The end ------------------------------------------------------------

    /// Disconnects everything and waits until it is done. A trainer that is lent
    /// is never taken away: this waits until it has come back, so end the ride
    /// first. Afterwards the hub does nothing any more.
    pub async fn close(&self) {
        self.core.stop_all();
        let tasks: Vec<_> = self.core.board.change(|inner| {
            let keepers = inner.entries.iter_mut().filter_map(|e| e.keeper.take());
            keepers.map(|keeper| keeper.task).collect()
        });
        for task in tasks {
            // One that died has nothing left to disconnect.
            let _ = task.await;
        }
    }
}
