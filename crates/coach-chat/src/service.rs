//! The chat as the interface drives it: commands in, events out, conversations
//! kept in the app's store.

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::atomic::Ordering;
use std::time::Duration;

use coach_app_core::coach::{ConversationLine, MessageLine, ProposalPreview, free_change_notice};
use coach_app_core::look::look_text;
use coach_app_core::offer::Offer;
use coach_app_core::open_page::OpenPage;
use coach_app_core::proposals::{ProposalCard, ProposalsState};
use coach_app_core::ride::RideStage;
use coach_app_core::system::CoachState;
use coach_app_core::view::format::day;
use coach_app_core::{App, Reply};
use coach_core::model::settings::{COACH_EFFORT, COACH_LOOKS_AT_RIDES, COACH_MODEL};
use coach_core::model::{
    Conversation, Id, LookState, Message, Proposal, ProposalStatus, Ride, Source, Speaker,
};
use coach_mcp::{Standing, ToolState, tool_label, tool_seen};
use serde::{Deserialize, Serialize};
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, JoinSet};
use tokio::time::Instant;

mod offered;

use crate::backend::Remedy;
use crate::backend::{
    ChatBackend, Failure, FailureKind, Said, SignIn, SignInStep, Start, Status, Turn, TurnEvent,
    Usage,
};
use crate::context::{self, quoted};
use crate::digest::digest;
use crate::providers::{Desk, ProviderCards};
use coach_mcp::Endpoint;
use offered::{Offered, Then};

/// How long a look that the rider has broken off waits after his last word, so that it is
/// not begun and broken off again while he talks.
const QUIET: Duration = Duration::from_secs(60);
/// How long the chat takes to end at the most: the host gives it five seconds.
const CLOSING: Duration = Duration::from_secs(4);

/// What the conversation of a look begins with: the app's words, not the rider's.
const LOOKED_AFTER: &str = "Your coach was asked to look at this ride after you finished it.";

/// Longest title of a conversation, in characters: the start of its first message.
const TITLE: usize = 60;

/// Most tool calls in one answer. The chats of the first trials needed 2 at most;
/// a plan with each of its workouts checked needs about 30.
const CALLS_IN_A_TURN: u32 = 50;
/// Most in one conversation, as long as the app runs. The trials needed 4.
const CALLS_IN_A_CONVERSATION: u32 = 300;

fn too_much_in_the_turn() -> Failure {
    let message = "The coach did too much for one answer and was stopped. Ask for less.".to_owned();
    Failure::new(FailureKind::TooMuch, message)
}

fn too_much_in_the_conversation() -> Failure {
    let message = "This conversation is at its limit. Start a new one.".to_owned();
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

/// What the coach is doing while he answers, for one line under the conversation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Working {
    /// "Starting", "Thinking", "Reading your calendar", "Waiting for your answer"; empty
    /// while he writes.
    pub text: String,
    /// Whether it is the rider who is waited for.
    pub waits: bool,
}

/// Something the rider may want to ask, to be sent as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Suggestion {
    /// The words, on the chip and in the message.
    pub text: String,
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
        /// It was opened with "Ask about this ride": the conversation is the rider's now.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        asked: bool,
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
    /// The rider answers a proposal in words: it is declined with them. If nobody waits for
    /// the answer, the words are sent as his message in the conversation the proposal was
    /// made in. Told back by [`ChatEvent::Answered`].
    Answer {
        /// Which.
        proposal: Id<Proposal>,
        /// What he says; none declines and sends nothing.
        words: String,
        /// The same as [`Send`](Self::Send)'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<OpenPage>,
    },
    /// The drawer was opened to ask about this: the next message is told of it, whatever
    /// page is open by then.
    AskAbout {
        /// The ride or plan, as a page.
        subject: OpenPage,
    },
    /// Stop the answer that is under way in the conversation shown.
    Cancel,
    /// The page that is beside the coach's pane: told when the pane opens and when the
    /// page changes with it open, and none when it closes.
    Looking {
        /// The same as [`Send`](Self::Send)'s.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at: Option<OpenPage>,
    },
    /// Have a ride looked at after all, whose look was not made.
    LookAgain {
        /// Which.
        ride: Id<Ride>,
    },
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
    /// Sign out of the account the app keeps for the coach shown. An answer under way is
    /// stopped first.
    SignOut,
    /// Give the sign-in up.
    CancelSignIn,
    /// Tell the providers' cards, and look how the chosen one stands.
    ListProviders,
    /// Choose a provider. It answers once it is ready; until then the one before does.
    SelectProvider {
        /// Its id, as its card has it.
        id: String,
    },
    /// Install a provider's program. Nothing happens while an installation runs.
    Install {
        /// Its id.
        id: String,
    },
    /// Give the installation up.
    CancelInstall,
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
        /// The version of the coach's program; none if it is not there.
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
        /// What the coach is doing in it; none unless he is answering.
        working: Option<Working>,
    },
    /// What became of an [`ChatCommand::Answer`].
    Answered {
        /// Which.
        proposal: Id<Proposal>,
        /// Whether it was declined: if not, his words are to be kept for another try.
        taken: bool,
        /// Where his words were sent; none if they were not sent as a message.
        conversation: Option<Id<Conversation>>,
    },
    /// What the coach is doing in a conversation; none when his turn is over.
    Working {
        /// In which conversation.
        conversation: Id<Conversation>,
        /// What.
        working: Option<Working>,
    },
    /// What the rider may ask, with the pane open on a conversation that is empty: at most
    /// three, or none. Told when it changes and after each `looking`.
    Suggestions(Vec<Suggestion>),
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
    /// The sign-in is over. Unless it was given up, a `status` follows that says
    /// how things stand.
    SignInEnded {
        /// Whether he gave it up.
        cancelled: bool,
    },
    /// The providers there are, each with its card, and which is chosen: told after
    /// `list_providers`, and from then on whenever one reads otherwise.
    Providers(ProviderCards),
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
                let state = failure.kind.lasting_state().unwrap_or(CoachState::Failed);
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
    spawn(app, Begin::With(backend))
}

/// The same with providers to choose from, whose backends are given the app's tools at
/// `server`. What is known of them is in `desk`, which outlives the chat.
#[must_use]
pub fn start_with(
    app: App,
    desk: &Desk,
    server: Endpoint,
) -> (Chat, mpsc::UnboundedReceiver<ChatEvent>) {
    spawn(app, Begin::Offered(desk.clone(), server))
}

/// What answers in a chat that starts.
enum Begin {
    With(Box<dyn ChatBackend>),
    Offered(Desk, Endpoint),
}

fn spawn(app: App, begin: Begin) -> (Chat, mpsc::UnboundedReceiver<ChatEvent>) {
    let (commands, taken) = mpsc::unbounded_channel();
    let (events, told) = mpsc::unbounded_channel();
    let task = tokio::spawn(async move {
        let (backend, offered) = match begin {
            Begin::With(backend) => (backend, None),
            Begin::Offered(desk, server) => {
                let mut chosen = app.coach_provider().await.unwrap_or_default();
                // A coach that this app does not have: the store is told which it is.
                let known = desk.or_first(&chosen);
                if known != chosen && !known.is_empty() {
                    chosen = known;
                    if let Err(error) = app.choose_coach_provider(chosen.clone()).await {
                        tracing::warn!(%error, "the coach was not noted");
                    }
                }
                let in_use = app.coach_in_use().await.unwrap_or_default();
                let (offered, backend) = Offered::begin(desk, server, &chosen, &in_use);
                (backend, Some(offered))
            }
        };
        let service = Service {
            app,
            backend,
            offered,
            switching: None,
            events,
            current: None,
            started: None,
            turn: None,
            sign_in: None,
            is_signing_out: false,
            signing_in: String::new(),
            calls: BTreeMap::new(),
            seen: BTreeSet::new(),
            told: BTreeMap::new(),
            unsent: BTreeMap::new(),
            tasks: JoinSet::new(),
            looking: BTreeMap::new(),
            held: Vec::new(),
            noted: BTreeSet::new(),
            ready: None,
            at: None,
            suggested: Vec::new(),
            is_suggestion_due: false,
            looks: Looks::default(),
            pinned: None,
            is_closing: false,
        };
        service.run(taken).await;
    });
    (Chat { commands, task }, told)
}

