//! An agent of any vendor as a backend: a child process that speaks the
//! [Agent Client Protocol](https://agentclientprotocol.com) on its input and output.
//!
//! ```text
//!   AcpBackend ── Order ──▶ driver ──────── prompt, cancel, leave ────────▶ connection ⇄ child
//!       ▲                     ▲                                                │
//!       └──── TurnEvent ──────┴───── queue: all that the agent says ◀──────────┘
//! ```
//!
//! The protocol is the official crate `agent-client-protocol`; none of its types leaves this
//! module. What is one vendor's own is in a [`Profile`].
//!
//! # The rules of who waits for whom
//!
//! An agent says things while it is asked things: it reports, asks leave and calls tools in
//! the middle of an answer, a call may wait an hour for the rider, and at any moment the
//! rider can cancel or the agent can die. No lock is held for any of it, and these hold:
//!
//! 1. **One owner.** The [`driver`] task alone has the child and the conversation. Everybody
//!    else sends it an order, and it does one after the other. So nothing is started twice
//!    and nothing is ended under somebody's hands.
//! 2. **What hears never waits.** The connection reads in a loop that a handler holds up.
//!    [`connection::hear`] puts what came into the queue and returns; a request takes along
//!    what it is answered with. So an open request holds nothing up.
//! 3. **One queue, in the agent's order.** The end of a turn and the end of the child come
//!    through it as well, behind all that was said before them. So nothing is lost at an end.
//! 4. **The queue is short.** While [too much](connection) waits, no more of the child's
//!    output is read, and the child has to wait. So one that floods fills no memory.
//! 5. **The driver waits for everything at once.** In a turn there is one `select!`: the
//!    queue, the rider's cancel, the clock, the open requests, and room for the next event.
//!    So whatever does not come, one of the others does. Outside of it there is one wait, for
//!    a child to end, of two seconds at most.
//! 6. **A request is answered once, and in its turn.** If the turn is cancelled or over it is
//!    answered so; one that comes between two turns too.
//! 7. **A cancelled turn is waited for.** Its answer is awaited, for
//!    [`AcpConfig::interrupt_limit`], and else the child is killed. So no turn ends by the end
//!    of the one before. A turn that is cancelled before the child
//!    is ready leaves it to get ready.
//! 8. **A child ends with all that it started.** It leads a group of processes. The group is
//!    killed before the child is waited for: until then nobody else can have its number.
//!
//! `tests/acp.rs` says which test holds each.
//!
//! # Life cycle
//!
//! As the other backend's: a child is started when the pane opens or with the first message,
//! stays between turns, and is ended by another conversation, a failure or
//! [`shutdown`](ChatBackend::shutdown). An earlier session is taken up, or given up once.
//! Getting ready asks nothing of a model.
//!
//! # Isolation
//!
//! The agent gets a cleared environment, an empty directory of the app's, and the app's tools
//! as its MCP server. It is offered no files and no terminal, and is refused leave for
//! anything but the app's tools. That is asked of it, not proved: what an agent can do with
//! tools of its own is its own affair. The server's secret goes to it over the pipe, and is
//! in no argument, no variable and no file.
//!
//! # What is an agent's own
//!
//! The rider's model and effort ([`Start`]) are set by the session's config options
//! ([`choice`]), and the allowance is asked for after a turn where the agent tells it. A
//! [`Profile`] may ask for a [start check](StartCheck): until it is passed nothing the agent
//! says or calls is taken. [`sign_in`](ChatBackend::sign_in) is by commands of the agent's
//! program where the profile has them ([`CliSignIn`]), and else not here.

mod child;
mod choice;
mod connection;
mod driver;
mod failure;
mod permission;
mod profile;
mod updates;
mod watch;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use coach_mcp::Endpoint;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

pub use permission::{DecidePermission, Permission, PermissionAsked};
pub use profile::{AgentError, CliSignIn, Profile, StartCheck};

use crate::backend::{
    ChatBackend, EVENTS, Failure, FailureKind, Pending, Said, SignIn, Start, Status, Turn,
};
use crate::claude::cli::Cli;
use crate::claude::sign_in;
use child::Running;
use connection::{Heard, Purpose, Trouble};
use driver::{Driver, Message, Order};

