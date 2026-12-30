//! One client: let in, listened to, and told what it asked for.
//!
//! # A client that is slow
//!
//! Nothing is queued for a client but the answers to its own commands and the events of
//! services, and both are limited: while [`COMMANDS_AT_ONCE`] are open its next command
//! is not read, and of the events the latest are kept. States are not queued at all. What is remembered is which revision of each area the
//! client was sent; when it has taken one message, the next is made from the states
//! as they are then. So a client that is slow skips states, one that is stuck costs
//! the memory of one message until it is taken for gone, and neither the app nor
//! another client waits: every connection is a task of its own that only reads.

use std::io::ErrorKind;
use std::sync::Arc;
use std::time::Duration;

use coach_app_core::App;
use coach_app_core::command::{Answer, Command, Failure, FailureKind};
use coach_app_core::wire::{Area, Revisions, Snapshot};
use serde_json::Value;
use tokio::io::{AsyncRead, AsyncWrite, AsyncWriteExt};
use tokio::net::UnixStream;
use tokio::sync::broadcast::error::RecvError;
use tokio::sync::{OwnedSemaphorePermit, Semaphore, broadcast, mpsc, watch};
use tokio::time::{Instant, sleep_until, timeout};

use crate::frame::{self, Lines};
use crate::log::log;
use crate::protocol::{
    COMMANDS_AT_ONCE, Farewell, FromHost, HEARTBEAT, Hello, LONGEST_REQUEST, PROTOCOL, Refusal,
    Refused, ToHost, Welcome,
};
use crate::service::{Event, Services};

/// How long a client has to introduce itself.
const INTRODUCTION: Duration = Duration::from_secs(5);
/// Changes are sent this far apart at least; what changes meanwhile goes together.
const PACE: Duration = Duration::from_millis(16);

/// What the host does now.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    /// It serves.
    Open,
    /// It ends the ride. The clients still see how; commands are refused.
    Closing,
    /// It is done.
    Over(Farewell),
}

/// What a client asked to see.
struct Subscription {
    areas: Vec<Area>,
    services: Vec<String>,
}

/// What all connections use.
pub(crate) struct Shared {
    pub(crate) app: App,
    pub(crate) services: Arc<Services>,
    pub(crate) secret: String,
    pub(crate) welcome: Welcome,
    pub(crate) phase: watch::Receiver<Phase>,
    /// How many clients were let in and are there.
    pub(crate) clients: watch::Sender<usize>,
    /// How long a client may be silent or take nothing.
    pub(crate) silence: Duration,
}

/// Counts a client as long as it lives.
struct Present<'a>(&'a watch::Sender<usize>);

impl<'a> Present<'a> {
    fn new(clients: &'a watch::Sender<usize>) -> Self {
        clients.send_modify(|count| *count += 1);
        Self(clients)
    }
}

impl Drop for Present<'_> {
    fn drop(&mut self) {
        self.0.send_modify(|count| *count -= 1);
    }
}

/// Serves a client until it is gone or the host ends.
pub(crate) async fn serve(stream: UnixStream, shared: Arc<Shared>) {
    let (reading, mut writing) = stream.into_split();
    let mut lines = Lines::new(reading, LONGEST_REQUEST);
    let hello = match introduction(&mut lines, &shared.secret).await {
        Ok(hello) => hello,
        Err(refused) => {
            let refused = refused.map(FromHost::Refused);
            if let Some(refused) = refused {
                log(format_args!("a client was refused: {refused:?}"));
                // It may not wait for the reason.
                let _ = frame::write(&mut writing, &refused, INTRODUCTION).await;
            }
            return;
        }
    };
    let _present = Present::new(&shared.clients);
    log(format_args!("{:?} is here", hello.client));
    let (subscribe, subscription) = watch::channel(None);
    let (answers, answered) = mpsc::unbounded_channel();
    let reader = Reader {
        shared: &shared,
        lines,
        subscribe,
        answers,
        open_commands: Arc::new(Semaphore::new(COMMANDS_AT_ONCE)),
    };
    let writer = Writer {
        shared: &shared,
        stream: writing,
        phase: shared.phase.clone(),
        subscription,
        answered,
        events: shared.services.events(),
        seen: Revisions::new(),
        sent_at: Instant::now(),
    };
    // Both in this task: when one ends, so does the other.
    let why = tokio::select! {
        why = reader.run() => why,
        why = writer.run() => why,
    };
    match why {
        Ok(()) => log(format_args!("{:?} has gone", hello.client)),
        // It went without reading everything.
        Err(error)
            if matches!(
                error.kind(),
                ErrorKind::ConnectionReset | ErrorKind::BrokenPipe
            ) =>
        {
            log(format_args!("{:?} has gone", hello.client));
        }
        Err(error) => log(format_args!("{:?} was given up: {error}", hello.client)),
    }
}

