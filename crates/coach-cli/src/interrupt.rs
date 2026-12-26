//! Ctrl-C, SIGTERM and SIGHUP (the terminal closing) ask the command to finish:
//! release the trainer and disconnect.
//!
//! Asking again ends the process at once, but not before the trainer has had
//! its chance to be released: people press Ctrl-C twice, and a trainer that is
//! left alone may keep its load. SIGHUP never forces, since a closing terminal
//! may send it more than once.

use std::io::Write;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use tokio::signal::unix::{SignalKind, signal};
use tokio::sync::{mpsc, watch};

/// How long asking again is ignored while a trainer is held.
const RELEASE_TIME: Duration = Duration::from_secs(2);

pub(crate) struct Interrupt {
    stop: watch::Receiver<bool>,
    keys: mpsc::UnboundedSender<()>,
    holds_trainer: Arc<AtomicBool>,
}

/// What to do about a wish to stop.
#[derive(Debug, PartialEq, Eq)]
enum Response {
    Stop,
    /// It is under way.
    Wait,
    Force,
}

/// `since` is how long ago the first wish was.
fn respond(since: Option<Duration>, is_forceful: bool, holds_trainer: bool) -> Response {
    match since {
        None => Response::Stop,
        Some(_) if !is_forceful => Response::Wait,
        Some(since) if holds_trainer && since < RELEASE_TIME => Response::Wait,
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
        let holds_trainer = Arc::new(AtomicBool::new(false));
        let holds = Arc::clone(&holds_trainer);
        tokio::spawn(async move {
            let mut first: Option<Instant> = None;
            loop {
                let is_forceful = tokio::select! {
                    _ = int.recv() => true,
                    _ = term.recv() => true,
                    Some(()) = pressed.recv() => true,
                    _ = hangup.recv() => false,
                };
                let holds_trainer = holds.load(Ordering::Relaxed);
                // Real time, also when the ride runs on a faster clock.
                match respond(first.map(|at| at.elapsed()), is_forceful, holds_trainer) {
                    Response::Stop => {
                        first = Some(Instant::now());
                        sender.send_replace(true);
                        tell("stopping (Ctrl-C again to quit without disconnecting)");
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
        Ok(Self {
            stop,
            keys,
            holds_trainer,
        })
    }

    /// Takes Ctrl-C pressed in raw mode, where it is a key and no signal.
    pub(crate) fn press(&self) {
        // The receiver lives as long as the runtime.
        let _ = self.keys.send(());
    }

    /// Says whether a trainer is held now and has to be released before the
    /// process may end.
    pub(crate) fn set_holds_trainer(&self, holds: bool) {
        self.holds_trainer.store(holds, Ordering::Relaxed);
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
        for (since, is_forceful, holds_trainer, expected) in [
            (None, true, true, Response::Stop),
            (None, false, true, Response::Stop),
            (ago(1), true, true, Response::Wait),
            (ago(1900), true, true, Response::Wait),
            (ago(2100), true, true, Response::Force),
            (ago(1), true, false, Response::Force),
            (ago(9000), false, true, Response::Wait),
        ] {
            assert_eq!(respond(since, is_forceful, holds_trainer), expected);
        }
    }
}
