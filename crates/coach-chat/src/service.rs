//! The chat as the interface drives it: commands in, events out, conversations
//! kept in the app's store.

use std::collections::BTreeSet;

use coach_app_core::App;
use coach_app_core::coach::{ConversationLine, MessageLine};
use coach_core::model::{Conversation, Id, Message, Proposal, Source, Speaker};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::backend::{ChatBackend, Failure, FailureKind, Start, Status, Turn, TurnEvent, Usage};
use crate::digest::digest;

/// Longest title of a conversation, in characters: the start of its first message.
const TITLE: usize = 60;

/// What the interface asks of the chat.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatCommand {
    /// Look whether the coach can be talked to.
    CheckStatus,
    /// Tell the conversations there are.
    List,
    /// Show a conversation and go on with it.
    Open {
        /// Which.
        conversation: Id<Conversation>,
    },
    /// The next message begins a new conversation.
    New,
    /// The rider says something.
    Send {
        /// What.
        text: String,
    },
    /// Stop the answer that is under way.
    Cancel,
    /// Delete a conversation with its messages.
    Delete {
        /// Which.
        conversation: Id<Conversation>,
    },
    /// Cancel what runs and end the backend. No command is taken after this.
    Shutdown,
}

/// How a turn ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TurnOutcome {
    /// With an answer.
    Answered,
    /// The rider stopped it.
    Cancelled,
    /// Without one; [`ChatEvent::Failed`] said why just before.
    Failed,
}

/// What the chat tells the interface.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ChatEvent {
    /// Whether the coach can be talked to.
    Status(Status),
    /// The conversations, the latest first.
    Conversations(Vec<ConversationLine>),
    /// The conversation that is shown now; none for a new one.
    Opened {
        /// Which.
        conversation: Option<Id<Conversation>>,
        /// What was said so far.
        messages: Vec<MessageLine>,
    },
    /// A message is complete and kept. It replaces the text shown so far of the
    /// answer under way, if it is the coach's.
    Message {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// The message.
        message: MessageLine,
    },
    /// More of the answer under way.
    Text {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// What to add.
        text: String,
    },
    /// The coach calls a tool.
    ToolStarted {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// Tells this call from others.
        call: String,
        /// The tool.
        tool: String,
        /// What it is doing, for the rider.
        label: String,
    },
    /// The tool has returned.
    ToolFinished {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// Which call.
        call: String,
        /// The tool.
        tool: String,
        /// What it was doing.
        label: String,
        /// Whether it could not do it.
        failed: bool,
    },
    /// Something went wrong on the way and it is tried again.
    Retrying {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// What, for the rider.
        message: String,
    },
    /// The turn is over: the next message can be sent.
    TurnEnded {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// How.
        outcome: TurnOutcome,
        /// What it took, if it was answered.
        usage: Option<Usage>,
    },
    /// Something could not be done.
    Failed(Failure),
}

/// The chat service, as its users hold it. Dropping it shuts it down.
#[derive(Debug)]
pub struct Chat {
    commands: mpsc::UnboundedSender<ChatCommand>,
    task: JoinHandle<()>,
}

impl Chat {
    /// Asks something of the chat. What comes of it is told by the events.
    pub fn command(&self, command: ChatCommand) {
        // Only refused after a shutdown, when nothing is wanted any more.
        let _ = self.commands.send(command);
    }

    /// Shuts down and waits until the backend is ended.
    pub async fn shutdown(self) {
        self.command(ChatCommand::Shutdown);
        let _ = self.task.await;
    }
}

/// Starts the chat on the runtime this is called in.
#[must_use]
pub fn start(
    app: App,
    backend: Box<dyn ChatBackend>,
) -> (Chat, mpsc::UnboundedReceiver<ChatEvent>) {
    let (commands, taken) = mpsc::unbounded_channel();
    let (events, told) = mpsc::unbounded_channel();
    let service = Service {
        app,
        backend,
        events,
        current: None,
        started: None,
        turn: None,
    };
    let task = tokio::spawn(service.run(taken));
    (Chat { commands, task }, told)
}

/// The turn that runs.
struct Running {
    conversation: Id<Conversation>,
    turn: Turn,
    /// The answer so far.
    text: String,
    /// A tool came after some text: what follows is a new paragraph.
    is_broken: bool,
    /// The proposals there were when it began.
    known: BTreeSet<Id<Proposal>>,
}

