//! Asks a program its version, which is how it is known to run on this computer.

use std::io::{self, Read};
use std::os::unix::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Stdio};
use std::sync::mpsc;
use std::thread;
use std::time::{Duration, Instant};

use rustix::process::{Pid, Signal, WaitId, WaitIdOptions, kill_process_group, waitid};
use tokio_util::sync::CancellationToken;

use super::failure::{InstallErrorKind, Stop};
use crate::program;

const LOOK: Duration = Duration::from_millis(20);
/// A file just written can be held open a moment by a child that another thread has just
/// begun; this often it is tried again.
const BUSY: usize = 50;

fn start(
    path: &Path,
    leading: &[String],
    work: &Path,
    settings: Option<(&str, &PathBuf)>,
) -> io::Result<Child> {
    let mut command = tokio::process::Command::new(path);
    program::clear_environment(&mut command, &[] as &[&str]);
    let mut command = command.into_std();
    command
        .args(leading)
        .arg("--version")
        .current_dir(work)
        .envs(settings)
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

/// The version the program says when asked with `leading` before the question, or nothing if
/// what it says holds none. Fails if it does not run, or has not ended within `limit`. Either
/// way, whatever it started is ended with it.
pub(super) fn version(
    path: &Path,
    leading: &[String],
    work: &Path,
    settings: Option<(&str, &PathBuf)>,
    limit: Duration,
    cancel: &CancellationToken,
) -> Result<Option<String>, Stop> {
    let does_not = |seen: &dyn std::fmt::Display| Stop::new(InstallErrorKind::DoesNotRun, seen);
    let mut child = start(path, leading, work, settings).map_err(|error| does_not(&error))?;
    let (sender, said) = mpsc::channel();
    if let Some(output) = child.stdout.take() {
        thread::spawn(move || {
            let mut text = Vec::new();
            // What came before an error counts.
            let mut output = output;
            let _ = output.by_ref().take(4096).read_to_end(&mut text);
            let _ = sender.send(text);
            // The rest is read too: a closed pipe would end a program that says much.
            let _ = io::copy(&mut output, &mut io::sink());
        });
    }
    let group = Pid::from_child(&child);
    // Seen to have ended, and left unreaped: until it is waited for, nobody else can have its
    // number, so the group that is killed is its own.
    let seen = WaitIdOptions::EXITED | WaitIdOptions::NOHANG | WaitIdOptions::NOWAIT;
    let deadline = Instant::now() + limit;
    let ended = loop {
        match waitid(WaitId::Pid(group), seen) {
            Ok(Some(_)) => break Ok(()),
            Ok(None) if !cancel.is_cancelled() && Instant::now() < deadline => thread::sleep(LOOK),
            Ok(None) => break Err(does_not(&"it did not end")),
            Err(error) => break Err(does_not(&error)),
        }
    };
    // With it all that it started, however it ended.
    let _ = kill_process_group(group, Signal::KILL);
    let status = child.wait();
    if cancel.is_cancelled() {
        return Err(Stop::Cancelled);
    }
    ended?;
    let status = status.map_err(|error| does_not(&error))?;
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
