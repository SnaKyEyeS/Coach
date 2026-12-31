//! Every thread of the app's work stands still, and the rider still has his ride: what he asks
//! for through the socket reaches it, and a host that is told to stop frees the trainer.
//!
//! In real time, with the three runtimes of the program.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use coach_app_core::command::Command;
use coach_app_core::ride::RideAction;
use coach_app_core::{DataDir, DeviceSource, Options, RideThread};
use coach_devices::hub::LeaseState;
use coach_devices::transport::sim::SimTransport;
use coach_host::client::Client;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use coach_host::protocol::Farewell;
use common::{get_ready, soon, start_ride};
use tokio::runtime::{Builder, Runtime};
use tokio::sync::oneshot;
use tokio::time::{sleep, timeout};

fn threads(count: usize) -> Runtime {
    Builder::new_multi_thread()
        .worker_threads(count)
        .enable_all()
        .build()
        .unwrap()
}

/// Both threads of the app's work stand still in a task until this is dropped.
struct StandingStill(Arc<AtomicBool>);

impl StandingStill {
    fn of(work: &Runtime) -> Self {
        let (goes_on, both) = (Arc::new(AtomicBool::new(false)), Arc::new(Barrier::new(3)));
        for _ in 0..2 {
            let (goes_on, both) = (Arc::clone(&goes_on), Arc::clone(&both));
            work.spawn(async move {
                both.wait();
                while !goes_on.load(Ordering::SeqCst) {
                    std::thread::sleep(Duration::from_millis(1));
                }
            });
        }
        both.wait();
        Self(goes_on)
    }
}

impl Drop for StandingStill {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

/// How long it takes until this holds.
async fn until(holds: impl Fn() -> bool) -> Duration {
    let begun = Instant::now();
    let held = timeout(Duration::from_secs(5), async {
        while !holds() {
            sleep(Duration::from_millis(1)).await;
        }
    });
    held.await.map_or(Duration::MAX, |()| begun.elapsed())
}

#[test]
fn a_client_is_heard_and_a_stop_frees_the_trainer_while_the_apps_threads_stand_still() {
    let (front, work, rides) = (threads(1), threads(2), RideThread::start().unwrap());
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let mut app = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Other(Arc::new(sim.clone())),
    );
    app.rides = Some(rides.handle().clone());
    let mut options = HostOptions::new(app, RuntimeDir::at(root.path().join("run")));
    options.work = Some(work.handle().clone());
    let took = front.block_on(async {
        let host = Host::start(options).await.unwrap();
        let hub = host.app().hub().clone();
        let address = host.address().clone();
        let (stop, stopped) = oneshot::channel::<()>();
        let mut running = tokio::spawn(host.run(async {
            let _ = stopped.await;
        }));
        let mut client = Client::connect(&address, "test").await.unwrap();
        get_ready(&mut client).await;
        start_ride(&mut client).await;
        assert!(until(|| sim.load().is_some()).await < Duration::from_secs(5));

        let standing_still = StandingStill::of(&work);
        let mut took = Vec::new();
        let ask = |action| {
            // Its answer comes with the screen, which waits. The ride does not.
            let asked = client.send(Command::Act { action });
            async move {
                let answered = timeout(Duration::from_millis(1), asked).await;
                assert!(!matches!(answered, Ok(Err(_))), "{answered:?}");
            }
        };
        ask(RideAction::Pause).await;
        took.push(("a pause", until(|| sim.load().is_none()).await));
        ask(RideAction::Resume).await;
        took.push(("on again", until(|| sim.load().is_some()).await));
        let _ = stop.send(());
        let is_free = || {
            let states = hub.states();
            let states = states.borrow();
            sim.load().is_none() && states.iter().all(|state| state.lease == LeaseState::Free)
        };
        took.push(("told to stop, the trainer free", until(is_free).await));
        drop(standing_still);
        assert_eq!(soon(&mut running).await.unwrap(), Farewell::Stopped);
        took
    });
    println!("{took:#?}");
    for (what, time) in took {
        assert!(time < Duration::from_secs(1), "{what}: {time:?}");
    }
    work.shutdown_timeout(Duration::from_secs(5));
}
