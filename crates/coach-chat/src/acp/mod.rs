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
//! 4. **What waits is short.** While [too much](connection) waits, heard and not taken or said
//!    and not written, no more of the child's output is read, and the child has to wait. So one
//!    that floods fills no memory. One that asks and does not read the answers can wait for
//!    ever like that: after ten seconds of it, it is ended as one that did not finish.
//! 5. **The driver waits for everything at once.** In a turn there is one `select!`: the
//!    queue, the child's own end (a process of its own can hold its output open), the
//!    rider's cancel, the clock, the open requests, and room for the next event.
//!    So whatever does not come, one of the others does. Outside of it there is one wait, for
//!    a child to end, of two seconds at most.
//! 6. **A request is answered once, and in its turn.** If the turn is cancelled or over it is
//!    answered so; one that comes between two turns too. Leave is given in the session of the
//!    turn only, and not any more once the call it is for has turned out to be another.
//! 7. **A cancelled turn is waited for.** Its answer is awaited, for
//!    [`AcpConfig::interrupt_limit`], and else the child is killed. So no turn ends by the end
//!    of the one before. A turn that is cancelled before the child
//!    is ready leaves it to get ready.
//! 8. **A child ends with all that it started.** It leads a group of processes, which is
//!    killed. One that is asked to end by the end of its input leaves what it started a moment
//!    to end by itself, and what is left of the group then is killed. The number of the group
//!    is nobody else's while the child is not waited for or the group has a member.
//!
//! `tests/acp.rs` says which test holds each.
//!
//! # Whose tool a call is of
//!
//! Leave is given for the app's own tools and for nothing else, and a call is shown under the
//! label of one of them only if it is one. [`updates`] decides both, by one rule:
//!
//! - **A call is ours only if every name it has ever carried is the name of the same one tool
//!   of ours.** Every name: in each field that the [`Profile`] has read and in the protocol's
//!   `name`, as the call began, in each update and in each request for leave. To the letter, but
//!   for the ways to write the server before it ([`updates`] has the list).
//! - Two fields that do not agree, a name that is not ours or is another of ours, an empty one:
//!   **the call is another's, for good**, whatever it says later. Leave that is asked for it is
//!   refused, also if it was asked before and is not decided.
//! - **What is there and cannot be read is not nothing.** A `name`, `title` or `kind` that is no
//!   text, the same in the profile's field or in what stands on the way to it, and a message
//!   about the call that cannot be read as a whole, each make it another's for good as well.
//!   That is looked for in what the agent sent, before the protocol's types read it, for they
//!   take it for nothing said. Only what is not there, or null, says nothing. What is said of a
//!   call without an identifier that can be read is said of none: a request like that is
//!   answered with an error and anything else is passed over.
//! - A call that carries no name is nobody's: it is refused, and can still be named.
//! - **A title is no name.** It counts as one only if the profile says that the agent gives no
//!   others, and then only for a call that is said to read, search or think, and never to do
//!   anything else. All other kinds change or run something, carry something out (fetch), or show
//!   nothing ("other", which also stands for a kind that is not said or not known).
//! - A `tool_call` with an identifier that was used is a new call, and what was asked for the
//!   one before falls. An identifier that was ever another's is not trusted again in the turn:
//!   a request names a call by nothing else.
//!
//! # Life cycle
//!
//! As the other backend's: a child is started when the pane opens or with the first message,
//! stays between turns, and is ended by another conversation, a failure or
//! [`shutdown`](ChatBackend::shutdown). Getting ready asks nothing of a model. Turns that are
//! sent while one runs have their turn after it; a shutdown cancels all of them.
//!
//! An earlier session is taken up. It is given up for a new one only if the agent says that it
//! cannot take sessions up, or says that it is not there (a second agent is asked first where
//! the words may mean that its program ended), or dies of it twice in a row, two seconds or
//! more apart. A limit, a
//! busy service or a login that is missing is told as what it is, and the session stays.
//!
//! An agent that takes no instructions with a session is told them in a message, with each one
//! until one of them was answered, and then never again. Its session is made known
//! ([`TurnEvent::Session`](crate::TurnEvent::Session)) only then: so one that is known from an
//! earlier run of the app has had them.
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
//! ([`choice`]), as is the profile's mode, in which the agent asks leave for what is not
//! allowed: a session that cannot be put in it is not talked in. The allowance is asked for
//! after a turn where the agent tells it. A [`Profile`] may ask for a [start check](StartCheck): until it is passed nothing the agent says or calls is taken.
//! [`sign_in`](ChatBackend::sign_in) is by commands of the agent's program where the profile
//! has them ([`CliSignIn`]), and else not here.

mod child;
mod choice;
mod connection;
mod driver;
mod failure;
mod permission;
mod profile;
mod updates;
mod watch;

use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use coach_mcp::Endpoint;
use tokio::sync::{mpsc, oneshot};
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

pub use permission::{DecidePermission, Permission, PermissionAsked};
pub use profile::{AgentError, CliSignIn, Profile, StartCheck};

