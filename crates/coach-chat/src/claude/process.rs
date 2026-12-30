//! The child itself: started, fed, watched and ended.

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::PathBuf;
use std::process::Stdio;
use std::time::Duration;

use serde_json::{Value, json};
use tokio::io::{AsyncBufReadExt as _, AsyncReadExt as _, AsyncWriteExt as _, BufReader, Lines};
use tokio::process::{Child, ChildStderr, ChildStdin, ChildStdout, Command};
use tokio::sync::mpsc;
use tokio::task::JoinHandle;
use tokio::time::{Instant, timeout};
use tokio_util::sync::CancellationToken;

use super::ClaudeConfig;
use super::protocol::{Reading, interrupt_line, qualified, user_line};
use crate::backend::{Failure, FailureKind, Said, Start, Status, TurnEvent};
use crate::context;

/// How long a child has to end once its input is closed.
pub(super) const PATIENCE: Duration = Duration::from_secs(2);
/// How long `claude --version` and `claude auth status` may take.
const QUESTION_LIMIT: Duration = Duration::from_secs(20);
/// What of the environment the child gets: what a program needs, and where the
/// login is.
const PASSED_ON: [&str; 8] = [
    "HOME",
    "PATH",
    "USER",
    "LOGNAME",
    "LANG",
    "XDG_RUNTIME_DIR",
    "XDG_CONFIG_HOME",
    "CLAUDE_CONFIG_DIR",
];

/// What the chat coach is told beyond the brief.
const PANEL: &str = "\n\nYou answer in a narrow chat panel: keep it short, without headings or \
                     tables. A call that proposes something waits until the rider has answered, so \
                     say what you propose before you call it. A context block whose first line \
                     begins \"The app asks you\" is the app's own request, made when a ride \
                     has ended and nobody reads yet: do what it says; a proposal then returns \
                     at once as pending, for the rider to answer later. Your context may name the \
                     account's e-mail address: never repeat it, and never write it anywhere.";

struct Running {
    child: Child,
    stdin: ChildStdin,
    lines: Lines<BufReader<ChildStdout>>,
    /// Whether it refused to start because it does not know an option.
    refusal: JoinHandle<bool>,
    /// It has shown what it can use, in an earlier turn.
    is_checked: bool,
    /// It was started to resume a session.
    resumes: bool,
    /// A message has been written to it.
    is_used: bool,
    /// It has no memory of the conversation: it was not started to resume it and has not
    /// yet named a session of its own.
    is_forgetful: bool,
}

/// The conversation and its child.
#[derive(Default)]
pub(super) struct State {
    child: Option<Running>,
    session: Option<String>,
    /// The rider's choice; empty for the configured one.
    model: String,
    /// The same for the effort.
    effort: String,
}

/// The file that tells the child of the app's server.
pub(super) fn secret_file(config: &ClaudeConfig) -> PathBuf {
    let directory = config.secret_directory.as_ref();
    directory
        .unwrap_or(&config.directory)
        .join(format!("coach-mcp-{}.json", std::process::id()))
}

fn write_secret(config: &ClaudeConfig) -> io::Result<PathBuf> {
    use std::io::Write as _;
    use std::os::unix::fs::OpenOptionsExt as _;

    let path = secret_file(config);
    // Made anew, so that the permissions are ours.
    match fs::remove_file(&path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let servers = json!({"mcpServers": {coach_mcp::SERVER_NAME: {
        "type": "http",
        "url": config.server.url,
        "headers": {"Authorization": format!("Bearer {}", config.server.secret)},
        // A proposal waits for the rider.
        "timeout": u64::try_from(config.tool_limit.as_millis()).unwrap_or(u64::MAX),
    }}});
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&path)?;
    file.write_all(servers.to_string().as_bytes())?;
    Ok(path)
}

/// Where programs are looked for. The apps of macOS are given a path without the places
/// that programs are installed in.
fn search_path() -> Vec<PathBuf> {
    const OF_MACOS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/bin"));
    let others = OF_MACOS.iter().filter(|_| cfg!(target_os = "macos"));
    std::env::split_paths(&path)
        .chain(home)
        .chain(others.map(PathBuf::from))
        .collect()
}

