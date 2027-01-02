//! What the service needs of whatever answers in the chat.

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use coach_app_core::coach::NOT_SIGNED_IN;
use coach_app_core::offer::{Action, Offer};
use coach_app_core::system::CoachState;
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::service::ChatCommand;

/// Events kept until they are read; a backend waits when there are more.
pub(crate) const EVENTS: usize = 256;

/// How a conversation is begun or taken up.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Start {
    /// The backend's own name of an earlier conversation, to go on with it.
    pub session: Option<String>,
    /// The model the rider has chosen, by its short name; empty if he has chosen none.
    pub model: String,
    /// How much it is to think, in the words of the setting; empty if he has not said.
    pub effort: String,
}

/// A value an agent offers to be chosen, by its own names.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Choosable {
    /// What the agent calls it.
    pub id: String,
    /// What it is shown as.
    pub name: String,
}

/// What the session of an agent offers to be chosen, and what of the rider's choice it does
/// not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Offers {
    /// Its models.
    pub models: Vec<Choosable>,
    /// The one of them that a rider who has chosen none gets, once the agent has said it.
    pub default_model: Option<String>,
    /// What that one is called, where the agent says more than that it is the default.
    pub default_name: Option<String>,
    /// Its efforts, with the model that is chosen.
    pub efforts: Vec<Choosable>,
    /// What the rider has chosen and it does not offer, each in a sentence for him.
    pub notes: Vec<String>,
}

/// A message for the coach.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Said {
    /// What it is told: the app's context, if there is some, and the rider's words.
    pub text: String,
    /// What it must also be told, ahead of that, if it turns out to have no memory of the
    /// conversation: the account of the rider where `text` leaves it out because it was told
    /// before, and what has been said in the conversation, quoted. None if there is nothing of
    /// either.
    pub if_forgotten: Option<String>,
}

impl From<&str> for Said {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_owned(),
            if_forgotten: None,
        }
    }
}

impl From<String> for Said {
    fn from(text: String) -> Self {
        Self {
            text,
            if_forgotten: None,
        }
    }
}

/// What a turn yields. The last event of every turn is [`Ended`](Self::Ended),
/// [`Cancelled`](Self::Cancelled) or [`Failed`](Self::Failed).
#[derive(Debug, Clone, PartialEq)]
pub enum TurnEvent {
    /// The name under which the backend can take this conversation up again.
    Session(String),
    /// More of the answer.
    Text(String),
    /// A tool is called.
    ToolStarted {
        /// Tells this call from others.
        call: String,
        /// The tool's name.
        tool: String,
    },
    /// It has returned.
    ToolFinished {
        /// Which call.
        call: String,
        /// The tool's name.
        tool: String,
        /// Whether it did not do it.
        failed: bool,
    },
    /// Something went wrong on the way and it is tried again.
    Retrying(String),
    /// What one request to a model took, told where each request is paid for, before the
    /// turn's last event: also for a request that was tried again, broke off or was
    /// stopped.
    Spent {
        /// What it took.
        usage: Usage,
        /// Whether the service has not said all of it, and it is estimated.
        is_estimate: bool,
    },
    /// The answer is complete.
    Ended(Usage),
    /// The turn was cancelled.
    Cancelled,
    /// There is no answer.
    Failed(Failure),
}

impl TurnEvent {
    /// Whether nothing comes after it.
    #[must_use]
    pub fn is_last(&self) -> bool {
        matches!(self, Self::Ended(_) | Self::Cancelled | Self::Failed(_))
    }
}

/// What a turn took, as far as the backend tells.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Usage {
    /// Time from the message to the end of the answer, in milliseconds.
    pub duration_ms: u64,
    /// Tokens read, those from the cache included.
    pub input_tokens: u64,
    /// Of those, the ones read from the service's cache, which cost less; 0 where the
    /// backend does not tell them apart.
    #[serde(default, skip_serializing_if = "is_none_of")]
    pub cache_read_tokens: u64,
    /// Of those, the ones written to the cache, which cost more. The rest of
    /// [`input_tokens`](Self::input_tokens) was read at the full price.
    #[serde(default, skip_serializing_if = "is_none_of")]
    pub cache_written_tokens: u64,
    /// Tokens written.
    pub output_tokens: u64,
    /// The subscription's limit that is closest, if the backend knows.
    pub quota: Option<Quota>,
}