/// What a status was asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Purpose {
    /// The interface asked: it is told.
    Rider,
    /// The pane has opened: a child is started if the coach can be talked to.
    Pane,
    /// A ride is to be looked at.
    Look,
    /// The card of a provider is drawn.
    Card,
}

/// What a task that ran beside the chat's loop has come to.
enum Done {
    /// A backend said how it stands.
    Status(Purpose, String, Option<PathBuf>, Status),
    /// A backend was to sign out, and says how it stands.
    SignedOut(String, Option<PathBuf>, Status),
    /// A provider's program was looked for.
    Looked(String),
}

/// A ride that is to be looked at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Wanted {
    ride: Id<Ride>,
    /// The rider asked for it: it is made however old the ride is.
    asked: bool,
}

/// The rides that wait to be looked at.
#[derive(Default)]
struct Looks {
    /// The one that is next; a later one takes its place.
    waiting: Option<Wanted>,
    /// The one for which it is being asked whether the coach can be talked to.
    checking: Option<Wanted>,
    /// Not before then, after the rider has broken one off.
    not_before: Option<Instant>,
    /// One that was not made for want of a coach to ask: it is next once there is one.
    missed: Option<Wanted>,
    /// The last whose message found no coach. It is held for one only once, so that a coach
    /// that says it is ready and then is not is not asked over and over.
    found_none: Option<Id<Ride>>,
}

/// What a turn is about, if it is a look at a ride.
struct Look {
    ride: Id<Ride>,
    asked: bool,
    ending: LookEnding,
}

/// Why a look is being stopped, if it is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum LookEnding {
    /// Nobody stops it.
    Goes,
    /// Something else comes first: it is made again later.
    Waits,
    /// It is not to be made: the ride has none from now on.
    GivenUp {
        /// Its conversation stays, though nothing was said in it.
        keeps_conversation: bool,
    },
}

/// The turn that runs.
struct Running {
    conversation: Id<Conversation>,
    turn: Turn,
    /// The answer so far.
    text: String,
    /// The same, cut where tools were called.
    parts: Vec<String>,
    /// The tools it has called.
    calls: u32,
    /// Those that have not returned, by call.
    open: Vec<(String, String)>,
    /// What it has looked at, each once, in order.
    looked: Vec<&'static str>,
    /// Why the app stops it, once it does.
    over: Option<Failure>,
    /// A tool came after some text: what follows is a new paragraph.
    is_broken: bool,
    /// The proposals there were when it began.
    known: BTreeSet<Id<Proposal>>,
    /// It has called a tool that proposes, and that did not fail.
    has_proposed: bool,
    /// Proposals whose answer in words it is given: noted once it has had them.
    telling: Vec<Id<Proposal>>,
    /// The rider's words of it, as a later message tells them if this one never gets there.
    written: Option<String>,
    /// Something has been heard of it.
    is_heard: bool,
    /// What was last told of what it does.
    working: Option<Working>,
    /// The account of the rider it was given or has had, to be noted if it is answered.
    digest: String,
    look: Option<Look>,
}

struct Service {
    app: App,
    /// What answers.
    backend: Box<dyn ChatBackend>,
    /// The providers it was started with, if with any.
    offered: Option<Offered>,
    /// What the store is being told of the coach in use.
    switching: Option<Reply<()>>,
    events: mpsc::UnboundedSender<ChatEvent>,
    /// The conversation the next message goes to; none begins one.
    current: Option<Id<Conversation>>,
    /// The conversation the backend was last started for, the model and the effort.
    started: Option<(Id<Conversation>, String, String)>,
    turn: Option<Running>,
    sign_in: Option<SignIn>,
    /// Whether an account is being forgotten: until it is, nothing is asked of a coach.
    is_signing_out: bool,
    /// The provider it is for.
    signing_in: String,
    /// The tool calls of each conversation.
    calls: BTreeMap<Id<Conversation>, u32>,
    /// The proposals that have been looked at.
    seen: BTreeSet<Id<Proposal>>,
    /// What the coach was last told of the proposals of each conversation.
    told: BTreeMap<Id<Conversation>, String>,
    /// What the rider wrote in each conversation and stopped before it reached the coach.
    unsent: BTreeMap<Id<Conversation>, Vec<String>>,
    /// What runs beside the loop: whatever may take its time, so that the loop never
    /// waits for a program.
    tasks: JoinSet<Done>,
    /// The providers whose program is being looked for, with what follows from each look.
    looking: BTreeMap<String, Vec<Then>>,
    /// What was asked before there was a backend to ask it of.
    held: Vec<ChatCommand>,
    /// What the rider has been told of what the coach does not offer him.
    noted: BTreeSet<String>,
    /// Whether the coach could be talked to when last looked.
    ready: Option<bool>,
    /// The page beside the pane; none while it is closed.
    at: Option<OpenPage>,
    /// The suggestions last told.
    suggested: Vec<Suggestion>,
    is_suggestion_due: bool,
    looks: Looks,
    /// What the next message is about, if the drawer was opened to ask about it.
    pinned: Option<OpenPage>,
    is_closing: bool,
}

async fn next_step(sign_in: &mut Option<SignIn>) -> Option<SignInStep> {
    match sign_in {
        Some(running) => running.steps.recv().await,
        None => std::future::pending().await,
    }
}

async fn next_change(
    changes: &mut Option<watch::Receiver<u64>>,
) -> Result<(), watch::error::RecvError> {
    match changes {
        Some(changes) => changes.changed().await,
        None => std::future::pending().await,
    }
}

async fn next_event(turn: &mut Option<Running>) -> Option<TurnEvent> {
    match turn {
        Some(running) => running.turn.events.recv().await,
        None => std::future::pending().await,
    }
}

fn is_proposing(tool: &str) -> bool {
    matches!(tool, "propose" | "propose_plan")
}

impl Running {
    /// Whether it has proposed, or is about to.
    fn may_have_proposed(&self) -> bool {
        self.has_proposed || self.open.iter().any(|(_, tool)| is_proposing(tool))
    }
}

async fn until(moment: Option<Instant>) {
    match moment {
        Some(moment) => tokio::time::sleep_until(moment).await,
        None => std::future::pending().await,
    }
}

