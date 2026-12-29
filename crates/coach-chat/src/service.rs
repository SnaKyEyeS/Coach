//! The chat as the interface drives it: commands in, events out, conversations
//! kept in the app's store.

use std::collections::{BTreeMap, BTreeSet};

use coach_app_core::App;
use coach_app_core::coach::{ConversationLine, MessageLine, ProposalPreview, free_change_notice};
use coach_app_core::offer::Offer;
use coach_app_core::open_page::OpenPage;
use coach_app_core::proposals::{ProposalCard, ProposalsState};
use coach_app_core::system::CoachState;
use coach_core::model::settings::{COACH_EFFORT, COACH_MODEL};
use coach_core::model::{Conversation, Id, Message, Proposal, ProposalStatus, Source, Speaker};
use coach_mcp::{Standing, ToolState, tool_label};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;

use crate::backend::Remedy;
use crate::backend::{
    ChatBackend, Failure, FailureKind, SignIn, SignInStep, Start, Status, Turn, TurnEvent, Usage,
};
use crate::context::{self, quoted};
use crate::digest::digest;

/// Longest title of a conversation, in characters: the start of its first message.
const TITLE: usize = 60;

/// Most tool calls in one answer. The chats of the first trials needed 2 at most;
/// a plan with each of its workouts checked needs about 30.
const CALLS_IN_A_TURN: u32 = 50;
/// Most in one conversation, as long as the app runs. The trials needed 4.
const CALLS_IN_A_CONVERSATION: u32 = 300;

fn too_much_in_the_turn() -> Failure {
    let message = format!(
        "The coach used its tools {CALLS_IN_A_TURN} times for one answer, so the app stopped \
         it. Ask again, for less at once."
    );
    Failure::new(FailureKind::TooMuch, message)
}

fn too_much_in_the_conversation() -> Failure {
    let message = format!(
        "The coach has used its tools {CALLS_IN_A_CONVERSATION} times in this conversation, \
         the most for one. Start a new conversation to go on."
    );
    let mut failure = Failure::new(FailureKind::TooMuch, message);
    failure.remedy = Remedy::NewConversation;
    failure
}

/// Most proposals the coach is reminded of.
const NEWS: usize = 5;

/// Longest a change or an answer of the rider is told in.
const TOLD: usize = 200;

