//! Keeps the computer awake during a ride, as far as the ride needs it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};

use coach_session::{KeepAwake, RideSnapshot, Wakefulness, stay_awake};
use tokio::sync::watch;
use tokio::task::AbortHandle;

use crate::app::Core;

/// Lets the computer sleep again when it is dropped.
pub(super) struct Awake(AbortHandle);

impl Drop for Awake {
    fn drop(&mut self) {
        self.0.abort();
    }
}

impl Awake {
    /// Follows a ride until this is dropped.
    pub(super) fn during(core: &Arc<Core>, ride: watch::Receiver<Arc<RideSnapshot>>) -> Self {
        let is_told = Arc::new(AtomicBool::new(false));
        let weak = Arc::downgrade(core);
        let task = core.handle().spawn(stay_awake(
            ride,
            |ride| ride.state,
            move |what| take(weak.clone(), Arc::clone(&is_told), what),
        ));
        Self(task.abort_handle())
    }
}

/// Gets hold of what keeps the computer awake, or says once that it may sleep.
async fn take(core: Weak<Core>, is_told: Arc<AtomicBool>, what: Wakefulness) -> Option<KeepAwake> {
    let (awake, trouble) = match KeepAwake::start(what).await {
        Ok(awake) => {
            let is_lid_free = awake.as_ref().is_some_and(|awake| !awake.covers_lid());
            let trouble =
                "The computer stays awake during the ride, but not with the lid closed.".to_owned();
            (awake, is_lid_free.then_some(trouble))
        }
        Err(error) => {
            let trouble = format!(
                "The computer cannot be kept awake ({error}): leave the lid open, and see that it \
                 does not go to sleep."
            );
            (None, Some(trouble))
        }
    };
    if let Some(trouble) = trouble
        && what == Wakefulness::Full
        && !is_told.swap(true, Ordering::Relaxed)
        && let Some(core) = core.upgrade()
    {
        core.notice(trouble);
    }
    awake
}