/// What the coach looked at for an answer, in one sentence.
fn looked_at(seen: &[&str]) -> Option<String> {
    let what = match seen {
        [] => return None,
        [one] => (*one).to_owned(),
        [one, two] => format!("{one} and {two}"),
        [one, two, three] => format!("{one}, {two} and {three}"),
        [one, two, ..] => format!("{one}, {two} and more"),
    };
    Some(format!("Looked at {what}"))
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
        let mut plans = self.app.plan();
        let mut ride = self.app.ride();
        self.first_look();
        // Before the question, so that a ride saved meanwhile is not missed.
        // Seen without asking anything: that the coach is not there at all.
        if let Some(failure) = self.backend.missing() {
            self.tell(ChatEvent::connection(&Status::Unavailable(failure)));
        }
        let mut saved = self.app.rides_to_look_at();
        saved.mark_unchanged();
        let mut deleted = self.app.rides_deleted();
        deleted.mark_unchanged();
        let mut settings = self.app.settings();
        let mut is_looking = settings
            .latest()
            .get(&COACH_LOOKS_AT_RIDES)
            .unwrap_or(false);
        if let Ok(left) = self.app.ride_left_to_look_at().await {
            for conversation in left.given_up {
                self.forget_unsaid(conversation).await;
            }
            if let Some(ride) = left.ride {
                self.queue_look(Wanted { ride, asked: false }).await;
            }
        }
        let mut has_settings = true;
        let mut is_deleting = true;
        let desk = self.offered.as_ref().map(|offered| offered.desk.clone());
        let mut cards = desk.as_ref().map(Desk::subscribe);
        let mut is_watching = true;
        let mut has_plans = true;
        let mut has_rides = true;
        let mut is_saving = true;
        // A chat started again tells a client that had asked before.
        self.settle().await;
        loop {
            self.take_up_the_missed_look();
            self.start_look();
            if std::mem::take(&mut self.is_suggestion_due) {
                self.suggest(false).await;
            }
            let rested = self.looks.waiting.and(self.looks.not_before);
            tokio::select! {
                command = commands.recv() => match command {
                    Some(ChatCommand::Shutdown) | None => break,
                    Some(command) => {
                        self.command(command).await;
                        self.settle().await;
                    }
                },
                event = next_event(&mut self.turn) => {
                    self.turn_event(event).await;
                    if self.turn.is_none() {
                        self.settle().await;
                    }
                }
                step = next_step(&mut self.sign_in) => {
                    self.sign_in_step(step).await;
                    self.settle().await;
                }
                Some(done) = self.tasks.join_next(), if !self.tasks.is_empty() => {
                    match done {
                        Ok(Done::Status(purpose, id, program, status)) => {
                            self.status_came(purpose, id, program, status).await;
                        }
                        Ok(Done::Looked(id)) => self.looked(&id).await,
                        Ok(Done::SignedOut(id, program, status)) => {
                            self.signed_out(id, program, status).await;
                        }
                        // Only by a defect.
                        Err(error) => tracing::warn!(%error, "a task of the chat's failed"),
                    }
                    self.settle().await;
                }
                changed = next_change(&mut cards) => match changed {
                    Ok(()) => self.settle().await,
                    Err(_) => cards = None,
                },
                state = proposals.changed(), if is_watching => match state {
                    Some(state) => self.proposals_changed(&state).await,
                    None => is_watching = false,
                },
                state = plans.changed(), if has_plans => match state {
                    Some(_) => self.is_suggestion_due = true,
                    None => has_plans = false,
                },
                stage = ride.changed(), if has_rides => match stage {
                    Some(stage) => self.ride_moved(&stage).await,
                    None => has_rides = false,
                },
                changed = saved.changed(), if is_saving => match changed {
                    Ok(()) => {
                        let id = *saved.borrow_and_update();
                        if let Some(ride) = id {
                            self.queue_look(Wanted { ride, asked: false }).await;
                        }
                    }
                    Err(_) => is_saving = false,
                },
                changed = deleted.changed(), if is_deleting => match changed {
                    Ok(()) => self.ride_was_deleted().await,
                    Err(_) => is_deleting = false,
                },
                state = settings.changed(), if has_settings => match state {
                    Some(state) => {
                        // The model and the effort are on the cards.
                        self.settle().await;
                        let wanted = state.get(&COACH_LOOKS_AT_RIDES).unwrap_or(false);
                        if std::mem::replace(&mut is_looking, wanted) && !wanted {
                            self.looking_was_switched_off().await;
                        }
                    }
                    None => has_settings = false,
                },
                () = until(rested) => self.looks.not_before = None,
            }
        }
        self.is_closing = true;
        if let Some(running) = &self.sign_in {
            running.cancel.cancel();
            if let Some(desk) = &desk {
                desk.set_signing_in(None);
            }
        }
        // With what they run: a program that hangs is ended with its group.
        self.tasks.shutdown().await;
        // An agent that will not end does not hold the host past its limit: what is still
        // there goes with the program.
        let ending = async {
            self.stop_turn().await;
            self.backend.shutdown().await;
            self.end_shown().await;
        };
        if tokio::time::timeout(CLOSING, ending).await.is_err() {
            tracing::warn!("the coach did not end in time");
        }
        self.app.set_coach_unattended(false);
    }

    fn tell(&self, event: ChatEvent) {
        // Nobody listens any more: the conversation is kept all the same.
        let _ = self.events.send(event);
    }

    fn fail(&self, kind: FailureKind, message: impl ToString) {
        self.tell_failure(Failure::new(kind, message.to_string()));
    }

    fn tell_failure(&self, failure: Failure) {
        // What it says of the account stands on the card as well.
        if failure.kind.lasting_state().is_some()
            && let Some(offered) = &self.offered
        {
            let status = Status::Unavailable(failure.clone());
            offered.desk.said(&self.answering_id(), &status);
        }
        self.tell(ChatEvent::trouble(&failure, |at| self.app.moment_text(at)));
        self.tell(ChatEvent::Failed(failure));
    }

    /// Says what is new among the proposals of the coach.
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
        self.tell_working();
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
        if self.is_starting() || self.is_signing_out {
            match command {
                ChatCommand::Send { .. }
                | ChatCommand::Answer { .. }
                | ChatCommand::SignIn
                | ChatCommand::CheckStatus => return self.held.push(command),
                // What he has sent is taken and stopped: it cannot be stopped unseen.
                ChatCommand::Cancel => {
                    for held in std::mem::take(&mut self.held) {
                        if matches!(held, ChatCommand::Send { .. } | ChatCommand::Answer { .. }) {
                            self.carry_out(held).await;
                            self.cancel();
                        } else {
                            self.held.push(held);
                        }
                    }
                    return;
                }
                _ => {}
            }
        }
        self.carry_out(command).await;
    }

    async fn carry_out(&mut self, command: ChatCommand) {
        match command {
            ChatCommand::CheckStatus => {
                let id = self.shown_id();
                // One that was installed meanwhile is asked with its own backend.
                if let Some(offered) = &self.offered {
                    offered.desk.forget_failure(&id);
                    self.look_for(&id, Then::CheckStatus);
                } else {
                    self.ask_status(Purpose::Rider, &id);
                }
            }
            ChatCommand::ListProviders => self.list_providers().await,
            ChatCommand::SelectProvider { id } => self.select(id).await,
            ChatCommand::Install { id } => {
                if let Some(offered) = &self.offered {
                    offered.desk.set_listed();
                    offered.desk.install(&id);
                }
            }
            ChatCommand::CancelInstall => {
                if let Some(offered) = &self.offered {
                    offered.desk.cancel_install();
                }
            }
            ChatCommand::Preview { proposal } => self.preview(proposal).await,
            ChatCommand::List => self.list().await,
            ChatCommand::Open {
                conversation,
                asked,
            } => {
                if asked && let Err(error) = self.app.take_up_conversation(conversation).await {
                    self.fail(FailureKind::Storage, error);
                }
                self.open(conversation).await;
            }
            ChatCommand::New => {
                self.begin_anew();
                self.prewarm().await;
            }
            ChatCommand::Send { text, at } => self.send(text, at, None).await,
            ChatCommand::Answer {
                proposal,
                words,
                at,
            } => self.answer(proposal, words, at).await,
            ChatCommand::AskAbout { subject } => {
                self.pinned = Some(subject);
                self.suggest(true).await;
            }
            ChatCommand::Cancel => self.cancel(),
            ChatCommand::Delete { conversation } => self.delete(conversation).await,
            ChatCommand::Looking { at } => self.looking(at).await,
            ChatCommand::LookAgain { ride } => self.look_again(ride).await,
            ChatCommand::SignIn => self.sign_in(),
            ChatCommand::SignOut => self.sign_out().await,
            ChatCommand::CancelSignIn => {
                if let Some(running) = &self.sign_in {
                    running.cancel.cancel();
                }
            }
            ChatCommand::Shutdown => {}
        }
    }

    /// Has the backend of this provider say how it stands; it may take its time, and the chat
    /// goes on meanwhile. False if it has none, and nothing will be said: the rider has chosen
    /// another since.
    fn ask_status(&mut self, purpose: Purpose, id: &str) -> bool {
        let Some(backend) = self.backend_of(id) else {
            return false;
        };
        let status = backend.status();
        let (id, program) = (id.to_owned(), self.program_asked(id));
        self.tasks
            .spawn(async move { Done::Status(purpose, id, program, status.await) });
        true
    }

    /// The same of the coach that answers, for something that is to begin with him.
    fn ask_the_coach(&mut self, purpose: Purpose) {
        self.hand_over();
        self.ask_status(purpose, &self.answering_id());
    }

    /// What a program says of itself is told of that program alone: this is where every
    /// status comes, and `program` is whose it is.
    async fn status_came(
        &mut self,
        purpose: Purpose,
        id: String,
        program: Option<PathBuf>,
        status: Status,
    ) {
        if !self.is_of_the_coach(&id, program.as_deref()) {
            // The one in its place is asked.
            self.left_unsaid(&id);
            if purpose == Purpose::Card {
                self.ask_card(&id);
            } else {
                self.ask_status(purpose, &id);
            }
            return;
        }
        self.noted(&id, &status);
        // Of one that does not answer, or no longer, only its card is told.
        if id != self.answering_id() {
            // The one that has taken over since was ready, and makes the look.
            if purpose == Purpose::Look {
                self.look_may_begin().await;
            }
            return;
        }
        self.ready = Some(matches!(status, Status::Ready { .. }));
        self.is_suggestion_due = true;
        match purpose {
            Purpose::Rider => {
                self.tell(ChatEvent::connection(&status));
                self.tell(ChatEvent::Status(status));
                self.prewarm().await;
            }
            Purpose::Pane => self.prewarm().await,
            Purpose::Card => {
                self.tell(ChatEvent::connection(&status));
                self.prewarm().await;
            }
            Purpose::Look => {
                // Why a look cannot be made is said with the ride.
                if matches!(status, Status::Unavailable(_)) {
                    self.tell(ChatEvent::connection(&status));
                }
                self.look_may_begin().await;
            }
        }
    }

    fn sign_in(&mut self) {
        // Asked twice, the one that runs goes on.
        if self.sign_in.is_some() {
            return;
        }
        let id = self.shown_id();
        self.sign_in = self.shown_backend().sign_in();
        if self.sign_in.is_none() {
            self.fail(FailureKind::Service, "There is no account to sign in to.");
        } else {
            if let Some(offered) = &self.offered {
                offered.desk.set_signing_in(Some(id.clone()));
            }
            self.signing_in = id;
        }
    }

    /// Stops what the coach shown is doing, ends it, and has its account forgotten. What is
    /// sent meanwhile waits.
    async fn sign_out(&mut self) {
        if self.sign_in.is_some() || self.is_signing_out {
            return;
        }
        let id = self.shown_id();
        if id == self.answering_id() {
            // A look is made again later, and then says that nobody is signed in.
            self.stop_look(LookEnding::Waits).await;
            self.stop_turn().await;
            self.backend.shutdown().await;
            self.started = None;
        }
        let backend = self.shown_backend();
        backend.shutdown().await;
        match backend.sign_out() {
            Some(signed_out) => {
                self.is_signing_out = true;
                let program = self.program_asked(&id);
                self.tasks
                    .spawn(async move { Done::SignedOut(id, program, signed_out.await) });
            }
            None => self.fail(FailureKind::Service, "There is no account to sign out of."),
        }
    }

    /// The account has been asked to be forgotten: how it stands now, and what waited.
    async fn signed_out(&mut self, id: String, program: Option<PathBuf>, status: Status) {
        self.is_signing_out = false;
        let is_still_in = matches!(status, Status::Ready { .. });
        self.status_came(Purpose::Rider, id, program, status).await;
        if is_still_in {
            self.fail(FailureKind::Service, "Signing out did not work. Try again.");
        }
        for command in std::mem::take(&mut self.held) {
            self.carry_out(command).await;
        }
    }

    async fn sign_in_step(&mut self, step: Option<SignInStep>) {
        match step {
            Some(SignInStep::Ended(status)) => {
                self.sign_in = None;
                // The child is started anew, and takes the new login up.
                self.started = None;
                self.tell(ChatEvent::SignInEnded { cancelled: false });
                let id = std::mem::take(&mut self.signing_in);
                // Noted before the sign-in is over for the card, which would ask again.
                let program = self.program_asked(&id);
                self.noted(&id, &status);
                self.signed_in_ended();
                self.status_came(Purpose::Rider, id, program, status).await;
            }
            Some(SignInStep::Cancelled) | None => {
                self.sign_in = None;
                self.signed_in_ended();
                self.tell(ChatEvent::SignInEnded { cancelled: true });
            }
        }
    }

    fn signed_in_ended(&mut self) {
        if let Some(offered) = &self.offered {
            offered.desk.set_signing_in(None);
        }
    }

    async fn list(&self) {
        match self.app.conversations().await {
            Ok(conversations) => self.tell(ChatEvent::Conversations(conversations)),
            Err(error) => self.fail(FailureKind::Storage, error),
        }
    }

    async fn open(&mut self, conversation: Id<Conversation>) {
        match self.app.conversation_messages(conversation).await {
            Ok(messages) => {
                if self.current != Some(conversation) {
                    self.pinned = None;
                }
                self.current = Some(conversation);
                let running = self.turn.as_ref();
                let running = running.filter(|turn| turn.conversation == conversation);
                let answering = running.is_some();
                let working = running.and_then(|turn| turn.working.clone());
                self.tell(ChatEvent::Opened {
                    conversation: self.current,
                    messages,
                    answering,
                    working,
                });
                self.is_suggestion_due = true;
                self.prewarm().await;
            }
            Err(error) => self.fail(FailureKind::Storage, error),
        }
    }

    fn cancel(&mut self) {
        let Some(running) = &self.turn else {
            return;
        };
        // A look that goes on beside what the rider reads is not what he stops.
        if running.look.is_none() || self.current == Some(running.conversation) {
            running.turn.cancel.cancel();
        }
    }

    /// Cancels the turn that runs, if one does, and waits for its end.
    async fn stop_turn(&mut self) {
        if let Some(running) = &self.turn {
            running.turn.cancel.cancel();
        }
        while self.turn.is_some() {
            let event = next_event(&mut self.turn).await;
            Box::pin(self.turn_event(event)).await;
        }
    }

    /// Ends a look that runs for this reason; another turn is left alone.
    async fn stop_look(&mut self, ending: LookEnding) {
        if let Some(look) = self.turn.as_mut().and_then(|turn| turn.look.as_mut()) {
            look.ending = ending;
            self.stop_turn().await;
        }
    }

    async fn delete(&mut self, conversation: Id<Conversation>) {
        let running = self.turn.as_ref();
        if running.is_some_and(|turn| turn.conversation == conversation && turn.look.is_none()) {
            self.fail(FailureKind::Busy, "The coach is still answering in it.");
            return;
        }
        self.give_up_the_look_of(conversation).await;
        // It may have gone with the look.
        let session = self.app.backend_session(conversation).await;
        let session = session.ok().flatten();
        let there = self.app.conversations().await;
        let is_there = there.map_or(true, |all| all.iter().any(|line| line.id == conversation));
        if is_there && let Err(error) = self.app.delete_conversation(conversation).await {
            self.fail(FailureKind::Storage, error);
            return;
        }
        // Where the look has taken the conversation with it, it had no session yet.
        if let Some((coach, session)) = session {
            self.delete_session(&coach, &session);
        }
        self.unsent.remove(&conversation);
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

    /// A conversation is being deleted: a look that waits or runs for it is given up, and
    /// one that failed is left to the rider.
    async fn give_up_the_look_of(&mut self, conversation: Id<Conversation>) {
        let Ok(all) = self.app.conversations().await else {
            return;
        };
        let line = all.iter().find(|line| line.id == conversation);
        let Some(ride) = line.and_then(|line| line.ride) else {
            return;
        };
        let Ok(Some(found)) = self.app.ride_to_look_at(ride).await else {
            return;
        };
        if found.conversation != Some(conversation) {
            return;
        }
        if found.is_pending {
            self.give_up(ride, true).await;
        } else if let Err(error) = self.app.leave_the_look_to_the_rider(ride).await {
            self.fail(FailureKind::Storage, error);
        }
    }

    /// The look at a ride is not made, whether it waits or runs.
    async fn give_up(&mut self, ride: Id<Ride>, keeps_conversation: bool) {
        self.looks.waiting = self.looks.waiting.filter(|wanted| wanted.ride != ride);
        self.looks.checking = self.looks.checking.filter(|wanted| wanted.ride != ride);
        let running = self.turn.as_ref().and_then(|turn| turn.look.as_ref());
        if running.is_some_and(|look| look.ride == ride) {
            self.stop_look(LookEnding::GivenUp { keeps_conversation })
                .await;
        } else if let Err(error) = self.app.set_ride_look(ride, None).await {
            self.fail(FailureKind::Storage, error);
        }
    }

    /// Looks for rides that are gone give up; their conversations stay.
    async fn ride_was_deleted(&mut self) {
        let running = self.turn.as_ref().and_then(|turn| turn.look.as_ref());
        let rides = [
            running.map(|look| look.ride),
            self.looks.waiting.map(|wanted| wanted.ride),
            self.looks.checking.map(|wanted| wanted.ride),
        ];
        for ride in rides.into_iter().flatten() {
            if matches!(self.app.ride_to_look_at(ride).await, Ok(None)) {
                self.give_up(ride, true).await;
            }
        }
    }

    /// Off means off: what runs is stopped, and what waits is not made.
    async fn looking_was_switched_off(&mut self) {
        self.looks = Looks::default();
        self.stop_look(LookEnding::GivenUp {
            keeps_conversation: false,
        })
        .await;
        match self.app.drop_pending_looks().await {
            Ok(conversations) => {
                for conversation in conversations {
                    self.forget_unsaid(conversation).await;
                }
            }
            Err(error) => self.fail(FailureKind::Storage, error),
        }
    }

    /// The next message begins a new conversation.
    fn begin_anew(&mut self) {
        self.current = None;
        self.pinned = None;
        self.tell(ChatEvent::Opened {
            conversation: None,
            messages: Vec::new(),
            answering: false,
            working: None,
        });
        self.is_suggestion_due = true;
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
            working: None,
        });
        Ok(conversation)
    }

    fn chosen(&self) -> (String, String) {
        let settings = self.app.settings().latest();
        let model = settings.get(&COACH_MODEL).unwrap_or_default();
        // Only what he has chosen himself: the usual effort is the backend's own.
        let has_said = settings
            .items
            .iter()
            .any(|item| item.key == COACH_EFFORT.spec.key && item.is_set);
        let effort = settings.get(&COACH_EFFORT).filter(|_| has_said);
        (model, effort.unwrap_or_default())
    }

    /// Tells the backend which conversation follows; none is a new one. Whatever begins passes
    /// here, so here the chosen coach takes over: nothing begins with the one before.
    async fn take_up(
        &mut self,
        conversation: Option<Id<Conversation>>,
    ) -> coach_app_core::Result<()> {
        self.hand_over();
        self.switched().await;
        let (model, effort) = self.chosen();
        let Some(conversation) = conversation else {
            self.started = None;
            self.backend.start(Start {
                session: None,
                model,
                effort,
            });
            return Ok(());
        };
        let started = (conversation, model.clone(), effort.clone());
        if self.started.as_ref() == Some(&started) {
            return Ok(());
        }
        // Only a session of its own: another is told the conversation from the store.
        let coach = self.answering_id();
        let found = self.app.backend_session(conversation).await?;
        let session = found.filter(|(owner, _)| *owner == coach);
        self.backend.start(Start {
            session: session.map(|(_, session)| session),
            model,
            effort,
        });
        self.started = Some(started);
        Ok(())
    }

    /// Has the child of the conversation shown started, so that the first answer comes
    /// sooner: only with the pane open, to a coach that can be talked to, with nothing
    /// under way. Nothing is said to it.
    async fn prewarm(&mut self) {
        if self.at.is_none() || self.ready != Some(true) || self.turn.is_some() {
            return;
        }
        if self.is_signing_out {
            return;
        }
        if self.app.ride().latest().is_active() {
            return;
        }
        // What is wrong is said when he sends.
        if self.take_up(self.current).await.is_ok() {
            self.backend.prepare();
        }
    }

    async fn looking(&mut self, at: Option<OpenPage>) {
        let was_closed = self.at.is_none();
        self.at = at;
        if self.at.is_none() {
            self.pinned = None;
            return;
        }
        if was_closed && self.ready != Some(true) && !self.is_starting() {
            self.ask_the_coach(Purpose::Pane);
        }
        self.suggest(true).await;
        self.prewarm().await;
    }

    /// Tells what the rider may ask, if the pane is open and that is another than was
    /// told, or he has just looked.
    async fn suggest(&mut self, is_asked: bool) {
        let Some(at) = self.pinned.clone().or_else(|| self.at.clone()) else {
            return;
        };
        if self.at.is_none() {
            return;
        }
        let answering = self
            .turn
            .as_ref()
            .is_some_and(|turn| turn.look.is_none() || Some(turn.conversation) == self.current);
        let is_empty = match self.current {
            Some(conversation) => {
                let messages = self.app.conversation_messages(conversation).await;
                messages.is_ok_and(|messages| messages.is_empty())
            }
            None => true,
        };
        let suggestions = if self.ready == Some(true) && !answering && is_empty {
            let texts = self.app.suggestions(&at).await;
            texts.into_iter().map(|text| Suggestion { text }).collect()
        } else {
            Vec::new()
        };
        if is_asked || suggestions != self.suggested {
            self.suggested = suggestions.clone();
            self.tell(ChatEvent::Suggestions(suggestions));
        }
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

    /// Whether the coach waits, in this turn of the rider's, for the answer to this.
    fn is_waited_for(&self, proposal: Id<Proposal>) -> bool {
        self.turn.as_ref().is_some_and(|turn| {
            turn.look.is_none()
                && !turn.known.contains(&proposal)
                && turn.open.iter().any(|(_, tool)| is_proposing(tool))
        })
    }

    /// The conversation a proposal was made in, also one whose answer is still under way.
    async fn made_in(&self, proposal: Id<Proposal>) -> Option<Id<Conversation>> {
        if let Some(turn) = &self.turn
            && turn.may_have_proposed()
            && !turn.known.contains(&proposal)
            && self.proposals_of_the_coach().contains(&proposal)
        {
            return Some(turn.conversation);
        }
        self.app
            .conversation_of_proposal(proposal)
            .await
            .ok()
            .flatten()
    }

    async fn answer(&mut self, proposal: Id<Proposal>, words: String, at: Option<OpenPage>) {
        let words = words.trim().to_owned();
        let not_taken = ChatEvent::Answered {
            proposal,
            taken: false,
            conversation: None,
        };
        let waits = self.is_waited_for(proposal);
        let is_busy = self.turn.as_ref().is_some_and(|turn| turn.look.is_none());
        if is_busy && !waits && !words.is_empty() {
            self.fail(FailureKind::Busy, "The coach is still answering.");
            return self.tell(not_taken);
        }
        let conversation = if waits || words.is_empty() {
            None
        } else {
            self.made_in(proposal).await
        };
        if let Err(error) = self.app.decline(proposal, words.clone()).await {
            self.fail(FailureKind::Storage, error);
            return self.tell(not_taken);
        }
        self.tell(ChatEvent::Answered {
            proposal,
            taken: true,
            conversation,
        });
        if let Some(conversation) = conversation {
            if self.current != Some(conversation) {
                self.open(conversation).await;
            }
            self.send(words, at, Some(proposal)).await;
        }
    }

    /// What the rider has answered to proposals and the coach has not heard, of other
    /// conversations than this one or of none: to be said once, with their ids.
    async fn answers_from_elsewhere(
        &self,
        conversation: Id<Conversation>,
    ) -> (Vec<Id<Proposal>>, Option<String>) {
        let Ok(untold) = self.app.untold_answers().await else {
            return (Vec::new(), None);
        };
        let messages = self.app.conversation_messages(conversation).await;
        let here: BTreeSet<_> = messages
            .unwrap_or_default()
            .into_iter()
            .flat_map(|message| message.proposals)
            .collect();
        let state = self.app.proposals().latest();
        let lines: Vec<String> = untold
            .iter()
            .filter(|id| !here.contains(id))
            .filter_map(|id| state.find(*id))
            .map(standing)
            .collect();
        let news = (!lines.is_empty()).then(|| {
            format!(
                "The rider has answered proposals of yours from elsewhere:\n{}\n",
                lines.join("\n")
            )
        });
        (untold, news)
    }

    /// `answered` is the proposal these words were an answer to.
    async fn send(&mut self, text: String, at: Option<OpenPage>, answered: Option<Id<Proposal>>) {
        if self.turn.as_ref().is_some_and(|turn| turn.look.is_none()) {
            self.fail(FailureKind::Busy, "The coach is still answering.");
            return;
        }
        if text.trim().is_empty() {
            return;
        }
        // The rider comes first, in whichever conversation: the look is made again later.
        if self.turn.is_some() {
            self.looks.not_before = Some(Instant::now() + QUIET);
            self.stop_look(LookEnding::Waits).await;
        }
        let conversation = match self.conversation(&text).await {
            Ok(conversation) => conversation,
            Err(error) => return self.fail(FailureKind::Storage, error),
        };
        if self.calls.get(&conversation) >= Some(&CALLS_IN_A_CONVERSATION) {
            return self.tell_failure(too_much_in_the_conversation());
        }
        if let Err(error) = self.take_up(Some(conversation)).await {
            return self.fail(FailureKind::Storage, error);
        }
        // Before the message is kept: once it is out, the turn begins with little in between.
        let (telling, elsewhere) = self.answers_from_elsewhere(conversation).await;
        // Before the message is kept, so that the account does not tell of it.
        let (digest, forgotten) = match self.account(conversation).await {
            Ok(account) => account,
            Err(error) => return self.fail(FailureKind::Storage, error),
        };
        let history = match self.history(conversation, Some(&text)).await {
            Ok(history) => history,
            Err(error) => return self.fail(FailureKind::Storage, error),
        };
        let message = Message {
            conversation,
            speaker: Speaker::Rider,
            text: text.clone(),
            proposals: Vec::new(),
            looked: None,
        };
        match self.app.add_message(message).await {
            Ok(message) => self.tell(ChatEvent::Message {
                conversation,
                message,
            }),
            // Not sent either: what cannot be kept is not said.
            Err(error) => return self.fail(FailureKind::Storage, error),
        }
        let at = self.pinned.take().or(at);
        // The day and where he is go with every message, what is new only when it is.
        let mut told = if forgotten {
            context::today_line(self.app.day_now())
        } else {
            digest.clone()
        };
        if let Some(open) = &at
            && let Some(shown) = self.app.shown(open).await
        {
            told += &context::looking_at(&shown);
        }
        told.extend(self.news(conversation).await);
        let mut answers = "";
        let mut proposal = String::new();
        if let Some(card) = answered.and_then(|id| {
            let state = self.app.proposals().latest();
            state.find(id).cloned()
        }) {
            let first = quoted(card.changes.first().map_or("", String::as_str), TOLD);
            told += &format!(
                "The rider's message is their answer to your proposal {first}, which they \
                 have just declined.\n"
            );
            proposal = first;
            answers = ", as their answer to your proposal ";
        }
        told.extend(elsewhere);
        let written = format!(
            "- {}{answers}{proposal}\n",
            quoted(&text, context::OF_A_MESSAGE)
        );
        // What he stopped before it got there goes with what he says next, unless that is
        // the same words again.
        if let Some(before) = self.unsent.get_mut(&conversation) {
            before.retain(|stopped| *stopped != written);
            if !before.is_empty() {
                told += &format!(
                    "Before this message the rider wrote what follows, and stopped you before \
                     it reached you:\n{}",
                    before.concat()
                );
            }
        }
        // For a session that turns out to have none of the conversation.
        let mut unremembered = if forgotten {
            digest.clone()
        } else {
            String::new()
        };
        unremembered += &history;
        let said = Said {
            text: context::with(&told, &text),
            if_forgotten: (!unremembered.is_empty()).then_some(unremembered),
        };
        self.begin_turn(conversation, said, digest, None);
        if let Some(running) = &mut self.turn {
            running.telling = telling;
            running.written = Some(written);
        }
    }

    /// What has been said in a conversation so far, for a coach that does not have it; empty
    /// where only the app has spoken. `again` is what the rider is about to say: where he said
    /// the same and the coach has not answered since, it is not told twice.
    async fn history(
        &self,
        conversation: Id<Conversation>,
        again: Option<&str>,
    ) -> coach_app_core::Result<String> {
        let messages = self.app.conversation_messages(conversation).await?;
        if messages
            .iter()
            .all(|message| message.speaker == Speaker::App)
        {
            return Ok(String::new());
        }
        let proposals = self.app.proposals().latest();
        let answered = messages
            .iter()
            .rposition(|message| message.speaker == Speaker::Coach)
            .map_or(0, |at| at + 1);
        let earlier: Vec<_> = messages
            .into_iter()
            .enumerate()
            .filter(|(at, message)| {
                *at < answered
                    || message.speaker != Speaker::Rider
                    || again != Some(message.text.as_str())
            })
            .map(|(_, message)| message)
            // Of the app's own lines only its request to look at a ride was said to the coach.
            .filter(|message| message.speaker != Speaker::App || message.text == LOOKED_AFTER)
            .map(|message| context::Earlier {
                who: match message.speaker {
                    Speaker::Rider => "Rider",
                    Speaker::Coach => "You",
                    Speaker::App => "The app",
                },
                proposals: message
                    .proposals
                    .iter()
                    .filter_map(|id| proposals.find(*id).map(standing))
                    .collect(),
                text: message.text,
            })
            .collect();
        Ok(context::history(&earlier))
    }

    /// The account of the rider as it is, and whether the coach has had just that in this
    /// conversation: then it is not said again.
    async fn account(
        &self,
        conversation: Id<Conversation>,
    ) -> coach_app_core::Result<(String, bool)> {
        let digest = digest(&self.app).await?;
        let told = self.app.told(conversation).await?;
        let has_had_it = told.as_deref() == Some(digest.as_str());
        Ok((digest, has_had_it))
    }

    fn begin_turn(
        &mut self,
        conversation: Id<Conversation>,
        said: Said,
        digest: String,
        look: Option<Look>,
    ) {
        self.turn = Some(Running {
            conversation,
            known: self.proposals_of_the_coach(),
            has_proposed: false,
            telling: Vec::new(),
            written: None,
            turn: self.backend.send(said),
            text: String::new(),
            parts: vec![String::new()],
            calls: 0,
            open: Vec::new(),
            looked: Vec::new(),
            over: None,
            is_broken: false,
            is_heard: false,
            working: None,
            digest,
            look,
        });
        self.is_suggestion_due = true;
        self.tell_working();
    }

    /// What the coach is doing now.
    fn working(&self) -> Option<Working> {
        let running = self.turn.as_ref()?;
        // A look does not wait for him.
        let waits = running.open.iter().any(|(_, tool)| is_proposing(tool))
            && running.look.is_none()
            && self
                .app
                .proposals()
                .latest()
                .pending
                .iter()
                .any(|card| card.source == Source::Coach && !running.known.contains(&card.id));
        let text = if waits {
            "Waiting for your answer".to_owned()
        } else if let Some((_, tool)) = running.open.last() {
            let label = tool_label(tool, ToolState::Running);
            label.strip_suffix(WAITS).unwrap_or(&label).to_owned()
        } else if running.parts.last().is_some_and(|part| !part.is_empty()) {
            // The answer is being written: the text itself shows.
            String::new()
        } else if running.is_heard {
            // Between two tools and before the first word, which can be many seconds.
            "Thinking".to_owned()
        } else {
            "Starting".to_owned()
        };
        Some(Working { text, waits })
    }

    fn tell_working(&mut self) {
        let working = self.working();
        let Some(running) = &mut self.turn else {
            return;
        };
        if running.working != working {
            running.working = working.clone();
            let conversation = running.conversation;
            self.tell(ChatEvent::Working {
                conversation,
                working,
            });
        }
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
        running.is_heard = true;
        match event {
            TurnEvent::Session(session) => {
                let coach = self.answering_id();
                if let Err(error) = self
                    .app
                    .set_backend_session(conversation, coach, session)
                    .await
                {
                    self.fail(FailureKind::Storage, error);
                }
            }
            TurnEvent::Text(text) => {
                if let Some(part) = running.parts.last_mut() {
                    *part += &text;
                }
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
                running.parts.push(String::new());
                running.open.push((call.clone(), tool.clone()));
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
                running.open.retain(|(open, _)| *open != call);
                running.has_proposed |= !failed && is_proposing(&tool);
                if !failed
                    && let Some(seen) = tool_seen(&tool)
                    && !running.looked.contains(&seen)
                {
                    running.looked.push(seen);
                }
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
        self.tell_working();
    }

    /// Keeps what was answered and says that the turn is over.
    async fn end(&mut self, outcome: TurnOutcome, usage: Option<Usage>, failure: Option<Failure>) {
        let Some(mut running) = self.turn.take() else {
            return;
        };
        let conversation = running.conversation;
        // However the child ended it: it was the app that stopped it.
        let (outcome, usage, failure) = match running.over.take() {
            Some(over) => (TurnOutcome::Failed, None, Some(over)),
            None => (outcome, usage, failure),
        };
        let mut proposals: Vec<_> = self
            .proposals_of_the_coach()
            .difference(&running.known)
            .copied()
            .collect();
        // One that came while a look ran and that it did not make is not its own.
        if running.look.is_some() && !running.may_have_proposed() {
            proposals.clear();
        }
        self.note_fitness(outcome, failure.as_ref());
        // Of a look that did not come to its end only what waits for him is kept.
        let is_kept = running.look.is_none() || outcome == TurnOutcome::Answered;
        if (is_kept && !running.text.trim().is_empty()) || !proposals.is_empty() {
            // Said once, in the quiet line over an answer of the rider's own.
            let mut notes = match self.backend.offers() {
                Some(offers) if running.look.is_none() => offers.notes,
                _ => Vec::new(),
            };
            notes.retain(|note| self.noted.insert(note.clone()));
            notes.extend(looked_at(&running.looked));
            let message = Message {
                conversation,
                speaker: Speaker::Coach,
                // Claude Code tells the coach the account's address: none is kept.
                text: if is_kept {
                    coach_mcp::without_addresses(&running.text)
                } else {
                    String::new()
                },
                proposals: proposals.clone(),
                looked: (!notes.is_empty()).then(|| notes.join(" ")),
            };
            self.keep(conversation, message).await;
        }
        // One that was stopped before the message got to the coach has told him nothing.
        let is_handed_over = running.turn.handed_over.load(Ordering::Acquire);
        if is_handed_over {
            // What was carried with it is there now, whatever became of the answer.
            self.unsent.remove(&conversation);
            // Another's session lacks what this one has now been told.
            let coach = self.answering_id();
            if let Err(error) = self
                .app
                .forget_session_of_another(conversation, coach)
                .await
            {
                self.fail(FailureKind::Storage, error);
            }
        } else {
            self.told.remove(&conversation);
            // One that failed he sees fail, and sends again himself.
            if outcome == TurnOutcome::Cancelled {
                let before = self.unsent.entry(conversation).or_default();
                before.extend(running.written.take());
                before.drain(..before.len().saturating_sub(NEWS));
            }
        }
        if is_handed_over && outcome != TurnOutcome::Failed {
            if let Err(error) = self
                .app
                .set_told(conversation, running.digest.clone())
                .await
            {
                self.fail(FailureKind::Storage, error);
            }
            let telling = std::mem::take(&mut running.telling);
            if !telling.is_empty()
                && let Err(error) = self.app.answers_were_told(telling).await
            {
                self.fail(FailureKind::Storage, error);
            }
        }
        let found_no_coach = failure.as_ref().is_some_and(|failure| {
            matches!(
                failure.kind,
                FailureKind::NotLoggedIn | FailureKind::NotInstalled
            )
        });
        if let Some(failure) = failure {
            if found_no_coach {
                self.ready = Some(false);
            }
            // Whatever failed, the next message starts the backend afresh.
            self.started = None;
            self.told.remove(&conversation);
            // A look that fails is said on the ride's page, quietly.
            if running.look.is_none() {
                let message = Message {
                    conversation,
                    speaker: Speaker::App,
                    text: coach_mcp::without_addresses(&failure.message),
                    proposals: Vec::new(),
                    looked: None,
                };
                self.keep(conversation, message).await;
                self.tell_failure(failure);
            }
        }
        let was_look = running.look.is_some();
        // Recorded before the turn is said to be over, so that whoever asks then finds it.
        if let Some(look) = running.look {
            self.app.set_coach_unattended(false);
            if !self.is_closing {
                let answer = running.parts.iter().max_by_key(|part| part.chars().count());
                let answer = answer.map(|part| coach_mcp::without_addresses(part));
                let answer = answer.map(|part| look_text(&part)).unwrap_or_default();
                let has_said = !proposals.is_empty();
                let missed = (found_no_coach
                    && !has_said
                    && look.ending == LookEnding::Goes
                    && self.looks.found_none != Some(look.ride))
                .then_some(Wanted {
                    ride: look.ride,
                    asked: look.asked,
                });
                self.look_ended(look, conversation, outcome, answer, has_said)
                    .await;
                if let Some(wanted) = missed {
                    self.looks.found_none = Some(wanted.ride);
                    self.miss_look(wanted).await;
                }
            }
        } else if self.looks.not_before.is_some() {
            // The rider goes on talking: the look waits for him to have done.
            self.looks.not_before = Some(Instant::now() + QUIET);
        }
        self.tell(ChatEvent::Working {
            conversation,
            working: None,
        });
        self.tell(ChatEvent::TurnEnded {
            conversation,
            outcome,
            usage,
        });
        self.is_suggestion_due = true;
        if was_look && !self.is_closing {
            self.prewarm().await;
        }
    }

    // Looks at rides.

    /// Has a ride looked at when its turn comes: the latest one asked for is next.
    async fn queue_look(&mut self, wanted: Wanted) {
        let running = self.turn.as_ref().and_then(|turn| turn.look.as_ref());
        let is_checked = self
            .looks
            .checking
            .is_some_and(|one| one.ride == wanted.ride);
        if running.is_some_and(|look| look.ride == wanted.ride) || is_checked {
            return;
        }
        // This one comes first, whether it is the missed one or newer than it.
        self.looks.missed = None;
        if let Some(before) = self.looks.waiting.replace(wanted)
            && before.ride != wanted.ride
        {
            self.drop_look(before).await;
        }
    }

    /// Takes the look off a ride that is not looked at after all, and with it the
    /// conversation begun for it, unless something was said in it. One the rider asked for
    /// stays to be asked for again.
    async fn drop_look(&mut self, wanted: Wanted) {
        let conversation = self.look_s_own(wanted.ride).await;
        // A ride whose conversation stays keeps it, as one that was not looked at.
        let left = (wanted.asked || conversation.is_some())
            .then(|| (LookState::Failed, String::new(), conversation));
        let is_kept = left.is_some();
        let _ = self.app.set_ride_look(wanted.ride, left).await;
        if is_kept {
            // It is for the rider to ask for.
            let _ = self.app.leave_the_look_to_the_rider(wanted.ride).await;
        }
    }

    /// The conversation of a look that is not made now. One in which nothing but the app has
    /// spoken is deleted; one that stays is named, and the ride keeps it, so that the next
    /// try is made in it: a look has one conversation.
    async fn look_s_own(&mut self, ride: Id<Ride>) -> Option<Id<Conversation>> {
        let found = self.app.ride_to_look_at(ride).await.ok().flatten()?;
        self.forget_unsaid(found.conversation?).await;
        // Only one that is still there is named.
        self.app
            .ride_to_look_at(ride)
            .await
            .ok()
            .flatten()?
            .conversation
    }

    /// Deletes a conversation of a look in which the coach said nothing.
    async fn forget_unsaid(&mut self, conversation: Id<Conversation>) {
        let messages = self.app.conversation_messages(conversation).await;
        let session = self.app.backend_session(conversation).await;
        let session = session.ok().flatten();
        if messages.is_ok_and(|all| all.iter().all(|one| one.speaker == Speaker::App))
            && self.app.delete_conversation(conversation).await.is_ok()
        {
            if let Some((coach, session)) = session {
                self.delete_session(&coach, &session);
            }
            if self.current == Some(conversation) {
                self.begin_anew();
            }
            if self
                .started
                .as_ref()
                .is_some_and(|(id, ..)| *id == conversation)
            {
                self.started = None;
            }
            self.list().await;
        }
    }

    /// The look that found no coach is next, once there is one and no newer ride waits.
    fn take_up_the_missed_look(&mut self) {
        if self.ready == Some(true)
            && let Some(wanted) = self.looks.missed.take()
            && self.looks.waiting.is_none()
            && self.looks.checking.is_none()
        {
            self.looks.waiting = Some(wanted);
        }
    }

    /// Says with the ride that the look was not made, and holds it for a coach.
    async fn miss_look(&mut self, wanted: Wanted) {
        if let Err(error) = self.app.keep_the_look_for_the_coach(wanted.ride).await {
            self.fail(FailureKind::Storage, error);
        }
        self.looks.missed = Some(wanted);
    }

    /// If a ride waits and nothing stands in its way, asks whether the coach can be
    /// talked to; the answer begins the look.
    fn start_look(&mut self) {
        let is_resting = self
            .looks
            .not_before
            .is_some_and(|then| Instant::now() < then);
        if self.turn.is_some()
            || self.looks.checking.is_some()
            || self.looks.waiting.is_none()
            || is_resting
            || self.is_starting()
            || self.is_signing_out
            || self.app.ride().latest().is_active()
        {
            return;
        }
        self.looks.checking = self.looks.waiting.take();
        self.ask_the_coach(Purpose::Look);
    }

    async fn look_may_begin(&mut self) {
        let Some(wanted) = self.looks.checking.take() else {
            return;
        };
        if self.turn.is_some() || self.app.ride().latest().is_active() {
            // A newer one takes its place.
            if self.looks.waiting.is_none() {
                self.looks.waiting = Some(wanted);
            } else {
                self.drop_look(wanted).await;
            }
            return;
        }
        let is_wanted = self.app.settings().latest().get(&COACH_LOOKS_AT_RIDES);
        if !is_wanted.unwrap_or(false) {
            self.drop_look(wanted).await;
        } else if self.ready != Some(true) {
            self.fail_look(wanted.ride).await;
            self.miss_look(wanted).await;
        } else if self.begin_look(wanted).await.is_err() {
            self.fail_look(wanted.ride).await;
        }
    }

    async fn fail_look(&mut self, ride: Id<Ride>) {
        let failed = (
            LookState::Failed,
            String::new(),
            self.look_s_own(ride).await,
        );
        let _ = self.app.set_ride_look(ride, Some(failed)).await;
    }

    async fn begin_look(&mut self, wanted: Wanted) -> coach_app_core::Result<()> {
        let Wanted { ride, asked } = wanted;
        let Some(found) = self.app.ride_to_look_at(ride).await? else {
            return Ok(());
        };
        // It has waited for so long that it is not made by itself any more.
        if !asked && !found.is_fresh {
            self.fail_look(ride).await;
            return Ok(());
        }
        let conversation = match found.conversation {
            Some(conversation) => conversation,
            None => {
                let title = format!("Your ride of {}", day(found.date));
                let conversation = self.app.start_look_conversation(ride, title).await?;
                let message = Message {
                    conversation,
                    speaker: Speaker::App,
                    text: LOOKED_AFTER.to_owned(),
                    proposals: Vec::new(),
                    looked: None,
                };
                self.keep(conversation, message).await;
                conversation
            }
        };
        let pending = (LookState::Pending, String::new(), Some(conversation));
        self.app.set_ride_look(ride, Some(pending)).await?;
        self.list().await;
        self.take_up(Some(conversation)).await?;
        let digest = digest(&self.app).await?;
        let request = context::look_request(ride, &found.title, found.date, &found.ended_text);
        let history = self.history(conversation, None).await?;
        let said = Said {
            text: context::alone(&format!("{request}{digest}")),
            if_forgotten: (!history.is_empty()).then_some(history),
        };
        self.app.set_coach_unattended(true);
        let look = Look {
            ride,
            asked,
            ending: LookEnding::Goes,
        };
        self.begin_turn(conversation, said, digest, Some(look));
        Ok(())
    }

    async fn look_ended(
        &mut self,
        look: Look,
        conversation: Id<Conversation>,
        outcome: TurnOutcome,
        answer: String,
        has_proposed: bool,
    ) {
        let ride = look.ride;
        let state = match (look.ending, outcome) {
            (LookEnding::Waits, _) => {
                let wanted = Wanted {
                    ride,
                    asked: look.asked,
                };
                if self.looks.waiting.is_none() {
                    self.looks.waiting = Some(wanted);
                } else {
                    self.drop_look(wanted).await;
                }
                return;
            }
            (LookEnding::GivenUp { keeps_conversation }, _) => {
                if !keeps_conversation && !has_proposed {
                    self.forget_unsaid(conversation).await;
                }
                let _ = self.app.set_ride_look(ride, None).await;
                return;
            }
            (LookEnding::Goes, TurnOutcome::Answered) if !answer.is_empty() => LookState::Ready,
            (LookEnding::Goes, TurnOutcome::Answered | TurnOutcome::Failed) => LookState::Failed,
            (LookEnding::Goes, TurnOutcome::Cancelled) => LookState::Stopped,
        };
        // One he stopped stays: he is looking at it.
        if state == LookState::Failed && !has_proposed {
            self.forget_unsaid(conversation).await;
        }
        let text = if state == LookState::Ready {
            answer
        } else {
            String::new()
        };
        let _ = self
            .app
            .set_ride_look(ride, Some((state, text, Some(conversation))))
            .await;
    }

    async fn look_again(&mut self, ride: Id<Ride>) {
        let Ok(Some(found)) = self.app.ride_to_look_at(ride).await else {
            return;
        };
        let pending = (LookState::Pending, String::new(), found.conversation);
        if let Err(error) = self.app.set_ride_look(ride, Some(pending)).await {
            return self.fail(FailureKind::Storage, error);
        }
        self.app.note_the_look_asked_again(ride);
        // Asked for: if it fails, it is for him to ask again.
        if let Err(error) = self.app.leave_the_look_to_the_rider(ride).await {
            return self.fail(FailureKind::Storage, error);
        }
        self.looks.not_before = None;
        self.queue_look(Wanted { ride, asked: true }).await;
    }

    /// Nothing of a look runs while a ride does.
    async fn ride_moved(&mut self, stage: &RideStage) {
        if stage.is_active() {
            self.stop_look(LookEnding::Waits).await;
        }
    }
}
