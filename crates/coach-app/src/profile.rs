//! Geometry of the workout profile strip, free of any drawing.

use coach_core::units::Watts;
use coach_session::{Step, StepTarget, Zone, total_duration};

/// Height of a free ride, as a share of FTP: a rider's own, easy pace.
const FREE_RIDE: f32 = 0.5;

/// One step as a block. Positions and heights are fractions of the strip.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Block {
    /// Left edge.
    pub left: f32,
    /// Right edge.
    pub right: f32,
    /// Height of the left side.
    pub left_height: f32,
    /// Height of the right side.
    pub right_height: f32,
    /// Zone of the step's mean target; none for a free ride.
    pub zone: Option<Zone>,
}

/// Lays the steps side by side, width by duration and height by intensity.
/// The tallest step (at least FTP) reaches the top.
#[must_use]
pub fn blocks(steps: &[Step], ftp: Watts) -> Vec<Block> {
    let total = total_duration(steps).as_secs_f32();
    if total <= 0.0 || ftp.0 <= 0 {
        return Vec::new();
    }
    let ends = |step: &Step| match step.target {
        StepTarget::Power { from, to } => [from, to].map(|watts| (watts / ftp.as_f64()) as f32),
        StepTarget::FreeRide => [FREE_RIDE; 2],
    };
    let top = steps.iter().flat_map(ends).fold(1.0_f32, f32::max);
    let mut start = 0.0;
    steps
        .iter()
        .map(|step| {
            let left = start / total;
            let [from, to] = ends(step);
            start += step.duration.as_secs_f32();
            Block {
                left,
                right: start / total,
                left_height: from / top,
                right_height: to / top,
                zone: step.target.mean().map(|watts| Zone::of(watts, ftp)),
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const FTP: Watts = Watts(200);

    fn step(seconds: u64, target: StepTarget) -> Step {
        Step {
            name: "".into(),
            duration: Duration::from_secs(seconds),
            target,
            cadence: None,
        }
    }

    fn power(from: f64, to: f64) -> StepTarget {
        StepTarget::Power { from, to }
    }

    #[test]
    fn widths_follow_durations_and_heights_intensity() {
        let blocks = blocks(
            &[
                step(60, power(100.0, 100.0)),
                step(180, power(120.0, 240.0)),
            ],
            FTP,
        );
        assert_eq!((blocks[0].left, blocks[0].right), (0.0, 0.25));
        assert_eq!((blocks[1].left, blocks[1].right), (0.25, 1.0));
        assert_eq!(blocks[1].right_height, 1.0);
        assert_eq!(blocks[1].left_height, 0.5);
        assert_eq!(blocks[0].zone, Some(Zone::Z1));
        assert_eq!(blocks[1].zone, Some(Zone::Z3));
    }

    #[test]
    fn easy_workouts_are_scaled_to_ftp() {
        let easy = [step(60, power(100.0, 100.0))];
        assert_eq!(blocks(&easy, FTP)[0].left_height, 0.5);
        assert!(blocks(&[], FTP).is_empty());
    }

    #[test]
    fn a_free_ride_has_a_block_without_a_zone() {
        let block = blocks(&[step(60, StepTarget::FreeRide)], FTP)[0];
        assert_eq!((block.left_height, block.zone), (FREE_RIDE, None));
    }
}
