//! Keeping the computer awake during a ride: nobody touches the keyboard for an
//! hour, and the lid may be closed.
//!
//! Only while the ride runs. In a pause the rider may close the lid and put the
//! computer in a bag: it must sleep then, or it runs hot there until its battery is
//! empty. Idling is kept off for a while longer, or a computer whose keyboard nobody
//! has touched for an hour would fall asleep in the middle of a short break.

use std::io;
use std::process::Stdio;
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, Command};
use tokio::sync::watch;
use tokio::time::{Instant, sleep_until, timeout};

use crate::snapshot::RideState;

/// How long a pause, or a ride that has not begun or waits to be saved, keeps the
/// computer from idling.
const BREAK: Duration = Duration::from_secs(10 * 60);

/// What the computer must not do by itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Wakefulness {
    /// Sleep, whether it idles or its lid is closed: somebody rides.
    Full,
    /// Sleep because nobody touches it. Closing its lid is something else.
    NoIdling,
    /// It may do as it likes.
    None,
}

impl Wakefulness {
    /// What a ride needs that has been in this state for so long.
    fn needed(state: RideState, since: Duration) -> Self {
        match state {
            RideState::Riding => Self::Full,
            RideState::Ready | RideState::Paused(_) | RideState::Finished if since < BREAK => {
                Self::NoIdling
            }
            RideState::Ready | RideState::Paused(_) | RideState::Finished => Self::None,
        }
    }
}

/// Sees to it that the computer is as wakeful as a ride needs it, from now on and
/// until this is dropped. After the end of the ride it stays awake: the trainer is
/// being released and the ride saved. `take` gets hold of something that keeps it so;
/// what was held before is let go of afterwards.
pub async fn stay_awake<S, T, F>(
    mut ride: watch::Receiver<S>,
    state_of: impl Fn(&S) -> RideState,
    mut take: impl FnMut(Wakefulness) -> F,
) where
    F: Future<Output = T>,
{
    let mut held: Option<(Wakefulness, T)> = None;
    let mut state = state_of(&ride.borrow_and_update());
    let mut since = Instant::now();
    let mut is_over = false;
    loop {
        let needed = if is_over {
            Wakefulness::Full
        } else {
            Wakefulness::needed(state, since.elapsed())
        };
        if held.as_ref().map(|(what, _)| *what) != Some(needed) {
            held = Some((needed, take(needed).await));
        }
        if is_over {
            std::future::pending::<()>().await;
        }
        tokio::select! {
            changed = ride.changed() => is_over = changed.is_err(),
            () = sleep_until(since + BREAK), if needed == Wakefulness::NoIdling => {}
        }
        let now = state_of(&ride.borrow_and_update());
        // One pause after another, whatever the reason, is one.
        if (now == RideState::Riding) != (state == RideState::Riding) {
            since = Instant::now();
        }
        state = now;
    }
}

/// How long the lock may take to be granted.
const PATIENCE: Duration = Duration::from_secs(3);

/// Holds the computer awake until it is dropped, or the process ends in any way.
///
/// The lock of systemd-logind, or what `caffeinate` asks of macOS, belongs to a small
/// helper process, which lives for as long as the pipe to it is open.
#[derive(Debug)]
pub struct KeepAwake {
    _helper: Child,
    covers_lid: bool,
}

impl KeepAwake {
    /// Takes the lock: against idling, and while somebody rides also against sleep
    /// and, if that is allowed, against the closing of the lid. `None` if nothing is
    /// asked for.
    ///
    /// # Errors
    /// If this system has no such lock, or does not grant it.
    pub async fn start(what: Wakefulness) -> io::Result<Option<Self>> {
        let held = |helper, covers_lid| Self {
            _helper: helper,
            covers_lid,
        };
        Ok(Some(match what {
            Wakefulness::None => return Ok(None),
            // No program can keep a Mac awake whose lid is closed. `-s` holds only
            // while it is plugged in.
            Wakefulness::NoIdling if IS_MAC => held(caffeinate("-di").await?, false),
            Wakefulness::Full if IS_MAC => held(caffeinate("-dis").await?, false),
            Wakefulness::NoIdling => held(inhibit("idle").await?, false),
            Wakefulness::Full => match inhibit("idle:sleep:handle-lid-switch").await {
                Ok(helper) => held(helper, true),
                Err(_) => held(inhibit("idle:sleep").await?, false),
            },
        }))
    }

    /// Whether the lid may be closed too.
    #[must_use]
    pub fn covers_lid(&self) -> bool {
        self.covers_lid
    }
}

const IS_MAC: bool = cfg!(target_os = "macos");

/// The same on macOS: the display and the computer stay on for as long as the program
/// it runs does.
async fn caffeinate(what: &str) -> io::Result<Child> {
    let mut command = Command::new("/usr/bin/caffeinate");
    command.args([what, "/bin/cat"]);
    hold(command).await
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
    use std::sync::{Arc, Mutex, PoisonError};

    use super::*;
    use crate::snapshot::PauseCause;

    #[tokio::test]
    async fn a_helper_that_answers_is_held_until_dropped() -> io::Result<()> {
        let mut helper = hold(Command::new("cat")).await?;
        assert_eq!(helper.try_wait()?, None);
        // Its input ends when this process does, however that happens.
        drop(helper.stdin.take());
        assert!(helper.wait().await?.success());
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn only_a_ride_that_runs_holds_the_lid() {
        use RideState::{Finished, Paused, Ready, Riding};
        use Wakefulness::{Full, NoIdling, None};
        let (state, ride) = watch::channel(Ready);
        let now = Arc::new(Mutex::new(None));
        let seen = Arc::clone(&now);
        let task = tokio::spawn(stay_awake(
            ride,
            |state| *state,
            move |what| {
                *seen.lock().unwrap_or_else(PoisonError::into_inner) = what;
                std::future::ready(())
            },
        ));
        let held = async |after_s| {
            tokio::time::sleep(Duration::from_secs(after_s)).await;
            *now.lock().unwrap_or_else(PoisonError::into_inner)
        };
        assert_eq!(held(1).await, NoIdling);
        for state_now in [
            Paused(PauseCause::Rider),
            Paused(PauseCause::NotPedalling),
            Finished,
        ] {
            state.send_replace(Riding);
            assert_eq!(held(3600).await, Full);
            state.send_replace(state_now);
            assert_eq!(held(1).await, NoIdling, "{state_now:?}");
            assert_eq!(held(9 * 60).await, NoIdling, "{state_now:?}");
            // Another reason to stand is no new break.
            state.send_replace(Paused(PauseCause::TrainerLost));
            assert_eq!(held(61).await, None, "{state_now:?}");
        }
        // It is over: the trainer is being released.
        drop(state);
        assert_eq!(held(1).await, Full);
        assert!(!task.is_finished());
        task.abort();
    }

    #[tokio::test]
    async fn a_lock_that_is_not_granted_is_an_error() {
        // Refused, and not installed.
        assert!(hold(Command::new("false")).await.is_err());
        assert!(hold(Command::new("no-such-program")).await.is_err());
    }
}
