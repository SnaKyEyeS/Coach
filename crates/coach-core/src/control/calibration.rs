//! How the reference answers to what the trainer is told, learned while riding.

use std::collections::VecDeque;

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

/// What the learner takes for granted, and how sure it is of what it measures.
#[derive(Debug, Clone, Copy)]
pub(super) struct Uncertainty {
    /// Standard deviation of the gain with healthy devices.
    pub(super) gain: f64,
    /// Standard deviation of the offset, in watts.
    pub(super) offset: f64,
    /// Inertia of the flywheel at the cranks to begin with, in kg·m², and its
    /// standard deviation.
    pub(super) inertia: (f64, f64),
    /// Least standard deviation of one reading, in watts.
    pub(super) measurement: f64,
    /// A reading further from the prediction than this many standard deviations is
    /// a surprise, and counts the less the further it is.
    pub(super) surprise: f64,
    /// Share of the evidence that survives from one reading to the next.
    pub(super) memory: f64,
    /// Readings that must lean to one side to show that something has changed.
    pub(super) persistence: usize,
}

/// A few seconds of riding.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Reading {
    /// What the trainer was told, in watts.
    pub(super) command: f64,
    /// What the reference read.
    pub(super) reference: f64,
    /// Power that went into speeding the cranks up, for an inertia of 1 kg·m².
    pub(super) kinetic: f64,
}

impl Reading {
    /// What each of the learned numbers is multiplied by.
    fn factors(self) -> Vector {
        [self.command, 1.0, self.kinetic]
    }
}

/// What came of a reading.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Learned {
    AsExpected,
    /// Too far off to be believed in full.
    Surprising,
    /// The last readings all lean to one side: what was known no longer holds,
    /// and was learned anew from them.
    Anew,
}

/// Largest inertia believed, in kg·m²: that of a rider and bicycle of 85 kg on
/// the road in a gear of 8 m per turn of the cranks is 140, which no trainer
/// has a reason to exceed.
const LARGEST_INERTIA: f64 = 150.0;
/// Readings over which the scatter is averaged: 2 min of 5 s.
const SCATTER_LENGTH: f64 = 24.0;
/// Largest jump between two readings that counts as scatter, in standard
/// deviations.
const LARGEST_JUMP: f64 = 3.0;
/// The last readings lean to one side if, in each third of them, the mean is off
/// to that side by this many standard deviations of a single one. That is far
/// beyond chance. Less is learned soon enough in the usual way, which leaves
/// time to notice a trainer that is a few watts short.
const LEANING: f64 = 1.5;
/// No reading counts for more than this in such a mean, so that most of each
/// third must lean: something that passes sooner is not taken for a change.
const LEANING_MOST: f64 = 2.0;

/// How much readings scatter, from the jumps between one and the next. A
/// reference that is off by the same amount for long does not jump, so it is not
/// taken for a noisy one.
#[derive(Debug, Clone, Copy)]
struct Scatter {
    variance: f64,
    least: f64,
    last: Option<f64>,
}

impl Scatter {
    fn new(least: f64) -> Self {
        Self {
            variance: least * least,
            least,
            last: None,
        }
    }

    fn add(&mut self, error: f64) {
        if let Some(last) = self.last.replace(error) {
            // Each of the two readings has a part in the jump.
            let jump = (error - last).powi(2) / 2.0;
            let limit = LARGEST_JUMP * LARGEST_JUMP * self.deviation().powi(2);
            self.variance += (jump.min(limit) - self.variance) / SCATTER_LENGTH;
        }
    }

    fn deviation(self) -> f64 {
        self.variance.sqrt().max(self.least)
    }
}

type Vector = [f64; 3];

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
///
/// # The flywheel
///
/// Legs that speed up put power into the flywheel that the trainer was not told
/// to ask for, and get it back when they slow down. At 85 rpm on a heavy
/// flywheel, 1 rpm in 5 s is 6 W: more than the meters differ. So the inertia is
/// learned along with the calibration. While it is unknown, a reading at a
/// changing cadence says little about the calibration, and is weighed so.
///
/// # Surprises
///
/// No reading is thrown away for being far from what is expected. If it were, a
/// learner that is wrong would drop the readings that say so, keep those that
/// happen to agree, and grow ever surer. A surprise counts for less instead, on
/// both sides alike.
#[derive(Debug, Clone)]
pub(super) struct Learner {
    uncertainty: Uncertainty,
    estimate: Calibration,
    /// Inertia of the flywheel at the cranks, in kg·m²: in the gear ridden, or where the
    /// speed of the wheel measures it, in one middle gear for all.
    inertia: f64,
    /// What was measured, for readings with a standard deviation of 1 W: when they
    /// turn out to scatter more, that holds for those before as well.
    evidence: Matrix,
    scatter: Scatter,
    /// The last readings, oldest first.
    recent: VecDeque<Reading>,
}

