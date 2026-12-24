//! From recorded altitudes to a road that can be ridden.
//!
//! Recorded altitudes are wrong by metres: over the ten metres between two points
//! of a track that is a gradient of tens of percent which no road has. The way
//! from the one to the other, all along the horizontal distance:
//!
//! 1. **Even spacing.** The altitude is read off every [`Smoothing::spacing_m`]
//!    metres, on straight lines between the points.
//! 2. **Outliers.** Each value is replaced by the median of itself and two
//!    neighbours on either side, which removes a single wild point and leaves
//!    any even slope as it is.
//! 3. **Smoothing.** A straight line is fitted around each point, by weighted
//!    least squares over [`Smoothing::reach_m`] metres to either side, the weight
//!    falling to zero at that distance (local linear regression with a triangular
//!    kernel). A constant gradient comes through unchanged, also at the ends;
//!    hills much shorter than the reach are flattened.
//! 4. **Steepest gradient.** What is still steeper than
//!    [`Smoothing::steepest_percent`] is cut down to that: the altitude becomes
//!    the middle between the lowest line above it and the highest line below it
//!    that keep the limit. Where the limit is kept nothing changes, and no error
//!    is carried along the road.
//! 5. **Ripples.** Between one turning point and the next, two metres or more
//!    apart in altitude, the road only goes up or only goes down. So the rises
//!    of the finished road add up to its climbing, and ripples do not add up to a
//!    mountain.
//!
//! With a reach of 0 only steps 1 and 4 are done.

/// How altitudes are made into a road.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Smoothing {
    /// How far to either side of a point others have a say, in metres. More is
    /// smoother; 0 keeps the altitudes as they are, but for the steepest
    /// gradient. Default 75: with errors of 3 m a flat road stays within some
    /// 5 %, and a ramp of 80 m at 20 % keeps 18.
    pub reach_m: f64,
    /// Steepest gradient, up or down, in percent. Default 25: the steepest
    /// climbs of Flanders have some 22.
    pub steepest_percent: f64,
    /// Distance between the points of the result, in metres. Default 10: finer
    /// than what the physics averages over.
    pub spacing_m: f64,
}

impl Default for Smoothing {
    fn default() -> Self {
        Self {
            reach_m: 75.0,
            steepest_percent: 25.0,
            spacing_m: 10.0,
        }
    }
}

impl Smoothing {
    /// Within what makes sense, whatever was asked for.
    pub(crate) fn bounded(self) -> Self {
        let or = |value: f64, default: f64| if value.is_finite() { value } else { default };
        let default = Self::default();
        Self {
            reach_m: or(self.reach_m, default.reach_m).clamp(0.0, 1000.0),
            steepest_percent: or(self.steepest_percent, default.steepest_percent).clamp(1.0, 100.0),
            spacing_m: or(self.spacing_m, default.spacing_m).clamp(1.0, 100.0),
        }
    }
}

/// Altitudes at even steps of horizontal distance.
#[derive(Debug, Clone)]
pub(crate) struct Profile {
    pub(crate) step: f64,
    pub(crate) altitudes: Vec<f64>,
}

impl Profile {
    /// Makes a smooth profile of `(horizontal distance, altitude)` points. The
    /// distances ascend strictly from zero, and there are at least two.
    pub(crate) fn new(points: &[(f64, f64)], smoothing: Smoothing) -> Self {
        let Smoothing {
            reach_m,
            steepest_percent,
            spacing_m,
        } = smoothing.bounded();
        let length = points.last().map_or(0.0, |point| point.0);
        let count = (length / spacing_m).round().max(1.0);
        let step = length / count;
        let mut altitudes = resample(points, step, count as usize);
        let most = step * steepest_percent / 100.0;
        if reach_m > 0.0 {
            altitudes = fit_lines(&medians(&altitudes), step, reach_m);
            limit(&mut altitudes, most);
            flatten_ripples(&mut altitudes);
        } else {
            limit(&mut altitudes, most);
        }
        Self { step, altitudes }
    }

