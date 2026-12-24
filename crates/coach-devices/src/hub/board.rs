//! The hub's shared memory: every device's state, and who listens.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use coach_core::sample::SourceId;
use coach_core::units::Instant;
use tokio::sync::{Notify, mpsc, watch};
use tokio::task::JoinHandle;

use super::debts::Debts;
use super::state::{DeviceState, LeaseState, Link};
use crate::control::TrainerControl;
use crate::event::{DeviceEvent, Events};
use crate::transport::Discovery;

/// The hold on the task that keeps a device connected.
pub(super) struct Keeper {
    /// Asks it to disconnect and end.
    pub(super) stop: watch::Sender<bool>,
    /// Has it try to connect now instead of later.
    pub(super) wake: Arc<Notify>,
    pub(super) task: JoinHandle<()>,
}

/// One device.
pub(super) struct Entry {
    pub(super) state: DeviceState,
    /// While the device is in use.
    pub(super) control: Option<Arc<dyn TrainerControl>>,
    /// The last one stays until the next: it may still be disconnecting.
    pub(super) keeper: Option<Keeper>,
}

impl Entry {
    /// Has it tried at once if it is not connected. A connected one would only
    /// remember it until the link is next lost.
    fn wake(&self) {
        if let Some(keeper) = &self.keeper
            && self.state.link != Link::Connected
        {
            keeper.wake.notify_one();
        }
    }
}

#[derive(Default)]
pub(super) struct Inner {
    pub(super) entries: Vec<Entry>,
    pub(super) is_closed: bool,
    pub(super) devices_so_far: u32,
    listeners: Vec<Events>,
}

impl Inner {
    pub(super) fn entry(&mut self, source: SourceId) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|e| e.state.source == source)
    }
}

/// Everything goes through one lock, so that states, their publication and the
/// events that listeners get are in one order.
pub(super) struct Board {
    inner: Mutex<Inner>,
    states: watch::Sender<Arc<[DeviceState]>>,
}

impl Board {
    pub(super) fn new() -> Self {
        Self {
            inner: Mutex::default(),
            states: watch::Sender::new(Arc::from([])),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn publish(&self, inner: &Inner) {
        let states = inner.entries.iter().map(|e| e.state.clone()).collect();
        self.states.send_replace(states);
    }

    /// Changes something and shows it.
    pub(super) fn change<T>(&self, change: impl FnOnce(&mut Inner) -> T) -> T {
        let mut inner = self.lock();
        let result = change(&mut inner);
        self.publish(&inner);
        result
    }

    /// Changes one device; nothing if it has been forgotten.
    pub(super) fn update(&self, source: SourceId, change: impl FnOnce(&mut Entry)) {
        self.change(|inner| {
            if let Some(entry) = inner.entry(source) {
                change(entry);
            }
        });
    }

    pub(super) fn states(&self) -> watch::Receiver<Arc<[DeviceState]>> {
        self.states.subscribe()
    }

    /// Waits until this holds for a device, or it has been forgotten.
    pub(super) async fn wait_until(&self, source: SourceId, holds: fn(&DeviceState) -> bool) {
        let mut states = self.states();
        // The sender lives as long as `self`.
        let _ = states
            .wait_for(|states| {
                states
                    .iter()
                    .find(|state| state.source == source)
                    .is_none_or(holds)
            })
            .await;
    }

    pub(super) fn listen(&self, now: Instant) -> mpsc::UnboundedReceiver<DeviceEvent> {
        let (sender, receiver) = mpsc::unbounded_channel();
        let mut inner = self.lock();
        for entry in &inner.entries {
            for event in entry.state.as_events(now) {
                // The receiver is right here.
                let _ = sender.send(event);
            }
        }
        inner.listeners.push(sender);
        receiver
    }

    /// Takes an event in and passes it on.
    pub(super) fn take(&self, event: &DeviceEvent) {
        let mut inner = self.lock();
        let is_news = inner
            .entry(event.source())
            .is_some_and(|entry| entry.state.take(event));
        inner
            .listeners
            .retain(|listener| listener.send(event.clone()).is_ok());
        if is_news {
            self.publish(&inner);
        }
    }

    /// A release that could not be told in time has been made up for. While somebody
    /// has the control, his own release counts.
    pub(super) fn released_late(&self, source: SourceId, debts: &Arc<Debts>) {
        self.update(source, |entry| {
            if entry.state.lease == LeaseState::Free {
                debts.settle(&entry.state.known.address);
            }
        });
    }

    /// A scan has heard a device: no use in waiting any longer to connect it.
    pub(super) fn heard(&self, discovery: &Discovery) {
        self.change(|inner| {
            let mut entries = inner.entries.iter_mut();
            let Some(entry) = entries.find(|e| e.state.known.address == discovery.id.0) else {
                return;
            };
            entry.state.is_alive();
            entry.wake();
        });
    }

    /// Somebody is waiting for the devices.
    pub(super) fn wake_all(&self) {
        self.lock().entries.iter().for_each(Entry::wake);
    }
}
