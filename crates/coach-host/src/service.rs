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
//!
//! # A service that fails
//!
//! One that does not start, or [dies](Service::died), is stopped, told to the rider
//! (the area `system`) and started again by itself after [`BACKOFF`]; after that
//! only when a client asks ([`ToHost::Restart`](crate::protocol::ToHost::Restart)).
//! One that then stays up for [`STEADY`] has its tries again. What is said to it
//! meanwhile is answered with [`StartService::refusal`]. The rides run in tasks of
//! their own and do not wait for any of this.

use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use coach_app_core::App;
use futures::FutureExt;
use futures::future::BoxFuture;
use serde::Serialize;
use serde_json::Value;
use tokio::sync::{broadcast, mpsc, watch};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, timeout};

use crate::log::log;

/// How long a service may take to start, and to stop.
const PATIENCE: Duration = Duration::from_secs(5);
/// How many events are kept for a client that is slow to take them. One that is slower
/// is told that it has missed some.
const EVENTS_KEPT: usize = 4096;
/// The pauses before the tries to start a failed service again.
pub const BACKOFF: [Duration; 3] = [
    Duration::from_secs(1),
    Duration::from_secs(5),
    Duration::from_secs(30),
];
/// A service that has run this long was not failing over and over.
pub const STEADY: Duration = Duration::from_secs(60);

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

    /// Waits until it no longer works, though nobody stopped it.
    async fn died(&self) -> Died {
        std::future::pending().await
    }

    /// Whether it has, so that nothing is said to it any more.
    fn is_dead(&self) -> bool {
        false
    }

    /// Ends it. A ride may still be ending beside it. Also called once it has died.
    async fn stop(&self);
}

/// Why a service that ran no longer does.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Died {
    /// What the rider reads, after "... is unavailable: ".
    pub why: String,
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
const DID_NOT_START: &str = "it did not start";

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
    /// Starts it, inside the host's runtime. Called again to start it anew.
    pub start: Box<dyn FnMut(App, Events) -> Starting + Send>,
    /// The events that say it takes nothing, given the sentence for the rider; none if the
    /// service has no such event.
    pub refusal: Option<fn(String) -> Vec<Value>>,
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

/// One service of the host, running or not.
struct Supervised {
    name: &'static str,
    called: &'static str,
    refusal: Option<fn(String) -> Vec<Value>>,
    running: Mutex<Option<Arc<dyn Service>>>,
    /// Asks for a try now.
    restart: mpsc::Sender<()>,
}

