//! A client for Rust programs: the command line and the tests. It does not listen to
//! the events of services.
//!
//! ```no_run
//! # use coach_host::{client::Client, place::RuntimeDir, start::{Starter, ensure}};
//! # use coach_app_core::{DataDir, command::Command, wire::{Area, AreaState}};
//! # async fn ride() -> Result<(), Box<dyn std::error::Error>> {
//! let runtime = RuntimeDir::of_user()?;
//! let address = ensure(&runtime, DataDir::of_user()?.root(), &Starter::usual()).await?;
//! let mut client = Client::connect(&address, "example").await?;
//! client.subscribe(&[Area::Ride]);
//! client.send(Command::StartRide).await?;
//! let stage = client.until(|states| match states.get(Area::Ride)? {
//!     AreaState::Ride(stage) if !stage.is_active() => Some(stage.clone()),
//!     _ => None,
//! });
//! println!("{:?}", stage.await?);
//! # Ok(())
//! # }
//! ```

use std::collections::{BTreeMap, HashMap};
use std::io;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use coach_app_core::command::{Answer, Command, Failure};
use coach_app_core::wire::{Area, AreaState, Snapshot};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::AbortHandle;
use tokio::time::timeout;

use crate::frame::{self, Lines};
use crate::place::HostAddress;
use crate::protocol::{
    Farewell, FromHost, HEARTBEAT, HOST_SILENCE, Hello, PROTOCOL, Refused, ToHost, Welcome,
};

/// Why there is no answer.
#[derive(Debug, Clone, thiserror::Error)]
pub enum ClientError {
    /// Nobody listens.
    #[error("Coach's background program cannot be reached: {0}")]
    NoHost(String),
    /// The host does not let this client in.
    #[error("{}", .0.message)]
    Refused(Refused),
    /// The command was not carried out.
    #[error("{}", .0.message)]
    Failed(Failure),
    /// The host has ended or does not answer any more. Whether a command that was
    /// sent has been carried out is not known.
    #[error("Coach's background program is gone{}", .0.map_or("", in_words))]
    Gone(Option<Farewell>),
}

fn in_words(farewell: Farewell) -> &'static str {
    match farewell {
        Farewell::Idle => ": nobody needed it",
        Farewell::Stopped => ": it was asked to stop",
        Farewell::Defect => ": it had a defect",
    }
}

/// The states the client has been sent.
#[derive(Debug, Clone, Default)]
pub struct States(BTreeMap<Area, Snapshot>);

impl States {
    /// The state of an area, once it has arrived.
    #[must_use]
    pub fn get(&self, area: Area) -> Option<&AreaState> {
        self.0.get(&area).map(|snapshot| &snapshot.state)
    }

    /// The number of its change; 0 before it has arrived.
    #[must_use]
    pub fn revision(&self, area: Area) -> u64 {
        self.0.get(&area).map_or(0, |snapshot| snapshot.revision)
    }

    /// Each that has arrived.
    pub fn iter(&self) -> impl Iterator<Item = &Snapshot> {
        self.0.values()
    }
}

type Answers = HashMap<u64, oneshot::Sender<Result<Answer, Failure>>>;

/// The commands without an answer; `Err` once there will be none any more.
type Waiting = Arc<Mutex<Result<Answers, Option<Farewell>>>>;

fn lock(waiting: &Waiting) -> MutexGuard<'_, Result<Answers, Option<Farewell>>> {
    waiting.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A connection to a host. Dropping it ends it.
#[derive(Debug)]
pub struct Client {
    welcome: Welcome,
    requests: mpsc::UnboundedSender<ToHost>,
    waiting: Waiting,
    states: watch::Receiver<States>,
    next_id: AtomicU64,
    tasks: [AbortHandle; 2],
}

impl Client {
    /// Connects to a host as `name`.
    ///
    /// # Errors
    /// If nobody listens there, or this client is refused.
    pub async fn connect(address: &HostAddress, name: &str) -> Result<Self, ClientError> {
        let no_host = |error: io::Error| ClientError::NoHost(error.to_string());
        let stream = UnixStream::connect(&address.socket)
            .await
            .map_err(no_host)?;
        let (reading, mut writing) = stream.into_split();
        // What a host of this program sends has no limit.
        let mut lines = Lines::new(reading, usize::MAX);
        let hello = ToHost::Hello(Hello {
            protocol: PROTOCOL,
            secret: address.secret.clone(),
            client: name.to_owned(),
        });
        frame::write(&mut writing, &hello, HOST_SILENCE)
            .await
            .map_err(no_host)?;
        let welcome = match next(&mut lines).await.map_err(no_host)? {
            Some(FromHost::Welcome(welcome)) => welcome,
            Some(FromHost::Refused(refused)) => return Err(ClientError::Refused(refused)),
            _ => return Err(ClientError::Gone(None)),
        };
        let (requests, to_send) = mpsc::unbounded_channel();
        let waiting = Arc::new(Mutex::new(Ok(HashMap::new())));
        let (shown, states) = watch::channel(States::default());
        let listening = tokio::spawn(listen(lines, shown, Arc::clone(&waiting)));
        let speaking = tokio::spawn(speak(writing, to_send));
        Ok(Self {
            welcome,
            requests,
            waiting,
            states,
            next_id: AtomicU64::new(1),
            tasks: [listening.abort_handle(), speaking.abort_handle()],
        })
    }

