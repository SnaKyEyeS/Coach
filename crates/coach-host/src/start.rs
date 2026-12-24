//! Starting a host that outlives whoever starts it.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use tokio::net::UnixStream;
use tokio::time::{Instant, sleep};

use crate::place::{HostAddress, RuntimeDir, plain};

/// The exit code of a host that finds another one on its data directory.
pub const ALREADY_RUNNING: u8 = 3;
/// How long to try: a host that is just ending may need this long to let a trainer
/// go that does not answer.
const PATIENCE: Duration = Duration::from_secs(50);
const LOOK: Duration = Duration::from_millis(20);
/// How long to wait when another host has the directory and cannot be reached: it is
/// starting or ending.
const AGAIN: Duration = Duration::from_millis(250);

/// How to start a host.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Starter {
    /// The program.
    pub program: PathBuf,
    /// What it is told besides the directory, such as `--sim`.
    pub arguments: Vec<OsString>,
}

impl Starter {
    /// The product's: `$COACH_HOST`, else `coach-host` beside the program that runs,
    /// else the one on the search path.
    #[must_use]
    pub fn usual() -> Self {
        let named = std::env::var_os("COACH_HOST").map(PathBuf::from);
        let beside = || {
            let program = std::env::current_exe().ok()?.with_file_name("coach-host");
            program.is_file().then_some(program)
        };
        Self {
            program: named.or_else(beside).unwrap_or_else(|| "coach-host".into()),
            arguments: Vec::new(),
        }
    }
}

/// No host could be started.
#[derive(Debug, thiserror::Error)]
pub enum StartHostError {
    /// The program cannot be run.
    #[error("{} cannot be started: {source}", .program.display())]
    Program {
        /// Which.
        program: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The data directory cannot be made or written in.
    #[error("{}: {source}", .data.display())]
    Data {
        /// Which.
        data: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// It ended at once.
    #[error("Coach's background program did not start: {0}")]
    Ended(String),
    /// It does not answer.
    #[error("Coach's background program does not answer; what it says is in {}", .0.display())]
    TimeOut(PathBuf),
}

/// The address of the host of a data directory if one listens there.
pub async fn find(runtime: &RuntimeDir, data: &Path) -> Option<HostAddress> {
    let address = runtime.address(data).ok()??;
    // A host that was killed leaves its file.
    UnixStream::connect(&address.socket).await.ok()?;
    Some(address)
}

/// Finds the host of a data directory, or starts one and waits until it listens.
///
/// # Errors
/// [`StartHostError`].
pub async fn ensure(
    runtime: &RuntimeDir,
    data: &Path,
    starter: &Starter,
) -> Result<HostAddress, StartHostError> {
    let data = &plain(data);
    let log = data.join("host.log");
    let end = Instant::now() + PATIENCE;
    let mut child: Option<Child> = None;
    while Instant::now() < end {
        if let Some(address) = find(runtime, data).await {
            return Ok(address);
        }
        let exited = match &mut child {
            None => {
                child = Some(spawn(runtime, data, &log, starter)?);
                None
            }
            Some(child) => child.try_wait().ok().flatten(),
        };
        match exited {
            None => sleep(LOOK).await,
            Some(status) if status.code() == Some(ALREADY_RUNNING.into()) => {
                sleep(AGAIN).await;
                child = None;
            }
            Some(status) => {
                let said = fs::read_to_string(&log).unwrap_or_default();
                let last = said.lines().last().map(str::to_owned);
                return Err(StartHostError::Ended(
                    last.unwrap_or_else(|| status.to_string()),
                ));
            }
        }
    }
    Err(StartHostError::TimeOut(log))
}

fn spawn(
    runtime: &RuntimeDir,
    data: &Path,
    log: &Path,
    starter: &Starter,
) -> Result<Child, StartHostError> {
    let (output, errors) = open_log(log).map_err(|source| StartHostError::Data {
        data: data.to_owned(),
        source,
    })?;
    Command::new(&starter.program)
        .args(["run", "--detached", "--data-dir"])
        .arg(data)
        .arg("--runtime-dir")
        .arg(runtime.path())
        .args(&starter.arguments)
        .stdin(Stdio::null())
        .stdout(output)
        .stderr(errors)
        .spawn()
        .map_err(|source| StartHostError::Program {
            program: starter.program.clone(),
            source,
        })
}

/// Opens the log of the next host, twice. The one before stays: it may tell why that
/// one ended.
fn open_log(log: &Path) -> io::Result<(File, File)> {
    if let Some(directory) = log.parent() {
        fs::create_dir_all(directory)?;
    }
    match fs::rename(log, log.with_extension("log.1")) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
        _ => {}
    }
    let file = File::create(log)?;
    Ok((file.try_clone()?, file))
}
