//! The strip of a workout or a ride: its steps as blocks side by side, for the
//! cards of the calendar, the library and the ride screen.

use std::time::Duration;

use coach_core::metrics::PowerZones;
use coach_core::units::Watts;
use serde::{Deserialize, Serialize};

/// Height of a stretch without a target or a measured power, as a share of FTP:
/// a rider's own, easy pace.
const UNKNOWN: f64 = 0.5;

/// A zone by its number: 1 for the easiest. Power has seven.
pub type ZoneNumber = u8;

/// The number of the zone that holds this power; `None` without a real FTP.
#[must_use]
pub fn power_zone(zones: &PowerZones, watts: f64, ftp: Watts) -> Option<ZoneNumber> {
    (ftp.0 > 0).then(|| zones.index_of(watts, ftp) as ZoneNumber + 1)
}

/// A stretch of constant or evenly changing power.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Stretch {
    /// How long.
    pub duration: Duration,
    /// Power in watts at its start and its end, if there is one.
    pub watts: Option<(f64, f64)>,
    /// It has no target on purpose: the rider chooses his power.
    pub is_free: bool,
}

/// One stretch as a block. Positions and heights are fractions of the strip.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Block {
    /// Left edge.
    pub left: f32,
    /// Right edge.
    pub right: f32,
    /// Height of the left side.
    pub left_height: f32,
    /// Height of the right side.
    pub right_height: f32,
    /// Zone of its mean power; none for a free stretch, or if no power was measured.
    pub zone: Option<ZoneNumber>,
    /// It has no target on purpose, and is no rest: the rider chooses his power there. Its
    /// height says nothing then. Never so of what was ridden, which has its power.
    pub is_free: bool,
}

/// The power, as a share of FTP, that reaches the top of the strip: that of the tallest
/// stretch, and at least FTP.
#[must_use]
pub fn top(stretches: &[Stretch], ftp: Watts) -> f64 {
    let ends = stretches.iter().flat_map(|stretch| ends(stretch, ftp));
    ends.fold(1.0, f64::max)
}

fn ends(stretch: &Stretch, ftp: Watts) -> [f64; 2] {
    stretch.watts.map_or([UNKNOWN; 2], |(from, to)| {
        [from, to].map(|watts| watts / ftp.as_f64())
    })
}

/// Lays the stretches side by side, width by duration and height by intensity.
/// The tallest (at least FTP) reaches the top.
#[must_use]
pub fn blocks(stretches: &[Stretch], ftp: Watts, zones: &PowerZones) -> Vec<Block> {
    let total: Duration = stretches.iter().map(|stretch| stretch.duration).sum();
    if total.is_zero() || ftp.0 <= 0 {
        return Vec::new();
    }
    let top = top(stretches, ftp);
    let mut start = Duration::ZERO;
    stretches
        .iter()
        .map(|stretch| {
            let left = start.div_duration_f32(total);
            let [from, to] = ends(stretch, ftp);
            start += stretch.duration;
            let mean = stretch.watts.map(|(from, to)| f64::midpoint(from, to));
            Block {
                left,
                right: start.div_duration_f32(total),
                left_height: (from / top) as f32,
                right_height: (to / top) as f32,
                zone: mean.and_then(|watts| power_zone(zones, watts, ftp)),
                is_free: stretch.is_free,
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const FTP: Watts = Watts(200);

    fn stretch(seconds: u64, watts: Option<(f64, f64)>) -> Stretch {
        Stretch {
            duration: Duration::from_secs(seconds),
            is_free: watts.is_none(),
            watts,
        }
    }

    fn laid_out(stretches: &[Stretch]) -> Vec<Block> {
        blocks(stretches, FTP, &PowerZones::default())
    }

    #[test]
    fn widths_follow_durations_and_heights_intensity() {
        let blocks = laid_out(&[
            stretch(60, Some((100.0, 100.0))),
            stretch(180, Some((120.0, 240.0))),
        ]);
        assert_eq!((blocks[0].left, blocks[0].right), (0.0, 0.25));
        assert_eq!((blocks[1].left, blocks[1].right), (0.25, 1.0));
        assert_eq!(blocks[1].right_height, 1.0);
        assert_eq!(blocks[1].left_height, 0.5);
        assert_eq!((blocks[0].zone, blocks[1].zone), (Some(1), Some(3)));
    }

    #[test]
    fn easy_workouts_are_scaled_to_ftp() {
        let easy = [stretch(60, Some((100.0, 100.0)))];
        assert_eq!(laid_out(&easy)[0].left_height, 0.5);
        assert!(laid_out(&[]).is_empty());
    }

    #[test]
    fn a_free_ride_has_a_block_without_a_zone() {
        let block = laid_out(&[stretch(60, None)])[0];
        assert_eq!((block.left_height, block.zone), (0.5, None));
    }
}