use crate::AgentFolders;
use crate::backend::{
    ChatBackend, EVENTS, Failure, FailureKind, Offers, Pending, Said, SignIn, Start, Status, Turn,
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
    /// The folders of the app's that it works with, if it is one of the app's agents.
    folders: Option<AgentFolders>,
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
            folders: None,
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

    /// The agent `id` of the app's list, as the app runs it: in its own folders under `folder`,
    /// the coach's folder in the app's data, with its settings and sign-in there.
    #[must_use]
    pub fn of_agent(mut profile: Profile, folder: &Path, id: &str, server: Endpoint) -> Self {
        let folders = AgentFolders::of(folder, id);
        profile.keep_settings_in(&folders.settings);
        let mut config = Self::new(profile, folders.work.clone(), server);
        config.folders = Some(folders);
        config
    }

    /// Claude's agent as the app knows it ([`builtin_agents`]), as [`of_agent`](Self::of_agent)
    /// runs it.
    ///
    /// [`builtin_agents`]: crate::builtin_agents
    ///
    /// # Errors
    ///
    /// Only if the entry that is built in is broken, which a test rules out.
    pub fn claude(folder: impl Into<PathBuf>, server: Endpoint) -> Result<Self, serde_json::Error> {
        let profile = crate::providers::claude_profile()?;
        Ok(Self::of_agent(profile, &folder.into(), "claude", server))
    }

    /// Makes the agent's folders, before anything of it is started.
    fn prepare_folders(&self) -> io::Result<()> {
        self.folders.as_ref().map_or(Ok(()), AgentFolders::prepare)
    }

    /// The agent's program as one that is asked things, where its profile has a way.
    fn cli(&self) -> Option<Cli> {
        let sign_in = self.profile.cli.as_ref()?;
        // One that cannot be made is found out by what is started.
        let _ = self.prepare_folders();
        Some(Cli {
            program: child::find(self),
            leading: sign_in.leading.clone(),
            workspace: self.workspace.clone(),
            passed_on: self.profile.passed_on.clone(),
            environment: self.profile.environment.clone(),
            sign_in_limit: self.sign_in_limit,
            signs_in_by_browser: true,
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
    /// Cancels every turn that was sent: each has a token under this one.
    turns: CancellationToken,
    /// What the last session that was opened offers, as the driver has it.
    offers: Arc<Mutex<Option<Offers>>>,
}

impl AcpBackend {
    /// A backend that starts no child before it is asked to prepare or to answer.
    #[must_use]
    pub fn new(config: AcpConfig) -> Self {
        Self {
            config: Arc::new(config),
            orders: None,
            next: None,
            turns: CancellationToken::new(),
            offers: Arc::default(),
        }
    }

    fn order(&mut self, order: Order) {
        // One whose driver is gone, by a defect, gets another.
        self.orders.take_if(|orders| orders.is_closed());
        let offers = &self.offers;
        let orders = self.orders.get_or_insert_with(|| {
            let (orders, asked) = mpsc::unbounded_channel();
            let driver = Driver::new(Arc::clone(&self.config), Arc::clone(offers));
            tokio::spawn(driver.run(asked));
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
        let cancel = self.turns.child_token();
        let start = self.next.take();
        let handed_over = Arc::new(AtomicBool::new(false));
        self.order(Order::Turn(Message {
            start,
            said,
            cancel: cancel.clone(),
            events: sender,
            handed_over: Arc::clone(&handed_over),
        }));
        Turn {
            events,
            cancel,
            handed_over,
        }
    }

    fn delete_session(&mut self, session: &str) {
        self.order(Order::Delete(session.to_owned()));
    }

    fn missing(&self) -> Option<Failure> {
        let is_missing = child::find(&self.config).is_none();
        is_missing.then(|| failure::of(&self.config.profile, FailureKind::NotInstalled))
    }

    fn offers(&self) -> Option<Offers> {
        let offers = self.offers.lock().unwrap_or_else(PoisonError::into_inner);
        offers.clone()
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

    fn sign_out(&mut self) -> Option<Pending<Status>> {
        // As the sign-in, by the program's own command line, so with the same environment.
        let cli = self.config.cli()?;
        Some(Box::pin(async move { cli.sign_out().await }))
    }

    fn shutdown(&mut self) -> Pending<()> {
        // It may be used again: later turns are under another.
        std::mem::take(&mut self.turns).cancel();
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
        self.turns.cancel();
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
            match child.next().await {
                None => return Err(Trouble::Closed),
                Some(Heard::Ready(ready)) => return ready,
                Some(Heard::Notice(method, params)) => {
                    let said = watch::says_signed_out(&method, &params);
                    is_signed_out = said.unwrap_or(is_signed_out);
                }
                Some(_) => {}
            }
        }
    })
    .await;
    if config.profile.cli.is_some() && matches!(ready, Ok(Ok(_))) {
        // The last word counts: it may correct itself.
        let listening = async {
            while let Some(heard) = child.next().await {
                if let Heard::Notice(method, params) = heard {
                    let said = watch::says_signed_out(&method, &params);
                    is_signed_out = said.unwrap_or(is_signed_out);
                }
            }
        };
        let _ = timeout(ACCOUNT_LIMIT, listening).await;
    }
    // Ended as it likes to be: it may be writing its files.
    child.stop().await;
    let of = |kind| Status::Unavailable(failure::of(&config.profile, kind));
    let status = match ready {
        Ok(Ok(opened)) => Status::Ready {
            version: opened.version,
        },
        Ok(Err(Trouble::Failed(failure))) => Status::Unavailable(failure),
        Ok(Err(Trouble::Closed | Trouble::Lost)) => of(FailureKind::Stopped),
        Err(_) => of(FailureKind::Stalled),
    };
    Looked {
        status,
        is_signed_out,
    }
}