/// How long an agent that says who is signed in is listened to for it, once it is ready.
const ACCOUNT_LIMIT: Duration = Duration::from_millis(500);

/// How an agent is run.
#[derive(Clone)]
pub struct AcpConfig {
    /// Which agent it is.
    pub profile: Arc<Profile>,
    /// The program to run; none looks for the profile's.
    pub program: Option<PathBuf>,
    /// The directory it runs in: one of the app's own that holds nothing, outside any
    /// repository. Agents file their sessions under it, so keep it the same.
    pub workspace: PathBuf,
    /// The app's MCP server.
    pub server: Endpoint,
    /// Who decides about a call of the app's tools that the agent asks leave for.
    pub decide: DecidePermission,
    /// How long it may take to get ready.
    pub start_limit: Duration,
    /// Longest silence while the coach answers.
    pub silence_limit: Duration,
    /// Longest silence while a tool runs: a proposal waits for the rider.
    pub tool_limit: Duration,
    /// How long it may take to stop a turn.
    pub interrupt_limit: Duration,
    /// Longest turn, whatever is heard: nothing waits without end.
    pub turn_limit: Duration,
    /// How long the rider has to sign in.
    pub sign_in_limit: Duration,
}

impl AcpConfig {
    /// The usual way to run it.
    #[must_use]
    pub fn new(profile: Profile, workspace: impl Into<PathBuf>, server: Endpoint) -> Self {
        Self {
            profile: Arc::new(profile),
            program: None,
            workspace: workspace.into(),
            server,
            decide: permission::allow_our_tools(),
            start_limit: Duration::from_secs(60),
            silence_limit: Duration::from_secs(180),
            tool_limit: Duration::from_secs(3600),
            // The host gives a service five seconds to stop.
            interrupt_limit: Duration::from_secs(2),
            // A proposal may wait up to 55 minutes for the rider, if he set it so.
            turn_limit: Duration::from_secs(3600),
            sign_in_limit: Duration::from_secs(600),
        }
    }

    /// The usual way to run Claude's agent, as the app knows it ([`builtin_agents`]). It works
    /// where the direct adapter's [`ClaudeConfig::new`] of the same directory does, so that
    /// one's conversations can be taken up.
    ///
    /// [`builtin_agents`]: crate::builtin_agents
    /// [`ClaudeConfig::new`]: crate::ClaudeConfig::new
    ///
    /// # Errors
    ///
    /// Only if the entry that is built in is broken, which a test rules out.
    pub fn claude(
        directory: impl Into<PathBuf>,
        server: Endpoint,
    ) -> Result<Self, serde_json::Error> {
        let profile = crate::providers::claude_profile()?;
        Ok(Self::new(
            profile,
            directory.into().join("workspace"),
            server,
        ))
    }

    /// The agent's program as one that is asked things, where its profile has a way.
    fn cli(&self) -> Option<Cli> {
        let sign_in = self.profile.cli.as_ref()?;
        Some(Cli {
            program: child::find(self),
            leading: sign_in.leading.clone(),
            workspace: self.workspace.clone(),
            passed_on: self.profile.passed_on.clone(),
            environment: self.profile.environment.clone(),
            sign_in_limit: self.sign_in_limit,
        })
    }
}

/// An agent, driven over the Agent Client Protocol.
pub struct AcpBackend {
    config: Arc<AcpConfig>,
    /// To the driver, once it runs.
    orders: Option<mpsc::UnboundedSender<Order>>,
    /// A conversation that is to begin with the next order.
    next: Option<Start>,
    /// Cancels the turn that runs.
    running: CancellationToken,
}

impl AcpBackend {
    /// A backend that starts no child before it is asked to prepare or to answer.
    #[must_use]
    pub fn new(config: AcpConfig) -> Self {
        Self {
            config: Arc::new(config),
            orders: None,
            next: None,
            running: CancellationToken::new(),
        }
    }

    fn order(&mut self, order: Order) {
        // One whose driver is gone, by a defect, gets another.
        self.orders.take_if(|orders| orders.is_closed());
        let orders = self.orders.get_or_insert_with(|| {
            let (orders, asked) = mpsc::unbounded_channel();
            tokio::spawn(Driver::new(Arc::clone(&self.config)).run(asked));
            orders
        });
        // If it is lost the turn's events end, which the service takes for a failure.
        let _ = orders.send(order);
    }
}

