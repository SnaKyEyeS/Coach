//! The trainer between rides. Nothing may leave it braking: what a crash or a lost
//! link has left on it is taken off as soon as it is there, and the rider can ask for
//! it at any time.

use std::sync::{Arc, Weak};
use std::time::Duration;

use coach_core::sample::{Capability, SourceId};
use coach_devices::control::ControlError;
use coach_devices::hub::{ControlLease, DeviceState, HubError, LeaseState, Link};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::devices::{display_name, state_of};
use crate::error::AppError;
use crate::plain;
use crate::reply::Reply;

/// How long to wait before a trainer that has just dropped out is looked for again.
const AGAIN: Duration = Duration::from_secs(1);

/// Taking the load off a trainer by hand, between rides.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReleaseOffer {
    /// It on a button.
    pub label: String,
    /// When to do it, for the rider.
    pub text: String,
    /// The trainer may still hold a load: nothing has confirmed that it was released.
    pub is_advised: bool,
}

/// What to offer for a device: nothing if it is no trainer that can be released now.
pub(crate) fn release_offer(core: &Core, state: &DeviceState) -> Option<ReleaseOffer> {
    let is_free = state.link == Link::Connected
        && state.lease == LeaseState::Free
        && state.can(Capability::TrainerControl)
        && lock(&core.ride).is_none();
    let is_advised = core.hub.debts().has(&state.known.address);
    let text = if is_advised {
        "It may still hold an earlier load. This releases it."
    } else {
        "Pedals heavy with no ride? This releases the load."
    };
    is_free.then(|| ReleaseOffer {
        label: "Release the trainer".to_owned(),
        text: text.to_owned(),
        is_advised,
    })
}

/// Whoever may have loaded it, this takes the load off.
async fn release(lease: ControlLease) -> std::result::Result<(), ControlError> {
    lease.control().assume_held();
    lease.release().await.map(|_| ())
}

fn is_there(state: &DeviceState) -> bool {
    state.is_wanted && state.link == Link::Connected && state.can(Capability::TrainerControl)
}

/// Waits until the trainer with this address is connected; `None` if the app is gone.
async fn connected(core: &Weak<Core>, address: &str) -> Option<SourceId> {
    let is_it = |state: &&DeviceState| state.known.address == address && is_there(state);
    let mut states = core.upgrade()?.hub.states();
    let states = states
        .wait_for(|states| states.iter().any(|state| is_it(&state)))
        .await
        .ok()?;
    states.iter().find(is_it).map(|state| state.source)
}

/// Frees a trainer that an earlier run of the app may have left loaded, as soon as it
/// is connected: it still holds what it was told, and nobody else knows (decision 162).
pub(crate) async fn free_as_soon_as_it_is_there(core: Weak<Core>, address: String) {
    while let Some(source) = connected(&core, &address).await {
        let Some(this) = core.upgrade() else { return };
        let _held = this.trainer.lock().await;
        if lock(&this.ride).is_some() {
            // A ride has the trainer, or will in a moment: its end makes up for it.
            return;
        }
        let failure = match this.hub.lease(source).await {
            Ok(lease) => release(lease).await.err().map(|error| {
                (this.options.log)(&format!("the trainer could not be released: {error}"));
                plain::control(&error).to_owned()
            }),
            // It has just dropped out, or was let go of.
            Err(HubError::NotConnected | HubError::Unknown) => {
                tokio::time::sleep(AGAIN).await;
                continue;
            }
            // Of what the hub says of itself, in words of ours.
            Err(error) => Some(error.to_string()),
        };
        if let Some(cause) = failure {
            this.urgent(format!(
                "The trainer may still hold the power of an earlier ride: the trainer could not \
                 be released: {cause}. Unplug it for a moment."
            ));
        }
        return;
    }
}

impl App {
    /// Takes the load off a trainer that is connected, whoever has put it there: for
    /// the rider who finds the pedals heavy without a ride. What the answer says is
    /// for him.
    pub fn release_trainer(&self, address: impl Into<String>) -> Reply<String> {
        const IN_A_RIDE: AppError =
            AppError::NotNow("The ride has the trainer: a pause or its end releases it.");
        let (address, core) = (address.into(), Arc::clone(self.core()));
        self.spawn(async move {
            if lock(&core.ride).is_some() {
                return Err(IN_A_RIDE);
            }
            // Perhaps it is being released already.
            let _held = core.trainer.lock().await;
            if lock(&core.ride).is_some() {
                return Err(IN_A_RIDE);
            }
            let state = state_of(&core, &address)?;
            let released = release(core.hub.lease(state.source).await?).await;
            released.map_err(|error| {
                (core.options.log)(&format!("the trainer could not be released: {error}"));
                AppError::NotReleased(error)
            })?;
            Ok(format!(
                "{} released. Pedals still heavy? Unplug it briefly.",
                display_name(&state)
            ))
        })
    }
}
