//! The agent's program: started, and ended with all that it started itself.

use std::fs;
use std::path::PathBuf;
use std::pin::pin;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;

use rustix::process::{
    Pid, Signal, WaitId, WaitIdOptions, kill_process_group, test_kill_process_group, waitid,
};
use tokio::process::{Child, Command};
use tokio::signal::unix::{self, SignalKind};
use tokio::task::JoinSet;
use tokio::time::{Instant, sleep, sleep_until, timeout, timeout_at};
use tokio_util::sync::CancellationToken;

use super::AcpConfig;
use super::connection::{Heard, Hearing, Opening, Purpose, Talk, connect};
use super::failure;
use super::watch::Watch;
use crate::backend::{Failure, FailureKind};
use crate::program;

/// How long an agent has to end once its input is closed.
const PATIENCE: Duration = Duration::from_secs(2);
/// How long all that an agent started has, from when its input was closed, to end by itself.
/// Claude's adapter ends as soon as it has told Claude Code to, which may still be writing its
/// files. Shorter than the host waits for the chat to end.
const ENDING: Duration = Duration::from_secs(3);
/// How often it is looked whether they have.
const LOOK: Duration = Duration::from_millis(20);
/// How long nothing may come any more from an agent that has ended, before that is the end of
/// its output. It usually ends at once; a process of its own can hold it open.
const LAST_WORDS: Duration = Duration::from_secs(1);

/// An agent's processes: the one the app started, which leads a group, and what that one
/// started.
struct Group {
    child: Child,
    /// The group, until it is struck or seen to be empty. Its number is the leader's, which
    /// nobody else can get before the leader has been waited for and the group has no member
    /// left: so the group is struck before the leader is waited for, or while it has members.
    group: Option<Pid>,
    /// Told whenever a process of the app's has ended.
    ends: Option<unix::Signal>,
}

impl Group {
    /// Whether the leader has ended. It is not waited for by that: its number stays its own.
    fn has_ended(&self) -> bool {
        let options = WaitIdOptions::EXITED | WaitIdOptions::NOWAIT | WaitIdOptions::NOHANG;
        self.group
            .is_none_or(|leader| !matches!(waitid(WaitId::Pid(leader), options), Ok(None)))
    }

    /// Until the leader has ended.
    async fn ended(&mut self) {
        while !self.has_ended() {
            match &mut self.ends {
                // One that comes between the look and this is kept.
                Some(ends) => drop(ends.recv().await),
                None => std::future::pending().await,
            }
        }
    }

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

    /// As [`end`](Self::end), but what the leader started has until `by` to end by itself.
    async fn end_by(mut self, by: Instant) {
        if timeout_at(by, self.ended()).await.is_err() {
            return self.end().await;
        }
        let _ = timeout(PATIENCE, self.child.wait()).await;
        while let Some(group) = self.group {
            // It fails if all of them are gone: then the number may become another's.
            if test_kill_process_group(group).is_err() {
                self.group = None;
            } else if Instant::now() < by {
                sleep(LOOK).await;
            } else {
                self.strike();
            }
        }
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
    hearing: Hearing,
    /// Since when it has ended and nothing more was heard.
    ended: Option<Instant>,
    /// Its session, once it has one.
    pub(super) talk: Option<Talk>,
    /// When it has to have one.
    pub(super) opens_by: Instant,
    /// It was asked to take a session up.
    pub(super) is_resuming: bool,
    /// A message has been given to it.
    pub(super) is_used: bool,
    /// What it has shown of itself.
    pub(super) watch: Watch,
}

/// The next thing that is heard, or none once the speaker has ended and nothing was heard for
/// [a while](LAST_WORDS) after that. `ended` is since when that is so; it is kept from one call to
/// the next, also if a call is given up.
async fn next_or_end<T>(
    next: impl Future<Output = Option<T>>,
    end: impl Future<Output = ()>,
    ended: &mut Option<Instant>,
) -> Option<T> {
    let (mut next, mut end) = (pin!(next), pin!(end));
    loop {
        let since = *ended;
        tokio::select! {
            biased;
            heard = &mut next => {
                *ended = since.map(|_| Instant::now());
                return heard;
            }
            () = &mut end, if since.is_none() => *ended = Some(Instant::now()),
            () = sleep_until(since.unwrap_or_else(Instant::now) + LAST_WORDS),
                if since.is_some() => return None,
        }
    }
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
        config.prepare_folders().map_err(cannot)?;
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
        let group = Group {
            child,
            group,
            ends: unix::signal(SignalKind::child()).ok(),
        };
        let pipes = pipes.ok_or_else(|| failure::of(profile, FailureKind::Stopped))?;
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
            ended: None,
            talk: None,
            opens_by: Instant::now() + config.start_limit,
            is_resuming: false,
            is_used: false,
            watch: Watch::new(profile.start_check, profile.mode.clone()),
        })
    }

    /// The next thing it says; none if it is gone. What it said before it ended comes first.
    pub(super) async fn next(&mut self) -> Option<Heard> {
        next_or_end(self.hearing.next(), self.group.ended(), &mut self.ended).await
    }

    /// The next thing that it has said already, or that it is gone.
    pub(super) fn waiting(&mut self) -> Option<Option<Heard>> {
        let heard = self.hearing.waiting();
        heard.or_else(|| self.group.has_ended().then_some(None))
    }

    /// Closes its input, by which it knows to end, and kills what is still there after a
    /// moment.
    pub(super) async fn stop(mut self) {
        let by = Instant::now() + ENDING;
        self.close.cancel();
        // Its output ends when it does.
        let _ = timeout(PATIENCE, async { while self.next().await.is_some() {} }).await;
        drop(self.connection);
        self.group.end_by(by).await;
    }

    /// Ends it now.
    pub(super) async fn kill(self) {
        drop(self.connection);
        self.group.end().await;
    }
}

#[cfg(test)]
mod tests {
    use std::future::{pending, ready};

    use tokio::sync::mpsc;
    use tokio::time::sleep;

    use super::*;

    #[tokio::test(start_paused = true)]
    async fn the_last_words_are_heard_for_as_long_as_they_come() {
        let (speaker, mut words) = mpsc::unbounded_channel();
        tokio::spawn(async move {
            for word in 0..5 {
                sleep(LAST_WORDS * 4 / 5).await;
                let _ = speaker.send(word);
            }
            // Something holds the line open.
            pending::<()>().await;
            drop(speaker);
        });
        let began = Instant::now();
        let mut ended = None;
        // It has ended before the first of them.
        for word in 0..5 {
            let heard = next_or_end(words.recv(), ready(()), &mut ended).await;
            assert_eq!(heard, Some(word));
        }
        let heard = next_or_end(words.recv(), ready(()), &mut ended).await;
        assert_eq!(heard, None);
        assert!(began.elapsed() >= LAST_WORDS * 5);

        // One that has not ended is waited for.
        let mut ended = None;
        let waiting = next_or_end(words.recv(), pending(), &mut ended);
        assert!(timeout(LAST_WORDS * 100, waiting).await.is_err());
    }
}