impl ChatBackend for AcpBackend {
    fn start(&mut self, start: Start) {
        self.next = Some(start);
    }

    fn prepare(&mut self) {
        let start = self.next.take();
        self.order(Order::Prepare(start));
    }

    fn send(&mut self, said: Said) -> Turn {
        let (sender, events) = mpsc::channel(EVENTS);
        let cancel = CancellationToken::new();
        self.running = cancel.clone();
        let start = self.next.take();
        self.order(Order::Turn(Message {
            start,
            said,
            cancel: cancel.clone(),
            events: sender,
        }));
        Turn { events, cancel }
    }

    fn missing(&self) -> Option<Failure> {
        let is_missing = child::find(&self.config).is_none();
        is_missing.then(|| failure::of(&self.config.profile, FailureKind::NotInstalled))
    }

    fn status(&mut self) -> Pending<Status> {
        let config = Arc::clone(&self.config);
        Box::pin(async move {
            let looked = look(&config).await;
            match config.cli() {
                // The program is asked as well: an agent that says nothing of the account
                // has not said that somebody is signed in.
                Some(cli) if !looked.is_signed_out => match looked.status {
                    Status::Ready { .. } => cli.status().await,
                    unavailable => unavailable,
                },
                Some(_) => {
                    Status::Unavailable(failure::of(&config.profile, FailureKind::NotLoggedIn))
                }
                None => looked.status,
            }
        })
    }

    fn sign_in(&mut self) -> Option<SignIn> {
        self.config.cli().map(sign_in::start)
    }

    fn shutdown(&mut self) -> Pending<()> {
        self.running.cancel();
        let ended = self.orders.as_ref().and_then(|orders| {
            let (done, ended) = oneshot::channel();
            orders.send(Order::Shutdown(done)).ok()?;
            Some(ended)
        });
        Box::pin(async move {
            if let Some(ended) = ended {
                let _ = ended.await;
            }
        })
    }
}

impl Drop for AcpBackend {
    fn drop(&mut self) {
        // The driver ends its child when nobody can ask anything of it any more.
        self.running.cancel();
    }
}

/// What a child of its own, ended again, showed of the agent.
struct Looked {
    status: Status,
    /// It said that nobody is signed in.
    is_signed_out: bool,
}

/// Whether the agent runs and speaks the protocol: asked of a child of its own, which has no
/// session. One that has its own way of signing in is listened to a moment longer for what it
/// says of the account.
async fn look(config: &AcpConfig) -> Looked {
    let mut child = match Running::start(config, Purpose::Look) {
        Ok(child) => child,
        Err(failure) => {
            return Looked {
                status: Status::Unavailable(failure),
                is_signed_out: false,
            };
        }
    };
    let mut is_signed_out = false;
    let ready = timeout(config.start_limit, async {
        loop {
            match child.hearing.next().await {
                None => return Err(Trouble::Closed),
                Some(Heard::Ready(ready)) => return ready,
                Some(Heard::Notice(method, params)) => {
                    is_signed_out |= watch::says_signed_out(&method, &params);
                }
                Some(_) => {}
            }
        }
    })
    .await;
    if config.profile.cli.is_some() && matches!(ready, Ok(Ok(_))) && !is_signed_out {
        let listening = async {
            while let Some(heard) = child.hearing.next().await {
                if let Heard::Notice(method, params) = heard
                    && watch::says_signed_out(&method, &params)
                {
                    is_signed_out = true;
                    return;
                }
            }
        };
        let _ = timeout(ACCOUNT_LIMIT, listening).await;
    }
    child.kill().await;
    let of = |kind| Status::Unavailable(failure::of(&config.profile, kind));
    let status = match ready {
        Ok(Ok(opened)) => Status::Ready {
            version: opened.version,
        },
        Ok(Err(Trouble::Failed(failure))) => Status::Unavailable(failure),
        Ok(Err(Trouble::Closed)) => of(FailureKind::Stopped),
        Err(_) => of(FailureKind::Stalled),
    };
    Looked {
        status,
        is_signed_out,
    }
}
