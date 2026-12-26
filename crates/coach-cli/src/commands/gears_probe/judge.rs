//! What may not happen while a gear is set, and what the power says of a step. Pure: values
//! and times in, verdicts out.

use std::time::Duration;

use coach_devices::zwift::trainer::estimated_power;

/// Nobody needs more in this trial, in watts.
const MOST_POWER: f64 = 200.0;
/// So much more than what the step should take is too much,
const OVER: f64 = 1.5;
/// if it lasts so long.
const OVER_FOR: Duration = Duration::from_secs(3);
/// Legs that have turned faster than this,
const TURNING: f64 = 50.0;
/// and turn slower than this, are being stopped.
const STOPPING: f64 = 40.0;
/// Without a word of the power for so long nothing watches.
const SILENCE: Duration = Duration::from_secs(5);
/// The cadence that the trial asks for.
pub(super) const CADENCE: f64 = 60.0;

/// What the trainer is set to, as far as it was told.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Setting {
    pub(super) ratio: f64,
    pub(super) incline: f64,
}

/// The stop rules. Armed from the first gear that is written.
#[derive(Debug, Default)]
pub(super) struct Guard {
    pub(super) mass: f64,
    /// The gear that is the bicycle's own.
    pub(super) neutral: f64,
    /// What the trainer has at neutral, over what the model says, from 1 to 1.5.
    factor: f64,
    set: Option<Setting>,
    changed_at: Duration,
    over_since: Option<Duration>,
    heard_at: Option<Duration>,
    cadence: Option<f64>,
    has_turned: bool,
    /// What neutral takes was measured: then the rules hold in it as well.
    has_baseline: bool,
}

impl Guard {
    pub(super) fn new(mass: f64) -> Self {
        Self {
            mass,
            factor: 1.0,
            ..Self::default()
        }
    }

    /// The trainer is told this from now on.
    pub(super) fn set(&mut self, setting: Setting, now: Duration) {
        if self.set != Some(setting) {
            self.set = Some(setting);
            self.changed_at = now;
            self.over_since = None;
            self.has_turned = self.cadence.is_some_and(|rpm| rpm > TURNING);
        }
    }

    /// What the model says of the neutral gear at this cadence.
    pub(super) fn neutral_power(&self, cadence: f64) -> f64 {
        estimated_power(self.neutral, cadence, self.mass, 0.0)
    }

    /// Takes what was measured at neutral: the rules allow for a trainer that brakes more
    /// than the model, up to half as much again.
    pub(super) fn measured_at_neutral(&mut self, power: f64, cadence: f64) {
        self.has_baseline = true;
        let model = self.neutral_power(cadence);
        if model > 0.0 {
            self.factor = (power / model).clamp(1.0, OVER);
        }
    }

    /// Whether anything but the neutral gear on a level road is set.
    pub(super) fn is_off_neutral(&self) -> bool {
        self.set
            .is_some_and(|set| set.incline != 0.0 || (set.ratio - self.neutral).abs() > 1e-4)
    }

    /// Whether neutral was measured.
    pub(super) fn has_baseline(&self) -> bool {
        self.has_baseline
    }

    /// Whether the power is more than the step should take, for however short a time.
    pub(super) fn is_over(&self) -> bool {
        self.over_since.is_some()
    }

    /// Whether this is clearly more than neutral takes at the cadence of now: then it is the
    /// brake, and not legs that turn faster.
    pub(super) fn is_more_than_neutral(&self, watts: f64) -> bool {
        watts > 1.2 * self.factor * self.neutral_power(self.cadence.unwrap_or(CADENCE))
    }

    /// The most that the step may take for long: of what it should, and never less than
    /// what neutral takes, so that a trainer that ignores an easier gear is not too much.
    fn limit(&self, set: Setting) -> f64 {
        let cadence = self.cadence.unwrap_or(CADENCE).max(CADENCE);
        let step = estimated_power(set.ratio, cadence, self.mass, set.incline);
        OVER * self.factor * step.max(self.neutral_power(cadence))
    }