#[allow(clippy::trivially_copy_pass_by_ref)] // What serde calls takes a reference.
fn is_none_of(tokens: &u64) -> bool {
    *tokens == 0
}

/// How much of a limit of the subscription is used.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Quota {
    /// Which limit, as the backend names it: "five_hour".
    pub window: String,
    /// Share of it that is used, 0 to 1.
    pub used_share: Option<f64>,
    /// When it starts afresh.
    pub resets_at_unix_ms: Option<i64>,
}

/// Why there is no answer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    /// What kind, for whoever has to react.
    pub kind: FailureKind,
    /// It in a sentence or two for the rider: what is wrong and what he can do.
    pub message: String,
    /// What the interface can offer him.
    pub remedy: Remedy,
    /// For a limit that is reached: when it starts afresh, if that is known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub retry_at_unix_ms: Option<i64>,
}

/// What the rider can do about a failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Remedy {
    /// Send the message again.
    TryAgain,
    /// Come back later.
    Wait,
    /// Install the coach's program, which its card offers, then look again.
    Install,
    /// Sign in to Claude, with the chat's `sign_in`.
    SignIn,
    /// See the Claude account's plan and billing.
    CheckAccount,
    /// Choose another model in the settings.
    ChooseModel,
    /// Have the chat started again (the host's `restart`).
    Restart,
    /// Begin a new conversation.
    NewConversation,
    /// Nothing but telling whoever looks after the app.
    Report,
}

impl Remedy {
    /// It as something to press. The commands are the chat's own ([`ChatCommand`]); without
    /// one the interface has to do it, such as lead to the settings.
    fn offer(self) -> Option<Offer> {
        let of = |action, label: &str, command: Option<ChatCommand>| {
            Some(Offer::of_another(action, label, command.as_ref()))
        };
        match self {
            Self::TryAgain => of(Action::TryAgain, "Try again", None),
            Self::Wait | Self::Report => None,
            Self::Install => of(
                Action::Install,
                "Look again",
                Some(ChatCommand::CheckStatus),
            ),
            Self::SignIn => of(
                Action::SignIn,
                "Sign in to Claude",
                Some(ChatCommand::SignIn),
            ),
            Self::CheckAccount => of(Action::CheckAccount, "See your Claude account", None),
            Self::ChooseModel => of(Action::ChooseModel, "Choose another model", None),
            Self::Restart => of(Action::Restart, "Start the coach again", None),
            Self::NewConversation => of(
                Action::BeginAnew,
                "Start a new conversation",
                Some(ChatCommand::New),
            ),
        }
    }
}

/// The kinds of failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FailureKind {
    /// The coach's program is not on this computer.
    NotInstalled,
    /// The coach's program does not do what the app asks of it.
    Outdated,
    /// Nobody is signed in, or the login is no good any more.
    NotLoggedIn,
    /// The account's plan or billing does not allow it.
    NoPlan,
    /// The service does not accept the key.
    BadKey,
    /// The account that the key is of has no credit, or has spent what it may.
    NoCredit,
    /// The chosen model cannot be used with this account.
    NoModel,
    /// The subscription's limit is reached.
    UsageLimit,
    /// The service answered with an error, or cannot be reached.
    Service,
    /// The coach has not finished in the time there is for it.
    Stalled,
    /// The coach's program stopped.
    Stopped,
    /// The chat itself does not run: nothing said to it is taken.
    NotRunning,
    /// The coach would have been able to use more than the app's tools.
    NotIsolated,
    /// The coach cannot reach the app's tools.
    NoTools,
    /// A turn is running already.
    Busy,
    /// The coach has used its tools more often than is allowed.
    TooMuch,
    /// The app could not keep or read the conversation.
    Storage,
}

impl FailureKind {
    /// What it says of the coach beyond the turn it ended; `None` if nothing.
    #[must_use]
    pub fn lasting_state(self) -> Option<CoachState> {
        match self {
            Self::NotInstalled => Some(CoachState::NotInstalled),
            Self::NotLoggedIn | Self::BadKey => Some(CoachState::NotSignedIn),
            Self::NoPlan | Self::NoCredit => Some(CoachState::Failed),
            _ => None,
        }
    }