/// Reads the hello. `Err(None)` if the client left without a word, as one does that
/// only looks whether anybody listens.
async fn introduction<R: AsyncRead + Unpin>(
    lines: &mut Lines<R>,
    secret: &str,
) -> Result<Hello, Option<Refused>> {
    let refuse = |reason, message: String| {
        Some(Refused {
            reason,
            message,
            protocol: PROTOCOL,
        })
    };
    let no_hello = || {
        let message = "A client begins with a hello.".to_owned();
        refuse(Refusal::NoHello, message)
    };
    let line = match timeout(INTRODUCTION, lines.next()).await {
        Ok(Ok(Some(line))) => line,
        Ok(Ok(None)) => return Err(None),
        Ok(Err(_)) | Err(_) => return Err(no_hello()),
    };
    // The version first: the rest may look different in another one.
    let hello: Value = serde_json::from_slice(line).map_err(|_| no_hello())?;
    let version = hello["hello"]["protocol"].as_u64().ok_or_else(no_hello)?;
    if version != u64::from(PROTOCOL) {
        let message = format!(
            "This program speaks version {version} of Coach's protocol, the one in the \
             background version {PROTOCOL}. Close Coach everywhere, wait half a minute and \
             start it again."
        );
        return Err(refuse(Refusal::Version, message));
    }
    let Ok(ToHost::Hello(hello)) = serde_json::from_value(hello) else {
        return Err(no_hello());
    };
    if !is_same(&hello.secret, secret) {
        let message = "The secret is not that of this run: read the address file again.";
        return Err(refuse(Refusal::Secret, message.to_owned()));
    }
    Ok(hello)
}

/// Compares without telling by the time how much is right.
fn is_same(given: &str, expected: &str) -> bool {
    let differences = given.bytes().zip(expected.bytes());
    given.len() == expected.len() && differences.fold(0, |all, (a, b)| all | (a ^ b)) == 0
}

/// What the reader gives the writer to say.
enum Reply {
    Command {
        id: u64,
        result: Result<Answer, Failure>,
        /// Lets the next command in when the answer is sent.
        _open: OwnedSemaphorePermit,
    },
    NotUnderstood(String),
}

struct Reader<'a, R> {
    shared: &'a Shared,
    lines: Lines<R>,
    subscribe: watch::Sender<Option<Subscription>>,
    answers: mpsc::UnboundedSender<Reply>,
    open_commands: Arc<Semaphore>,
}

impl<R: AsyncRead + Unpin> Reader<'_, R> {
    async fn run(mut self) -> std::io::Result<()> {
        while let Some(line) = timeout(self.shared.silence, self.lines.next()).await?? {
            match serde_json::from_slice(line) {
                Ok(ToHost::Command { id, command }) => self.command(id, command).await,
                Ok(ToHost::Subscribe { areas, services }) => {
                    let areas = areas.unwrap_or_else(|| Area::ALL.to_vec());
                    self.subscribe
                        .send_replace(Some(Subscription { areas, services }));
                }
                Ok(ToHost::Tell { service, message }) => {
                    if let Err(error) = self.shared.services.tell(&service, message) {
                        self.not_understood(&format!("{service}: {error}"));
                    }
                }
                Ok(ToHost::Restart { service }) => {
                    if let Err(error) = self.shared.services.restart(&service) {
                        self.not_understood(&format!("{service}: {error}"));
                    }
                }
                Ok(ToHost::Alive) => {}
                Ok(ToHost::Hello(_)) => self.not_understood("There was a hello already."),
                Err(error) => self.not_understood(&error.to_string()),
            }
        }
        Ok(())
    }

    /// Tells the client why. The log does not repeat it: a reason quotes what was
    /// sent, which may be a key or what the rider wrote.
    fn not_understood(&self, message: &str) {
        log("a message was not understood; the client was told why");
        let _ = self.answers.send(Reply::NotUnderstood(message.to_owned()));
    }

    /// Has a command carried out. Commands are begun in the order they come in.
    async fn command(&self, id: u64, command: Value) {
        // The semaphore is never closed.
        let Ok(open) = Arc::clone(&self.open_commands).acquire_owned().await else {
            return;
        };
        let refused = |kind, message: String| Failure {
            kind,
            message,
            details: Vec::new(),
        };
        let begun = if *self.shared.phase.borrow() == Phase::Open {
            serde_json::from_value::<Command>(command)
                .map(|command| self.shared.app.dispatch(command))
                .map_err(|error| Failure {
                    // The reason names fields and types: not for the rider to read.
                    details: vec![error.to_string()],
                    ..refused(
                        FailureKind::Invalid,
                        "Coach did not understand that. Restart it if this goes on.".to_owned(),
                    )
                })
        } else {
            Err(refused(
                FailureKind::Closed,
                "the app is closing".to_owned(),
            ))
        };
        let answers = self.answers.clone();
        tokio::spawn(async move {
            let result = match begun {
                Ok(reply) => reply.await.map_err(|error| Failure::from(&error)),
                Err(failure) => Err(failure),
            };
            // The client may be gone; the command is carried out all the same.
            let _ = answers.send(Reply::Command {
                id,
                result,
                _open: open,
            });
        });
    }
}

