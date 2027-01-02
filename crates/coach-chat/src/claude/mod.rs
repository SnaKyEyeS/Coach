//! The installed, logged-in, unmodified Claude Code as a backend: one long-lived
//! `claude -p` that reads and writes JSON lines.
//!
//! # Life cycle
//!
//! - The child is started when the pane of the coach opens ([`prepare`](ChatBackend::prepare)),
//!   or else with the first message, with the conversation's session if there is one to
//!   resume. Starting it writes nothing to it, so nothing is asked of Claude before the
//!   rider says something.
//! - It stays between turns. Another conversation, a failure or
//!   [`shutdown`](ChatBackend::shutdown) ends it; the next message starts another.
//! - A session that cannot be resumed (another account, gone from Claude Code's
//!   files) is given up once, and the conversation goes on in a fresh one with the
//!   digest.
//! - A turn is cancelled by an interrupt; a child that does not answer it in
//!   [`ClaudeConfig::interrupt_limit`] is killed.
//! - A child from which nothing is heard for [`ClaudeConfig::silence_limit`], or
//!   for [`ClaudeConfig::tool_limit`] while a tool waits for the rider, is killed;
//!   so is one whose turn takes longer than [`ClaudeConfig::turn_limit`].
//!
//! # Signing in
//!
//! `claude auth login` is run with its input and output piped; see [`sign_in`].
//!
//! # Isolation
//!
//! The child gets no built-in tool, no settings, no project files and no MCP
//! server but the app's, and a cleared environment. It is checked, not trusted:
//! if it says at the start of a turn that it can use anything else, it is killed.
//! The app never reads Claude Code's own files: whether it is logged in is asked
//! of `claude auth status`, and only the answer yes or no is kept.

pub(crate) mod cli;
mod process;
mod protocol;
pub(crate) mod sign_in;

use std::path::PathBuf;
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use coach_mcp::Endpoint;
use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

use crate::backend::{ChatBackend, EVENTS, Failure, Pending, Said, SignIn, Start, Status, Turn};

/// How the child is run.
#[derive(Debug, Clone)]
pub struct ClaudeConfig {
    /// The `claude` to run; none looks for it on the `PATH` and in
    /// `~/.local/bin`.
    pub program: Option<PathBuf>,
    /// The model, as `--model` takes it, unless the rider has chosen one; empty asks for none,
    /// and Claude Code uses its own.
    pub model: String,
    /// The effort, as `--effort` takes it, unless the rider has chosen one.
    pub effort: String,
    /// A directory of the app's own, outside any repository: the child runs in an
    /// empty one inside it. Claude Code files its sessions under that path, so
    /// keep it the same from run to run.
    pub directory: PathBuf,
    /// Where the file with the server's secret goes; readable by the user only,
    /// and removed when the backend is dropped. Default: the run-time directory,
    /// or else [`directory`](Self::directory).
    pub secret_directory: Option<PathBuf>,
    /// The app's MCP server.
    pub server: Endpoint,
    /// Longest silence while the coach answers.
    pub silence_limit: Duration,
    /// Longest silence while a tool runs: a proposal waits for the rider.
    pub tool_limit: Duration,
    /// How long an interrupt may take.
    pub interrupt_limit: Duration,
    /// Longest turn, whatever is heard: nothing waits without end.
    pub turn_limit: Duration,
    /// How long the rider has to sign in.
    pub sign_in_limit: Duration,
}

impl ClaudeConfig {
    /// The usual way to run it.
    #[must_use]
    pub fn new(directory: impl Into<PathBuf>, server: Endpoint) -> Self {
        Self {
            program: None,
            model: String::new(),
            effort: "medium".to_owned(),
            directory: directory.into(),
            secret_directory: std::env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from),
            server,
            silence_limit: Duration::from_secs(180),
            tool_limit: Duration::from_secs(3600),
            // The host gives a service five seconds to stop.
            interrupt_limit: Duration::from_secs(2),
            // A proposal may wait up to 55 minutes for the rider, if he set it so.
            turn_limit: Duration::from_secs(3600),
            sign_in_limit: Duration::from_secs(600),
        }
    }
}

/// Whether there is no `claude` to be run.
pub(crate) fn is_missing(config: &ClaudeConfig) -> bool {
    process::is_missing(config)
}

/// Claude Code, driven as a subprocess.
pub struct ClaudeCodeBackend {
    config: Arc<ClaudeConfig>,
    /// The child, held by the turn that runs.
    state: Arc<tokio::sync::Mutex<process::State>>,
    /// A conversation that is to begin with the next message.
    next: Arc<Mutex<Option<Start>>>,
    /// Cancels the turn that runs.
    running: CancellationToken,
}

impl ClaudeCodeBackend {
    /// A backend that starts no child before it is asked to prepare or to answer.
    #[must_use]
    pub fn new(config: ClaudeConfig) -> Self {
        Self {
            config: Arc::new(config),
            state: Arc::default(),
            next: Arc::default(),
            running: CancellationToken::new(),
        }
    }
}

impl ChatBackend for ClaudeCodeBackend {
    fn start(&mut self, start: Start) {
        *self.next.lock().unwrap_or_else(PoisonError::into_inner) = Some(start);
    }

    fn prepare(&mut self) {
        let config = Arc::clone(&self.config);
        let state = Arc::clone(&self.state);
        let next = Arc::clone(&self.next);
        tokio::spawn(async move {
            let mut state = state.lock().await;
            // Taken with the state held: whoever comes first starts it.
            let start = next.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(start) = start {
                state.begin(start).await;
            }
            // What is wrong is said when a message is sent.
            let _ = state.ready(&config);
        });
    }

    fn send(&mut self, said: Said) -> Turn {
        let (sender, events) = mpsc::channel(EVENTS);
        let cancel = CancellationToken::new();
        self.running = cancel.clone();
        let config = Arc::clone(&self.config);
        let state = Arc::clone(&self.state);
        let next = Arc::clone(&self.next);
        let cancelled = cancel.clone();
        let handed_over = Arc::new(AtomicBool::new(false));
        let handed = Arc::clone(&handed_over);
        tokio::spawn(async move {
            let mut state = state.lock().await;
            let start = next.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(start) = start {
                state.begin(start).await;
            }
            let last = state
                .turn(&config, &said, &cancelled, &sender, &handed)
                .await;
            let _ = sender.send(last).await;
        });
        Turn {
            events,
            cancel,
            handed_over,
        }
    }

    fn missing(&self) -> Option<Failure> {
        process::is_missing(&self.config).then(Failure::not_installed)
    }

    fn status(&mut self) -> Pending<Status> {
        let config = Arc::clone(&self.config);
        Box::pin(async move { process::cli(&config).status().await })
    }

    fn sign_in(&mut self) -> Option<SignIn> {
        Some(sign_in::start(process::cli(&self.config)))
    }

    fn shutdown(&mut self) -> Pending<()> {
        self.running.cancel();
        let state = Arc::clone(&self.state);
        Box::pin(async move { state.lock().await.stop().await })
    }
}

impl Drop for ClaudeCodeBackend {
    fn drop(&mut self) {
        self.running.cancel();
        // The child is killed when its handle is dropped; the secret's file goes.
        let _ = std::fs::remove_file(process::secret_file(&self.config));
    }
}
