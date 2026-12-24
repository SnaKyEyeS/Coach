//! The coach that stops working: the rider is told, and a host that ends it on
//! purpose says nothing.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use coach_app_core::{DataDir, DeviceSource, Options};
use coach_chat::{ChatBackend, Start, Status, Turn};
use coach_host::coach;
use coach_host::host::{Host, HostOptions};
use coach_host::place::RuntimeDir;
use common::{Raw, soon};

/// A backend with a defect: it breaks the chat at the first message.
struct Broken;

type Pending<T> = std::pin::Pin<Box<dyn Future<Output = T> + Send>>;

impl ChatBackend for Broken {
    fn start(&mut self, _: Start) {}

    fn send(&mut self, _: String) -> Turn {
        panic!("a defect, on purpose")
    }

    fn status(&mut self) -> Pending<Status> {
        Box::pin(std::future::pending())
    }

    fn shutdown(&mut self) -> Pending<()> {
        Box::pin(async {})
    }
}

#[tokio::test(flavor = "multi_thread")]
async fn a_chat_that_dies_is_told_to_the_rider() {
    let root = tempfile::tempdir().unwrap();
    let options = Options::new(
        DataDir::at(root.path().join("data")),
        DeviceSource::Simulated { seed: 1 },
    );
    let mut options = HostOptions::new(options, RuntimeDir::at(root.path().join("run")));
    options.services = vec![coach::with_backend(|_| Box::new(Broken))];
    let host = Host::start(options).await.unwrap();
    let (app, address) = (host.app().clone(), host.address().clone());
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(host.run(async {
        let _ = stopped.await;
    }));
    let mut system = app.system();
    assert!(system.latest().unavailable.is_empty());

    let mut raw = Raw::welcomed(&address).await;
    raw.say_text(r#"{"tell":{"service":"chat","message":{"send":{"text":"Hi"}}}}"#)
        .await;
    let state = soon(system.until(|state| !state.unavailable.is_empty()))
        .await
        .unwrap();
    let failure = &state.unavailable[0];
    assert_eq!(failure.service, coach::CHAT);
    assert!(
        failure.text.starts_with("The coach is unavailable: ") && failure.why.contains("open"),
        "{failure:?}"
    );
    let _ = stop.send(());
    soon(running).await.unwrap();
}