impl Supervised {
    fn running(&self) -> Option<Arc<dyn Service>> {
        self.running
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn set(&self, service: Option<Arc<dyn Service>>) {
        *self.running.lock().unwrap_or_else(PoisonError::into_inner) = service;
    }

    /// The sentence for the rider about it, as the app shows it.
    fn sentence(&self, app: &App) -> String {
        let system = app.system().latest();
        let failure = system
            .unavailable
            .iter()
            .find(|one| one.service == self.name);
        failure.map_or_else(
            || format!("{} is unavailable.", self.called),
            |failure| failure.text.clone(),
        )
    }

    /// Tells the rider that it failed and what comes of it, and whoever listens to it.
    fn report(&self, app: &App, events: &Events, why: &str, is_tried_again: bool) {
        let why = why.trim_end_matches('.');
        let next = if is_tried_again {
            "It is being started again"
        } else {
            "Start it again, or close Coach and open it again"
        };
        app.set_service_failure(self.name, self.called, Some(&format!("{why}. {next}")));
        if let Some(refusal) = self.refusal {
            for event in refusal(self.sentence(app)) {
                events.send(&event);
            }
        }
    }
}

/// Starts a service once, within [`PATIENCE`]; a defect in it is a failure too.
async fn start_once(
    start: &mut (dyn FnMut(App, Events) -> Starting + Send),
    app: &App,
    events: &Events,
) -> Result<Arc<dyn Service>, NotStarted> {
    let starting = AssertUnwindSafe(async { start(app.clone(), events.clone()).await });
    match timeout(PATIENCE, starting.catch_unwind()).await {
        Ok(Ok(started)) => started.map(Arc::from),
        Ok(Err(_)) => Err("it panicked while starting".into()),
        Err(_) => Err("it did not start in time".into()),
    }
}

/// Waits until the host stops its services, or is gone.
async fn stopped(stopping: &mut watch::Receiver<bool>) {
    let _ = stopping.wait_for(|&is| is).await;
}

async fn stop_one(name: &str, service: &dyn Service) {
    if timeout(PATIENCE, service.stop()).await.is_err() {
        log(format_args!("{name} did not stop in time"));
    }
}

/// Watches a service, and starts it again when it has failed.
struct Supervisor {
    app: App,
    events: Events,
    start: Box<dyn FnMut(App, Events) -> Starting + Send>,
    this: Arc<Supervised>,
    restart: mpsc::Receiver<()>,
    stopping: watch::Receiver<bool>,
}

impl Supervisor {
    /// `failed` is why the first start did not work, if it did not.
    async fn run(mut self, mut failed: Option<String>) {
        let mut tries = 0;
        loop {
            if let Some(service) = self.this.running() {
                let since = Instant::now();
                let died = tokio::select! {
                    died = service.died() => died,
                    // It works: there is nothing to do.
                    Some(()) = self.restart.recv() => continue,
                    () = stopped(&mut self.stopping) => {
                        return stop_one(self.this.name, &*service).await;
                    }
                };
                log(format_args!("{} has failed: {}", self.this.name, died.why));
                if since.elapsed() >= STEADY {
                    tries = 0;
                }
                // Told first: who finds it gone finds the reason.
                self.this
                    .report(&self.app, &self.events, &died.why, tries < BACKOFF.len());
                self.this.set(None);
                stop_one(self.this.name, &*service).await;
                failed = Some(died.why);
                continue;
            }
            let pause = BACKOFF.get(tries).copied();
            tokio::select! {
                () = sleep(pause.unwrap_or_default()), if pause.is_some() => tries += 1,
                Some(()) = self.restart.recv() => tries = 0,
                () = stopped(&mut self.stopping) => return,
            }
            let started = tokio::select! {
                started = start_once(&mut *self.start, &self.app, &self.events) => started,
                () = stopped(&mut self.stopping) => return,
            };
            match started {
                Ok(service) => {
                    log(format_args!("{} has started", self.this.name));
                    failed = None;
                    self.this.set(Some(service));
                    self.app
                        .set_service_failure(self.this.name, self.this.called, None);
                }
                Err(NotStarted { why, cause }) => {
                    log(format_args!("{} did not start: {cause}", self.this.name));
                    let why = failed.insert(why);
                    self.this
                        .report(&self.app, &self.events, why, tries < BACKOFF.len());
                }
            }
        }
    }
}

/// The services of the host.
pub(crate) struct Services {
    app: App,
    supervised: Vec<Arc<Supervised>>,
    events: broadcast::Sender<Event>,
    stopping: watch::Sender<bool>,
    supervisors: Mutex<JoinSet<()>>,
}

impl Services {
    /// Starts them. One that fails is told to the rider and tried again; the rides
    /// do not depend on any.
    pub(crate) async fn start(app: &App, starters: Vec<StartService>) -> Self {
        let events = broadcast::Sender::new(EVENTS_KEPT);
        let stopping = watch::Sender::new(false);
        let mut supervised = Vec::new();
        let mut supervisors = JoinSet::new();
        for StartService {
            name,
            called,
            mut start,
            refusal,
        } in starters
        {
            let (restart, restarts) = mpsc::channel(1);
            let this = Arc::new(Supervised {
                name,
                called,
                refusal,
                running: Mutex::default(),
                restart,
            });
            let events = Events::new(name, events.clone());
            let failed = match start_once(&mut *start, app, &events).await {
                Ok(service) => {
                    this.set(Some(service));
                    app.set_service_failure(name, called, None);
                    None
                }
                Err(NotStarted { why, cause }) => {
                    log(format_args!("{name} did not start: {cause}"));
                    this.report(app, &events, &why, true);
                    Some(why)
                }
            };
            let supervisor = Supervisor {
                app: app.clone(),
                events,
                start,
                this: Arc::clone(&this),
                restart: restarts,
                stopping: stopping.subscribe(),
            };
            supervisors.spawn(supervisor.run(failed));
            supervised.push(this);
        }
        Self {
            app: app.clone(),
            supervised,
            events,
            stopping,
            supervisors: Mutex::new(supervisors),
        }
    }

    /// Every service the host has, whether it runs just now or not.
    pub(crate) fn names(&self) -> Vec<String> {
        self.supervised
            .iter()
            .map(|one| one.name.to_owned())
            .collect()
    }

    pub(crate) fn events(&self) -> broadcast::Receiver<Event> {
        self.events.subscribe()
    }

    fn find(&self, service: &str) -> Result<&Supervised, String> {
        let found = self.supervised.iter().find(|one| one.name == service);
        found
            .map(|one| &**one)
            .ok_or_else(|| "there is no such service".to_owned())
    }

    /// Hands a message to a service. One that does not run answers with its refusal.
    pub(crate) fn tell(&self, service: &str, message: Value) -> Result<(), String> {
        let service = self.find(service)?;
        if let Some(running) = service.running().filter(|running| !running.is_dead()) {
            return running.tell(message);
        }
        let sentence = service.sentence(&self.app);
        match service.refusal {
            Some(refusal) => {
                let events = Events::new(service.name, self.events.clone());
                for event in refusal(sentence) {
                    events.send(&event);
                }
                Ok(())
            }
            None => Err(sentence),
        }
    }

    /// Has a service that failed tried now, with all its tries again. One that runs
    /// is left alone.
    pub(crate) fn restart(&self, service: &str) -> Result<(), String> {
        // Full: a try is asked for already.
        let _ = self.find(service)?.restart.try_send(());
        Ok(())
    }

