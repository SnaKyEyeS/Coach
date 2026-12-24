//! The ride's hold on the trainer: carries out its orders, and gives the control
//! back at the end.
//!
//! A task of its own, for two reasons. A command may take many seconds (a trainer
//! that does not answer is asked again), and the ride must not wait for it. And
//! letting go must not depend on how the ride ends: whenever the [`Rig`] is
//! dropped, be it by a normal end, an error, a panic or a cancelled task, this
//! task gives the [`ControlLease`] back, which releases the trainer. Should this
//! task itself die, the lease does so by itself. The devices stay connected.

use std::sync::atomic::{AtomicU64, Ordering};

use coach_devices::control::{ControlError, Released, TrainerControl};
use coach_devices::hub::ControlLease;
use futures::stream::{FuturesUnordered, StreamExt};
use tokio::sync::{mpsc, oneshot};

use crate::machine::{Answer, Order, Reply};

/// The ride's hold on the trainer.
pub(crate) struct Rig {
    orders: mpsc::UnboundedSender<Order>,
    answers: mpsc::UnboundedReceiver<Answer>,
}

/// Tells when the trainer is free, and whether it took its release.
pub(crate) type Freed = oneshot::Receiver<Result<Released, ControlError>>;

impl Rig {
    /// Takes charge of the trainer, if there is one to be controlled.
    /// `may_be_loaded`: another run of the app may have left it holding
    /// something. Then control is taken at once, so that the first release is
    /// told and not thought needless.
    pub(crate) fn new(lease: Option<ControlLease>, may_be_loaded: bool) -> (Self, Freed) {
        let (orders, mut incoming) = mpsc::unbounded_channel();
        let (outgoing, answers) = mpsc::unbounded_channel();
        let (done, freed) = oneshot::channel();
        tokio::spawn(async move {
            let result = match lease {
                Some(lease) => {
                    if may_be_loaded {
                        // If it is refused now, the release asks for it again.
                        let _ = lease.control().request_control().await;
                    }
                    carry_out_orders(lease.control(), incoming, outgoing).await;
                    lease.release().await
                }
                None => {
                    while incoming.recv().await.is_some() {}
                    Ok(Released::NotHeld)
                }
            };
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
                let engages = matches!(order, Order::Hold(_)) && !is_engaged;
                is_engaged = matches!(order, Order::Hold(_));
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
        Order::Hold(load) => {
            if engages {
                // Some machines want a started session before they take a
                // target; others have no such notion, or say it has started
                // already. If it matters, setting the load fails as well.
                let _ = control.start().await;
                if is_overtaken() {
                    return None;
                }
            }
            control.hold(load).await.map(|()| None)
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