    /// What the host said about itself.
    #[must_use]
    pub fn welcome(&self) -> &Welcome {
        &self.welcome
    }

    /// Asks for these areas from now on, instead of those before.
    pub fn subscribe(&self, areas: &[Area]) {
        // If the host is gone, the next call says so.
        let _ = self.requests.send(ToHost::Subscribe {
            areas: Some(areas.to_vec()),
            services: Vec::new(),
        });
    }

    /// Has a command carried out. When this returns, [`states`](Self::states) show the
    /// effect.
    ///
    /// # Errors
    /// [`ClientError::Failed`] with the host's reason, or [`ClientError::Gone`].
    pub async fn send(&self, command: Command) -> Result<Answer, ClientError> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let command = serde_json::to_value(command)
            .map_err(|error| ClientError::NoHost(error.to_string()))?;
        let (sender, answer) = oneshot::channel();
        match &mut *lock(&self.waiting) {
            Ok(waiting) => waiting.insert(id, sender),
            Err(farewell) => return Err(ClientError::Gone(*farewell)),
        };
        let _ = self.requests.send(ToHost::Command { id, command });
        match answer.await {
            Ok(result) => result.map_err(ClientError::Failed),
            Err(_) => Err(self.gone()),
        }
    }

    /// The states as they are now.
    #[must_use]
    pub fn states(&self) -> States {
        self.states.borrow().clone()
    }

    /// Waits for new states.
    ///
    /// # Errors
    /// [`ClientError::Gone`].
    pub async fn changed(&mut self) -> Result<States, ClientError> {
        match self.states.changed().await {
            Ok(()) => Ok(self.states.borrow_and_update().clone()),
            Err(_) => Err(self.gone()),
        }
    }

    /// Waits until the states, which may be the present ones, have what is looked for.
    ///
    /// # Errors
    /// [`ClientError::Gone`].
    pub async fn until<T>(
        &mut self,
        look: impl Fn(&States) -> Option<T>,
    ) -> Result<T, ClientError> {
        loop {
            if let Some(found) = look(&self.states.borrow_and_update()) {
                return Ok(found);
            }
            if self.states.changed().await.is_err() {
                return Err(self.gone());
            }
        }
    }

    fn gone(&self) -> ClientError {
        let farewell = lock(&self.waiting).as_ref().err().copied().flatten();
        ClientError::Gone(farewell)
    }
}

impl Drop for Client {
    fn drop(&mut self) {
        for task in &self.tasks {
            task.abort();
        }
    }
}

async fn next(lines: &mut Lines<OwnedReadHalf>) -> io::Result<Option<FromHost>> {
    while let Some(line) = timeout(HOST_SILENCE, lines.next()).await?? {
        // What is not understood was added after this client was made.
        if let Ok(message) = serde_json::from_slice(line) {
            return Ok(Some(message));
        }
    }
    Ok(None)
}

/// Takes in what the host says until it is gone.
async fn listen(mut lines: Lines<OwnedReadHalf>, shown: watch::Sender<States>, waiting: Waiting) {
    let mut farewell = None;
    let answered = |id, result| {
        let sender = lock(&waiting).as_mut().ok().and_then(|all| all.remove(&id));
        if let Some(sender) = sender {
            // Whoever asked may have given up.
            let _ = sender.send(result);
        }
    };
    while let Ok(Some(message)) = next(&mut lines).await {
        match message {
            FromHost::States(changed) => shown.send_modify(|states| {
                for snapshot in changed {
                    states.0.insert(snapshot.state.area(), snapshot);
                }
            }),
            FromHost::Answer { id, answer } => answered(id, Ok(answer)),
            FromHost::Failure { id, failure } => answered(id, Err(failure)),
            FromHost::Bye { reason } => farewell = Some(reason),
            FromHost::Welcome(_)
            | FromHost::Refused(_)
            | FromHost::NotUnderstood { .. }
            | FromHost::Event { .. }
            | FromHost::Missed { .. }
            | FromHost::Alive => {}
        }
    }
    // Drops the senders: whoever waits is told.
    *lock(&waiting) = Err(farewell);
}

/// Says what is asked for, and now and then that the client is there.
async fn speak(mut stream: OwnedWriteHalf, mut requests: mpsc::UnboundedReceiver<ToHost>) {
    loop {
        let message = match timeout(HEARTBEAT, requests.recv()).await {
            Ok(Some(message)) => message,
            Ok(None) => return,
            Err(_) => ToHost::Alive,
        };
        if frame::write(&mut stream, &message, HOST_SILENCE)
            .await
            .is_err()
        {
            // The listener notices.
            return;
        }
    }
}
