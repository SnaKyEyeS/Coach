//! Whether the legs are at rest, and the one door to the trainer, which is shut unless they
//! are.
//!
//! What a firmware makes of a gear is not known, so no order of writes is safe for somebody
//! who pedals. A load that stays he can leave by stopping; what may not happen is a write that
//! changes it under turning legs. So there is none, on any path: [`at_rest_only`] refuses it, whoever
//! asks. What is not known counts as turning.

use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use coach_devices::gate::gated;
use coach_devices::transport::Connection;
use coach_devices::zwift::trainer::is_request;
use tokio::time::Instant;

/// The legs have to have been at rest for so long,
const REST: Duration = Duration::from_secs(2);
/// with something heard no longer ago than this.
const HEARD: Duration = Duration::from_millis(2_500);
/// Before a write the trial waits for word as fresh as this: who starts again is then seen as
/// soon as what measures him can tell.
const FRESH: Duration = Duration::from_millis(300);

#[derive(Debug, Default)]
struct State {
    /// Since when all that was heard said that they rest.
    since: Option<Instant>,
    heard_at: Option<Instant>,
    /// When the trainer last said that the cranks turn.
    trainer_turned_at: Option<Instant>,
    /// He was told to pedal, and it was not heard yet. One who does not is not hurt by a write
    /// that is not made; a sensor that is stuck at rest would hide that he does.
    is_expected_to_turn: bool,
}

/// What is known of the legs.
#[derive(Debug, Default)]
pub(super) struct Legs(Mutex<State>);

impl Legs {
    fn state(&self) -> std::sync::MutexGuard<'_, State> {
        self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Takes a word of what judges the legs: the power meter or, without one, the trainer.
    pub(super) fn hear(&self, is_turning: bool) {
        let now = Instant::now();
        let mut state = self.state();
        // Nobody knows what they did in a gap.
        let is_gap = state.heard_at.is_none_or(|at| now - at > HEARD);
        state.heard_at = Some(now);
        if is_turning {
            state.since = None;
            state.is_expected_to_turn = false;
        } else if is_gap || state.since.is_none() {
            state.since = Some(now);
        }
    }

    /// A word that says nothing of them: neither that they rest nor that he was heard to pedal.
    pub(super) fn hear_nothing(&self) {
        self.state().since = None;
    }

    /// The trainer says that the cranks turn. Beside a power meter that can only forbid: a
    /// meter may be stuck.
    pub(super) fn trainer_says_turning(&self) {
        self.state().trainer_turned_at = Some(Instant::now());
    }

    /// He was told to pedal: until that is heard, no word of rest is believed.
    pub(super) fn expect_turning(&self) {
        self.state().is_expected_to_turn = true;
    }

    fn rest_heard_within(&self, limit: Duration) -> bool {
        let state = self.state();
        !state.is_expected_to_turn
            && state.since.is_some_and(|at| at.elapsed() >= REST)
            && state.heard_at.is_some_and(|at| at.elapsed() <= limit)
            && state
                .trainer_turned_at
                .is_none_or(|at| at.elapsed() >= REST)
    }

    /// Whether they are known to be at rest.
    pub(super) fn are_at_rest(&self) -> bool {
        self.rest_heard_within(HEARD)
    }

    /// The same, from a word of just now.
    pub(super) fn are_at_rest_just_now(&self) -> bool {
        self.rest_heard_within(FRESH)
    }
}

/// The connection to the trainer, over which nothing but a request is written while the legs
/// are not known to be at rest: not by the trial, and not by the control that releases it.
pub(super) fn at_rest_only(inner: Arc<dyn Connection>, legs: Arc<Legs>) -> Arc<dyn Connection> {
    gated(
        inner,
        Arc::new(move |id, data| {
            (!is_request(id, data) && !legs.are_at_rest())
                .then(|| "not written: the legs are not known to be at rest".to_owned())
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn after(millis: u64) {
        tokio::time::advance(Duration::from_millis(millis)).await;
    }

    #[tokio::test(start_paused = true)]
    async fn rest_is_known_only_after_two_seconds_of_it_and_while_it_is_heard() {
        let legs = Legs::default();
        assert!(!legs.are_at_rest());
        for _ in 0..2 {
            legs.hear(false);
            assert!(!legs.are_at_rest());
            after(1_000).await;
        }
        legs.hear(false);
        assert!(legs.are_at_rest() && legs.are_at_rest_just_now());
        after(1_000).await;
        assert!(legs.are_at_rest() && !legs.are_at_rest_just_now());
        after(1_600).await;
        assert!(!legs.are_at_rest());
        // What they did in the gap is not known: it counts from anew.
        legs.hear(false);
        assert!(!legs.are_at_rest());
        after(2_000).await;
        legs.hear(false);
        assert!(legs.are_at_rest());
        legs.hear(true);
        assert!(!legs.are_at_rest());
    }

    #[tokio::test(start_paused = true)]
    async fn who_was_told_to_pedal_is_at_rest_only_after_he_was_heard_to() {
        let legs = Legs::default();
        legs.expect_turning();
        for _ in 0..10 {
            legs.hear(false);
            assert!(!legs.are_at_rest());
            after(1_000).await;
        }
        legs.hear(true);
        for _ in 0..3 {
            after(1_000).await;
            legs.hear(false);
        }
        assert!(legs.are_at_rest());
    }

    #[tokio::test(start_paused = true)]
    async fn the_trainer_can_only_forbid() {
        let legs = Legs::default();
        for _ in 0..4 {
            legs.hear(false);
            after(1_000).await;
        }
        assert!(legs.are_at_rest());
        legs.trainer_says_turning();
        assert!(!legs.are_at_rest());
        after(1_000).await;
        legs.hear(false);
        assert!(!legs.are_at_rest());
        after(1_000).await;
        legs.hear(false);
        assert!(legs.are_at_rest());
    }
}