fn program(config: &ClaudeConfig) -> Option<PathBuf> {
    if let Some(program) = &config.program {
        return program.is_file().then(|| program.clone());
    }
    search_path()
        .into_iter()
        .map(|directory| directory.join("claude"))
        .find(|candidate| candidate.is_file())
}

/// Whether there is no `claude` to be run.
pub(super) fn is_missing(config: &ClaudeConfig) -> bool {
    program(config).is_none()
}

/// A `claude` with a cleared environment, in an empty directory of the app's.
pub(super) fn command(config: &ClaudeConfig) -> Result<Command, Failure> {
    let program = program(config).ok_or_else(Failure::not_installed)?;
    let workspace = config.directory.join("workspace");
    fs::create_dir_all(&workspace).map_err(|error| cannot_start(&error))?;
    let passed: Vec<(&str, OsString)> = PASSED_ON
        .iter()
        .filter_map(|&key| Some((key, std::env::var_os(key)?)))
        .collect();
    let mut command = Command::new(program);
    command
        .current_dir(workspace)
        .env_clear()
        .envs(passed)
        // No notes of earlier sessions, no instruction files, and nothing about
        // this computer, whose paths hold the rider's name.
        .env("CLAUDE_CODE_DISABLE_AUTO_MEMORY", "1")
        .env("CLAUDE_CODE_DISABLE_CLAUDE_MDS", "1")
        .env("CLAUDE_CODE_DISABLE_ENVIRONMENT_INFO", "1")
        // A rider does not wait through ten tries.
        .env("CLAUDE_CODE_MAX_RETRIES", "3")
        .env("DISABLE_AUTOUPDATER", "1")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        // It may name files of the user's; nothing of it is used.
        .stderr(Stdio::null())
        .kill_on_drop(true)
        // A Ctrl-C in a terminal is for the app, which ends the child itself.
        .process_group(0);
    if cfg!(target_os = "macos")
        && let Ok(path) = std::env::join_paths(search_path())
    {
        // It may be a script that needs another program from there.
        command.env("PATH", path);
    }
    Ok(command)
}

pub(super) fn cannot_start(error: &io::Error) -> Failure {
    match error.kind() {
        io::ErrorKind::NotFound => Failure::not_installed(),
        io::ErrorKind::PermissionDenied => Failure::new(
            FailureKind::Stopped,
            "Claude Code cannot be started: it may not be run.",
        ),
        _ => Failure::new(
            FailureKind::Stopped,
            "Claude Code cannot be started. Install it again.",
        ),
    }
}

/// Whether the child says on its way out that it does not know an option. What it says may
/// name files of the user's: nothing of it is kept or shown.
async fn refuses(mut errors: ChildStderr) -> bool {
    const MOST: u64 = 4096;
    let mut said = Vec::new();
    let _ = (&mut errors).take(MOST).read_to_end(&mut said).await;
    // The rest is read as well, or a talkative child would wait for it.
    let _ = tokio::io::copy(&mut errors, &mut tokio::io::sink()).await;
    String::from_utf8_lossy(&said).contains("unknown option")
}