    /// The altitude at a horizontal distance.
    pub(crate) fn at(&self, distance: f64) -> f64 {
        let last = self.altitudes.len() - 1;
        let position = (distance / self.step).clamp(0.0, last as f64);
        let index = (position as usize).min(last.saturating_sub(1));
        let (from, to) = (self.altitudes[index], self.altitudes[(index + 1).min(last)]);
        from + (to - from) * (position - index as f64)
    }

    /// The gradient at a horizontal distance, in percent.
    pub(crate) fn gradient_at(&self, distance: f64) -> f64 {
        let half = self.step / 2.0;
        let length = self.step * (self.altitudes.len() - 1) as f64;
        let from = (distance - half).clamp(0.0, (length - self.step).max(0.0));
        (self.at(from + self.step) - self.at(from)) / self.step * 100.0
    }
}

fn resample(points: &[(f64, f64)], step: f64, count: usize) -> Vec<f64> {
    let mut next = 1;
    (0..=count)
        .map(|index| {
            let distance = index as f64 * step;
            while next + 1 < points.len() && points[next].0 < distance {
                next += 1;
            }
            let (from, to) = (points[next - 1], points[next]);
            let share = ((distance - from.0) / (to.0 - from.0)).clamp(0.0, 1.0);
            from.1 + (to.1 - from.1) * share
        })
        .collect()
}

/// The median of five; near the ends of as many as there are on both sides.
fn medians(values: &[f64]) -> Vec<f64> {
    (0..values.len())
        .map(|index| {
            let reach = 2.min(index).min(values.len() - 1 - index);
            let mut window = values[index - reach..=index + reach].to_vec();
            window.sort_by(f64::total_cmp);
            window[reach]
        })
        .collect()
}

/// The value at each point of the line that fits its neighbourhood best. Near an
/// end, where one side is missing, the other reaches further by as much: a line
/// through half as many values would follow the noise.
fn fit_lines(values: &[f64], step: f64, reach_m: f64) -> Vec<f64> {
    (0..values.len())
        .map(|index| {
            let to_end = index.min(values.len() - 1 - index) as f64 * step;
            let reach_m = reach_m + (reach_m - to_end).max(0.0);
            let reach = (reach_m / step).ceil() as usize;
            let first = index.saturating_sub(reach);
            let last = (index + reach).min(values.len() - 1);
            let (mut w0, mut w1, mut w2, mut y0, mut y1) = (0.0, 0.0, 0.0, 0.0, 0.0);
            for (offset, value) in values[first..=last].iter().enumerate() {
                let x = ((first + offset) as f64 - index as f64) * step;
                let weight = (1.0 - x.abs() / reach_m).max(0.0);
                w0 += weight;
                w1 += weight * x;
                w2 += weight * x * x;
                y0 += weight * value;
                y1 += weight * x * value;
            }
            let determinant = w0 * w2 - w1 * w1;
            // With a reach below the spacing a point is alone.
            if determinant > 1e-9 {
                (y0 * w2 - y1 * w1) / determinant
            } else {
                values[index]
            }
        })
        .collect()
}

/// Makes no two neighbours differ by more than `most`.
fn limit(values: &mut [f64], most: f64) {
    let envelope = |towards: fn(f64, f64) -> f64, most: f64| {
        let mut line = values.to_vec();
        for index in 1..line.len() {
            line[index] = towards(line[index], line[index - 1] + most);
        }
        for index in (1..line.len()).rev() {
            line[index - 1] = towards(line[index - 1], line[index] + most);
        }
        line
    };
    // The highest line that keeps the limit and is nowhere above the altitude,
    // and the lowest that is nowhere below.
    let below = envelope(f64::min, most);
    let above = envelope(f64::max, -most);
    for (value, (below, above)) in values.iter_mut().zip(below.iter().zip(&above)) {
        *value = f64::midpoint(*below, *above);
    }
}

/// Smallest difference in altitude between two turning points.
const RIPPLE_M: f64 = 2.0;

/// Makes the values only rise or only fall between turning points.
fn flatten_ripples(values: &mut [f64]) {
    for pair in turning_points(values).windows(2) {
        let (from, to) = (values[pair[0]], values[pair[1]]);
        let mut reached = from;
        for value in &mut values[pair[0]..=pair[1]] {
            reached = if to >= from {
                value.clamp(reached, to)
            } else {
                value.clamp(to, reached)
            };
            *value = reached;
        }
    }
}

