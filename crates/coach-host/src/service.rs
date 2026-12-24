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
pub type ServiceError = Box<dyn std::error::Error + Send + Sync>;

/// A service that is being started.
pub type Starting = BoxFuture<'static, Result<Box<dyn Service>, ServiceError>>;

/// A service that is to be started.
pub struct StartService {
    /// Its name, for the clients and the log.
    pub name: &'static str,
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
    /// Starts them. One that fails is missing; the rides do not depend on it.
    pub(crate) async fn start(app: &App, starters: Vec<StartService>) -> Self {
        let events = broadcast::Sender::new(EVENTS_KEPT);
        let mut running = Vec::new();
        for StartService { name, start } in starters {
            let events = Events {
                service: name,
                sender: events.clone(),
            };
            match timeout(PATIENCE, start(app.clone(), events)).await {
                Ok(Ok(service)) => running.push((name, service)),
                Ok(Err(error)) => log(format_args!("{name} did not start: {error}")),
                Err(_) => log(format_args!("{name} did not start in time")),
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
