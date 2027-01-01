//! The agent's program: started, and ended with all that it started itself.

use std::fs;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use tokio::process::{Child, Command};
use tokio::task::JoinSet;
use tokio::time::{Instant, timeout};
use tokio_util::sync::CancellationToken;

use super::AcpConfig;
use super::connection::{Hearing, Opening, Purpose, Talk, connect};
use super::failure;
use super::watch::Watch;
use crate::backend::{Failure, FailureKind};
use crate::program;

/// How long an agent has to end once its input is closed.
const PATIENCE: Duration = Duration::from_secs(2);

/// An agent's processes: the one the app started, which leads a group, and what that one
/// started.
struct Group {
    child: Child,
    /// The group, until it is struck. Its number is the leader's, which nobody else can get
    /// before the leader has been waited for: so the group is struck first, always.
    group: Option<Pid>,
}

impl Group {
    fn strike(&mut self) {
        if let Some(group) = self.group.take() {
            // It fails if all of them are gone.
            let _ = kill_process_group(group, Signal::KILL);
        }
    }

    async fn end(mut self) {
        self.strike();
        let _ = timeout(PATIENCE, self.child.wait()).await;
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.strike();
    }
}

/// An agent that runs. Dropping it ends it.
pub(super) struct Running {
    group: Group,
    /// The task of the connection, which ends with this.
    connection: JoinSet<()>,
    close: CancellationToken,
    /// What it says.
    pub(super) hearing: Hearing,
    /// Its session, once it has one.
    pub(super) talk: Option<Talk>,
    /// When it has to have one.
    pub(super) opens_by: Instant,
    /// It was started to take a session up.
    pub(super) resumes: bool,
    /// A message has been given to it.
    pub(super) is_used: bool,
    /// What it has shown of itself.
    pub(super) watch: Watch,
}

/// Where the program is.
pub(super) fn find(config: &AcpConfig) -> Option<PathBuf> {
    match &config.program {
        Some(program) => program.is_file().then(|| program.clone()),
        None => config.profile.find(),
    }
}

impl Running {
    /// Starts an agent. Nothing is waited for: what comes of it is heard.
    pub(super) fn start(config: &AcpConfig, purpose: Purpose) -> Result<Self, Failure> {
        let profile = &config.profile;
        let program =
            find(config).ok_or_else(|| failure::of(profile, FailureKind::NotInstalled))?;
        let cannot = |error| failure::cannot_start(profile, &error);
        fs::create_dir_all(&config.workspace).map_err(cannot)?;
        let mut command = Command::new(program);
        program::clear_environment(&mut command, &profile.passed_on);
        command
            .args(&profile.arguments)
            .current_dir(&config.workspace)
            .envs(profile.environment.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            // It may name files of the user's; nothing of it is used.
            .stderr(Stdio::null())
            .kill_on_drop(true)
            // A Ctrl-C in a terminal is for the app, which ends the child itself; and all
            // that it starts can be ended with it.
            .process_group(0);
        let mut child = command.spawn().map_err(cannot)?;
        let pipes = child.stdin.take().zip(child.stdout.take());
        let group = child
            .id()
            .and_then(|id| Pid::from_raw(i32::try_from(id).ok()?));
        let group = Group { child, group };
        let pipes = pipes.ok_or_else(|| failure::of(profile, FailureKind::Stopped))?;
        let resumes = matches!(purpose, Purpose::Talk(Some(_), _));
        let opening = Opening {
            profile: Arc::clone(profile),
            purpose,
            workspace: config.workspace.clone(),
            server: config.server.clone(),
        };
        let close = CancellationToken::new();
        let (hearing, talking) = connect(pipes, opening, close.clone());
        let mut connection = JoinSet::new();
        connection.spawn(talking);
        Ok(Self {
            group,
            connection,
            close,
            hearing,
            talk: None,
            opens_by: Instant::now() + config.start_limit,
            resumes,
            is_used: false,
            watch: Watch::new(profile.start_check),
        })
    }

    /// Closes its input, by which it knows to end, and kills what is still there after a
    /// moment.
    pub(super) async fn stop(mut self) {
        self.close.cancel();
        // Its output ends when it does.
        let _ = timeout(PATIENCE, async {
            while self.hearing.next().await.is_some() {}
        })
        .await;
        self.kill().await;
    }

    /// Ends it now.
    pub(super) async fn kill(self) {
        drop(self.connection);
        self.group.end().await;
    }
}
