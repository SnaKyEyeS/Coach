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
                let server = coach_mcp::serve(app.clone(), ServeOptions::default()).await?;
                let backend = backend(server.endpoint().clone());
                let (chat, told) = coach_chat::start(app.clone(), backend);
                let is_answering = Arc::new(AtomicBool::new(false));
                tokio::spawn(pass_on(app, told, events, Arc::clone(&is_answering)));
                Ok(Box::new(Coach {
                    chat: Mutex::new(Some(chat)),
                    server,
                    is_answering,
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
) {
    while let Some(event) = told.recv().await {
        match &event {
            ChatEvent::Status(status) => app.set_coach_connection(connection(status)),
            ChatEvent::Text { .. } | ChatEvent::ToolStarted { .. } | ChatEvent::Retrying { .. } => {
                is_answering.store(true, Ordering::Relaxed);
            }
            ChatEvent::TurnEnded { .. } => is_answering.store(false, Ordering::Relaxed),
            _ => {}
        }
        events.send(&event);
    }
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
