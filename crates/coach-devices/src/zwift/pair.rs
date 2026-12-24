//! What the two pods of a Click v2 have to know of each other. The left one passes on
//! what is pressed on the right one, also while that has no link to this computer: seen
//! on the owner's pods on 2026-12-24.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use tokio::sync::Notify;
use tokio::time::Instant;

use super::Model;
use crate::button::Button;

/// How far apart the two pods may tell of the same press. They did within the same
/// second, in either order.
const SAME_PRESS: Duration = Duration::from_millis(1500);
/// How long after one pod told of a press the other may tell of it again, when the right
/// one gets or loses its link in between.
const ECHO: Duration = Duration::from_millis(200);

/// The pods of one rider. Two pairs at once are not told apart.
#[derive(Debug, Default)]
pub(super) struct Pair(Mutex<State>);

#[derive(Debug, Default)]
struct State {
    /// Sessions with a left and with a right pod.
    lefts: u32,
    rights: u32,
    /// Has the right pod connected now instead of later.
    wake: Option<Arc<Notify>>,
    /// The last press that the right pod told of itself.
    told: Option<(Button, Instant)>,
    /// A press that the left pod passed on and the right one has not told of.
    missed_at: Option<Instant>,
    /// The last press taken from the left pod in place of the right one.
    taken: Option<(Button, Instant)>,
}

/// A session with a pod, for as long as it lasts.
pub(super) struct Session {
    pair: Arc<Pair>,
    model: Option<Model>,
}

impl Drop for Session {
    fn drop(&mut self) {
        let mut state = self.pair.lock();
        if let Some(count) = state.sessions(self.model) {
            *count = count.saturating_sub(1);
        }
    }
}

impl State {
    fn sessions(&mut self, model: Option<Model>) -> Option<&mut u32> {
        match model? {
            Model::V2Left => Some(&mut self.lefts),
            Model::V2Right => Some(&mut self.rights),
            Model::Click => None,
        }
    }
}

fn is_echo((other, at): (Button, Instant), button: Button) -> bool {
    other == button && at.elapsed() <= ECHO
}

impl Pair {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Notes that a pod is there, until the session is dropped.
    pub(super) fn begin(self: &Arc<Self>, model: Option<Model>) -> Session {
        let mut state = self.lock();
        if let Some(count) = state.sessions(model) {
            *count += 1;
        }
        if model == Some(Model::V2Right) {
            state.missed_at = None;
        }
        Session {
            pair: Arc::clone(self),
            model,
        }
    }

    /// How to have the right pod connected at once.
    pub(super) fn wake_right_by(&self, wake: Arc<Notify>) {
        self.lock().wake = Some(wake);
    }

    /// Whether the left pod is there.
    pub(super) fn has_left(&self) -> bool {
        self.lock().lefts > 0
    }

    /// The left pod passes on a press of the right one. Whether it counts: only if the
    /// right one is not there to tell of it.
    pub(super) fn passed_on(&self, button: Button) -> bool {
        let now = Instant::now();
        let mut state = self.lock();
        if state.rights == 0 {
            if state.told.is_some_and(|told| is_echo(told, button)) {
                return false;
            }
            state.taken = Some((button, now));
            if let Some(wake) = &state.wake {
                wake.notify_one();
            }
            return true;
        }
        let is_told = state.told.is_some_and(|(_, at)| now - at <= SAME_PRESS);
        if !is_told {
            state.missed_at.get_or_insert(now);
        }
        false
    }

    /// The right pod tells of a press. Whether it counts: not if it was already taken
    /// from the left one.
    pub(super) fn told(&self, button: Button) -> bool {
        let mut state = self.lock();
        state.told = Some((button, Instant::now()));
        state.missed_at = None;
        let taken = state.taken.take();
        !taken.is_some_and(|taken| is_echo(taken, button))
    }

    /// Whether the right pod has a link but does not tell of its presses.
    pub(super) fn is_right_deaf(&self) -> bool {
        let missed_at = self.lock().missed_at;
        missed_at.is_some_and(|at| at.elapsed() > SAME_PRESS)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Whichever pod tells first, while the right one gets or loses its link.
    #[tokio::test(start_paused = true)]
    async fn a_press_told_by_both_counts_once() {
        let pair = Arc::new(Pair::default());
        assert!(pair.passed_on(Button::Plus));
        let right = pair.begin(Some(Model::V2Right));
        assert!(!pair.told(Button::Plus));
        assert!(!pair.passed_on(Button::B));
        assert!(pair.told(Button::B));
        assert!(!pair.is_right_deaf());
        drop(right);
        assert!(!pair.passed_on(Button::B));
        tokio::time::sleep(Duration::from_millis(250)).await;
        assert!(pair.passed_on(Button::B));
    }
}