    fn remedy(self) -> Remedy {
        match self {
            Self::NotRunning => Remedy::Restart,
            Self::TooMuch => Remedy::TryAgain,
            Self::NotInstalled | Self::Outdated => Remedy::Install,
            Self::NotLoggedIn => Remedy::SignIn,
            Self::NoPlan | Self::BadKey | Self::NoCredit => Remedy::CheckAccount,
            Self::NoModel => Remedy::ChooseModel,
            Self::UsageLimit | Self::Busy => Remedy::Wait,
            Self::Service | Self::Stalled | Self::Stopped | Self::NoTools => Remedy::TryAgain,
            Self::NotIsolated | Self::Storage => Remedy::Report,
        }
    }
}

impl Failure {
    /// What the interface can offer the rider.
    pub(crate) fn offers(&self) -> Vec<Offer> {
        self.remedy.offer().into_iter().collect()
    }

    /// A failure of this kind, with the sentence the rider reads.
    #[must_use]
    pub fn new(kind: FailureKind, message: impl Into<String>) -> Self {
        Self {
            kind,
            message: message.into(),
            remedy: kind.remedy(),
            retry_at_unix_ms: None,
        }
    }

    pub(crate) fn not_logged_in() -> Self {
        Self::new(FailureKind::NotLoggedIn, NOT_SIGNED_IN)
    }
}

/// Whether the backend is ready, for the settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// It can be talked to.
    Ready {
        /// What it says of its version.
        version: String,
    },
    /// It cannot; why.
    Unavailable(Failure),
}

/// What signing in yields. [`Ended`](Self::Ended) or
/// [`Cancelled`](Self::Cancelled) comes last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SignInStep {
    /// It is over: how things stand now.
    Ended(Status),
    /// The rider gave it up.
    Cancelled,
}

/// A sign-in that runs.
#[derive(Debug)]
pub struct SignIn {
    /// What happens in it.
    pub steps: mpsc::Receiver<SignInStep>,
    /// Gives it up.
    pub cancel: CancellationToken,
}

/// A turn that runs.
#[derive(Debug)]
pub struct Turn {
    /// What happens in it.
    pub events: mpsc::Receiver<TurnEvent>,
    /// Cancels it.
    pub cancel: CancellationToken,
    /// Set once the message has been given to the coach, before anything that follows of it is
    /// told. A turn that ends without it has told him nothing.
    pub handed_over: Arc<AtomicBool>,
}

/// A future of a backend.
pub type Pending<T> = Pin<Box<dyn Future<Output = T> + Send>>;

/// Whatever answers in the chat. One turn at a time: the next one is sent when
/// the last event of the one before has come.
pub trait ChatBackend: Send + Sync {
    /// What follows belongs to this conversation. Takes effect with the next
    /// [`send`](Self::send).
    fn start(&mut self, start: Start);

    /// Makes ready what [`start`](Self::start) was last given, so that the next answer
    /// comes sooner. Nothing is said to the coach, and nothing of the rider's account is
    /// used.
    fn prepare(&mut self) {}

    /// Sends a message.
    fn send(&mut self, said: Said) -> Turn;

    /// What keeps it away that is seen without running or asking anything: that it is not
    /// on this computer. None if nothing is seen so.
    fn missing(&self) -> Option<Failure> {
        None
    }

    /// What the session it talks in offers; none before one is open, and of a backend that is
    /// not told.
    fn offers(&self) -> Option<Offers> {
        None
    }

    /// Looks whether it can be talked to.
    fn status(&mut self) -> Pending<Status>;

    /// Has the rider sign in, without a terminal; none if this backend has no
    /// account to sign in to.
    fn sign_in(&mut self) -> Option<SignIn> {
        None
    }

    /// Has what it keeps of a conversation deleted, as the rider has deleted it here. Best
    /// effort: nothing waits for it and nothing is said if it does not work.
    fn delete_session(&mut self, session: &str) {
        let _ = session;
    }

    /// Signs out of the account the app keeps for it and says how it stands then; none if
    /// this backend keeps none. To be called with no turn under way, once the backend has
    /// been shut down.
    fn sign_out(&mut self) -> Option<Pending<Status>> {
        None
    }

    /// Ends it. It may be started again.
    fn shutdown(&mut self) -> Pending<()>;
}