struct Service {
    app: App,
    backend: Box<dyn ChatBackend>,
    events: mpsc::UnboundedSender<ChatEvent>,
    /// The conversation the next message goes to; none begins one.
    current: Option<Id<Conversation>>,
    /// The conversation the backend was last started for.
    started: Option<Id<Conversation>>,
    turn: Option<Running>,
}

async fn next_event(turn: &mut Option<Running>) -> Option<TurnEvent> {
    match turn {
        Some(running) => running.turn.events.recv().await,
        None => std::future::pending().await,
    }
}

impl Service {
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<ChatCommand>) {
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(ChatCommand::Shutdown) | None => break,
                    Some(command) => self.command(command).await,
                },
                event = next_event(&mut self.turn) => self.turn_event(event).await,
            }
        }
        if let Some(running) = &self.turn {
            running.turn.cancel.cancel();
        }
        while self.turn.is_some() {
            let event = next_event(&mut self.turn).await;
            self.turn_event(event).await;
        }
        self.backend.shutdown().await;
    }

    fn tell(&self, event: ChatEvent) {
        // Nobody listens any more: the conversation is kept all the same.
        let _ = self.events.send(event);
    }

    fn fail(&self, kind: FailureKind, message: impl ToString) {
        self.tell(ChatEvent::Failed(Failure::new(kind, message.to_string())));
    }

    async fn command(&mut self, command: ChatCommand) {
        match command {
            ChatCommand::CheckStatus => {
                let status = self.backend.status().await;
                self.tell(ChatEvent::Status(status));
            }
            ChatCommand::List => self.list().await,
            ChatCommand::Open { conversation } => {
                match self.app.conversation_messages(conversation).await {
                    Ok(messages) => {
                        self.current = Some(conversation);
                        self.tell(ChatEvent::Opened {
                            conversation: self.current,
                            messages,
                        });
                    }
                    Err(error) => self.fail(FailureKind::Storage, error),
                }
            }
            ChatCommand::New => {
                self.current = None;
                self.tell(ChatEvent::Opened {
                    conversation: None,
                    messages: Vec::new(),
                });
            }
            ChatCommand::Send { text } => self.send(text).await,
            ChatCommand::Cancel => {
                if let Some(running) = &self.turn {
                    running.turn.cancel.cancel();
                }
            }
            ChatCommand::Delete { conversation } => self.delete(conversation).await,
            ChatCommand::Shutdown => {}
        }
    }

    async fn list(&self) {
        match self.app.conversations().await {
            Ok(conversations) => self.tell(ChatEvent::Conversations(conversations)),
            Err(error) => self.fail(FailureKind::Storage, error),
        }
    }

    async fn delete(&mut self, conversation: Id<Conversation>) {
        if self
            .turn
            .as_ref()
            .is_some_and(|t| t.conversation == conversation)
        {
            self.fail(FailureKind::Busy, "The coach is still answering in it.");
            return;
        }
        if let Err(error) = self.app.delete_conversation(conversation).await {
            self.fail(FailureKind::Storage, error);
            return;
        }
        if self.started == Some(conversation) {
            self.started = None;
        }
        if self.current == Some(conversation) {
            self.command_new();
        }
        self.list().await;
    }

    fn command_new(&mut self) {
        self.current = None;
        self.tell(ChatEvent::Opened {
            conversation: None,
            messages: Vec::new(),
        });
    }

    /// The conversation a message goes to, begun if there is none.
    async fn conversation(&mut self, text: &str) -> coach_app_core::Result<Id<Conversation>> {
        if let Some(conversation) = self.current {
            return Ok(conversation);
        }
        let first = text.trim().lines().next().unwrap_or_default();
        let mut title: String = first.chars().take(TITLE).collect();
        if title.len() < first.len() {
            title.push('…');
        }
        let conversation = self.app.start_conversation(title).await?;
        self.current = Some(conversation);
        self.tell(ChatEvent::Opened {
            conversation: self.current,
            messages: Vec::new(),
        });
        Ok(conversation)
    }

    /// Tells the backend which conversation follows.
    async fn take_up(&mut self, conversation: Id<Conversation>) -> coach_app_core::Result<()> {
        if self.started == Some(conversation) {
            return Ok(());
        }
        let conversations = self.app.conversations().await?;
        let session = conversations
            .into_iter()
            .find(|line| line.id == conversation)
            .and_then(|line| line.backend_session);
        let digest = digest(&self.app).await?;
        self.backend.start(Start { session, digest });
        self.started = Some(conversation);
        Ok(())
    }

    async fn keep(&self, conversation: Id<Conversation>, message: Message) {
        match self.app.add_message(message).await {
            Ok(message) => self.tell(ChatEvent::Message {
                conversation,
                message,
            }),
            Err(error) => self.fail(FailureKind::Storage, error),
        }
    }

    async fn send(&mut self, text: String) {
        if self.turn.is_some() {
            self.fail(FailureKind::Busy, "The coach is still answering.");
            return;
        }
        if text.trim().is_empty() {
            return;
        }
        let conversation = match self.conversation(&text).await {
            Ok(conversation) => conversation,
            Err(error) => return self.fail(FailureKind::Storage, error),
        };
        // Before the message is kept, so that a digest does not tell of it.
        if let Err(error) = self.take_up(conversation).await {
            return self.fail(FailureKind::Storage, error);
        }
        let message = Message {
            conversation,
            speaker: Speaker::Rider,
            text: text.clone(),
            proposals: Vec::new(),
        };
        match self.app.add_message(message).await {
            Ok(message) => self.tell(ChatEvent::Message {
                conversation,
                message,
            }),
            // Not sent either: what cannot be kept is not said.
            Err(error) => return self.fail(FailureKind::Storage, error),
        }
        self.turn = Some(Running {
            conversation,
            known: self.proposals_of_the_coach(),
            turn: self.backend.send(text),
            text: String::new(),
            is_broken: false,
        });
    }

    fn proposals_of_the_coach(&self) -> BTreeSet<Id<Proposal>> {
        let state = self.app.proposals().latest();
        state
            .pending
            .iter()
            .chain(state.recent.iter())
            .filter(|card| card.source == Source::Coach)
            .map(|card| card.id)
            .collect()
    }

    async fn turn_event(&mut self, event: Option<TurnEvent>) {
        let Some(running) = &mut self.turn else {
            return;
        };
        let conversation = running.conversation;
        let event = event.unwrap_or_else(|| {
            TurnEvent::Failed(Failure::new(
                FailureKind::Stopped,
                "The coach stopped without an answer.",
            ))
        });
        match event {
            TurnEvent::Session(session) => {
                if let Err(error) = self
                    .app
                    .set_backend_session(conversation, Some(session))
                    .await
                {
                    self.fail(FailureKind::Storage, error);
                }
            }
            TurnEvent::Text(text) => {
                let text = if std::mem::take(&mut running.is_broken) {
                    format!("\n\n{text}")
                } else {
                    text
                };
                running.text += &text;
                self.tell(ChatEvent::Text { conversation, text });
            }
            TurnEvent::ToolStarted { call, tool } => {
                running.is_broken = !running.text.is_empty();
                let label = coach_mcp::tool_label(&tool).to_owned();
                self.tell(ChatEvent::ToolStarted {
                    conversation,
                    call,
                    tool,
                    label,
                });
            }
            TurnEvent::ToolFinished { call, tool, failed } => {
                let label = coach_mcp::tool_label(&tool).to_owned();
                self.tell(ChatEvent::ToolFinished {
                    conversation,
                    call,
                    tool,
                    label,
                    failed,
                });
            }
            TurnEvent::Retrying(message) => self.tell(ChatEvent::Retrying {
                conversation,
                message,
            }),
            TurnEvent::Ended(usage) => self.end(TurnOutcome::Answered, Some(usage), None).await,
            TurnEvent::Cancelled => self.end(TurnOutcome::Cancelled, None, None).await,
            TurnEvent::Failed(failure) => {
                self.end(TurnOutcome::Failed, None, Some(failure)).await;
            }
        }
    }

    /// Keeps what was answered and says that the turn is over.
    async fn end(&mut self, outcome: TurnOutcome, usage: Option<Usage>, failure: Option<Failure>) {
        let Some(running) = self.turn.take() else {
            return;
        };
        let conversation = running.conversation;
        let proposals: Vec<_> = self
            .proposals_of_the_coach()
            .difference(&running.known)
            .copied()
            .collect();
        if !running.text.trim().is_empty() || !proposals.is_empty() {
            let message = Message {
                conversation,
                speaker: Speaker::Coach,
                text: running.text,
                proposals,
            };
            self.keep(conversation, message).await;
        }
        if let Some(failure) = failure {
            let message = Message {
                conversation,
                speaker: Speaker::App,
                text: failure.message.clone(),
                proposals: Vec::new(),
            };
            self.keep(conversation, message).await;
            self.tell(ChatEvent::Failed(failure));
            // Whatever failed, the next message starts the backend afresh.
            self.started = None;
        }
        self.tell(ChatEvent::TurnEnded {
            conversation,
            outcome,
            usage,
        });
    }
}
