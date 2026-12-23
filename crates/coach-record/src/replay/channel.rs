//! One value per second from irregular samples.

use super::HOLD_SECONDS;

/// Combines the samples of one second into its value.
pub(super) trait Accumulator: Default {
    type Value: Copy;
    fn add(&mut self, sample: Self::Value);
    fn value(&self) -> Option<Self::Value>;
}

/// The mean of the samples.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Mean {
    sum: f64,
    count: u32,
}

impl Accumulator for Mean {
    type Value = f64;

    fn add(&mut self, sample: f64) {
        self.sum += sample;
        self.count = self.count.saturating_add(1);
    }

    fn value(&self) -> Option<f64> {
        (self.count > 0).then(|| self.sum / f64::from(self.count))
    }
}

/// The last sample.
#[derive(Debug, Clone, Copy)]
pub(super) struct Latest<T>(Option<T>);

impl<T> Default for Latest<T> {
    fn default() -> Self {
        Self(None)
    }
}

impl<T: Copy> Accumulator for Latest<T> {
    type Value = T;

    fn add(&mut self, sample: T) {
        self.0 = Some(sample);
    }

    fn value(&self) -> Option<T> {
        self.0
    }
}

/// A quantity of one device, with its last value held for a while.
#[derive(Debug, Clone)]
pub(super) struct Channel<A: Accumulator> {
    open: A,
    last: Option<A::Value>,
    held: u32,
}

// Written out: the derive would ask the value to have a default too.
impl<A: Accumulator> Default for Channel<A> {
    fn default() -> Self {
        Self {
            open: A::default(),
            last: None,
            held: 0,
        }
    }
}

impl<A: Accumulator> Channel<A> {
    /// Adds a sample to the second in progress.
    pub(super) fn push(&mut self, sample: A::Value) {
        self.open.add(sample);
    }

    /// Ends the second in progress and returns its value.
    pub(super) fn close_second(&mut self) -> Option<A::Value> {
        if let Some(value) = core::mem::take(&mut self.open).value() {
            self.last = Some(value);
            self.held = 0;
        } else if self.held < HOLD_SECONDS {
            self.held += 1;
        } else {
            self.last = None;
        }
        self.last
    }

    /// Stops holding the last value.
    pub(super) fn forget(&mut self) {
        self.last = None;
    }
}
