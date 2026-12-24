//! Curves given by a few known points.

/// Points `(x, y)` with x increasing: straight lines between them, level before the first
/// and after the last.
pub(super) type Curve = &'static [(f64, f64)];

/// The curve's value at `x`; 0 for a curve without points.
pub(super) fn value_at(curve: Curve, x: f64) -> f64 {
    let after = curve.partition_point(|&(known, _)| known <= x);
    let before = after.checked_sub(1).and_then(|index| curve.get(index));
    match (before, curve.get(after)) {
        (Some(&(x0, y0)), Some(&(x1, y1))) => y0 + (y1 - y0) * (x - x0) / (x1 - x0),
        (Some(&(_, y)), None) | (None, Some(&(_, y))) => y,
        (None, None) => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn straight_between_the_points_and_level_outside() {
        const CURVE: Curve = &[(1.0, 10.0), (2.0, 20.0), (4.0, 0.0)];
        for (x, y) in [
            (f64::NEG_INFINITY, 10.0),
            (0.0, 10.0),
            (1.0, 10.0),
            (1.5, 15.0),
            (2.0, 20.0),
            (3.0, 10.0),
            (4.0, 0.0),
            (f64::INFINITY, 0.0),
        ] {
            assert_eq!(value_at(CURVE, x), y, "{x}");
        }
        assert_eq!(value_at(&[], 1.0), 0.0);
    }
}