impl Learner {
    pub(super) fn new(uncertainty: Uncertainty) -> Self {
        Self {
            uncertainty,
            estimate: Calibration::EQUAL,
            inertia: uncertainty.inertia.0.min(LARGEST_INERTIA),
            evidence: Matrix::default(),
            scatter: Scatter::new(uncertainty.measurement),
            recent: VecDeque::new(),
        }
    }

    pub(super) fn estimate(&self) -> Calibration {
        self.estimate
    }

    /// Standard deviation of one reading, in watts.
    pub(super) fn noise(&self) -> f64 {
        self.scatter.deviation()
    }

    /// Standard deviation of what the reference is expected to read for
    /// `command` at a steady cadence, in watts.
    pub(super) fn uncertainty_at(&self, command: f64) -> f64 {
        self.information().deviation([command, 1.0, 0.0])
    }

    /// What the reference would have read at a steady cadence.
    pub(super) fn steady(&self, reading: Reading) -> f64 {
        reading.reference - self.inertia * reading.kinetic
    }

    /// Learns from a reading.
    pub(super) fn learn(&mut self, reading: Reading) -> Learned {
        let error = self.error(reading);
        self.scatter.add(error);
        self.recent.push_back(reading);
        if self.recent.len() > self.uncertainty.persistence {
            self.recent.pop_front();
        }
        if self.learn_anew() {
            return Learned::Anew;
        }
        let expected = self
            .information()
            .deviation(reading.factors())
            .hypot(self.noise());
        let limit = self.uncertainty.surprise * expected;
        if error.abs() <= limit {
            self.update(reading, 1.0);
            Learned::AsExpected
        } else {
            self.update(reading, (limit / error).powi(2));
            Learned::Surprising
        }
    }

    /// Whether the mean of `count` readings at a steady cadence is what the
    /// estimate says, but for noise.
    pub(super) fn agrees(&self, command: f64, reference: f64, count: usize) -> bool {
        let error = reference - self.estimate.reference_for(command);
        error.abs() <= self.uncertainty.surprise * self.noise() / (count.max(1) as f64).sqrt()
    }

    fn error(&self, reading: Reading) -> f64 {
        self.steady(reading) - self.estimate.reference_for(reading.command)
    }

    /// If the last readings lean to one side, starts again from them.
    fn learn_anew(&mut self) -> bool {
        let count = self.recent.len();
        if count < self.uncertainty.persistence {
            return false;
        }
        let third = count.div_ceil(3);
        let deviations = |&reading: &Reading| {
            (self.error(reading) / self.noise()).clamp(-LEANING_MOST, LEANING_MOST)
        };
        let errors: Vec<_> = self.recent.iter().map(deviations).collect();
        let leans = |side: f64| {
            errors.chunks(third).all(|errors| {
                let mean = errors.iter().sum::<f64>() / errors.len() as f64;
                mean * side > LEANING
            })
        };
        if !leans(1.0) && !leans(-1.0) {
            return false;
        }
        self.evidence = Matrix::default();
        for reading in core::mem::take(&mut self.recent) {
            self.update(reading, 1.0);
        }
        true
    }

    /// Goes back to the calibration of `before`. The inertia stays: it is that of
    /// the gear, and a reference or a trainer that cannot be relied on says
    /// nothing against it.
    pub(super) fn restore_calibration(&mut self, before: &Self) {
        self.estimate = before.estimate;
        self.evidence = before.evidence.with_last_of(&self.evidence);
        self.recent.clear();
    }

    /// From now on the flywheel's part is measured in another way. What was learned of
    /// the inertia is a first guess again.
    pub(super) fn measure_flywheel_anew(&mut self) {
        self.evidence = self.evidence.with_last_of(&Matrix::default());
    }

