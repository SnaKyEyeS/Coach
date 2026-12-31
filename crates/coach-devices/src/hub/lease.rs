//! The right to command a trainer.

use std::sync::Arc;
use std::time::Duration;

use coach_core::sample::SourceId;
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio::time::{Instant, sleep, timeout_at};

use super::board::Board;
use super::debts::Debts;
use super::state::LeaseState;
use crate::control::{ControlError, Released, TrainerControl};

/// How long releasing the trainer is tried. Long enough for a link that has just
/// dropped to come back, and to go down the whole ladder of a trainer that does
/// not answer.
const RELEASE_LIMIT: Duration = Duration::from_secs(25);
const RELEASE_RETRY: Duration = Duration::from_secs(1);

/// The control of a trainer, held by one owner at a time.
///
/// However it goes (given back, dropped, its owner's task cancelled or dead of a
/// panic), a task of its own then releases the trainer: there is no other way
/// out. The device stays connected.
pub struct ControlLease {
    source: SourceId,
    control: Arc<dyn TrainerControl>,
    /// Dropping it is what gives the control back.
    let_go: oneshot::Sender<()>,
    released: oneshot::Receiver<Result<Released, ControlError>>,
}

/// Marks the trainer free, also if releasing it fails or panics.
pub(super) struct Free {
    source: SourceId,
    address: String,
    board: Arc<Board>,
    debts: Arc<Debts>,
}

impl Free {
    pub(super) fn new(
        source: SourceId,
        address: String,
        board: Arc<Board>,
        debts: Arc<Debts>,
    ) -> Self {
        Self {
            source,
            address,
            board,
            debts,
        }
    }

    fn set(&self, lease: LeaseState) {
        self.board
            .update(self.source, |entry| entry.state.lease = lease);
    }
}

impl Drop for Free {
    fn drop(&mut self) {
        self.set(LeaseState::Free);
    }
}

impl ControlLease {
    /// The caller has marked the trainer as held. It is released in this runtime.
    pub(super) fn new(control: Arc<dyn TrainerControl>, free: Free, runtime: &Handle) -> Self {
        let source = free.source;
        let (let_go, holder) = oneshot::channel::<()>();
        let (done, released) = oneshot::channel();
        let theirs = Arc::clone(&control);
        runtime.spawn(async move {
            // Never sent: it ends when the holder is gone.
            let _ = holder.await;
            free.set(LeaseState::Releasing);
            let result = release(&*theirs).await;
            if result.is_ok() {
                free.debts.settle(&free.address);
            }
            // Before the holder learns of it, who may want it again at once.
            drop(free);
            let _ = done.send(result);
        });
        Self {
            source,
            control,
            let_go,
            released,
        }
    }

    /// The trainer it is for.
    #[must_use]
    pub fn source(&self) -> SourceId {
        self.source
    }

    /// The trainer's control, for as long as the lease lasts.
    #[must_use]
    pub fn control(&self) -> &dyn TrainerControl {
        &*self.control
    }

    /// Gives the control back and waits until the trainer is released. The
    /// release goes on if this is cancelled.
    ///
    /// # Errors
    ///
    /// If the trainer could not be told for 25 s. It may still hold its load; it
    /// is released first of all when its link is back.
    pub async fn release(self) -> Result<Released, ControlError> {
        drop(self.let_go);
        // If the task died, the trainer was not told.
        self.released
            .await
            .unwrap_or(Err(ControlError::NotConnected))
    }
}

/// Releases the trainer, trying again for a while if it cannot be told.
async fn release(control: &dyn TrainerControl) -> Result<Released, ControlError> {
    let deadline = Instant::now() + RELEASE_LIMIT;
    let mut failure = ControlError::Timeout;
    loop {
        match timeout_at(deadline, control.release()).await {
            Ok(Ok(released)) => return Ok(released),
            Ok(Err(error)) => failure = error,
            Err(_) => return Err(failure),
        }
        if Instant::now() + RELEASE_RETRY >= deadline {
            return Err(failure);
        }
        sleep(RELEASE_RETRY).await;
    }
}
