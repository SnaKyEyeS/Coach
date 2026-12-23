//! Whether correcting works: do the pedals follow what the trainer is told?

use std::collections::VecDeque;

use super::window::Comparison;

/// Comparisons looked back on: 5 min of 5 s.
const LENGTH: usize = 60;
/// Comparisons averaged to say whether the target is met. Six of 5 s bring the
/// noise of the pedals to about 1 W; with fewer, a lucky average now and then
/// would hide a trainer that stays 5 W short.
const JUDGED: usize = 6;
/// Comparisons averaged to find a small lack: 2 min, noise 0.6 W.
const JUDGED_FOR_LONG: usize = 24;
/// Comparisons averaged to say whether the pedals follow again.
pub(super) const RECENT: usize = 3;
/// The target is met within this many watts, and this share of it.
const MET: (f64, f64) = (1.0, 0.004);
/// It is missed beyond this many watts, or beyond this many over the longer
/// average. The learner trails a trainer that warms up by 1.5 W at most.
const MISSED: f64 = 3.5;
const MISSED_FOR_LONG: f64 = 2.3;
/// Healthy pedals gain about 1 W per watt of command; a trainer at a limit
/// gains none. Below this it does not follow.
const LEAST_SLOPE: f64 = 0.4;
/// Accuracy to which the slope must be known before it is believed.
const SLOPE_ERROR: f64 = 0.25;

/// What a comparison shows about the correction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Progress {
    /// The pedals read the target.
    Met,
    /// Not yet, and nothing can be said about why.
    Open,
    /// The command was moved towards the target and the pedals did not follow.
    NotFollowing,
}

/// The comparisons since the target was last met.
///
/// When the pedals stay off target although the command has moved, either they
/// follow and more of the same will do, or they do not (the trainer is at the
/// lowest or highest power it can hold at this speed, or ignores commands) and
/// more would only build up. The slope of pedal power over command tells the
/// two apart. A command that moves while the target is met is neither: that is a
/// trainer drifting as it warms up.
#[derive(Debug, Clone)]
pub(super) struct Campaign {
    comparisons: VecDeque<Comparison>,
    /// Standard deviation of one comparison, in watts.
    noise: f64,
}

impl Campaign {
    pub(super) fn new(noise: f64) -> Self {
        Self {
            comparisons: VecDeque::new(),
            noise,
        }
    }

    pub(super) fn clear(&mut self) {
        self.comparisons.clear();
    }

    /// Forgets all but the last `count` comparisons.
    pub(super) fn keep_last(&mut self, count: usize) {
        let dropped = self.comparisons.len().saturating_sub(count);
        self.comparisons.drain(..dropped);
    }

    pub(super) fn add(&mut self, comparison: Comparison) -> Progress {
        self.comparisons.push_back(comparison);
        if self.comparisons.len() > LENGTH {
            self.comparisons.pop_front();
        }
        if self.comparisons.len() < JUDGED {
            return Progress::Open;
        }
        let missing = self.missing(JUDGED);
        if missing.abs() <= MET.0 + MET.1 * comparison.target {
            // The next campaign starts from here.
            self.comparisons.clear();
            return Progress::Met;
        }
        let for_long = self.missing(self.comparisons.len().min(JUDGED_FOR_LONG));
        let is_missed = missing.abs() >= MISSED
            || (self.comparisons.len() >= JUDGED_FOR_LONG && for_long.abs() >= MISSED_FOR_LONG);
        if is_missed && self.moved() * for_long > 0.0 && self.is_unanswered() {
            self.comparisons.clear();
            return Progress::NotFollowing;
        }
        Progress::Open
    }

    /// Command and reference averaged over the last comparisons, once there are
    /// enough.
    pub(super) fn recent(&self) -> Option<(f64, f64)> {
        (self.comparisons.len() >= RECENT).then(|| {
            (
                self.recent_mean(RECENT, |c| c.command),
                self.recent_mean(RECENT, |c| c.reference),
            )
        })
    }

    /// How much the reference is short of the target.
    fn missing(&self, count: usize) -> f64 {
        self.recent_mean(count, |c| c.target - c.reference)
    }

    fn recent_mean(&self, count: usize, value: impl Fn(&Comparison) -> f64) -> f64 {
        let recent = self.comparisons.iter().rev().take(count);
        recent.map(value).sum::<f64>() / count as f64
    }

    /// How far the command has moved, in watts.
    fn moved(&self) -> f64 {
        match (self.comparisons.front(), self.comparisons.back()) {
            (Some(first), Some(last)) => last.command - first.command,
            _ => 0.0,
        }
    }

    /// Whether the slope of the reference over the command is surely too small.
    fn is_unanswered(&self) -> bool {
        let count = self.comparisons.len() as f64;
        let mean =
            |value: fn(&Comparison) -> f64| self.comparisons.iter().map(value).sum::<f64>() / count;
        let (command, reference) = (mean(|c| c.command), mean(|c| c.reference));
        let (mut spread, mut together) = (0.0, 0.0);
        for c in &self.comparisons {
            spread += (c.command - command).powi(2);
            together += (c.command - command) * (c.reference - reference);
        }
        spread >= (self.noise / SLOPE_ERROR).powi(2) && together < LEAST_SLOPE * spread
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Tells the trainer 1 W more with each comparison, from 160 W for a target
    /// of 170, and stops at the first result.
    fn raise(reference: impl Fn(f64) -> f64) -> Option<(usize, Progress)> {
        let mut campaign = Campaign::new(3.0);
        (0..40).find_map(|index| {
            let command = 160.0 + index as f64;
            let progress = campaign.add(Comparison {
                target: 170.0,
                command,
                reference: reference(command),
                trainer: None,
            });
            (progress != Progress::Open).then_some((index, progress))
        })
    }

    #[test]
    fn pedals_that_follow_get_there() {
        assert!(matches!(raise(|command| command), Some((_, Progress::Met))));
        assert!(matches!(
            raise(|command| command - 8.0),
            Some((_, Progress::Met))
        ));
    }

    #[test]
    fn pedals_that_stay_are_noticed_before_long() {
        let result = raise(|_| 160.0);
        assert!(
            matches!(result, Some((8..=16, Progress::NotFollowing))),
            "{result:?}"
        );
    }

    #[test]
    fn a_small_lack_is_noticed_in_time() {
        let mut campaign = Campaign::new(3.0);
        let noticed = (0..200).position(|index| {
            let noise = [2.0, -3.0, 1.0, 0.0][index % 4];
            let comparison = Comparison {
                target: 170.0,
                // As the learner would creep: 1.5 W per minute.
                command: 170.0 + index as f64 / 8.0,
                reference: 167.0 + noise,
                trainer: None,
            };
            campaign.add(comparison) == Progress::NotFollowing
        });
        assert!(noticed.is_some_and(|index| index < 72), "{noticed:?}");
    }

    #[test]
    fn a_command_moving_while_the_target_is_met_is_a_drift() {
        let mut campaign = Campaign::new(3.0);
        for index in 0..100 {
            let progress = campaign.add(Comparison {
                target: 170.0,
                command: 160.0 + f64::from(index) / 4.0,
                reference: 169.0 + f64::from(index % 3),
                trainer: None,
            });
            assert_ne!(progress, Progress::NotFollowing);
        }
    }

    #[test]
    fn a_command_held_at_a_limit_proves_nothing() {
        let mut campaign = Campaign::new(3.0);
        for _ in 0..100 {
            let progress = campaign.add(Comparison {
                target: 280.0,
                command: 280.0,
                reference: 258.0,
                trainer: None,
            });
            assert_eq!(progress, Progress::Open);
        }
    }
}
