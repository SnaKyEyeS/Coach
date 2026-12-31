//! The task that keeps one device connected: it connects it, however long that
//! takes, and disconnects it when asked to, once nobody commands it any more.
//! Reconnecting after a loss is the device's own business.

use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::Capability;
use tokio::sync::{Notify, watch};
use tokio::task::JoinHandle;
use tokio::time::timeout;

use super::Core;
use super::board::{Board, Keeper};
use super::state::{DeviceState, LeaseState, Link};
use crate::device::{Device, DeviceOptions, FIRST_RETRY, LAST_RETRY, stopped};
use crate::event::{Events, Notice, Reporter};
use crate::transport::{DeviceId, Transport};

/// How long disconnecting may take. One that hangs is left to the end of the
/// process.
const CLOSE_LIMIT: Duration = Duration::from_secs(10);

struct Task {
    board: Arc<Board>,
    transport: Arc<dyn Transport>,
    events: Events,
    options: DeviceOptions,
    id: DeviceId,
}

impl Keeper {
    /// Starts keeping a device connected, once `previous` has let go of it.
    pub(super) fn start(
        core: &Core,
        state: &DeviceState,
        previous: Option<JoinHandle<()>>,
    ) -> Self {
        let (stop, stopping) = watch::channel(false);
        let wake = Arc::new(Notify::new());
        let task = Task {
            board: Arc::clone(&core.board),
            transport: Arc::clone(&core.transport),
            events: core.events.clone(),
            options: DeviceOptions {
                control: core.options.control.clone(),
                is_trainer: state.can(Capability::TrainerControl),
                wake: Arc::clone(&wake),
                shared: core.shared.clone(),
                ..DeviceOptions::new(state.source, core.clock.clone())
            },
            id: DeviceId(state.known.address.clone()),
        };
        let task = core.runtime.spawn(async move {
            if let Some(previous) = previous {
                // Dead or done: either way it holds the device no more.
                let _ = previous.await;
            }
            task.run(stopping).await;
        });
        Self { stop, wake, task }
    }
}

impl Task {
    async fn run(self, mut stop: watch::Receiver<bool>) {
        let source = self.options.source;
        let Some(device) = self.connect(&mut stop).await else {
            self.board.update(source, |entry| entry.state.lost());
            return;
        };
        stopped(&mut stop).await;
        // The trainer is released before its link is cut, whoever held it.
        self.board
            .wait_until(source, |state| state.lease == LeaseState::Free)
            .await;
        self.board.update(source, |entry| entry.control = None);
        let _ = timeout(CLOSE_LIMIT, device.close()).await;
        // Whoever listens did not ask for this, and must know.
        Reporter::new(source, self.options.clock.clone(), self.events.clone()).notice(Notice::Lost);
    }

    /// Tries until it is connected; `None` if asked to stop.
    async fn connect(&self, stop: &mut watch::Receiver<bool>) -> Option<Device> {
        let source = self.options.source;
        let mut delay = FIRST_RETRY;
        self.board.update(source, |entry| {
            entry.state.link = Link::Connecting;
            entry.state.failures = 0;
            entry.state.error = None;
        });
        loop {
            let connected = Device::connect(
                Arc::clone(&self.transport),
                self.id.clone(),
                self.options.clone(),
                self.events.clone(),
                stop,
            );
            match connected.await {
                Ok(None) => return None,
                Ok(Some(opened)) => {
                    // Before it is reported as connected: whoever hears that may
                    // want to use it.
                    self.board.update(source, |entry| {
                        let control = opened.trainer();
                        entry.state.offers(opened.capabilities());
                        entry.state.power_range = control.as_ref().and_then(|c| c.power_range());
                        entry.control = control;
                    });
                    return Some(opened.start());
                }
                Err(error) => self.board.update(source, |entry| {
                    entry.state.failures += 1;
                    entry.state.error = Some(error);
                }),
            }
            tokio::select! {
                () = stopped(stop) => return None,
                () = self.options.wake.notified() => delay = FIRST_RETRY,
                () = tokio::time::sleep(delay) => {}
            }
            delay = (delay * 2).min(LAST_RETRY);
        }
    }
}
