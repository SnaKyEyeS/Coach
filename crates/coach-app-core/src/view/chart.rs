//! The arithmetic of the live chart, free of any drawing.

use std::time::Duration;

/// A point in chart space: `x` and `y` both run from 0 to 1, `y` upwards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Point {
    /// Horizontal position, 0 at the oldest edge.
    pub x: f32,
    /// Height, 0 at the bottom.
    pub y: f32,
}

/// The visible range of both axes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Frame {
    /// Ride time at the right edge.
    pub now: Duration,
    /// Time shown, from the left edge to the right.
    pub window: Duration,
    /// Value at the bottom.
    pub low: f32,
    /// Value at the top.
    pub high: f32,
}

impl Frame {
    /// Where a value taken at `at` lands. Values outside the range are clamped
    /// vertically; times older than the window fall left of 0.
    #[must_use]
    pub fn place(&self, at: Duration, value: f32) -> Point {
        let age = self.now.as_secs_f32() - at.as_secs_f32();
        Point {
            x: 1.0 - age / self.window.as_secs_f32(),
            y: self.height_of(value),
        }
    }

    /// Height of a value, 0 to 1.
    #[must_use]
    pub fn height_of(&self, value: f32) -> f32 {
        ((value - self.low) / (self.high - self.low)).clamp(0.0, 1.0)
    }
}

/// Reduces a line to at most two points per pixel column, its lowest and
/// highest, so spikes survive. `points` must be ordered by `x` in 0 to 1.
#[must_use]
pub fn decimate(points: &[Point], columns: usize) -> Vec<Point> {
    if columns == 0 {
        return Vec::new();
    }
    let column = |point: &Point| ((point.x.max(0.0) * columns as f32) as usize).min(columns - 1);
    let mut reduced = Vec::with_capacity(points.len().min(columns * 2));
    for bucket in points.chunk_by(|a, b| column(a) == column(b)) {
        let mut low = 0;
        let mut high = 0;
        for (index, point) in bucket.iter().enumerate() {
            if point.y < bucket[low].y {
                low = index;
            }
            if point.y > bucket[high].y {
                high = index;
            }
        }
        reduced.push(bucket[low.min(high)]);
        if low != high {
            reduced.push(bucket[low.max(high)]);
        }
    }
    reduced
}

/// Splits a series into runs of equal key. Each run also takes the first item
/// of the next one, so that lines drawn run by run stay joined.
#[must_use]
pub fn runs<T, K: PartialEq>(items: &[T], key: impl Fn(&T) -> K) -> Vec<(K, &[T])> {
    let mut result = Vec::new();
    let mut start = 0;
    while start < items.len() {
        let current = key(&items[start]);
        let end = items[start..]
            .iter()
            .position(|item| key(item) != current)
            .map_or(items.len(), |offset| start + offset);
        let joined = (end + 1).min(items.len());
        result.push((current, &items[start..joined]));
        start = end;
    }
    result
}

/// The least multiple of `step` that is at least `value`.
#[must_use]
pub fn round_up(value: f32, step: f32) -> f32 {
    (value / step).ceil() * step
}

#[cfg(test)]
mod tests {
    use super::*;

    fn point(x: f32, y: f32) -> Point {
        Point { x, y }
    }

    #[test]
    fn places_by_age_and_clamps_height() {
        let frame = Frame {
            now: Duration::from_secs(700),
            window: Duration::from_secs(600),
            low: 0.0,
            high: 200.0,
        };
        assert_eq!(
            frame.place(Duration::from_secs(700), 100.0),
            point(1.0, 0.5)
        );
        assert_eq!(
            frame.place(Duration::from_secs(100), 500.0),
            point(0.0, 1.0)
        );
    }

    #[test]
    fn decimation_keeps_the_extremes_of_each_column_in_order() {
        let points = [
            point(0.0, 0.5),
            point(0.1, 0.9),
            point(0.2, 0.1),
            point(0.3, 0.4),
            point(0.6, 0.3),
        ];
        assert_eq!(
            decimate(&points, 2),
            [point(0.1, 0.9), point(0.2, 0.1), point(0.6, 0.3)]
        );
    }

    #[test]
    fn decimation_leaves_sparse_data_alone() {
        let points = [point(0.0, 0.1), point(0.5, 0.2), point(1.0, 0.3)];
        assert_eq!(decimate(&points, 1000), points);
        assert!(decimate(&points, 0).is_empty());
    }

    #[test]
    fn decimation_bounds_the_output() {
        let points: Vec<Point> = (0..10_000)
            .map(|i| point(i as f32 / 10_000.0, (i % 7) as f32 / 7.0))
            .collect();
        assert!(decimate(&points, 100).len() <= 200);
    }

    #[test]
    fn runs_overlap_by_one_item() {
        let items = [1, 1, 2, 2, 2, 1];
        let expected: Vec<(i32, &[i32])> = vec![(1, &[1, 1, 2]), (2, &[2, 2, 2, 1]), (1, &[1])];
        assert_eq!(runs(&items, |&i| i), expected);
        assert!(runs::<i32, i32>(&[], |&i| i).is_empty());
    }

    #[test]
    fn rounds_up_to_the_step() {
        assert_eq!(round_up(247.0, 50.0), 250.0);
        assert_eq!(round_up(250.0, 50.0), 250.0);
    }
}
