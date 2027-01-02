//! Starting a host that outlives whoever starts it.

use std::ffi::OsString;
use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

use coach_app_core::DataDir;
use coach_record::store::RideStore;
use rustix::process::{Pid, Signal, kill_process};
use tokio::net::UnixStream;
use tokio::time::{Instant, sleep, timeout};

use crate::BUILD;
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

/// What a host that cannot start puts before the line of its log that is for the rider: a
/// plain sentence, after the line that says the cause.
pub const FOR_THE_RIDER: &str = "for the rider: ";

/// No host could be started. Its text is for the rider; what lies under it is in the log.
#[derive(Debug, thiserror::Error)]
pub enum StartHostError {
    /// The program cannot be run.
    #[error("Coach's background program cannot be started.")]
    Program {
        /// Which.
        program: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The data directory cannot be made or written in.
    #[error("Coach cannot write in its data folder, {}.", .data.display())]
    Data {
        /// Which.
        data: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// It ended at once.
    #[error("Coach's background program did not start. {}", ended(.said.as_deref(), .log))]
    Ended {
        /// What it says to the rider, if it did.
        said: Option<String>,
        /// Where the rest is.
        log: PathBuf,
    },
    /// It does not answer.
    #[error("Coach's background program does not answer; what it says is in {}", .0.display())]
    TimeOut(PathBuf),
}

fn ended(said: Option<&str>, log: &Path) -> String {
    match said {
        Some(said) => said.to_owned(),
        None => format!("What it says is in {}.", log.display()),
    }
}

/// The address of the host of a data directory if one listens there.
pub async fn find(runtime: &RuntimeDir, data: &Path) -> Option<HostAddress> {
    let address = runtime.address(data).ok()??;
    // A host that was killed leaves its file.
    let stream = UnixStream::connect(&address.socket).await.ok()?;
    // And the next host listens at the same place. It takes the old file away before it
    // listens, but the file may have been read here before that: the address is of the host
    // that listens only if the process at the other end is the one the file names. Where the
    // system does not tell who is there, the file is believed.
    let listening = stream.peer_cred().ok()?.pid();
    let is_named = listening.is_none_or(|pid| u32::try_from(pid) == Ok(address.pid));
    is_named.then_some(address)
}

/// Whether a ride is being recorded in a data directory. Asked of the recording and not
/// of the host, which may be of any build.
fn has_ride(data: &Path) -> bool {
    let rides = RideStore::new(DataDir::at(data).rides()).rides();
    rides
        .unwrap_or_default()
        .iter()
        .any(|ride| !ride.state().finished && ride.is_being_recorded().unwrap_or(false))
}

/// Asks a host to end. It lets go of everything itself.
async fn stop(address: &HostAddress) -> io::Result<()> {
    // The process at the other end, whatever the file says.
    let stream = UnixStream::connect(&address.socket).await?;
    let process = stream.peer_cred()?.pid().and_then(Pid::from_raw);
    let process = process.ok_or(io::ErrorKind::NotFound)?;
    Ok(kill_process(process, Signal::TERM)?)
}

/// Finds the host of a data directory, or starts one and waits until it listens.
///
/// A host of another [build](BUILD) is ended and one of this build started, unless it has
/// a ride: then it stays, and its address says which build it is.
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
    // Once: a program that was named may be of another build for good.
    let mut may_replace = true;
    while Instant::now() < end {
        if let Some(address) = find(runtime, data).await {
            let is_ours = address.build == BUILD || child.is_some();
            if is_ours || !may_replace || has_ride(data) {
                return Ok(address);
            }
            may_replace = false;
            // One that cannot be ended is better than none.
            if stop(&address).await.is_err() {
                return Ok(address);
            }
            wait_until_gone(&address).await;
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
            Some(_) => {
                let written = fs::read_to_string(&log).unwrap_or_default();
                let said = written
                    .lines()
                    .rev()
                    .find_map(|line| line.strip_prefix(FOR_THE_RIDER))
                    .map(str::to_owned);
                return Err(StartHostError::Ended { said, log });
            }
        }
    }
    Err(StartHostError::TimeOut(log))
}

/// Waits until a host that was asked to end takes no more clients. It may be busy with
/// the trainer after that, and has the lock until it is done.
async fn wait_until_gone(address: &HostAddress) {
    let gone = async {
        while UnixStream::connect(&address.socket).await.is_ok() {
            sleep(LOOK).await;
        }
    };
    let _ = timeout(PATIENCE, gone).await;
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
        .map_err(|source| {
            let program = starter.program.clone();
            note(
                log,
                &format!("{} cannot be started: {source}", program.display()),
            );
            StartHostError::Program { program, source }
        })
}

/// Adds a line to the log, if it can be written.
fn note(log: &Path, line: &str) {
    if let Ok(mut file) = File::options().append(true).open(log) {
        let _ = writeln!(file, "error: {line}");
    }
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

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::place::Endpoint;

    /// A host that was killed leaves its file, and the next host listens at the same place:
    /// whoever read the file just before would take the old address, with its secret, for
    /// the new host's, and be refused.
    #[tokio::test]
    async fn an_address_is_of_the_host_that_listens_only_if_the_file_names_it() {
        let root = tempfile::tempdir().unwrap();
        let runtime = RuntimeDir::at(root.path().join("coach"));
        let data = root.path().join("data");
        let endpoint = Endpoint::open(&runtime, &data, &coach_app_core::counted_ids()).unwrap();
        assert_eq!(
            find(&runtime, &data).await.as_ref(),
            Some(&endpoint.address)
        );

        // The file of a host that is no more, while this process listens there.
        let left = HostAddress {
            pid: endpoint.address.pid + 1,
            ..endpoint.address.clone()
        };
        let file = runtime.address_file(&data);
        fs::write(&file, serde_json::to_vec(&left).unwrap()).unwrap();
        assert_eq!(runtime.address(&data).unwrap(), Some(left));
        assert_eq!(find(&runtime, &data).await, None);
    }
}