    pub(super) fn power(&mut self, watts: f64, now: Duration) -> Result<(), String> {
        self.heard_at = Some(now);
        let Some(set) = self.set else {
            return Ok(());
        };
        if watts > MOST_POWER {
            return Err(format!("the power went over {MOST_POWER} W ({watts:.0} W)"));
        }
        if !(self.is_off_neutral() || self.has_baseline) || watts <= self.limit(set) {
            self.over_since = None;
            return Ok(());
        }
        let since = *self.over_since.get_or_insert(now);
        if now.saturating_sub(since) >= OVER_FOR {
            return Err(format!(
                "the power stayed more than half above what this step should take ({watts:.0} W \
                 against at most {:.0} W)",
                self.limit(set)
            ));
        }
        Ok(())
    }

    pub(super) fn cadence(&mut self, rpm: f64) -> Result<(), String> {
        self.cadence = Some(rpm);
        if !self.is_off_neutral() {
            return Ok(());
        }
        if rpm > TURNING {
            self.has_turned = true;
        } else if rpm < STOPPING && self.has_turned {
            return Err(format!("the cadence fell to {rpm:.0} rpm"));
        }
        Ok(())
    }

    /// Whether the power is still heard while it matters.
    pub(super) fn silence(&self, now: Duration) -> Result<(), String> {
        let last = self
            .heard_at
            .unwrap_or(self.changed_at)
            .max(self.changed_at);
        if self.is_off_neutral() && now.saturating_sub(last) > SILENCE {
            return Err("no power was heard for 5 s".to_owned());
        }
        Ok(())
    }
}

/// A change counts only from so large a share of the power,
const LEAST_CHANGE: f64 = 0.10;
/// and from half of what the model says.
const OF_EXPECTED: f64 = 0.5;
/// Below so much the power did not change.
const NO_CHANGE: f64 = 0.08;

/// What was measured in a stretch of a step.
#[derive(Debug, Default)]
pub(super) struct Window {
    pub(super) power: Vec<f64>,
    pub(super) cadence: Vec<f64>,
}

fn mean(values: &[f64]) -> f64 {
    values.iter().sum::<f64>() / values.len().max(1) as f64
}

impl Window {
    pub(super) fn power(&self) -> f64 {
        mean(&self.power)
    }

    pub(super) fn cadence(&self) -> f64 {
        mean(&self.cadence)
    }

    /// The spread of the cadence around its mean, as a share of it.
    fn unevenness(&self) -> f64 {
        let centre = self.cadence();
        let squares: Vec<f64> = self.cadence.iter().map(|c| (c - centre).powi(2)).collect();
        mean(&squares).sqrt() / centre.max(1.0)
    }

    /// The mean power over what the model says of the mean cadence, and the variance of that
    /// figure. A second is much like the one before it, so only half of them are counted: an
    /// approximation.
    fn at_equal_cadence(&self, road: &dyn Fn(f64) -> f64) -> (f64, f64) {
        let model = road(self.cadence()).max(1.0);
        let value = self.power() / model;
        // What a second's own cadence explains of its power is no scatter.
        let paired = self.power.len() == self.cadence.len();
        let squares: f64 = self
            .power
            .iter()
            .enumerate()
            .map(|(i, power)| {
                let rpm = if paired {
                    self.cadence[i]
                } else {
                    self.cadence()
                };
                ((power - value * road(rpm)) / model).powi(2)
            })
            .sum();
        let count = self.power.len() as f64;
        (value, squares / (count - 1.0) * 2.0 / count)
    }
}

/// What the power says of a change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Verdict {
    Followed,
    Unchanged,
    /// With the reason.
    CannotTell(&'static str),
}

/// A verdict and what it rests on.
#[derive(Debug, Clone, Copy)]
pub(super) struct Judgement {
    pub(super) verdict: Verdict,
    /// The change of the power with it at equal cadence, as a share of the power without,
    /// and twice its standard error. None where the stretches cannot be compared.
    pub(super) change: Option<(f64, f64)>,
}

