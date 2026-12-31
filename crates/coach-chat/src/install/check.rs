//! Asks a program its version, which is how it is known to run on this computer.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, kill_process_group};
use tokio_util::sync::CancellationToken;

use super::failure::{InstallErrorKind, Stop};
use crate::program;

const LOOK: Duration = Duration::from_millis(20);
/// A file just written can be held open a moment by a child that another thread has just
/// begun; this often it is tried again.
const BUSY: usize = 50;

fn start(path: &Path) -> io::Result<Child> {
    let mut command = tokio::process::Command::new(path);
    program::clear_environment(&mut command, &[] as &[&str]);
    let mut command = command.into_std();
    command
        .arg("--version")
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .process_group(0);
    let mut tries = 0;
    loop {
        match command.spawn() {
            Err(error) if error.kind() == io::ErrorKind::ExecutableFileBusy && tries < BUSY => {
                tries += 1;
                thread::sleep(LOOK);
            }
            started => return started,
        }
    }
}

/// The version the program says, or nothing if what it says holds none. Fails if it does not
/// run, or has not ended within `limit`; then it is killed with all it started.
pub(super) fn version(
    path: &Path,
    limit: Duration,
    cancel: &CancellationToken,
) -> Result<Option<String>, Stop> {
    let does_not = |seen: &dyn std::fmt::Display| Stop::new(InstallErrorKind::DoesNotRun, seen);
    let mut child = start(path).map_err(|error| does_not(&error))?;
    let (sender, said) = mpsc::channel();
    if let Some(output) = child.stdout.take() {
        thread::spawn(move || {
            let mut text = Vec::new();
            // What came before an error counts.
            let _ = output.take(4096).read_to_end(&mut text);
            let _ = sender.send(text);
        });
    }
    let deadline = Instant::now() + limit;
    let status = loop {
        match child.try_wait() {
            Ok(Some(status)) => break status,
            Ok(None) if !cancel.is_cancelled() && Instant::now() < deadline => thread::sleep(LOOK),
            waited => {
                // Before it is waited for: until then nobody else can have its number.
                if let Some(group) = Pid::from_raw(child.id().cast_signed()) {
                    let _ = kill_process_group(group, Signal::KILL);
                }
                let _ = child.wait();
                return Err(match waited {
                    _ if cancel.is_cancelled() => Stop::Cancelled,
                    Err(error) => does_not(&error),
                    Ok(_) => does_not(&"it did not end"),
                });
            }
        }
    };
    if !status.success() {
        return Err(does_not(&status));
    }
    let said = said
        .recv_timeout(Duration::from_secs(1))
        .unwrap_or_default();
    Ok(String::from_utf8_lossy(&said)
        .split_whitespace()
        .find(|word| word.starts_with(|c: char| c.is_ascii_digit()))
        .map(str::to_owned))
}