/// A proposal and where it stands, in a line for the coach.
fn standing(card: &ProposalCard) -> String {
    let first = quoted(card.changes.first().map_or("", String::as_str), TOLD);
    let more = match card.changes.len() {
        0 | 1 => String::new(),
        count => format!(" (and {} more)", count - 1),
    };
    // It may hold what the rider answered.
    let stands = context::plain(&Standing::of(card).short).replace('\n', " ");
    format!("- {first}{more}: {stands}.")
}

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
        /// The page he has open, for the coach to be told; none says nothing of it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<OpenPage>,
    },
    /// Stop the answer that is under way.
    Cancel,
    /// Delete a conversation with its messages.
    Delete {
        /// Which.
        conversation: Id<Conversation>,
    },
    /// Tell what a waiting proposal would do to the calendar.
    Preview {
        /// Which.
        proposal: Id<Proposal>,
    },
    /// Have the rider sign in to Claude, without a terminal.
    SignIn,
    /// The code that the sign-in page shows.
    SignInCode {
        /// As he pasted it.
        code: String,
    },
    /// Give the sign-in up.
    CancelSignIn,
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
    /// Whether the coach can be talked to. Goes with the next version of the protocol: see
    /// [`Connection`](Self::Connection).
    Status(Status),
    /// Whether the coach can be reached, in the words of the app's `system.coach_state`.
    Connection {
        /// In a word.
        state: CoachState,
        /// In a sentence.
        text: String,
        /// The version of Claude Code; none if it is not there.
        version: Option<String>,
    },
    /// The conversations, the latest first.
    Conversations(Vec<ConversationLine>),
    /// The conversation that is shown now; none for a new one.
    Opened {
        /// Which.
        conversation: Option<Id<Conversation>>,
        /// What was said so far.
        messages: Vec<MessageLine>,
        /// Whether an answer is being made in it: an interface that reads it again
        /// takes this for how it stands.
        answering: bool,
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
    /// Where a call of a tool stands: told when it begins and when it is over.
    Tool {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// Tells this call from others.
        call: String,
        /// The tool.
        tool: String,
        /// Where it stands.
        state: CallState,
        /// What it is doing or has done, for the rider.
        text: String,
        /// That it waits for him; none unless it does.
        waiting_text: Option<String>,
    },
    /// The coach calls a tool. Goes with the next version of the protocol, as the two below.
    ToolStarted {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// Tells this call from others.
        call: String,
        /// The tool.
        tool: String,
        /// What it is doing, for the rider; for a proposal, that it waits for
        /// him.
        label: String,
        /// What to show in its place once it has worked.
        done_label: String,
    },
    /// The tool has returned.
    ToolFinished {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// Which call.
        call: String,
        /// The tool.
        tool: String,
        /// How it ended, for the rider: what it did, or that it did not work.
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
        /// The same.
        text: String,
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
    /// What a waiting proposal would do to the calendar: told when the coach
    /// makes one, and when asked.
    Preview(Box<ProposalPreview>),
    /// The coach has changed something without asking, in the freedom the rider
    /// gave him.
    Applied {
        /// The proposal that records it: what to give the app's `undo`.
        proposal: Id<Proposal>,
        /// Each change in a line.
        changes: Vec<String>,
        /// It for the rider, with what he can do.
        message: String,
        /// The same.
        text: String,
        /// What can be done about it. The commands are the app's.
        offers: Vec<Offer>,
    },
    /// The page on which the rider signs in, to be opened for him. It may show a
    /// code, which goes back as [`ChatCommand::SignInCode`].
    SignInPage {
        /// Its address.
        url: String,
    },
    /// The sign-in is over. Unless it was given up, a `status` follows that says
    /// how things stand.
    SignInEnded {
        /// Whether he gave it up.
        cancelled: bool,
    },
    /// Something could not be done. Goes with the next version of the protocol.
    Failed(Failure),
    /// Something could not be done.
    Trouble {
        /// What kind.
        kind: FailureKind,
        /// It for the rider: what is wrong and what he can do.
        text: String,
        /// For a limit that is reached: when it starts afresh, if that is known.
        retry_unix_ms: Option<i64>,
        /// That in words: "Tue 22 Dec, 18:41".
        retry_text: Option<String>,
        /// What can be done about it. The commands are the chat's.
        offers: Vec<Offer>,
    },
}

/// Where a call of a tool stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CallState {
    /// It is being carried out.
    Running,
    /// It waits for the rider's answer.
    Waiting,
    /// It has worked.
    Done,
    /// It could not do it.
    Failed,
}

/// What stands at the end of the words for a call that waits.
const WAITS: &str = " (waiting for you)";

impl ChatEvent {
    /// Whether the coach can be reached.
    #[must_use]
    pub fn connection(status: &Status) -> Self {
        let (state, text, version) = match status {
            Status::Ready { version } => {
                let text = "The coach is ready.".to_owned();
                (CoachState::Ready, text, Some(version.clone()))
            }
            Status::Unavailable(failure) => {
                let state = match failure.kind {
                    FailureKind::NotInstalled => CoachState::NotInstalled,
                    FailureKind::NotLoggedIn => CoachState::NotSignedIn,
                    _ => CoachState::Failed,
                };
                (state, failure.message.clone(), None)
            }
        };
        Self::Connection {
            state,
            text,
            version,
        }
    }

    /// Something could not be done. `in_words` says a moment for the rider.
    #[must_use]
    pub fn trouble(failure: &Failure, in_words: impl Fn(i64) -> String) -> Self {
        Self::Trouble {
            kind: failure.kind,
            text: failure.message.clone(),
            retry_unix_ms: failure.retry_at_unix_ms,
            retry_text: failure.retry_at_unix_ms.map(in_words),
            offers: failure.offers(),
        }
    }