/// Judges a change by the measured power alone: before it, with it, and after it was taken
/// back. `expected` is the share by which the model says the power changes; `road` is what
/// the model says the neutral gear takes at a cadence, by which what a change of cadence
/// alone explains is taken out. On a trainer that follows a road, the cadence and the gear
/// are all that the power hangs on.
///
/// "Followed" asks for half of the expected change, at least a tenth, and three standard
/// errors; "unchanged" for under 8 % with the expected change out of its margin.
pub(super) fn judge(
    before: &Window,
    during: &Window,
    after: &Window,
    expected: f64,
    road: &dyn Fn(f64) -> f64,
) -> Judgement {
    let cannot = |why| Judgement {
        verdict: Verdict::CannotTell(why),
        change: None,
    };
    let all = [before, during, after];
    if all
        .iter()
        .any(|w| w.power.len() < 5 || w.cadence.len() < 5 || w.power() < 5.0)
    {
        return cannot("too little was heard");
    }
    let cadences = all.map(Window::cadence);
    if cadences.iter().any(|c| !(45.0..=80.0).contains(c)) {
        return cannot("the cadence was far from 60 rpm");
    }
    let fastest = cadences.into_iter().fold(f64::MIN, f64::max);
    let slowest = cadences.into_iter().fold(f64::MAX, f64::min);
    if fastest / slowest > 1.08 {
        return cannot("the cadence changed");
    }
    if all.iter().any(|w| w.unevenness() > 0.08) {
        return cannot("the cadence was uneven");
    }
    let [(b, vb), (d, vd), (a, va)] = all.map(|w| w.at_equal_cadence(road));
    if (a / b - 1.0).abs() > 0.15 {
        return cannot("the power did not come back to where it was");
    }
    let without = f64::midpoint(a, b);
    let change = d / without - 1.0;
    let variance = vd / without.powi(2) + (d / without.powi(2)).powi(2) * (va + vb) / 4.0;
    let margin = 2.0 * variance.sqrt();
    let least = (OF_EXPECTED * expected.abs()).max(LEAST_CHANGE);
    let towards = change * expected.signum();
    let verdict = if towards >= least && towards >= 1.5 * margin {
        Verdict::Followed
    } else if change.abs() < NO_CHANGE && change.abs() + margin < least {
        Verdict::Unchanged
    } else if margin >= least / 2.0 {
        Verdict::CannotTell("the power was too uneven to be sure")
    } else {
        Verdict::CannotTell("the power changed, but not as the step would have it")
    };
    Judgement {
        verdict,
        change: Some((change, margin)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn steady(watts: f64) -> Window {
        Window {
            power: vec![watts; 20],
            cadence: vec![60.0; 20],
        }
    }

    #[test]
    fn only_a_change_of_the_measured_power_counts() {
        let road = |rpm: f64| estimated_power(3.0, rpm, 83.0, 0.0);
        let judge = |b: &Window, d: &Window, a: &Window| judge(b, d, a, -0.57, &road).verdict;
        let judged = |during| judge(&steady(85.0), &steady(during), &steady(85.0));
        assert_eq!(judged(36.0), Verdict::Followed);
        assert_eq!(judged(84.0), Verdict::Unchanged);
        assert!(matches!(judged(72.0), Verdict::CannotTell(_)));
        assert!(matches!(judged(130.0), Verdict::CannotTell(_)));
        let slower = Window {
            cadence: vec![50.0; 20],
            ..steady(36.0)
        };
        let verdict = judge(&steady(85.0), &slower, &steady(85.0));
        assert!(matches!(verdict, Verdict::CannotTell(_)));
        let stayed = judge(&steady(85.0), &steady(36.0), &steady(40.0));
        assert!(matches!(stayed, Verdict::CannotTell(_)));
    }
}
