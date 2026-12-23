//! How the reference answers to what the trainer is told, learned while riding.

/// The relation between a command and the reference:
/// `reference = gain × command + offset`, once the trainer has settled.
///
/// In ERG mode the trainer imposes the load, so this holds whatever the rider
/// does, as long as the trainer can deliver. It contains everything between the
/// command and the pedals: the error of the trainer's own meter, its warming up,
/// the losses of the chain, the error of the pedals.
///
/// Two numbers because a workout jumps between powers: with a difference in
/// watts only, meters 8 % apart would be 14 W off after a step from 95 to 270 W.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Calibration {
    /// Reference reading per watt of command.
    pub gain: f64,
    /// Reading of the reference that a command of zero would give, in watts.
    pub offset: f64,
}

impl Calibration {
    /// A trainer that does what it is told by the reference's own scale.
    pub const EQUAL: Self = Self {
        gain: 1.0,
        offset: 0.0,
    };

    /// What to tell the trainer for the reference to read `reference`.
    #[must_use]
    pub fn command_for(self, reference: f64) -> f64 {
        (reference - self.offset) / self.gain
    }

    /// What the reference reads when the trainer is told `command`.
    #[must_use]
    pub fn reference_for(self, command: f64) -> f64 {
        command * self.gain + self.offset
    }
}

/// How sure the learner is of what it starts from and of what it measures.
#[derive(Debug, Clone, Copy)]
pub(super) struct Uncertainty {
    /// Standard deviation of the gain with healthy devices.
    pub(super) gain: f64,
    /// Standard deviation of the offset, in watts.
    pub(super) offset: f64,
    /// Standard deviation of one measurement, in watts.
    pub(super) measurement: f64,
    /// A measurement further from the prediction than this many standard
    /// deviations is not used.
    pub(super) surprise: f64,
    /// Share of the evidence that survives from one measurement to the next.
    pub(super) memory: f64,
}

/// A symmetric 2 × 2 matrix over (gain, offset).
#[derive(Debug, Clone, Copy, PartialEq)]
struct Symmetric {
    gain: f64,
    cross: f64,
    offset: f64,
}

/// Recursive least squares on the calibration, starting from "healthy devices
/// agree within a few percent and a few watts".
///
/// One power level cannot tell a gain from an offset. The starting assumption
/// then shares the difference between them, at 170 W about nine parts in ten to
/// the gain: a trainer that warms up and pedals of another make differ in
/// proportion, while an offset is what zeroing removes. A second level, usually
/// the warm-up, settles it. Evidence fades towards the starting assumption, but
/// the estimate stays: the learner keeps following a drift, and never becomes
/// less certain than at the start.
#[derive(Debug, Clone)]
pub(super) struct Learner {
    uncertainty: Uncertainty,
    estimate: Calibration,
    /// Inverse of the covariance.
    information: Symmetric,
}

impl Learner {
    pub(super) fn new(uncertainty: Uncertainty) -> Self {
        Self {
            uncertainty,
            estimate: Calibration::EQUAL,
            information: prior(uncertainty),
        }
    }

    pub(super) fn estimate(&self) -> Calibration {
        self.estimate
    }

    /// Standard deviation of the reading expected for `command`, in watts.
    pub(super) fn uncertainty_at(&self, command: f64) -> f64 {
        let (gain, offset) = self.information.solve(command, 1.0);
        (command * gain + offset).max(0.0).sqrt()
    }

    /// Learns from a comparison however surprising, as if it were the first: what
    /// was known no longer holds.
    pub(super) fn relearn(&mut self, command: f64, reference: f64) {
        self.information = prior(self.uncertainty);
        self.update(command, reference);
    }

    /// Learns from what was told and what the reference read. Returns false, and
    /// learns nothing, if the reading is too far from what is expected.
    pub(super) fn learn(&mut self, command: f64, reference: f64) -> bool {
        let is_expected = self.expects(command, reference);
        if is_expected {
            self.update(command, reference);
        }
        is_expected
    }

    /// Whether the mean of `count` readings is what the estimate says, but for
    /// noise. Unlike [`expects`](Self::expects) it takes no account of how vague
    /// the estimate still is.
    pub(super) fn agrees(&self, command: f64, reference: f64, count: usize) -> bool {
        let Uncertainty {
            measurement,
            surprise,
            ..
        } = self.uncertainty;
        let error = reference - self.estimate.reference_for(command);
        error.abs() <= surprise * measurement / (count.max(1) as f64).sqrt()
    }

