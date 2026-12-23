//! Keeping the computer awake during a ride: nobody touches the keyboard for an
//! hour, and the lid may be closed.

use std::io;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::time::timeout;

/// How long the lock may take to be granted.
const PATIENCE: Duration = Duration::from_secs(3);

/// Holds the computer awake until it is dropped, or the process ends in any way.
///
/// The lock of systemd-logind belongs to a small helper process, which lives for
/// as long as the pipe to it is open.
#[derive(Debug)]
pub struct KeepAwake {
    _helper: Child,
    covers_lid: bool,
}

impl KeepAwake {
    /// Takes the lock: against idling and sleep, and if that is allowed against
    /// the closing of the lid.
    ///
    /// # Errors
    /// If this system has no such lock, or does not grant it.
    pub async fn start() -> io::Result<Self> {
        match inhibit("idle:sleep:handle-lid-switch").await {
            Ok(helper) => Ok(Self {
                _helper: helper,
                covers_lid: true,
            }),
            Err(_) => Ok(Self {
                _helper: inhibit("idle:sleep").await?,
                covers_lid: false,
            }),
        }
    }

    /// Whether the lid may be closed too.
    #[must_use]
    pub fn covers_lid(&self) -> bool {
        self.covers_lid
    }
}

async fn inhibit(what: &str) -> io::Result<Child> {
    let mut command = Command::new("systemd-inhibit");
    command
        .arg(format!("--what={what}"))
        .args(["--who=Coach", "--why=A ride is in progress", "--mode=block"])
        .arg("--no-ask-password")
        // Runs once the lock is held, and until its input ends.
        .arg("cat");
    hold(command).await
}

/// Starts a helper that repeats what it is told, and makes sure that it does.
async fn hold(mut command: Command) -> io::Result<Child> {
    let mut helper = command
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        // Ctrl-C in the terminal is not meant for it.
        .process_group(0)
        .kill_on_drop(true)
        .spawn()?;
    let echo = async {
        let (Some(input), Some(output)) = (&mut helper.stdin, &mut helper.stdout) else {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        };
        input.write_all(b".").await?;
        input.flush().await?;
        output.read_exact(&mut [0]).await?;
        Ok(())
    };
    timeout(PATIENCE, echo)
        .await
        .map_err(|_| io::Error::from(io::ErrorKind::TimedOut))??;
    Ok(helper)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn a_helper_that_answers_is_held_until_dropped() -> io::Result<()> {
        let mut helper = hold(Command::new("cat")).await?;
        assert_eq!(helper.try_wait()?, None);
        // Its input ends when this process does, however that happens.
        drop(helper.stdin.take());
        assert!(helper.wait().await?.success());
        Ok(())
    }

    #[tokio::test]
    async fn a_lock_that_is_not_granted_is_an_error() {
        // Refused, and not installed.
        assert!(hold(Command::new("false")).await.is_err());
        assert!(hold(Command::new("no-such-program")).await.is_err());
    }
}
