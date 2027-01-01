//! The coach as a [service](crate::service) of the host: the app's MCP server, and the
//! chat that uses it. The wiring only; both are crates of their own.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use coach_app_core::App;
use coach_app_core::system::{CoachConnection, CoachState};
use coach_chat::{
    Chat, ChatBackend, ChatCommand, ChatEvent, ClaudeCode, Desk, Failure, FailureKind, Provider,
    TurnOutcome, builtin_agents,
};
use coach_core::model::{Conversation, Id, Speaker};
use coach_mcp::{Endpoint, Handle, ServeOptions};
use serde_json::Value;
use tokio::sync::{mpsc, watch};

use crate::place::RuntimeDir;
use crate::service::{Died, Events, NotStarted, Service, StartService};

/// The name of the service: clients [tell](crate::protocol::ToHost::Tell) it
/// [`ChatCommand`]s, and it tells [`ChatEvent`]s.
pub const CHAT: &str = "chat";

/// The coach through the installed Claude Code. It is not started before the rider
/// says something.
#[must_use]
pub fn claude_code(data: &Path, runtime: &RuntimeDir) -> StartService {
    let folder = coach_chat::coach_folder(data);
    // Beside the host's own secret; what a crash leaves there the next host deletes.
    let secrets = runtime.path().to_owned();
    // The list is part of the program: a test of the chat reads it.
    let providers = builtin_agents()
        .unwrap_or_default()
        .into_iter()
        .filter(|entry| entry.id == "claude")
        .map(|entry| {
            let claude = ClaudeCode::new(entry, folder.clone());
            Arc::new(claude.with_secret_directory(secrets.clone())) as Arc<dyn Provider>
        })
        .collect();
    with_desk(Desk::new(providers))
}

/// The coach with these providers. What is installing goes on when the chat is started
/// again, and is given up when the host ends.
#[must_use]
pub fn with_desk(desk: Desk) -> StartService {
    let held = Held(desk);
    service(move |app, server| coach_chat::start_with(app, held.desk(), server))
}

/// Dropped with the service's recipe, as the host ends: no program is left behind.
struct Held(Desk);

impl Held {
    // Through a method: the closure then holds the guard itself, not its field.
    fn desk(&self) -> &Desk {
        &self.0
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.0.stop();
    }
}

/// The coach with something else that answers, made when the address of the MCP server
/// is known: for tests.
#[must_use]
pub fn with_backend(
    mut backend: impl FnMut(Endpoint) -> Box<dyn ChatBackend> + Send + 'static,
) -> StartService {
    service(move |app, server| coach_chat::start(app, backend(server)))
}

type Started = (Chat, mpsc::UnboundedReceiver<ChatEvent>);

fn service(chat: impl FnMut(App, Endpoint) -> Started + Send + 'static) -> StartService {
    let begin = Arc::new(Mutex::new(chat));
    // The conversation that is shown: a chat that is started again takes it up.
    let shown = Shown::default();
    StartService {
        name: CHAT,
        called: CALLED,
        refusal: Some(refusal),
        start: Box::new(move |app, events| {
            let begin = Arc::clone(&begin);
            let shown = Arc::clone(&shown);
            Box::pin(async move {
                // The chat cannot be without its tools: one failure for both.
                let server = coach_mcp::serve(app.clone(), ServeOptions::default())
                    .await
                    .map_err(|error| NotStarted {
                        why: NO_TOOLS.to_owned(),
                        cause: error.to_string(),
                    })?;
                let (chat, told) = (begin.lock().unwrap_or_else(PoisonError::into_inner))(
                    app.clone(),
                    server.endpoint().clone(),
                );
                let taken_up = *shown.lock().unwrap_or_else(PoisonError::into_inner);
                if let Some(conversation) = taken_up {
                    chat.command(ChatCommand::Open {
                        conversation,
                        asked: false,
                    });
                }
                let is_answering = Arc::new(AtomicBool::new(false));
                let is_stopping = Arc::new(AtomicBool::new(false));
                let (dies, died) = watch::channel(None);
                let open_turn = Shown::default();
                tokio::spawn(pass_on(
                    told,
                    server.ended(),
                    Watched {
                        app,
                        events: events.clone(),
                        is_answering: Arc::clone(&is_answering),
                        is_stopping: Arc::clone(&is_stopping),
                        dies,
                        shown,
                        open_turn: Arc::clone(&open_turn),
                    },
                ));
                Ok(Box::new(Coach {
                    chat: Mutex::new(Some(chat)),
                    server,
                    events,
                    is_answering,
                    is_stopping,
                    died,
                    open_turn,
                }) as Box<dyn Service>)
            })
        }),
    }
}