    fn tool(conversation: Id<Conversation>, call: &str, tool: &str, state: ToolState) -> Self {
        let label = tool_label(tool, state);
        let (text, waits) = match label.strip_suffix(WAITS) {
            Some(text) => (text.to_owned(), true),
            None => (label, false),
        };
        Self::Tool {
            conversation,
            call: call.to_owned(),
            tool: tool.to_owned(),
            state: match state {
                ToolState::Running if waits => CallState::Waiting,
                ToolState::Running => CallState::Running,
                ToolState::Done => CallState::Done,
                ToolState::Failed => CallState::Failed,
            },
            text,
            waiting_text: waits.then(|| "Waiting for your answer".to_owned()),
        }
    }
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

    /// Whether it takes no more commands: it was shut down, or has died.
    #[must_use]
    pub fn is_over(&self) -> bool {
        self.commands.is_closed()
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
        sign_in: None,
        calls: BTreeMap::new(),
        seen: BTreeSet::new(),
        told: BTreeMap::new(),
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
    /// The tools it has called.
    calls: u32,
    /// Why the app stops it, once it does.
    over: Option<Failure>,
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
    /// The conversation the backend was last started for, the model and the effort.
    started: Option<(Id<Conversation>, String, String)>,
    turn: Option<Running>,
    sign_in: Option<SignIn>,
    /// The tool calls of each conversation.
    calls: BTreeMap<Id<Conversation>, u32>,
    /// The proposals that have been looked at.
    seen: BTreeSet<Id<Proposal>>,
    /// What the coach was last told of the proposals of each conversation.
    told: BTreeMap<Id<Conversation>, String>,
}

async fn next_step(sign_in: &mut Option<SignIn>) -> Option<SignInStep> {
    match sign_in {
        Some(running) => running.steps.recv().await,
        None => std::future::pending().await,
    }
}

async fn next_event(turn: &mut Option<Running>) -> Option<TurnEvent> {
    match turn {
        Some(running) => running.turn.events.recv().await,
        None => std::future::pending().await,
    }
}

impl Service {
    async fn run(mut self, mut commands: mpsc::UnboundedReceiver<ChatCommand>) {
        let mut proposals = self.app.proposals();
        let now = proposals.latest();
        self.seen = now
            .pending
            .iter()
            .chain(now.recent.iter())
            .map(|card| card.id)
            .collect();
        let mut is_watching = true;
        loop {
            tokio::select! {
                command = commands.recv() => match command {
                    Some(ChatCommand::Shutdown) | None => break,
                    Some(command) => self.command(command).await,
                },
                event = next_event(&mut self.turn) => self.turn_event(event).await,
                step = next_step(&mut self.sign_in) => self.sign_in_step(step),
                state = proposals.changed(), if is_watching => match state {
                    Some(state) => self.proposals_changed(&state).await,
                    None => is_watching = false,
                },
            }
        }
        if let Some(running) = &self.sign_in {
            running.cancel.cancel();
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
        self.tell_failure(Failure::new(kind, message.to_string()));
    }

    fn tell_failure(&self, failure: Failure) {
        self.tell(ChatEvent::trouble(&failure, |at| self.app.moment_text(at)));
        self.tell(ChatEvent::Failed(failure));
    }

    /// Says what is new among the proposals of the coach, made here or by a
    /// Claude Code of the rider's own.
    async fn proposals_changed(&mut self, state: &ProposalsState) {
        for card in state.pending.iter().chain(state.recent.iter()) {
            if !self.seen.insert(card.id) || card.source != Source::Coach {
                continue;
            }
            if card.status == ProposalStatus::Pending {
                self.preview(card.id).await;
            } else if card.applied_without_asking {
                self.tell(ChatEvent::Applied {
                    proposal: card.id,
                    changes: card.changes.clone(),
                    message: free_change_notice(),
                    text: free_change_notice(),
                    offers: card.offers.clone(),
                });
            }
        }
    }

    async fn preview(&self, proposal: Id<Proposal>) {
        match self.app.proposal_preview(proposal).await {
            Ok(Some(preview)) => self.tell(ChatEvent::Preview(Box::new(preview))),
            // Decided on in the meantime.
            Ok(None) => {}
            Err(error) => self.fail(FailureKind::Storage, error),
        }
    }

    async fn command(&mut self, command: ChatCommand) {
        match command {
            ChatCommand::CheckStatus => {
                // Claude Code may take its time, and the chat goes on meanwhile.
                let status = self.backend.status();
                let events = self.events.clone();
                tokio::spawn(async move {
                    let status = status.await;
                    let _ = events.send(ChatEvent::connection(&status));
                    let _ = events.send(ChatEvent::Status(status));
                });
            }
            ChatCommand::Preview { proposal } => self.preview(proposal).await,
            ChatCommand::List => self.list().await,
            ChatCommand::Open { conversation } => {
                match self.app.conversation_messages(conversation).await {
                    Ok(messages) => {
                        self.current = Some(conversation);
                        let answering = self
                            .turn
                            .as_ref()
                            .is_some_and(|turn| turn.conversation == conversation);
                        self.tell(ChatEvent::Opened {
                            conversation: self.current,
                            messages,
                            answering,
                        });
                    }
                    Err(error) => self.fail(FailureKind::Storage, error),
                }
            }
            ChatCommand::New => self.begin_anew(),
            ChatCommand::Send { text, at } => self.send(text, at).await,
            ChatCommand::Cancel => {
                if let Some(running) = &self.turn {
                    running.turn.cancel.cancel();
                }
            }
            ChatCommand::Delete { conversation } => self.delete(conversation).await,
            ChatCommand::SignIn => self.sign_in(),
            ChatCommand::SignInCode { code } => {
                if let Some(running) = &self.sign_in {
                    // One code is waited for; a second while it is read is dropped
                    // with the sign-in that follows from the first.
                    let _ = running.code.try_send(code);
                }
            }
            ChatCommand::CancelSignIn => {
                if let Some(running) = &self.sign_in {
                    running.cancel.cancel();
                }
            }
            ChatCommand::Shutdown => {}
        }
    }

    fn sign_in(&mut self) {
        // Asked twice, the one that runs goes on.
        if self.sign_in.is_some() {
            return;
        }
        self.sign_in = self.backend.sign_in();
        if self.sign_in.is_none() {
            self.fail(FailureKind::Service, "There is no account to sign in to.");
        }
    }

    fn sign_in_step(&mut self, step: Option<SignInStep>) {
        match step {
            Some(SignInStep::Page(url)) => self.tell(ChatEvent::SignInPage { url }),
            Some(SignInStep::Ended(status)) => {
                self.sign_in = None;
                // The child is started anew, and takes the new login up.
                self.started = None;
                self.tell(ChatEvent::SignInEnded { cancelled: false });
                self.tell(ChatEvent::connection(&status));
                self.tell(ChatEvent::Status(status));
            }
            Some(SignInStep::Cancelled) | None => {
                self.sign_in = None;
                self.tell(ChatEvent::SignInEnded { cancelled: true });
            }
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
        if self
            .started
            .as_ref()
            .is_some_and(|(id, ..)| *id == conversation)
        {
            self.started = None;
        }
        if self.current == Some(conversation) {
            self.begin_anew();
        }
        self.list().await;
    }

    /// The next message begins a new conversation.
    fn begin_anew(&mut self) {
        self.current = None;
        self.tell(ChatEvent::Opened {
            conversation: None,
            messages: Vec::new(),
            answering: false,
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
            answering: false,
        });
        Ok(conversation)
    }

    /// Tells the backend which conversation follows.
    async fn take_up(&mut self, conversation: Id<Conversation>) -> coach_app_core::Result<()> {
        let settings = self.app.settings().latest();
        let model = settings.get(&COACH_MODEL).unwrap_or_default();
        let effort = settings.get(&COACH_EFFORT).unwrap_or_default();
        let started = (conversation, model.clone(), effort.clone());
        if self.started.as_ref() == Some(&started) {
            return Ok(());
        }
        let conversations = self.app.conversations().await?;
        let session = conversations
            .into_iter()
            .find(|line| line.id == conversation)
            .and_then(|line| line.backend_session);
        let digest = digest(&self.app).await?;
        self.backend.start(Start {
            session,
            digest,
            model,
            effort,
        });
        self.started = Some(started);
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

    async fn send(&mut self, text: String, at: Option<OpenPage>) {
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
        if self.calls.get(&conversation) >= Some(&CALLS_IN_A_CONVERSATION) {
            return self.tell_failure(too_much_in_the_conversation());
        }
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
        // Where he is goes with every message, what is new only when it is.
        let mut told = match &at {
            Some(open) => self.app.shown(open).await,
            None => None,
        }
        .map_or_else(String::new, |shown| context::looking_at(&shown));
        told.extend(self.news(conversation).await);
        let said = if told.is_empty() {
            text
        } else {
            context::with(&told, &text)
        };
        self.turn = Some(Running {
            conversation,
            known: self.proposals_of_the_coach(),
            turn: self.backend.send(said),
            text: String::new(),
            calls: 0,
            over: None,
            is_broken: false,
        });
    }

    /// Where the proposals of this conversation stand, if the coach has not been
    /// told just that: the rider may have answered after the coach stopped
    /// waiting, or taken a change back.
    async fn news(&mut self, conversation: Id<Conversation>) -> Option<String> {
        let messages = self.app.conversation_messages(conversation).await.ok()?;
        let state = self.app.proposals().latest();
        let mut lines: Vec<String> = messages
            .iter()
            .flat_map(|message| &message.proposals)
            .filter_map(|id| state.find(*id))
            .map(standing)
            .collect();
        lines.drain(..lines.len().saturating_sub(NEWS));
        if lines.is_empty() {
            return None;
        }
        let news = format!(
            "Where your proposals of this conversation stand now:\n{}\n",
            lines.join("\n")
        );
        let before = self.told.insert(conversation, news.clone());
        (before.as_ref() != Some(&news)).then_some(news)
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
                // What follows the cap is stopped, not shown.
                if running.over.is_some() {
                    return;
                }
                running.calls += 1;
                let total = self.calls.entry(conversation).or_default();
                *total += 1;
                running.over = if running.calls > CALLS_IN_A_TURN {
                    Some(too_much_in_the_turn())
                } else if *total > CALLS_IN_A_CONVERSATION {
                    Some(too_much_in_the_conversation())
                } else {
                    None
                };
                if running.over.is_some() {
                    running.turn.cancel.cancel();
                }
                running.is_broken = !running.text.is_empty();
                let label = tool_label(&tool, ToolState::Running);
                let done_label = tool_label(&tool, ToolState::Done);
                self.tell(ChatEvent::tool(
                    conversation,
                    &call,
                    &tool,
                    ToolState::Running,
                ));
                self.tell(ChatEvent::ToolStarted {
                    conversation,
                    call,
                    tool,
                    label,
                    done_label,
                });
            }
            TurnEvent::ToolFinished { call, tool, failed } => {
                let state = if failed {
                    ToolState::Failed
                } else {
                    ToolState::Done
                };
                let label = tool_label(&tool, state);
                self.tell(ChatEvent::tool(conversation, &call, &tool, state));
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
                text: message.clone(),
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
        // However the child ended it: it was the app that stopped it.
        let (outcome, usage, failure) = match running.over {
            Some(over) => (TurnOutcome::Failed, None, Some(over)),
            None => (outcome, usage, failure),
        };
        let proposals: Vec<_> = self
            .proposals_of_the_coach()
            .difference(&running.known)
            .copied()
            .collect();
        if !running.text.trim().is_empty() || !proposals.is_empty() {
            let message = Message {
                conversation,
                speaker: Speaker::Coach,
                // Claude Code tells the coach the account's address: none is kept.
                text: coach_mcp::without_addresses(&running.text),
                proposals,
            };
            self.keep(conversation, message).await;
        }
        if let Some(failure) = failure {
            let message = Message {
                conversation,
                speaker: Speaker::App,
                text: coach_mcp::without_addresses(&failure.message),
                proposals: Vec::new(),
            };
            self.keep(conversation, message).await;
            self.tell_failure(failure);
            // Whatever failed, the next message starts the backend afresh.
            self.started = None;
            self.told.remove(&conversation);
        }
        self.tell(ChatEvent::TurnEnded {
            conversation,
            outcome,
            usage,
        });
    }
}