struct Writer<'a, W> {
    shared: &'a Shared,
    stream: W,
    phase: watch::Receiver<Phase>,
    subscription: watch::Receiver<Option<Subscription>>,
    answered: mpsc::UnboundedReceiver<Reply>,
    events: broadcast::Receiver<Event>,
    /// What the client has been sent.
    seen: Revisions,
    sent_at: Instant,
}

impl<W: AsyncWrite + Unpin> Writer<'_, W> {
    async fn run(mut self) -> std::io::Result<()> {
        self.send(&FromHost::Welcome(self.shared.welcome.clone()))
            .await?;
        let mut changes = self.shared.app.changes();
        // When the changes that were told of are due.
        let mut due: Option<Instant> = None;
        loop {
            tokio::select! {
                biased;
                Ok(()) = self.subscription.changed() => {
                    self.seen.clear();
                    self.send_states().await?;
                }
                Some(reply) = self.answered.recv() => self.reply(reply).await?,
                // The sender lives in the services, which live as long.
                Some(event) = next_event(&mut self.events) => self.event(event).await?,
                Ok(phase) = over(&mut self.phase) => return self.goodbye(phase).await,
                () = sleep_until(due.unwrap_or(self.sent_at)), if due.is_some() => {
                    due = None;
                    self.send_states().await?;
                }
                true = changes.next(), if due.is_none() => {
                    due = Some(Instant::now().max(self.sent_at + PACE));
                }
                () = sleep_until(self.sent_at + HEARTBEAT) => {
                    self.send(&FromHost::Alive).await?;
                }
            }
        }
    }

    async fn send(&mut self, message: &FromHost) -> std::io::Result<()> {
        frame::write(&mut self.stream, message, self.shared.silence).await?;
        self.sent_at = Instant::now();
        Ok(())
    }

    /// Sends what the client asked to see and has not seen.
    async fn send_states(&mut self) -> std::io::Result<()> {
        let states: Vec<Snapshot> = {
            // Not marked as seen: a new one still has everything sent.
            let subscription = self.subscription.borrow();
            let Some(Subscription { areas, .. }) = subscription.as_ref() else {
                return Ok(());
            };
            let mut changed = self.shared.app.changed_since(&self.seen);
            changed.retain(|snapshot| areas.contains(&snapshot.state.area()));
            changed
        };
        if states.is_empty() {
            return Ok(());
        }
        for snapshot in &states {
            self.seen.insert(snapshot.state.area(), snapshot.revision);
        }
        self.send(&FromHost::States(states)).await
    }

    async fn reply(&mut self, reply: Reply) -> std::io::Result<()> {
        match reply {
            Reply::Command { id, result, _open } => {
                // First what it has changed: who has the answer has seen the effect.
                self.send_states().await?;
                self.send(&match result {
                    Ok(answer) => FromHost::Answer { id, answer },
                    Err(failure) => FromHost::Failure { id, failure },
                })
                .await
            }
            Reply::NotUnderstood(message) => self.send(&FromHost::NotUnderstood { message }).await,
        }
    }

    async fn event(&mut self, event: Result<Event, u64>) -> std::io::Result<()> {
        let is_wanted = {
            let subscription = self.subscription.borrow();
            let services = subscription.as_ref().map_or(&[][..], |s| &s.services);
            match &event {
                Ok(event) => services.iter().any(|service| service == event.service),
                Err(_) => !services.is_empty(),
            }
        };
        if !is_wanted {
            return Ok(());
        }
        // It may speak of what has changed: a proposal, for instance.
        self.send_states().await?;
        self.send(&match event {
            Ok(Event { service, event }) => FromHost::Event {
                service: service.to_owned(),
                event: Arc::unwrap_or_clone(event),
            },
            Err(events) => FromHost::Missed { events },
        })
        .await
    }

    async fn goodbye(mut self, reason: Farewell) -> std::io::Result<()> {
        while let Ok(reply) = self.answered.try_recv() {
            self.reply(reply).await?;
        }
        self.send_states().await?;
        self.send(&FromHost::Bye { reason }).await?;
        self.stream.shutdown().await
    }
}

/// The next event, or how many were missed.
async fn next_event(events: &mut broadcast::Receiver<Event>) -> Option<Result<Event, u64>> {
    match events.recv().await {
        Ok(event) => Some(Ok(event)),
        Err(RecvError::Lagged(missed)) => Some(Err(missed)),
        Err(RecvError::Closed) => None,
    }
}

/// Waits until the host is done.
async fn over(phase: &mut watch::Receiver<Phase>) -> Result<Farewell, watch::error::RecvError> {
    loop {
        if let Phase::Over(farewell) = *phase.borrow_and_update() {
            return Ok(farewell);
        }
        phase.changed().await?;
    }
}