    pub(crate) fn are_busy(&self) -> bool {
        self.supervised
            .iter()
            .filter_map(|one| one.running())
            .any(|service| service.is_busy())
    }

    pub(crate) async fn stop(&self) {
        self.stopping.send_replace(true);
        let mut supervisors = std::mem::take(
            &mut *self
                .supervisors
                .lock()
                .unwrap_or_else(PoisonError::into_inner),
        );
        while supervisors.join_next().await.is_some() {}
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};

    use coach_app_core::{DataDir, DeviceSource, Options};

    use super::*;

    /// A service that dies at once, or stays.
    struct Fragile {
        is_dying: bool,
    }

    #[async_trait]
    impl Service for Fragile {
        async fn died(&self) -> Died {
            if !self.is_dying {
                std::future::pending::<()>().await;
            }
            Died {
                why: "it broke".to_owned(),
            }
        }

        async fn stop(&self) {}
    }

    /// Starts that are counted; `outcome` says what each comes to.
    fn counted(
        starts: &Arc<AtomicUsize>,
        outcome: fn(usize) -> Result<bool, ()>,
    ) -> Vec<StartService> {
        let starts = Arc::clone(starts);
        vec![StartService {
            name: "chat",
            called: "The coach",
            refusal: Some(|sentence| vec![Value::String(sentence)]),
            start: Box::new(move |_, _| {
                let outcome = outcome(starts.fetch_add(1, Ordering::SeqCst));
                Box::pin(async move {
                    match outcome {
                        Ok(is_dying) => Ok(Box::new(Fragile { is_dying }) as Box<dyn Service>),
                        Err(()) => Err("no port".into()),
                    }
                })
            }),
        }]
    }

    fn app(root: &tempfile::TempDir) -> App {
        let data = DataDir::at(root.path().join("data"));
        App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap()
    }

    /// The rider's line, once it is as `wanted` says.
    async fn line(app: &App, wanted: impl Fn(Option<&str>) -> bool) -> String {
        let mut system = app.system();
        let state = system.until(|state| wanted(state.unavailable.first().map(|one| &*one.text)));
        let state = timeout(Duration::from_secs(300), state).await.unwrap();
        let state = state.unwrap();
        state
            .unavailable
            .first()
            .map_or_else(String::new, |one| one.text.clone())
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_keeps_dying_is_tried_three_times_and_then_on_request() {
        let root = tempfile::tempdir().unwrap();
        let app = app(&root);
        let starts = Arc::new(AtomicUsize::new(0));
        let began = Instant::now();
        let services = Services::start(&app, counted(&starts, |_| Ok(true))).await;
        let mut events = services.events();
        let given_up = line(&app, |line| {
            line.is_some_and(|line| line.contains("Start it again"))
        })
        .await;
        assert_eq!(
            given_up,
            "The coach is unavailable: it broke. Start it again, or close Coach and open it again."
        );
        assert_eq!(starts.load(Ordering::SeqCst), 4);
        let waited = began.elapsed();
        assert!(waited >= BACKOFF.iter().sum(), "{waited:?}");

        // Nothing more by itself, and what is said to it is answered.
        sleep(Duration::from_secs(600)).await;
        assert_eq!(starts.load(Ordering::SeqCst), 4);
        while events.try_recv().is_ok() {}
        services.tell("chat", Value::Null).unwrap();
        let refused = events.try_recv().unwrap();
        assert_eq!(*refused.event, Value::String(given_up));

        services.restart("chat").unwrap();
        sleep(Duration::from_secs(600)).await;
        assert_eq!(starts.load(Ordering::SeqCst), 8);
        assert!(services.restart("nothing").is_err());
        services.stop().await;
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_does_not_start_is_tried_again_until_it_does() {
        let root = tempfile::tempdir().unwrap();
        let app = app(&root);
        let starts = Arc::new(AtomicUsize::new(0));
        let third = |number| if number < 2 { Err(()) } else { Ok(false) };
        let services = Services::start(&app, counted(&starts, third)).await;
        assert_eq!(
            line(&app, |line| line.is_some()).await,
            format!("The coach is unavailable: {DID_NOT_START}. It is being started again.")
        );
        line(&app, |line| line.is_none()).await;
        assert_eq!(starts.load(Ordering::SeqCst), 3);
        // It works now: a request changes nothing.
        services.restart("chat").unwrap();
        sleep(Duration::from_secs(60)).await;
        assert_eq!(starts.load(Ordering::SeqCst), 3);
        services.stop().await;
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn one_that_never_answers_holds_nothing_up() {
        let root = tempfile::tempdir().unwrap();
        let app = app(&root);
        let starters = vec![StartService {
            name: "chat",
            called: "The coach",
            refusal: None,
            start: Box::new(|_, _| Box::pin(std::future::pending())),
        }];
        let services = Services::start(&app, starters).await;
        assert!(
            line(&app, |line| line.is_some())
                .await
                .contains(DID_NOT_START)
        );
        assert!(services.tell("chat", Value::Null).is_err());
        services.stop().await;
        app.close().await;
    }
}
