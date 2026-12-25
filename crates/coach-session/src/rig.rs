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
    /// Each with its number.
    orders: mpsc::UnboundedSender<(u64, Order)>,
    answers: mpsc::UnboundedReceiver<Answer>,
}

/// Tells when the trainer is free, and whether it took its release.
pub(crate) type Freed = oneshot::Receiver<Result<Released, ControlError>>;

impl Rig {
    /// Takes charge of the trainer, if there is one to be controlled.
    /// `may_be_loaded`: another run of the app may have left it holding
    /// something. Then the first release is told, not thought needless.
    pub(crate) fn new(lease: Option<ControlLease>, may_be_loaded: bool) -> (Self, Freed) {
        let (orders, mut incoming) = mpsc::unbounded_channel();
        let (outgoing, answers) = mpsc::unbounded_channel();
        let (done, freed) = oneshot::channel();
        tokio::spawn(async move {
            let result = match lease {
                Some(lease) => {
                    if may_be_loaded {
                        lease.control().assume_held();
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
    pub(crate) fn order(&self, number: u64, order: Order) {
        // The task lives until this sender is dropped.
        let _ = self.orders.send((number, order));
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
    mut orders: mpsc::UnboundedReceiver<(u64, Order)>,
    answers: mpsc::UnboundedSender<Answer>,
) {
    let newest = AtomicU64::new(0);
    let mut is_engaged = false;
    // Several may be under way: the control sends one at a time. A release overtakes
    // what is under way, and of the settings that wait only the newest is sent.
    let mut running = FuturesUnordered::new();
    loop {
        tokio::select! {
            order = orders.recv() => {
                let Some((number, order)) = order else { return };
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

/// Carries out one order. `None` if a newer one has made it pointless before the trainer said
/// anything to it. The newest is always answered: the ride waits for it.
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
        // back, or the trainer ours again.
        Err(ControlError::NotConnected | ControlError::Taken) => Reply::Kept,
        Err(ControlError::Overtaken) if is_overtaken() => return None,
        Err(error) => Reply::Failed(error.to_string()),
    };
    Some(Answer {
        number,
        order,
        reply,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Duration;

    use coach_core::sample::SourceId;
    use coach_core::units::Watts;
    use coach_devices::clock::SessionClock;
    use coach_devices::control::Load;
    use coach_devices::device::{Device, DeviceOptions};
    use coach_devices::select::find;
    use coach_devices::transport::Transport;
    use coach_devices::transport::sim::{SimTransport, TRAINER};

    use super::*;

    /// What the trainer has answered is told, also if a newer order has come meanwhile; what it
    /// was never asked is not. The newest is always answered, also if somebody else takes the
    /// trainer's load off under it.
    #[tokio::test(start_paused = true)]
    async fn every_order_that_was_sent_is_answered_and_the_newest_always()
    -> Result<(), Box<dyn std::error::Error>> {
        let sim = SimTransport::new(1);
        let transport: Arc<dyn Transport> = Arc::new(sim.clone());
        let scan = transport.scan().await?;
        let found = find(scan, &[TRAINER.to_owned()], Duration::from_secs(5)).await?;
        let (events, _heard) = mpsc::unbounded_channel();
        let options = DeviceOptions::new(SourceId(1), SessionClock::start());
        let device = Device::open(transport, found[0].id.clone(), options, events).await?;
        let trainer = device.trainer().ok_or("no trainer")?;
        sim.delay_responses(TRAINER, Duration::from_millis(1700));

        let (give, orders) = mpsc::unbounded_channel();
        let (answers, mut answered) = mpsc::unbounded_channel();
        let give_orders = async {
            let hold = |watts| Order::Hold(Load::Power(Watts(watts)));
            // The third and the fourth come while the second is under way.
            for (number, watts, then_wait_ms) in [
                (1, 100, 8000),
                (2, 110, 300),
                (3, 120, 300),
                (4, 130, 8000),
                (5, 140, 300),
            ] {
                give.send((number, hold(watts)))?;
                tokio::time::sleep(Duration::from_millis(then_wait_ms)).await;
            }
            trainer.release().await?;
            drop(give);
            Ok::<_, Box<dyn std::error::Error>>(())
        };
        let (given, ()) = tokio::join!(give_orders, carry_out_orders(&*trainer, orders, answers));
        given?;
        let heard: Vec<(u64, bool)> = std::iter::from_fn(|| answered.try_recv().ok())
            .map(|answer| (answer.number, matches!(answer.reply, Reply::Done(_))))
            .collect();
        assert_eq!(heard, [(1, true), (2, true), (4, true), (5, false)]);
        Ok(())
    }
}