    /// Whether a reading is within what is expected for `command`.
    fn expects(&self, command: f64, reference: f64) -> bool {
        let Uncertainty {
            measurement,
            surprise,
            ..
        } = self.uncertainty;
        let error = reference - self.estimate.reference_for(command);
        error.abs() <= surprise * self.uncertainty_at(command).hypot(measurement)
    }

    fn update(&mut self, command: f64, reference: f64) {
        let Uncertainty {
            measurement,
            memory,
            ..
        } = self.uncertainty;
        let noise = measurement * measurement;
        let error = reference - self.estimate.reference_for(command);
        let prior = prior(self.uncertainty);
        let fade = |evidence: f64, prior: f64| memory * evidence + (1.0 - memory) * prior;
        self.information = Symmetric {
            gain: fade(self.information.gain, prior.gain) + command * command / noise,
            cross: fade(self.information.cross, prior.cross) + command / noise,
            offset: fade(self.information.offset, prior.offset) + 1.0 / noise,
        };
        let (gain, offset) = self
            .information
            .solve(command * error / noise, error / noise);
        self.estimate.gain += gain;
        self.estimate.offset += offset;
    }
}

fn prior(uncertainty: Uncertainty) -> Symmetric {
    Symmetric {
        gain: uncertainty.gain.powi(-2),
        cross: 0.0,
        offset: uncertainty.offset.powi(-2),
    }
}

impl Symmetric {
    /// Solves `self · x = (gain, offset)`. The matrix is a sum of a positive
    /// diagonal and squares, so it can always be inverted.
    fn solve(self, gain: f64, offset: f64) -> (f64, f64) {
        let determinant = self.gain * self.offset - self.cross * self.cross;
        (
            (self.offset * gain - self.cross * offset) / determinant,
            (self.gain * offset - self.cross * gain) / determinant,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn learner() -> Learner {
        Learner::new(Uncertainty {
            gain: 0.05,
            offset: 3.0,
            measurement: 3.0,
            surprise: 3.0,
            memory: 0.96,
        })
    }

    #[test]
    fn the_calibration_inverts_itself() {
        let calibration = Calibration {
            gain: 0.92,
            offset: -4.0,
        };
        assert!((calibration.command_for(calibration.reference_for(200.0)) - 200.0).abs() < 1e-9);
    }

    #[test]
    fn two_levels_tell_gain_from_offset() {
        let truth = Calibration {
            gain: 0.95,
            offset: 5.0,
        };
        let mut learner = learner();
        for command in [90.0, 130.0].repeat(20) {
            assert!(learner.learn(command, truth.reference_for(command)));
        }
        // Close far beyond the levels it was learned at: with a difference in
        // watts only, or in proportion only, it would be 12 or 11 W off.
        let predicted = learner.estimate().command_for(280.0);
        assert!(
            (predicted - truth.command_for(280.0)).abs() < 6.0,
            "{predicted}"
        );
    }

    #[test]
    fn one_level_is_mostly_taken_for_a_gain() {
        let mut learner = learner();
        for _ in 0..30 {
            learner.learn(170.0, 160.0);
        }
        let estimate = learner.estimate();
        assert!((estimate.reference_for(170.0) - 160.0).abs() < 0.3);
        let by_gain = (1.0 - estimate.gain) * 170.0;
        assert!((8.4..9.2).contains(&by_gain), "{by_gain}");
    }

    #[test]
    fn grows_certain_where_it_was_ridden() {
        let mut learner = learner();
        let before = learner.uncertainty_at(170.0);
        assert!((before - 9.0).abs() < 0.1, "{before}");
        for _ in 0..30 {
            learner.learn(170.0, 175.0);
        }
        assert!(learner.uncertainty_at(170.0) < 1.0);
        assert!(learner.uncertainty_at(280.0) > learner.uncertainty_at(170.0));
    }

    #[test]
    fn a_surprise_is_refused_until_learned_anew() {
        let mut learner = learner();
        for _ in 0..30 {
            assert!(learner.learn(170.0, 175.0));
        }
        let before = learner.estimate();
        assert!(!learner.learn(170.0, 155.0));
        assert_eq!(learner.estimate(), before);
        learner.relearn(170.0, 155.0);
        assert!((learner.estimate().reference_for(170.0) - 157.0).abs() < 1.0);
    }

    #[test]
    fn follows_a_slow_drift() {
        let mut learner = learner();
        for step in 0..360 {
            // 6 W in half an hour.
            learner.learn(170.0, 170.0 + f64::from(step) / 60.0);
        }
        assert!((learner.estimate().reference_for(170.0) - 176.0).abs() < 1.0);
    }
}
