//! The arithmetic of a chart's scale.

/// The least multiple of `step` that is at least `value`.
#[must_use]
pub fn round_up(value: f32, step: f32) -> f32 {
    (value / step).ceil() * step
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_up_to_the_step() {
        assert_eq!(round_up(247.0, 50.0), 250.0);
        assert_eq!(round_up(250.0, 50.0), 250.0);
    }
}
