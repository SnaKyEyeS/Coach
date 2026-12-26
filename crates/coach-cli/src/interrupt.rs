//! Ctrl-C, SIGTERM and SIGHUP (the terminal closing) ask the command to finish:
//! release the trainer and disconnect.
//!
//! Asking again ends the process at once, but not before the trainer has had
//! its chance to be released: people press Ctrl-C twice, and a trainer that is
//! left alone may keep its load. SIGHUP never forces, since a closing terminal
//! may send it more than once.
//!
//! A trainer that does its gears itself (`gears-probe`) holds its gear when it is left
//! alone, and its way out may have to connect again, three times 20 s. There asking again
//! is ignored for [`OWN_GEARS_TIME`]; after that it still ends a program that hangs.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{mpsc, watch};

/// How long asking again is ignored while a trainer is held.
const RELEASE_TIME: Duration = Duration::from_secs(2);
/// And while a trainer with a gear of its own is held: more than its whole way out takes.
const OWN_GEARS_TIME: Duration = Duration::from_secs(180);

pub(crate) struct Interrupt {
    stop: watch::Receiver<bool>,
    keys: mpsc::UnboundedSender<()>,
    /// For how many milliseconds asking again is ignored; 0 while no trainer is held.
    held: Arc<AtomicU64>,
}

/// What to do about a wish to stop.
#[derive(Debug, PartialEq, Eq)]
enum Response {
    Stop,
    /// It is under way.
    Wait,
    Force,
}

/// `since` is how long ago the first wish was; `held` for how long asking again is ignored,
/// if a trainer is held.
fn respond(since: Option<Duration>, is_forceful: bool, held: Option<Duration>) -> Response {
    match since {
        None => Response::Stop,
        Some(_) if !is_forceful => Response::Wait,
        Some(since) if held.is_some_and(|held| since < held) => Response::Wait,
        Some(_) => Response::Force,
    }
}

/// Tells the person at the terminal, which may be in raw mode or gone.
fn tell(line: &str) {
    let _ = write!(std::io::stderr(), "{line}\r\n");
}

impl Interrupt {
    pub(crate) fn install() -> std::io::Result<Self> {
        let mut int = signal(SignalKind::interrupt())?;
        let mut term = signal(SignalKind::terminate())?;
        let mut hangup = signal(SignalKind::hangup())?;
        let (sender, stop) = watch::channel(false);
        let (keys, mut pressed) = mpsc::unbounded_channel();
        let held = Arc::new(AtomicU64::new(0));
        let holds = Arc::clone(&held);
        tokio::spawn(async move {
            let mut first: Option<Instant> = None;
            loop {
                let is_forceful = tokio::select! {
                    _ = int.recv() => true,
                    _ = term.recv() => true,
                    Some(()) = pressed.recv() => true,
                    _ = hangup.recv() => false,
                };
                let millis = holds.load(Ordering::Relaxed);
                let held = (millis > 0).then(|| Duration::from_millis(millis));
                let holds_trainer = held.is_some();
                let is_own_gears = held == Some(OWN_GEARS_TIME);
                // Real time, also when the ride runs on a faster clock.
                match respond(first.map(|at| at.elapsed()), is_forceful, held) {
                    Response::Stop => {
                        first = Some(Instant::now());
                        sender.send_replace(true);
                        tell(if is_own_gears {
                            "stopping: STOP PEDALLING, then pull the trainer's plug. Wait until \
                             the trainer is released; Ctrl-C again is ignored for 3 minutes."
                        } else {
                            "stopping (Ctrl-C again to quit without disconnecting)"
                        });
                    }
                    Response::Wait if is_own_gears => {
                        tell("still leaving: stop pedalling, pull the plug, and please wait");
                    }
                    Response::Wait if holds_trainer => tell("releasing the trainer, please wait"),
                    Response::Wait => {}
                    Response::Force => {
                        crate::terminal::restore();
                        if holds_trainer {
                            tell(
                                "stopped by force: the trainer may not have been released. If it \
                                 still resists, unplug it for a moment",
                            );
                        }
                        std::process::exit(130);
                    }
                }
            }
        });
        Ok(Self { stop, keys, held })
    }

    /// Takes Ctrl-C pressed in raw mode, where it is a key and no signal.
    pub(crate) fn press(&self) {
        // The receiver lives as long as the runtime.
        let _ = self.keys.send(());
    }

    /// Says whether a trainer is held now and has to be released before the
    /// process may end.
    pub(crate) fn set_holds_trainer(&self, holds: bool) {
        self.hold(holds.then_some(RELEASE_TIME));
    }

    /// The same for a trainer that does its gears itself, whose way out takes longer.
    pub(crate) fn set_holds_own_gears(&self) {
        self.hold(Some(OWN_GEARS_TIME));
    }

    fn hold(&self, held: Option<Duration>) {
        let millis = held.map_or(0, |held| {
            u64::try_from(held.as_millis()).unwrap_or(u64::MAX)
        });
        self.held.store(millis, Ordering::Relaxed);
    }

    /// Whether a stop has been asked for.
    pub(crate) fn requested(&self) -> bool {
        *self.stop.borrow()
    }

    /// For what waits for a stop beside other things.
    pub(crate) fn subscribe(&self) -> watch::Receiver<bool> {
        self.stop.clone()
    }

    /// Waits for a stop to be asked for.
    pub(crate) async fn wait(&mut self) {
        // The sender lives as long as the runtime.
        let _ = self.stop.wait_for(|&stop| stop).await;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn force_waits_for_the_trainer() {
        let ago = |millis| Some(Duration::from_millis(millis));
        let (held, own) = (Some(RELEASE_TIME), Some(OWN_GEARS_TIME));
        for (since, is_forceful, held, expected) in [
            (None, true, held, Response::Stop),
            (None, false, held, Response::Stop),
            (ago(1), true, held, Response::Wait),
            (ago(1900), true, held, Response::Wait),
            (ago(2100), true, held, Response::Force),
            (ago(1), true, None, Response::Force),
            (ago(9000), false, held, Response::Wait),
            // A way out that connects again is not cut short by impatience,
            (ago(2100), true, own, Response::Wait),
            (ago(100_000), true, own, Response::Wait),
            // but a program that hangs can still be ended.
            (ago(181_000), true, own, Response::Force),
        ] {
            assert_eq!(respond(since, is_forceful, held), expected);
        }
    }
}
