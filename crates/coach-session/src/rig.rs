//! The hardware of a ride: carries out orders to the trainer, and gives
//! everything back at the end.
//!
//! A task of its own, for two reasons. A command may take many seconds (a
//! trainer that does not answer is asked again), and the ride must not wait for
//! it. And cleaning up must not depend on how the ride ends: whenever the
//! [`Rig`] is dropped, be it by a normal end, an error, a panic or a cancelled
//! task, this task frees the trainer and disconnects every device. There is no
//! other way out.

use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use coach_devices::control::{ControlError, Released, TrainerControl};
use futures::stream::{FuturesUnordered, StreamExt};
use tokio::sync::{mpsc, oneshot};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout, timeout_at};

use crate::connect::ConnectedDevice;
use crate::machine::{Answer, Order, Reply};

/// How long freeing the trainer is tried. Long enough for a link that has just
/// dropped to come back, and to go down the whole ladder of a trainer that does
/// not answer.
const RELEASE_LIMIT: Duration = Duration::from_secs(25);
const RELEASE_RETRY: Duration = Duration::from_secs(1);
/// How long disconnecting may take.
const CLOSE_LIMIT: Duration = Duration::from_secs(10);

/// The ride's hold on the hardware.
pub(crate) struct Rig {
    orders: mpsc::UnboundedSender<Order>,
    answers: mpsc::UnboundedReceiver<Answer>,
}

/// Tells when the hardware is free, and whether the trainer took its release.
pub(crate) type Freed = oneshot::Receiver<Result<Released, ControlError>>;

impl Rig {
    /// Takes charge of the devices. `control` is the trainer that gets the
    /// orders.
    pub(crate) fn new(
        devices: Vec<ConnectedDevice>,
        control: Option<Arc<dyn TrainerControl>>,
    ) -> (Self, Freed) {
        let (orders, incoming) = mpsc::unbounded_channel();
        let (outgoing, answers) = mpsc::unbounded_channel();
        let (done, freed) = oneshot::channel();
        tokio::spawn(async move {
            let result = match control {
                Some(control) => {
                    carry_out_orders(&*control, incoming, outgoing).await;
                    release(&*control).await
                }
                None => {
                    let mut incoming = incoming;
                    while incoming.recv().await.is_some() {}
                    Ok(Released::NotHeld)
                }
            };
            close_all(devices).await;
            // Nobody may be waiting any more.
            let _ = done.send(result);
        });
        (Self { orders, answers }, freed)
    }

    /// Gives an order. It overtakes earlier ones that are not done yet.
    pub(crate) fn order(&self, order: Order) {
        // The task lives until this sender is dropped.
        let _ = self.orders.send(order);
    }

    /// How the last order went. Never returns after the task has died.
    pub(crate) async fn answer(&mut self) -> Answer {
        match self.answers.recv().await {
            Some(answer) => answer,
            None => std::future::pending().await,
        }
    }
}

/// Carries out orders until the ride lets go.
async fn carry_out_orders(
    control: &dyn TrainerControl,
    mut orders: mpsc::UnboundedReceiver<Order>,
    answers: mpsc::UnboundedSender<Answer>,
) {
    let newest = AtomicU64::new(0);
    let mut number = 0;
    let mut is_engaged = false;
    // Several may be under way: the control queues them in the order they are
    // first polled, and gives up an earlier one when it sees a later one.
    let mut running = FuturesUnordered::new();
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some(order) = order else { return };
                number += 1;
                newest.store(number, Ordering::Relaxed);
                let engages = matches!(order, Order::SetPower(_)) && !is_engaged;
                is_engaged = matches!(order, Order::SetPower(_));
                running.push(carry_out(control, order, engages, number, &newest));
            }
            Some(answer) = running.next(), if !running.is_empty() => {
                if let Some(answer) = answer {
                    let _ = answers.send(answer);
                }
            }
        }
    }
}

/// Carries out one order. `None` if a newer one has made it pointless.
async fn carry_out(
    control: &dyn TrainerControl,
    order: Order,
    engages: bool,
    number: u64,
    newest: &AtomicU64,
) -> Option<Answer> {
    let is_overtaken = || newest.load(Ordering::Relaxed) != number;
    let result = match order {
        Order::SetPower(watts) => {
            if engages {
                // Some machines want a started session before they take a
                // target; others have no such notion, or say it has started
                // already. If it matters, setting the power fails as well.
                let _ = control.start().await;
                if is_overtaken() {
                    return None;
                }
            }
            control.set_target_power(watts).await.map(|()| None)
        }
        Order::Release => control.release().await.map(|released| match released {
            Released::By(step) => Some(step.name()),
            Released::NotHeld => None,
        }),
    };
    let reply = match result {
        Ok(how) => Reply::Done(how),
        // The control remembers what is wanted, and sees to it when the link is
        // back.
        Err(ControlError::NotConnected) => Reply::Kept,
        Err(ControlError::Overtaken) => return None,
        Err(error) => Reply::Failed(error.to_string()),
    };
    (!is_overtaken()).then_some(Answer { order, reply })
}

/// Frees the trainer, trying again for a while if it cannot be told.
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

/// Disconnects devices all at once, so that a slow one does not delay the
/// others.
pub(crate) async fn close_all(devices: Vec<ConnectedDevice>) {
    let mut closing: JoinSet<()> = JoinSet::new();
    for connected in devices {
        closing.spawn(connected.device.close());
    }
    // One that hangs is left to the end of the process.
    let _ = timeout(CLOSE_LIMIT, async {
        while closing.join_next().await.is_some() {}
    })
    .await;
}