/// Where the values turn, ends included: every high is at least [`RIPPLE_M`] above
/// the lows beside it, but for those at the ends.
fn turning_points(values: &[f64]) -> Vec<usize> {
    let mut points = vec![0];
    // The lowest and highest since the last turning point, and whether the way
    // from there is up, once that is known.
    let (mut low, mut high) = (0, 0);
    let mut is_up = None;
    for (index, &value) in values.iter().enumerate() {
        if value > values[high] {
            high = index;
        }
        if value < values[low] {
            low = index;
        }
        if is_up != Some(true) && value - values[low] >= RIPPLE_M {
            points.push(low);
            (high, is_up) = (index, Some(true));
        } else if is_up != Some(false) && values[high] - value >= RIPPLE_M {
            points.push(high);
            (low, is_up) = (index, Some(false));
        }
        // What lies before the last turn does not count any more.
        match is_up {
            Some(true) => low = high,
            Some(false) => high = low,
            None => {}
        }
    }
    points.extend(is_up.map(|is_up| if is_up { high } else { low }));
    points.push(values.len().saturating_sub(1));
    points.dedup();
    points
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn ascent(values: &[f64]) -> f64 {
        let mut values = values.to_vec();
        flatten_ripples(&mut values);
        values.windows(2).map(|w| (w[1] - w[0]).max(0.0)).sum()
    }

    #[test]
    fn climbing_counts_whole_hills_and_no_ripples() {
        let ripples: Vec<f64> = (0..1000).map(|i| f64::from(i % 2)).collect();
        assert!(ascent(&ripples) <= 1.0);
        assert_eq!(ascent(&[0.0, 10.0, 4.0, 9.0, 0.0]), 15.0);
        // A climb with a dip too small to end it, after a small descent.
        assert_eq!(ascent(&[5.0, 4.5, 4.0, 8.0, 7.0, 12.0]), 8.0);
        assert_eq!(ascent(&[0.0, 30.0, 29.0, 28.5, 27.0]), 30.0);
        assert_eq!(ascent(&[3.0]), 0.0);
    }

    proptest! {
        #[test]
        fn the_limit_holds_and_changes_nothing_that_keeps_it(
            values in proptest::collection::vec(-100.0_f64..100.0, 2..60),
            most in 0.1_f64..50.0,
        ) {
            let mut limited = values.clone();
            limit(&mut limited, most);
            prop_assert!(limited.windows(2).all(|w| (w[1] - w[0]).abs() <= most + 1e-9));
            let once = limited.clone();
            limit(&mut limited, most);
            prop_assert!(once.iter().zip(&limited).all(|(a, b)| (a - b).abs() < 1e-9));
        }

        #[test]
        fn flattening_moves_nothing_by_more_than_a_ripple(
            values in proptest::collection::vec(-20.0_f64..20.0, 1..80),
        ) {
            let steepest = |v: &[f64]| v.windows(2).map(|w| (w[1] - w[0]).abs()).fold(0.0, f64::max);
            let mut flat = values.clone();
            flatten_ripples(&mut flat);
            prop_assert!(values.iter().zip(&flat).all(|(a, b)| (a - b).abs() < RIPPLE_M));
            prop_assert!(steepest(&flat) <= steepest(&values) + 1e-9);
            let once = flat.clone();
            flatten_ripples(&mut flat);
            prop_assert_eq!(once, flat);
        }

        #[test]
        fn an_even_slope_comes_through(
            slope in -24.0_f64..24.0,
            length in 30.0_f64..5000.0,
            reach in 0.0_f64..300.0,
        ) {
            let points = [(0.0, 7.0), (length, 7.0 + length * slope / 100.0)];
            let profile = Profile::new(&points, Smoothing { reach_m: reach, ..Smoothing::default() });
            for share in [0.0, 0.1, 0.5, 0.97, 1.0] {
                let expected = 7.0 + length * share * slope / 100.0;
                prop_assert!((profile.at(length * share) - expected).abs() < 1e-6);
                prop_assert!((profile.gradient_at(length * share) - slope).abs() < 1e-6);
            }
        }
    }
}