    /// Learns from a reading that counts for a share of `weight`.
    fn update(&mut self, reading: Reading, weight: f64) {
        let error = weight * self.error(reading);
        let factors = reading.factors();
        self.evidence
            .fade_and_add(self.uncertainty.memory, factors, weight);
        let variance = self.noise().powi(2);
        let [gain, offset, inertia] = self
            .information()
            .solve(factors.map(|factor| factor * error / variance));
        self.estimate.gain += gain;
        self.estimate.offset += offset;
        self.inertia = (self.inertia + inertia).clamp(0.0, LARGEST_INERTIA);
    }

    /// Inverse of the covariance of what was learned: the assumption at the
    /// start, and what was measured since.
    fn information(&self) -> Matrix {
        let variance = self.noise().powi(2);
        let Uncertainty {
            gain,
            offset,
            inertia: (_, inertia),
            ..
        } = self.uncertainty;
        let mut information = self.evidence;
        for (index, deviation) in [gain, offset, inertia].into_iter().enumerate() {
            let row = &mut information.0[index];
            for value in row.iter_mut() {
                *value /= variance;
            }
            row[index] += deviation.powi(-2);
        }
        information
    }
}

/// A symmetric matrix over (gain, offset, inertia).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Matrix([Vector; 3]);

impl Matrix {
    /// This matrix with the last number, by itself, taken from `other`.
    fn with_last_of(mut self, other: &Self) -> Self {
        for index in 0..2 {
            self.0[index][2] = 0.0;
            self.0[2][index] = 0.0;
        }
        self.0[2][2] = other.0[2][2];
        self
    }

    /// Lets go of what is not kept by `memory`, and adds the square of `factors`,
    /// times `weight`.
    fn fade_and_add(&mut self, memory: f64, factors: Vector, weight: f64) {
        for (row, a) in self.0.iter_mut().zip(factors) {
            for (value, b) in row.iter_mut().zip(factors) {
                *value = memory * *value + weight * a * b;
            }
        }
    }

    /// Standard deviation of the sum of the learned numbers times `factors`.
    fn deviation(&self, factors: Vector) -> f64 {
        let solved = self.solve(factors);
        let variance: f64 = factors.iter().zip(solved).map(|(a, b)| a * b).sum();
        variance.max(0.0).sqrt()
    }

    /// Solves `self · x = right`. The matrix is a sum of a positive diagonal and
    /// squares, so it can always be inverted.
    fn solve(&self, right: Vector) -> Vector {
        let (mut rows, mut right) = (self.0, right);
        for pivot in 0..3 {
            for row in (0..3).filter(|&row| row != pivot) {
                let factor = rows[row][pivot] / rows[pivot][pivot];
                for column in pivot..3 {
                    rows[row][column] -= factor * rows[pivot][column];
                }
                right[row] -= factor * right[pivot];
            }
        }
        core::array::from_fn(|index| right[index] / rows[index][index])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn learner() -> Learner {
        Learner::new(Uncertainty {
            gain: 0.05,
            offset: 3.0,
            inertia: (20.0, 20.0),
            measurement: 3.0,
            surprise: 2.5,
            memory: 0.96,
            persistence: 12,
        })
    }

    fn steady(command: f64, reference: f64) -> Reading {
        Reading {
            command,
            reference,
            kinetic: 0.0,
        }
    }

    /// What the pedals are expected to read at 170 W.
    fn at_170(learner: &Learner) -> f64 {
        learner.estimate().reference_for(170.0)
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
            let learned = learner.learn(steady(command, truth.reference_for(command)));
            assert_eq!(learned, Learned::AsExpected);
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
            learner.learn(steady(170.0, 160.0));
        }
        assert!((at_170(&learner) - 160.0).abs() < 0.3);
        let by_gain = (1.0 - learner.estimate().gain) * 170.0;
        assert!((8.4..9.2).contains(&by_gain), "{by_gain}");
    }

    #[test]
    fn grows_certain_where_it_was_ridden() {
        let mut learner = learner();
        let before = learner.uncertainty_at(170.0);
        assert!((before - 9.0).abs() < 0.1, "{before}");
        for _ in 0..30 {
            learner.learn(steady(170.0, 175.0));
        }
        assert!(learner.uncertainty_at(170.0) < 1.0);
        assert!(learner.uncertainty_at(280.0) > learner.uncertainty_at(170.0));
    }

    #[test]
    fn follows_a_slow_drift() {
        let mut learner = learner();
        for step in 0..360 {
            // 6 W in half an hour.
            learner.learn(steady(170.0, 170.0 + f64::from(step) / 60.0));
        }
        assert!((at_170(&learner) - 176.0).abs() < 1.0);
    }

