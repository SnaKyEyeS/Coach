//! How long the pedals take to show what the trainer was told.

use core::time::Duration;

use crate::units::Instant;

/// Smallest step that stands out from the noise of a single pedal sample.
const MIN_STEP: f64 = 30.0;
/// Share of the step after which it counts as made. One sample beyond could be
/// noise, two in a row are not.
const ARRIVED: f64 = 0.85;
/// A step that has not arrived by then says nothing about the response time.
const GIVE_UP: Duration = Duration::from_secs(20);

#[derive(Debug, Clone, Copy)]
struct Step {
    at: Instant,
    from: f64,
    to: f64,
    /// Time of the first of the samples that have arrived.
    arrived_at: Option<Instant>,
}

/// Measures the response to each large step.
#[derive(Debug, Clone, Default)]
pub(super) struct ResponseTime {
    step: Option<Step>,
    measured: Option<Duration>,
}

impl ResponseTime {
    /// The time measured so far: half of it from the last step, half from those
    /// before.
    pub(super) fn measured(&self) -> Option<Duration> {
        self.measured
    }

    /// The reference should now go from one value to another.
    pub(super) fn step(&mut self, from: f64, to: f64, at: Instant) {
        self.step = ((to - from).abs() >= MIN_STEP).then_some(Step {
            at,
            from,
            to,
            arrived_at: None,
        });
    }

    /// The step under way will not be made as announced.
    pub(super) fn cancel(&mut self) {
        self.step = None;
    }

    pub(super) fn sample(&mut self, watts: f64, at: Instant) {
        let Some(step) = &mut self.step else {
            return;
        };
        if Duration::from_millis(at.millis_since(step.at)) > GIVE_UP {
            self.step = None;
            return;
        }
        if (watts - step.from) / (step.to - step.from) < ARRIVED {
            step.arrived_at = None;
            return;
        }
        let Some(arrived_at) = step.arrived_at else {
            step.arrived_at = Some(at);
            return;
        };
        let taken = Duration::from_millis(arrived_at.millis_since(step.at));
        self.measured = Some(self.measured.map_or(taken, |before| (before + taken) / 2));
        self.step = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn respond(response: &mut ResponseTime, readings: &[f64]) {
        response.step(100.0, 200.0, Instant(0));
        for (second, &watts) in readings.iter().enumerate() {
            response.sample(watts, Instant(1000 * (second as u64 + 1)));
        }
    }

    #[test]
    fn measures_the_first_of_two_samples_that_arrived() {
        let mut response = ResponseTime::default();
        respond(&mut response, &[110.0, 190.0, 160.0, 188.0, 195.0]);
        assert_eq!(response.measured(), Some(Duration::from_secs(4)));
        respond(&mut response, &[150.0, 190.0, 190.0]);
        assert_eq!(response.measured(), Some(Duration::from_secs(3)));
    }

    #[test]
    fn small_steps_and_steps_never_made_say_nothing() {
        let mut response = ResponseTime::default();
        response.step(100.0, 120.0, Instant(0));
        response.sample(120.0, Instant(1000));
        response.sample(120.0, Instant(2000));
        assert_eq!(response.measured(), None);
        respond(&mut response, &[100.0; 30]);
        response.sample(200.0, Instant(31_000));
        response.sample(200.0, Instant(32_000));
        assert_eq!(response.measured(), None);
    }
}