/// A conversation, as the chat last told of it.
type Shown = Arc<Mutex<Option<Id<Conversation>>>>;

/// The events for what is said to a chat that does not run.
fn refusal(sentence: String) -> Vec<Value> {
    let failure = Failure::new(FailureKind::NotRunning, sentence);
    let trouble = ChatEvent::trouble(&failure, |_| String::new());
    // They are plain data.
    [trouble, ChatEvent::Failed(failure)]
        .map(|event| serde_json::to_value(event).unwrap_or_default())
        .into()
}

struct Coach {
    /// Until it is stopped.
    chat: Mutex<Option<Chat>>,
    server: Handle,
    events: Events,
    is_answering: Arc<AtomicBool>,
    /// The chat is ended on purpose.
    is_stopping: Arc<AtomicBool>,
    /// Why it no longer works, once it does not.
    died: watch::Receiver<Option<&'static str>>,
    /// The conversation in which an answer is waited for.
    open_turn: Shown,
}

#[async_trait]
impl Service for Coach {
    fn tell(&self, message: Value) -> Result<(), String> {
        let command = match serde_json::from_value(message) {
            Ok(ChatCommand::Shutdown) => return Err("the host ends the chat".to_owned()),
            Ok(command) => command,
            Err(error) => return Err(error.to_string()),
        };
        let chat = self.chat.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some(chat) = &*chat {
            chat.command(command);
        }
        Ok(())
    }

    /// An answer is finished and kept though the interface is gone.
    fn is_busy(&self) -> bool {
        self.is_answering.load(Ordering::Relaxed)
    }

    async fn died(&self) -> Died {
        let mut died = self.died.clone();
        // With the one who watches gone, the chat is gone too.
        let why = match died.wait_for(Option::is_some).await {
            Ok(why) => why.unwrap_or(CHAT_ENDED),
            Err(_) => CHAT_ENDED,
        };
        Died {
            why: why.to_owned(),
        }
    }

    fn is_dead(&self) -> bool {
        let chat = self.chat.lock().unwrap_or_else(PoisonError::into_inner);
        self.died.borrow().is_some() || chat.as_ref().is_none_or(Chat::is_over)
    }

    async fn stop(&self) {
        self.is_stopping.store(true, Ordering::Relaxed);
        let chat = self
            .chat
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        // First what waits for the rider, or the answer under way would not end.
        self.server.stop();
        if let Some(chat) = chat {
            chat.shutdown().await;
        }
        // A chat that died in an answer has not said that it is over.
        let open = self
            .open_turn
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(conversation) = *open {
            self.events.send(&ChatEvent::TurnEnded {
                conversation,
                outcome: TurnOutcome::Failed,
                usage: None,
            });
        }
    }
}

/// What [`pass_on`] shares with the service whose chat it listens to.
struct Watched {
    app: App,
    events: Events,
    is_answering: Arc<AtomicBool>,
    is_stopping: Arc<AtomicBool>,
    dies: watch::Sender<Option<&'static str>>,
    shown: Shown,
    open_turn: Shown,
}

