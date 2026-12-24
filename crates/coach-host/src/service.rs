//! What runs beside the app in the host and uses it: the coach's MCP server and the
//! chat, the synchronisation.
//!
//! To plug one in: implement [`Service`] for what runs, and give a [`StartService`]
//! to [`HostOptions::services`](crate::host::HostOptions::services); the product's
//! list is in `main.rs`.
//!
//! A service gets the [`App`], so whatever it writes shows in the states like
//! everything else. What is no state, such as an answer that arrives word by word, it
//! tells as [events](Events) of its own, and clients speak to it with
//! [`ToHost::Tell`](crate::protocol::ToHost::Tell). The host passes both on by the
//! name of the service and reads neither.

use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coach_app_core::App;
use futures::future::{BoxFuture, join_all};
use serde::Serialize;
use serde_json::Value;
use tokio::sync::broadcast;
use tokio::time::timeout;

use crate::log::log;

/// How long a service may take to start, and to stop.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many events are kept for a client that is slow to take them. One that is slower
/// is told that it has missed some.
const EVENTS_KEPT: usize = 4096;

/// Something that runs beside the app.
#[async_trait]
pub trait Service: Send + Sync {
    /// Takes what a client says to it. What comes of it is told by events.
    ///
    /// # Errors
    /// If it makes no sense, in words: a defect of the client.
    fn tell(&self, message: Value) -> Result<(), String> {
        let _ = message;
        Err("this service takes no messages".to_owned())
    }

    /// Whether the host should stay for it though nobody looks and no ride is on: an
    /// upload under way, for instance. Asked once a second.
    fn is_busy(&self) -> bool {
        false
    }

    /// Ends it. A ride may still be ending beside it.
    async fn stop(&self);
}

/// Why a service did not start.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NotStarted {
    /// What the rider reads, with what he can do, after "... is unavailable: ".
    pub why: String,
    /// What the log says.
    pub cause: String,
}

/// What the rider reads if the service has nothing better to say.
const DID_NOT_START: &str = "it did not start. Close Coach and open it again";

impl<E: std::fmt::Display> From<E> for NotStarted {
    fn from(error: E) -> Self {
        Self {
            why: DID_NOT_START.to_owned(),
            cause: error.to_string(),
        }
    }
}

/// A service that is being started.
pub type Starting = BoxFuture<'static, Result<Box<dyn Service>, NotStarted>>;

/// A service that is to be started.
pub struct StartService {
    /// Its name, for the clients and the log.
    pub name: &'static str,
    /// What the rider calls it, with a capital: "The coach".
    pub called: &'static str,
    /// Starts it, inside the host's runtime.
    pub start: Box<dyn FnOnce(App, Events) -> Starting + Send>,
}

/// Something a service told.
#[derive(Debug, Clone)]
pub(crate) struct Event {
    pub(crate) service: &'static str,
    pub(crate) event: Arc<Value>,
}

/// Where a service tells what happens. Clones are the same.
#[derive(Debug, Clone)]
pub struct Events {
    service: &'static str,
    sender: broadcast::Sender<Event>,
}

impl Events {
    pub(crate) fn new(service: &'static str, sender: broadcast::Sender<Event>) -> Self {
        Self { service, sender }
    }

    /// Tells every client that asked for the events of this service. The states of the
    /// app that had changed before are sent first.
    pub fn send(&self, event: &impl Serialize) {
        match serde_json::to_value(event) {
            Ok(event) => {
                // Nobody has to listen.
                let _ = self.sender.send(Event {
                    service: self.service,
                    event: Arc::new(event),
                });
            }
            Err(error) => log(format_args!("{}: an event is lost: {error}", self.service)),
        }
    }
}

/// The services that run.
pub(crate) struct Services {
    running: Vec<(&'static str, Box<dyn Service>)>,
    events: broadcast::Sender<Event>,
}

impl Services {
    /// Starts them. One that fails is missing, and the rider is told; the rides do
    /// not depend on it.
    pub(crate) async fn start(app: &App, starters: Vec<StartService>) -> Self {
        let events = broadcast::Sender::new(EVENTS_KEPT);
        let mut running = Vec::new();
        for StartService {
            name,
            called,
            start,
        } in starters
        {
            let events = Events::new(name, events.clone());
            let started = timeout(PATIENCE, start(app.clone(), events))
                .await
                .unwrap_or_else(|_| Err("it did not start in time".into()));
            match started {
                Ok(service) => {
                    app.set_service_failure(name, called, None);
                    running.push((name, service));
                }
                Err(NotStarted { why, cause }) => {
                    log(format_args!("{name} did not start: {cause}"));
                    app.set_service_failure(name, called, Some(&why));
                }
            }
        }
        Self { running, events }
    }

    pub(crate) fn names(&self) -> Vec<String> {
        self.running
            .iter()
            .map(|(name, _)| (*name).to_owned())
            .collect()
    }

    pub(crate) fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    pub(crate) fn tell(&self, service: &str, message: Value) -> Result<(), String> {
        let service = self.running.iter().find(|(name, _)| *name == service);
        let (_, service) = service.ok_or_else(|| "there is no such service".to_owned())?;
        service.tell(message)
    }

    pub(crate) fn are_busy(&self) -> bool {
        self.running.iter().any(|(_, service)| service.is_busy())
    }

    pub(crate) async fn stop(&self) {
        join_all(self.running.iter().map(async |(name, service)| {
            if timeout(PATIENCE, service.stop()).await.is_err() {
                log(format_args!("{name} did not stop in time"));
            }
        }))
        .await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use coach_app_core::{DataDir, DeviceSource, Options};

    use super::*;

    struct Quiet;

    #[async_trait]
    impl Service for Quiet {
        async fn stop(&self) {}
    }

    fn starter(start: impl Fn() -> Starting + Send + 'static) -> Vec<StartService> {
        vec![StartService {
            name: "chat",
            called: "The coach",
            start: Box::new(move |_, _| start()),
        }]
    }

    /// The rider's line about the coach, once it shows `expected` services as failed.
    async fn told(app: &App, expected: usize) -> Vec<String> {
        let mut system = app.system();
        let state = system.until(|state| state.unavailable.len() == expected);
        let state = timeout(PATIENCE, state).await.unwrap().unwrap();
        state
            .unavailable
            .iter()
            .map(|one| one.text.clone())
            .collect()
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_does_not_start_is_told_to_the_rider_until_it_does() {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();

        Services::start(&app, starter(|| Box::pin(async { Err("no port".into()) }))).await;
        let expected = format!("The coach is unavailable: {DID_NOT_START}.");
        assert_eq!(told(&app, 1).await, [expected.clone()]);

        Services::start(
            &app,
            starter(|| Box::pin(async { Ok(Box::new(Quiet) as _) })),
        )
        .await;
        assert!(told(&app, 0).await.is_empty());

        // One that never answers does not hold up the host.
        Services::start(&app, starter(|| Box::pin(std::future::pending()))).await;
        assert_eq!(told(&app, 1).await, [expected]);
        app.close().await;
    }
}
