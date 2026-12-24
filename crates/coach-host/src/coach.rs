//! The coach as a [service](crate::service) of the host: the app's MCP server, and the
//! chat that uses it. The wiring only; both are crates of their own.

use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use async_trait::async_trait;
use coach_app_core::App;
use coach_app_core::system::CoachConnection;
use coach_chat::{
    Chat, ChatBackend, ChatCommand, ChatEvent, ClaudeCodeBackend, ClaudeConfig, FailureKind, Status,
};
use coach_mcp::{Endpoint, Handle, ServeOptions};
use serde_json::Value;
use tokio::sync::mpsc;

use crate::service::{Events, Service, StartService};

/// The name of the service: clients [tell](crate::protocol::ToHost::Tell) it
/// [`ChatCommand`]s, and it tells [`ChatEvent`]s.
pub const CHAT: &str = "chat";

/// The coach through the installed Claude Code. It is not started before the rider
/// says something.
#[must_use]
pub fn claude_code(data: &Path) -> StartService {
    let directory = data.join("coach");
    with_backend(|server| Box::new(ClaudeCodeBackend::new(ClaudeConfig::new(directory, server))))
}

/// The coach with something else that answers, made when the address of the MCP server
/// is known: for tests.
#[must_use]
pub fn with_backend(
    backend: impl FnOnce(Endpoint) -> Box<dyn ChatBackend> + Send + 'static,
) -> StartService {
    StartService {
        name: CHAT,
        start: Box::new(|app, events| {
            Box::pin(async {
                // The chat cannot be without its tools: one failure for both.
                let server = match coach_mcp::serve(app.clone(), ServeOptions::default()).await {
                    Ok(server) => server,
                    Err(error) => {
                        unavailable(&app, Some(NO_TOOLS));
                        return Err(error.into());
                    }
                };
                unavailable(&app, None);
                let backend = backend(server.endpoint().clone());
                let (chat, told) = coach_chat::start(app.clone(), backend);
                let is_answering = Arc::new(AtomicBool::new(false));
                let is_stopping = Arc::new(AtomicBool::new(false));
                tokio::spawn(pass_on(
                    app,
                    told,
                    events,
                    Arc::clone(&is_answering),
                    Arc::clone(&is_stopping),
                ));
                Ok(Box::new(Coach {
                    chat: Mutex::new(Some(chat)),
                    server,
                    is_answering,
                    is_stopping,
                }) as Box<dyn Service>)
            })
        }),
    }
}

struct Coach {
    /// Until it is stopped.
    chat: Mutex<Option<Chat>>,
    server: Handle,
    is_answering: Arc<AtomicBool>,
    /// The chat is ended on purpose.
    is_stopping: Arc<AtomicBool>,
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
    }
}

/// Passes on what the chat tells, and has the app show whether the coach is there.
async fn pass_on(
    app: App,
    mut told: mpsc::UnboundedReceiver<ChatEvent>,
    events: Events,
    is_answering: Arc<AtomicBool>,
    is_stopping: Arc<AtomicBool>,
) {
    while let Some(event) = told.recv().await {
        match &event {
            ChatEvent::Status(status) => app.set_coach_connection(connection(status)),
            // A turn that finds the coach gone says more than the last look did.
            ChatEvent::Failed(failure) if is_about_the_connection(failure.kind) => {
                app.set_coach_connection(connection(&Status::Unavailable(failure.clone())));
            }
            ChatEvent::Text { .. } | ChatEvent::ToolStarted { .. } | ChatEvent::Retrying { .. } => {
                is_answering.store(true, Ordering::Relaxed);
            }
            ChatEvent::TurnEnded { .. } => is_answering.store(false, Ordering::Relaxed),
            _ => {}
        }
        events.send(&event);
    }
    // The chat tells until it ends: unasked, that is a defect of its own.
    if !is_stopping.load(Ordering::Relaxed) {
        is_answering.store(false, Ordering::Relaxed);
        unavailable(&app, Some(CHAT_ENDED));
    }
}

/// Why the rider has no coach, as he reads it, with what he can do.
const NO_TOOLS: &str = "its tools could not be started on this computer. Close Coach and open \
                        it again";
const CHAT_ENDED: &str = "its chat stopped unexpectedly. Close Coach and open it again";

fn unavailable(app: &App, why: Option<&str>) {
    app.set_service_failure(CHAT, "The coach", why);
}

fn is_about_the_connection(kind: FailureKind) -> bool {
    matches!(
        kind,
        FailureKind::NotInstalled | FailureKind::NotLoggedIn | FailureKind::NoPlan
    )
}

fn connection(status: &Status) -> CoachConnection {
    match status {
        // Which subscription it is does not say.
        Status::Ready { .. } => CoachConnection::Ready { subscription: None },
        Status::Unavailable(failure) => match failure.kind {
            FailureKind::NotInstalled => CoachConnection::NotInstalled,
            FailureKind::NotLoggedIn => CoachConnection::NotSignedIn,
            _ => CoachConnection::Failed(failure.message.clone()),
        },
    }
}