fn spawn(
    config: &ClaudeConfig,
    (model, effort): (&str, &str),
    session: Option<&str>,
) -> Result<Running, Failure> {
    let or = |chosen: &str, usual: &str| if chosen.is_empty() { usual } else { chosen }.to_owned();
    let mut command = command(config)?;
    let servers = write_secret(config).map_err(|error| cannot_start(&error))?;
    let allowed: Vec<String> = coach_mcp::tools()
        .iter()
        .map(|tool| qualified(tool.name))
        .collect();
    command
        .args(["-p", "--input-format", "stream-json"])
        .args(["--output-format", "stream-json", "--verbose"])
        .arg("--include-partial-messages")
        .arg("--strict-mcp-config")
        .arg("--mcp-config")
        .arg(servers)
        .args(["--setting-sources", "", "--tools", ""])
        .args(["--disable-slash-commands", "--no-chrome"])
        // Anything not allowed here is refused, never asked about.
        .args(["--permission-mode", "dontAsk"])
        .args(["--allowedTools", &allowed.join(",")])
        .args(["--model", &or(model, &config.model)])
        .args(["--effort", &or(effort, &config.effort)])
        .args(["--system-prompt", &format!("{}{PANEL}", coach_mcp::brief())])
        .stdin(Stdio::piped())
        .stderr(Stdio::piped());
    if let Some(session) = session {
        command.args(["--resume", session]);
    }
    let mut child = command.spawn().map_err(|error| cannot_start(&error))?;
    let pipes = (child.stdin.take(), child.stdout.take(), child.stderr.take());
    let (Some(stdin), Some(stdout), Some(stderr)) = pipes else {
        return Err(Failure::new(
            FailureKind::Stopped,
            "Claude Code cannot be spoken to.",
        ));
    };
    Ok(Running {
        child,
        stdin,
        lines: BufReader::new(stdout).lines(),
        refusal: tokio::spawn(refuses(stderr)),
        is_checked: false,
        resumes: session.is_some(),
        is_used: false,
        is_forgetful: session.is_none(),
    })
}

impl Running {
    async fn write(&mut self, line: &str) -> io::Result<()> {
        self.stdin.write_all(line.as_bytes()).await?;
        self.stdin.flush().await
    }

    async fn end(self) {
        let Self {
            mut child, stdin, ..
        } = self;
        drop(stdin);
        if timeout(PATIENCE, child.wait()).await.is_err() {
            let _ = child.kill().await;
        }
    }
}

/// How one attempt at a turn went.
enum Attempt {
    Over(TurnEvent),
    /// The session to resume is not there.
    SessionLost,
}

impl State {
    /// Another conversation: the child knows the one before. One that was started for
    /// just this and has not been spoken to is kept.
    pub(super) async fn begin(&mut self, start: Start) {
        let is_unused = self.child.as_ref().is_some_and(|child| !child.is_used);
        let is_same = self.session == start.session
            && self.model == start.model
            && self.effort == start.effort;
        if !(is_unused && is_same) {
            self.stop().await;
        }
        self.session = start.session;
        self.model = start.model;
        self.effort = start.effort;
    }

    pub(super) async fn stop(&mut self) {
        if let Some(child) = self.child.take() {
            child.end().await;
        }
    }

    /// Ends the child at once.
    async fn kill(&mut self) {
        if let Some(mut running) = self.child.take() {
            let _ = running.child.kill().await;
        }
    }

    /// Sends a message and passes on what comes, up to the last event, which is
    /// returned.
    pub(super) async fn turn(
        &mut self,
        config: &ClaudeConfig,
        said: &Said,
        cancel: &CancellationToken,
        events: &mpsc::Sender<TurnEvent>,
    ) -> TurnEvent {
        match self.attempt(config, said, cancel, events).await {
            Attempt::Over(last) => last,
            Attempt::SessionLost => {
                self.session = None;
                match self.attempt(config, said, cancel, events).await {
                    Attempt::Over(last) => last,
                    Attempt::SessionLost => TurnEvent::Failed(stopped()),
                }
            }
        }
    }

    /// One go at a turn: the child is there, it is given the message, it is
    /// listened to, and what that came to is dealt with.
    async fn attempt(
        &mut self,
        config: &ClaudeConfig,
        said: &Said,
        cancel: &CancellationToken,
        events: &mpsc::Sender<TurnEvent>,
    ) -> Attempt {
        if cancel.is_cancelled() {
            return Attempt::Over(TurnEvent::Cancelled);
        }
        let is_resuming = match self.ready(config) {
            Ok(is_resuming) => is_resuming,
            Err(failure) => return Attempt::Over(TurnEvent::Failed(failure)),
        };
        self.give(said).await;
        let mut turn = Turn::new(config, cancel);
        turn.reading.is_checked = self.child.as_ref().is_some_and(|child| child.is_checked);
        let ending = self.listen(&mut turn, events).await;
        self.conclude(ending, &turn, is_resuming).await
    }