    #[test]
    fn a_surprise_counts_for_little_until_it_lasts() {
        let mut learner = learner();
        for _ in 0..30 {
            learner.learn(steady(170.0, 175.0));
        }
        let before = at_170(&learner);
        for _ in 0..8 {
            assert_eq!(learner.learn(steady(170.0, 145.0)), Learned::Surprising);
        }
        let moved = before - at_170(&learner);
        assert!((0.1..3.0).contains(&moved), "{moved}");
        let learned = (0..4).any(|_| learner.learn(steady(170.0, 145.0)) == Learned::Anew);
        assert!(learned);
        assert!((at_170(&learner) - 145.0).abs() < 3.0);
    }

    #[test]
    fn a_wrong_start_is_corrected_though_some_readings_agree_with_it() {
        let mut learner = learner();
        for _ in 0..30 {
            learner.learn(steady(80.0, 88.0));
        }
        // 80 W on average, half of the readings close to what was learned.
        for noise in [8.0, -9.0, 5.0, -4.0].repeat(8) {
            learner.learn(steady(80.0, 80.0 + noise));
        }
        let reads = learner.estimate().reference_for(80.0);
        assert!((reads - 80.0).abs() < 3.0, "{reads}");
    }

    #[test]
    fn the_flywheel_is_not_taken_for_the_meters() {
        let mut learner = learner();
        // Speeding up all the time at first, as at the start of a ride.
        for kinetic in [0.8, 0.5, 0.3, 0.2, -0.4, 0.4, -0.3, -0.5, 0.6, -0.6].repeat(3) {
            learner.learn(Reading {
                command: 80.0,
                reference: 80.0 + 35.0 * kinetic,
                kinetic,
            });
            let reads = learner.estimate().reference_for(80.0);
            assert!((reads - 80.0).abs() < 4.5, "{reads}");
        }
        assert!((learner.inertia - 35.0).abs() < 2.0, "{}", learner.inertia);
        assert!((learner.estimate().reference_for(80.0) - 80.0).abs() < 0.5);
    }

    #[test]
    fn scatter_is_measured_and_a_constant_error_is_none() {
        let mut quiet = learner();
        let mut noisy = learner();
        for sign in [1.0, 1.0, -1.0, -1.0].repeat(15) {
            quiet.learn(steady(100.0, 130.0));
            noisy.learn(steady(100.0, 100.0 + sign * 12.0));
        }
        assert!(quiet.noise() < 3.5, "{}", quiet.noise());
        assert!((9.0..13.0).contains(&noisy.noise()), "{}", noisy.noise());
    }

    #[test]
    fn surprises_do_not_make_it_surer() {
        let uncertainty = |reference: f64| {
            let mut learner = learner();
            for _ in 0..10 {
                learner.learn(steady(170.0, 170.0));
            }
            for _ in 0..8 {
                learner.learn(steady(170.0, reference));
            }
            learner.uncertainty_at(170.0)
        };
        let (expected, surprised) = (uncertainty(170.0), uncertainty(130.0));
        assert!(surprised > 1.2 * expected, "{surprised} {expected}");
    }

    #[test]
    fn an_impossible_inertia_is_not_learned() {
        for (sign, bound) in [(-1.0, 0.0), (1.0, LARGEST_INERTIA)] {
            let mut learner = learner();
            for kinetic in [0.05, -0.05].repeat(100) {
                learner.learn(Reading {
                    command: 100.0,
                    reference: 100.0 + sign * 300.0 * kinetic,
                    kinetic,
                });
            }
            assert_eq!(learner.inertia, bound);
        }
    }

    #[test]
    fn going_back_keeps_the_inertia_of_the_gear() {
        let mut learner = learner();
        let before = learner.clone();
        for kinetic in [0.4, -0.4, 0.2, -0.3].repeat(6) {
            learner.learn(Reading {
                command: 80.0,
                reference: 90.0 + 45.0 * kinetic,
                kinetic,
            });
        }
        let surer = learner.information().deviation([0.0, 0.0, 1.0]);
        learner.restore_calibration(&before);
        assert_eq!(learner.estimate(), before.estimate());
        assert!((learner.inertia - 45.0).abs() < 3.0, "{}", learner.inertia);
        assert!((learner.uncertainty_at(80.0) - before.uncertainty_at(80.0)).abs() < 0.2);
        let kept = learner.information().deviation([0.0, 0.0, 1.0]);
        assert!((kept - surer).abs() < 0.5, "{kept} {surer}");
    }
}