/// Passes on what the chat tells, has the app show whether the coach is there, and
/// says when the chat or its tools are gone.
async fn pass_on(
    mut told: mpsc::UnboundedReceiver<ChatEvent>,
    tools_ended: impl Future<Output = ()> + Send,
    watched: Watched,
) {
    let set = |shown: &Shown, to| *shown.lock().unwrap_or_else(PoisonError::into_inner) = to;
    let mut tools_ended = std::pin::pin!(tools_ended);
    let mut has_tools = true;
    loop {
        let event = tokio::select! {
            event = told.recv() => event,
            () = &mut tools_ended, if has_tools => {
                has_tools = false;
                if !watched.is_stopping.load(Ordering::Relaxed) {
                    watched.dies.send_replace(Some(TOOLS_STOPPED));
                }
                continue;
            }
        };
        let Some(event) = event else { break };
        match &event {
            // First the state, then the event that says the same.
            ChatEvent::Connection { state, text, .. } => {
                watched.app.set_coach_connection(connection(*state, text));
            }
            // A turn that finds the coach gone says more than the last look did.
            ChatEvent::Trouble { kind, text, .. } => {
                if let Some(state) = kind.lasting_state() {
                    watched.app.set_coach_connection(connection(state, text));
                }
            }
            ChatEvent::Opened { conversation, .. } => set(&watched.shown, *conversation),
            ChatEvent::Message {
                conversation,
                message,
            } if message.speaker == Speaker::Rider => {
                set(&watched.open_turn, Some(*conversation));
            }
            // A look at a ride has no words of the rider's before it.
            ChatEvent::Working {
                working: Some(_), ..
            }
            | ChatEvent::Text { .. }
            | ChatEvent::ToolStarted { .. }
            | ChatEvent::Retrying { .. } => {
                watched.is_answering.store(true, Ordering::Relaxed);
            }
            ChatEvent::TurnEnded { .. } => {
                watched.is_answering.store(false, Ordering::Relaxed);
                set(&watched.open_turn, None);
            }
            _ => {}
        }
        watched.events.send(&event);
    }
    // The chat tells until it ends: unasked, that is a defect of its own.
    if !watched.is_stopping.load(Ordering::Relaxed) {
        watched.is_answering.store(false, Ordering::Relaxed);
        watched.dies.send_replace(Some(CHAT_ENDED));
    }
}

/// What the rider calls it.
const CALLED: &str = "The coach";
/// Why the rider has no coach, as he reads it; what comes of it is added.
const NO_TOOLS: &str = "its tools could not be started on this computer";
const CHAT_ENDED: &str = "its chat stopped unexpectedly";
const TOOLS_STOPPED: &str = "its tools stopped unexpectedly";

fn connection(state: CoachState, text: &str) -> CoachConnection {
    match state {
        CoachState::Unknown => CoachConnection::Unknown,
        // Which subscription it is does not say.
        CoachState::Ready => CoachConnection::Ready,
        CoachState::NotInstalled => CoachConnection::NotInstalled,
        CoachState::NotSignedIn => CoachConnection::NotSignedIn,
        CoachState::Failed => CoachConnection::Failed(text.to_owned()),
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use std::time::Duration;

    use coach_app_core::{DataDir, DeviceSource, Options};
    use tokio::sync::broadcast;
    use tokio::time::timeout;

    use super::*;

    const PATIENCE: Duration = Duration::from_secs(5);

    #[tokio::test]
    async fn tools_that_stop_unasked_end_the_service() {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        for is_stopping in [true, false] {
            let server = coach_mcp::serve(app.clone(), ServeOptions::default())
                .await
                .unwrap();
            let (chat, told) = mpsc::unbounded_channel();
            let (dies, mut died) = watch::channel(None);
            let watched = Watched {
                app: app.clone(),
                events: Events::new(CHAT, broadcast::Sender::new(8)),
                is_answering: Arc::default(),
                is_stopping: Arc::new(AtomicBool::new(is_stopping)),
                dies,
                shown: Shown::default(),
                open_turn: Shown::default(),
            };
            let passing = tokio::spawn(pass_on(told, server.ended(), watched));
            // Stands in for a defect: the server ends, whoever had it do so.
            server.stop();
            if is_stopping {
                timeout(PATIENCE, server.ended()).await.unwrap();
                drop(chat);
                timeout(PATIENCE, passing).await.unwrap().unwrap();
                assert_eq!(*died.borrow(), None);
            } else {
                let why = timeout(PATIENCE, died.wait_for(Option::is_some)).await;
                assert_eq!(*why.unwrap().unwrap(), Some(TOOLS_STOPPED));
                passing.abort();
            }
        }
        app.close().await;
    }
}