    /// Starts a child if none runs. Says whether it was started to resume a session and
    /// has not answered yet: a failure before its first word would then be the session's.
    pub(super) fn ready(&mut self, config: &ClaudeConfig) -> Result<bool, Failure> {
        if let Some(running) = self.child.as_mut() {
            if running.is_used {
                return Ok(false);
            }
            // One that waited may have gone meanwhile: another takes its place.
            if matches!(running.child.try_wait(), Ok(None)) {
                return Ok(running.resumes);
            }
            self.child = None;
        }
        let is_resuming = self.session.is_some();
        self.child = Some(spawn(
            config,
            (&self.model, &self.effort),
            self.session.as_deref(),
        )?);
        Ok(is_resuming)
    }

    /// Hands the child the message, after what it has forgotten if it has.
    async fn give(&mut self, said: &Said) {
        let Some(child) = self.child.as_mut() else {
            return;
        };
        child.is_used = true;
        let message = match &said.if_forgotten {
            Some(forgotten) if child.is_forgetful => context::with(forgotten, &said.text),
            _ => said.text.clone(),
        };
        // If it is gone, the end of its output tells; if it does not read, the
        // silence does.
        let _ = timeout(PATIENCE, child.write(&user_line(&message))).await;
    }

    /// Reads what the child says and passes it on, until the turn or the child is
    /// over or too long has passed.
    async fn listen(&mut self, turn: &mut Turn<'_>, events: &mpsc::Sender<TurnEvent>) -> Ending {
        loop {
            let deadline = turn.deadline();
            let Some(child) = self.child.as_mut() else {
                return Ending::Closed;
            };
            let line = tokio::select! {
                line = child.lines.next_line() => line,
                () = turn.cancel.cancelled(), if turn.interrupted.is_none() => {
                    let _ = timeout(PATIENCE, child.write(&interrupt_line())).await;
                    turn.interrupted = Some(Instant::now());
                    continue;
                }
                () = tokio::time::sleep_until(deadline) => return Ending::TimedOut,
            };
            let Ok(Some(line)) = line else {
                return Ending::Closed;
            };
            // Anything that is not a line of the protocol is passed over, and is no
            // sign of life.
            let Ok(line) = serde_json::from_str::<Value>(&line) else {
                continue;
            };
            if line["type"].is_string() {
                turn.heard = Instant::now();
            }
            let was_begun = turn.reading.is_begun;
            let events_of_line = turn.reading.read(&line);
            if let Some(child) = self.child.as_mut() {
                child.is_checked = turn.reading.is_checked;
            }
            for event in events_of_line {
                if let TurnEvent::Session(session) = &event {
                    self.session = Some(session.clone());
                    if let Some(child) = self.child.as_mut() {
                        child.is_forgetful = false;
                    }
                }
                if event.is_last() {
                    return Ending::Said { event, was_begun };
                }
                let _ = events.send(event).await;
            }
        }
    }

