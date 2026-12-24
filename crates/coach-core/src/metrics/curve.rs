//! Best powers, and the shape of a ride, from its seconds.

/// The durations of a power curve, in seconds: close together where power falls
/// quickly.
pub const CURVE_SECONDS: [u32; 18] = [
    1, 5, 10, 15, 30, 60, 120, 180, 300, 480, 600, 900, 1200, 1800, 2700, 3600, 5400, 7200,
];

/// The best average over some duration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BestAverage {
    /// The average.
    pub value: f64,
    /// Index of the first second of it.
    pub start: usize,
}

/// The highest average of a series over each of these durations, in seconds;
/// `None` for one that the series is too short for. The first of several equals.
///
/// A second without a value counts as zero: a gap can only make a best lower,
/// never invent one.
#[must_use]
pub fn best_averages(series: &[Option<f64>], durations: &[u32]) -> Vec<Option<BestAverage>> {
    let mut sums = Vec::with_capacity(series.len() + 1);
    let mut sum = 0.0;
    sums.push(sum);
    for value in series {
        sum += value.unwrap_or(0.0);
        sums.push(sum);
    }
    durations
        .iter()
        .map(|&seconds| {
            let length = seconds as usize;
            if length == 0 || length > series.len() {
                return None;
            }
            let mut best = BestAverage {
                value: f64::NEG_INFINITY,
                start: 0,
            };
            for start in 0..=series.len() - length {
                let value = (sums[start + length] - sums[start]) / f64::from(seconds);
                if value > best.value {
                    best = BestAverage { value, start };
                }
            }
            Some(best)
        })
        .collect()
}

/// Cuts a series into at most `most` stretches of equal length, none shorter
/// than `shortest` seconds, and averages each: its length in seconds, and `None`
/// where nothing is known. What is left over makes the last one shorter.
#[must_use]
pub fn stretches(
    series: &[Option<f64>],
    shortest: usize,
    most: usize,
) -> Vec<(usize, Option<f64>)> {
    let length = series.len().div_ceil(most.max(1)).max(shortest).max(1);
    series
        .chunks(length)
        .map(|chunk| (chunk.len(), mean(chunk)))
        .collect()
}

/// The mean of the values there are.
#[must_use]
pub fn mean(series: &[Option<f64>]) -> Option<f64> {
    let known = series.iter().flatten().count();
    (known > 0).then(|| series.iter().flatten().sum::<f64>() / known as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn known(values: &[f64]) -> Vec<Option<f64>> {
        values.iter().copied().map(Some).collect()
    }

    #[test]
    fn the_best_is_the_highest_average_and_the_first_of_equals() {
        // By hand: of 1 s it is 400; of 2 s (100 + 400) / 2 and (400 + 100) / 2,
        // the first of which starts at 1; of 3 s 600 / 3; of 5 s 800 / 5.
        let series = known(&[100.0, 100.0, 400.0, 100.0, 100.0]);
        let best = best_averages(&series, &[1, 2, 3, 5, 6, 0]);
        let best: Vec<_> = best
            .iter()
            .map(|best| best.map(|b| (b.value, b.start)))
            .collect();
        assert_eq!(
            best,
            [
                Some((400.0, 2)),
                Some((250.0, 1)),
                Some((200.0, 0)),
                Some((160.0, 0)),
                None,
                None
            ]
        );
    }

    #[test]
    fn a_gap_never_makes_a_best_higher() {
        let series = [Some(200.0), None, Some(200.0)];
        let best = best_averages(&series, &[3]);
        assert_eq!(best[0].map(|b| b.value.round()), Some(133.0));
    }

    #[test]
    fn a_ride_is_cut_into_few_stretches() {
        let series = known(&[10.0, 20.0, 30.0, 40.0, 50.0]);
        assert_eq!(
            stretches(&series, 1, 3),
            [(2, Some(15.0)), (2, Some(35.0)), (1, Some(50.0))]
        );
        assert_eq!(stretches(&series, 4, 100).len(), 2);
        assert_eq!(stretches(&[None, None], 1, 1), [(2, None)]);
        assert!(stretches(&[], 1, 3).is_empty());
    }
}
