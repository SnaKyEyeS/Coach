//! Claude Code as a program that is asked things: its version, whether it is signed in, and
//! to sign in. The direct adapter runs `claude`; over the Agent Client Protocol it is the
//! agent's program with `--cli` before the arguments.

use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use rustix::process::{Pid, Signal, kill_process_group};
use tokio::io::AsyncReadExt as _;
use tokio::process::{Child, Command};
use tokio::time::timeout;

use crate::backend::{Failure, FailureKind, Status};
use crate::claude_check;
use crate::program;

/// How long `--version` and `auth status` may take.
const QUESTION_LIMIT: Duration = Duration::from_secs(20);
/// The most that is kept of an answer.
const ANSWER: u64 = 64 * 1024;

/// A program that speaks Claude Code's command line.
pub(crate) struct Cli {
    /// The program; none if it is not there.
    pub(crate) program: Option<PathBuf>,
    /// What comes before the arguments.
    pub(crate) leading: Vec<String>,
    /// The empty directory of the app's that it runs in.
    pub(crate) workspace: PathBuf,
    /// Variables of the app's environment that it gets beside what every program does.
    pub(crate) passed_on: Vec<String>,
    /// Variables that are set for it.
    pub(crate) environment: Vec<(String, String)>,
    /// How long the rider has to sign in.
    pub(crate) sign_in_limit: Duration,
    /// Signing in is by the browser that the program opens itself: it gets the rider's
    /// environment for it, and no address is passed on.
    pub(crate) signs_in_by_browser: bool,
}

pub(crate) fn cannot_start(error: &io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::NotFound => claude_check::failed(FailureKind::NotInstalled, false),
        io::ErrorKind::PermissionDenied => Failure::new(
            FailureKind::Stopped,
            "Claude Code cannot be started: it may not be run.",
        ),
        _ => Failure::new(
            FailureKind::Stopped,
            "Claude Code cannot be started and needs installing anew.",
        ),
    }
}

/// Ends all that a program started when it is dropped: a program that starts another leaves
/// it running otherwise. The group is struck before the leader is waited for, so its number
/// cannot be anybody else's.
pub(crate) struct Group(Option<Pid>);

impl Group {
    /// The group that a child leads.
    pub(crate) fn of(child: &Child) -> Self {
        Self(
            child
                .id()
                .and_then(|id| Pid::from_raw(i32::try_from(id).ok()?)),
        )
    }

    /// Leaves it be: its leader has been waited for, so the number may be another's.
    pub(crate) fn forget(&mut self) {
        self.0 = None;
    }

    /// Ends it now.
    pub(crate) fn strike(&mut self) {
        if let Some(group) = self.0.take() {
            // It fails if all of them are gone.
            let _ = kill_process_group(group, Signal::KILL);
        }
    }
}

impl Drop for Group {
    fn drop(&mut self) {
        self.strike();
    }
}

impl Cli {
    /// The program with a cleared environment, in an empty directory of the app's.
    pub(crate) fn command(&self) -> Result<Command, Failure> {
        let program = self
            .program
            .as_ref()
            .ok_or_else(|| claude_check::failed(FailureKind::NotInstalled, false))?;
        std::fs::create_dir_all(&self.workspace).map_err(|error| cannot_start(&error))?;
        let mut command = Command::new(program);
        program::clear_environment(&mut command, &self.passed_on);
        command
            .args(&self.leading)
            .current_dir(&self.workspace)
            .envs(self.environment.iter().map(|(key, value)| (key, value)))
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            // It may name files of the user's; nothing of it is used.
            .stderr(Stdio::null())
            .kill_on_drop(true)
            // A Ctrl-C in a terminal is for the app, which ends the child itself.
            .process_group(0);
        Ok(command)
    }

    /// What it prints to a question.
    async fn ask(&self, arguments: &[&str]) -> Result<Vec<u8>, Failure> {
        let mut command = self.command()?;
        command.args(arguments);
        let mut child = command.spawn().map_err(|error| cannot_start(&error))?;
        let mut group = Group::of(&child);
        let mut printed = Vec::new();
        let answered = timeout(QUESTION_LIMIT, async {
            if let Some(output) = child.stdout.take() {
                output.take(ANSWER).read_to_end(&mut printed).await?;
            }
            Ok::<_, io::Error>(())
        })
        .await;
        group.strike();
        let _ = child.wait().await;
        answered
            .map_err(|_| Failure::new(FailureKind::Stalled, "Claude Code does not answer."))?
            .map_err(|error| cannot_start(&error))?;
        Ok(printed)
    }

    /// Has the program forget the account it is signed in to, and says how it stands then.
    pub(crate) async fn sign_out(&self) -> Status {
        // Whatever it printed or ended with, what it says now is what counts.
        match self.ask(&["auth", "logout"]).await {
            Ok(_) => self.status().await,
            Err(failure) => Status::Unavailable(failure),
        }
    }

    /// Whether it is there and logged in. Of what `auth status` prints, which includes the
    /// account, only `loggedIn` is read.
    pub(crate) async fn status(&self) -> Status {
        #[derive(serde::Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct Login {
            logged_in: bool,
        }
        let version = match self.ask(&["--version"]).await {
            Ok(output) => String::from_utf8_lossy(&output).trim().to_owned(),
            Err(failure) => return Status::Unavailable(failure),
        };
        match self.ask(&["auth", "status", "--json"]).await {
            Ok(output) => match serde_json::from_slice::<Login>(&output) {
                Ok(Login { logged_in: false }) => Status::Unavailable(Failure::not_logged_in()),
                // A version without this command is found out by the first message.
                _ => Status::Ready { version },
            },
            Err(failure) => Status::Unavailable(failure),
        }
    }
}