    /// What the end of the listening means for the turn and for the child.
    async fn conclude(&mut self, ending: Ending, turn: &Turn<'_>, is_resuming: bool) -> Attempt {
        let is_interrupted = turn.interrupted.is_some();
        match ending {
            Ending::TimedOut => {
                self.kill().await;
                Attempt::Over(if is_interrupted {
                    TurnEvent::Cancelled
                } else {
                    TurnEvent::Failed(Failure::new(
                        FailureKind::Stalled,
                        "The coach did not finish in time. Try again.",
                    ))
                })
            }
            Ending::Closed => {
                let is_refused = match self.child.take() {
                    Some(mut running) => {
                        // Waited for, so that nothing is left of it.
                        let _ = timeout(PATIENCE, running.child.wait()).await;
                        let refusal = timeout(PATIENCE, running.refusal).await;
                        matches!(refusal, Ok(Ok(true)))
                    }
                    None => false,
                };
                if is_interrupted {
                    Attempt::Over(TurnEvent::Cancelled)
                } else if is_refused && !turn.reading.is_begun {
                    // Before the conversation is given up for lost: it is not to blame.
                    Attempt::Over(TurnEvent::Failed(outdated()))
                } else if is_resuming && !turn.reading.is_begun {
                    Attempt::SessionLost
                } else {
                    Attempt::Over(TurnEvent::Failed(stopped()))
                }
            }
            // The child answered the interrupt and goes on.
            Ending::Said { .. } if is_interrupted => Attempt::Over(TurnEvent::Cancelled),
            Ending::Said { event, was_begun } => {
                if !matches!(event, TurnEvent::Ended(_)) {
                    // A child that failed is not trusted to do better, nor to pick
                    // up a new login.
                    self.kill().await;
                    if is_resuming && !was_begun && !turn.reading.is_begun {
                        return Attempt::SessionLost;
                    }
                }
                Attempt::Over(event)
            }
        }
    }
}

/// How the listening to a child ended.
enum Ending {
    /// It said the turn is over; whether it had begun to answer before that line.
    Said { event: TurnEvent, was_begun: bool },
    /// Its output is closed.
    Closed,
    /// It took too long.
    TimedOut,
}

/// What is known of the turn that is listened to.
struct Turn<'a> {
    config: &'a ClaudeConfig,
    cancel: &'a CancellationToken,
    reading: Reading,
    heard: Instant,
    end: Instant,
    interrupted: Option<Instant>,
}

impl<'a> Turn<'a> {
    fn new(config: &'a ClaudeConfig, cancel: &'a CancellationToken) -> Self {
        let now = Instant::now();
        Self {
            config,
            cancel,
            reading: Reading::default(),
            heard: now,
            end: now + config.turn_limit,
            interrupted: None,
        }
    }

    /// When waiting for the next line ends.
    fn deadline(&self) -> Instant {
        let limit = if self.reading.calls.is_empty() {
            self.config.silence_limit
        } else {
            self.config.tool_limit
        };
        self.interrupted.map_or_else(
            || self.end.min(self.heard + limit),
            |at| at + self.config.interrupt_limit,
        )
    }
}

fn outdated() -> Failure {
    Failure::new(FailureKind::Outdated, "Update Claude Code, then try again.")
}

fn stopped() -> Failure {
    Failure::new(
        FailureKind::Stopped,
        "Claude Code stopped without an answer. Try again.",
    )
}

/// What `claude` prints to a question.
async fn ask(config: &ClaudeConfig, arguments: &[&str]) -> Result<Vec<u8>, Failure> {
    let mut command = command(config)?;
    command.args(arguments);
    let output = timeout(QUESTION_LIMIT, command.output())
        .await
        .map_err(|_| Failure::new(FailureKind::Stalled, "Claude Code does not answer."))?
        .map_err(|error| cannot_start(&error))?;
    Ok(output.stdout)
}

/// Whether it is there and logged in. Of what `claude auth status` prints, which
/// includes the account, only `loggedIn` is read.
pub(super) async fn status(config: &ClaudeConfig) -> Status {
    #[derive(serde::Deserialize)]
    #[serde(rename_all = "camelCase")]
    struct Login {
        logged_in: bool,
    }
    let version = match ask(config, &["--version"]).await {
        Ok(output) => String::from_utf8_lossy(&output).trim().to_owned(),
        Err(failure) => return Status::Unavailable(failure),
    };
    match ask(config, &["auth", "status", "--json"]).await {
        Ok(output) => match serde_json::from_slice::<Login>(&output) {
            Ok(Login { logged_in: false }) => Status::Unavailable(Failure::not_logged_in()),
            // A version without this command is found out by the first message.
            _ => Status::Ready { version },
        },
        Err(failure) => Status::Unavailable(failure),
    }
}
