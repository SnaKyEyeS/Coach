//! How a road lies across: how much of its width can be ridden on, and which lines there are.
//!
//! All that riders do beside one another comes from here, so that a race on a lane of 3 m is
//! ridden on 3 m. What two bicycles need between them is the same on every road, and is in
//! [`sight`](super::sight).

use super::bot::BESIDE_THE_BUNCH;
use super::sight::APART;

/// The two lines that a bunch rides in, by their distance from the middle, in metres.
pub(super) const FILE: f64 = 0.5;
/// The narrowest road that a race can be ridden on, in metres: the two lines of a bunch and,
/// beside them, one who goes back to its end.
pub const NARROWEST_M: f64 = 2.8;
/// The widest, in metres: more than any road has.
pub const WIDEST_M: f64 = 50.0;

/// What a rider keeps free between his wheels and the edge of the road, as a share of its
/// width: half a metre on an ordinary road of 6 m, a quarter of one on a lane of 3 m, where
/// everybody rides nearer to the edge because there is no other place. Judgement.
const KEPT_FREE: f64 = 1.0 / 12.0;
/// ... but never less than this, in metres: half a handlebar is 0.21 m, and the hands stay
/// over the road. And never more than that: a wide road is not ridden in its middle.
const LEAST_FREE: f64 = 0.25;
const MOST_FREE: f64 = 0.5;
/// Between two lines, in metres, where a free one is looked for.
const LINES: f64 = 0.5;

/// The part of a road that is ridden on.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Lane {
    /// How far from the middle of the road one may ride, in metres.
    edge_m: f64,
}

impl Lane {
    /// That of a road so many metres wide.
    pub(super) fn of(road_width_m: f64) -> Self {
        let free = (KEPT_FREE * road_width_m).clamp(LEAST_FREE, MOST_FREE);
        Self {
            edge_m: road_width_m / 2.0 - free,
        }
    }

    /// Whether a race can be ridden on a road so many metres wide.
    pub(super) fn is_enough(road_width_m: f64) -> bool {
        (NARROWEST_M..=WIDEST_M).contains(&road_width_m)
    }

    /// The nearest place to this one that is on it, by the distance from the middle.
    pub(super) fn within(self, aside_m: f64) -> f64 {
        aside_m.clamp(-self.edge_m, self.edge_m)
    }

    /// Whether this is on it.
    pub(super) fn has(self, aside_m: f64) -> bool {
        (-self.edge_m..=self.edge_m).contains(&aside_m)
    }

    /// The lines that a free one is chosen from, from the left to the right.
    pub(super) fn lines(self) -> impl Iterator<Item = f64> {
        let count = (2.0 * self.edge_m / LINES).floor().max(1.0);
        let apart = 2.0 * self.edge_m / count;
        // The last one would be beyond the edge on some roads, by a rounding.
        (0..=count as i32).map(move |index| self.within(f64::from(index) * apart - self.edge_m))
    }

    /// The line of one who goes back beside a bunch, on the side that he is on.
    pub(super) fn beside_the_bunch(self, aside_m: f64) -> f64 {
        BESIDE_THE_BUNCH.min(self.edge_m).copysign(aside_m)
    }
}

/// Whether one who goes back is far enough aside for the bunch to pass him.
pub(super) fn is_out_of_the_way(aside_m: f64) -> bool {
    aside_m.abs() > FILE + APART + 0.1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_ordinary_road_and_a_narrow_lane() {
        let road = Lane::of(6.0);
        assert_eq!(road.edge_m, 2.5);
        let lines: Vec<f64> = road.lines().collect();
        assert_eq!(lines.len(), 11);
        assert_eq!((lines[0], lines[3], lines[10]), (-2.5, -1.0, 2.5));
        assert_eq!(road.beside_the_bunch(-0.3), -1.6);

        let lane = Lane::of(3.0);
        assert_eq!(lane.edge_m, 1.25);
        assert_eq!(lane.lines().count(), 6);
        assert_eq!(lane.beside_the_bunch(0.3), 1.25);
        assert_eq!((lane.within(2.0), lane.within(-0.4)), (1.25, -0.4));
        assert!(lane.has(1.25) && !lane.has(1.26) && !lane.has(f64::NAN));
    }

    /// On every road that is raced on: two lines, and somebody beside them who is in nobody's
    /// way.
    #[test]
    fn there_is_room_beside_a_bunch() {
        for tenths in 28..=500 {
            let width = f64::from(tenths) / 10.0;
            assert!(Lane::is_enough(width));
            let lane = Lane::of(width);
            assert!(is_out_of_the_way(lane.beside_the_bunch(1.0)), "{width}");
            let lines: Vec<f64> = lane.lines().collect();
            let apart = lines.windows(2).map(|pair| pair[1] - pair[0]);
            assert!(
                apart.into_iter().all(|metres| metres >= LINES - 1e-9),
                "{width}"
            );
        }
        assert!(!Lane::is_enough(2.7) && !Lane::is_enough(f64::NAN) && !Lane::is_enough(60.0));
    }

    /// Not even by a rounding: a race that is saved while somebody is on his way there would be
    /// refused.
    #[test]
    fn no_line_that_is_offered_is_beyond_the_edge() {
        for hundredths in 280..=5000 {
            let width_m = f64::from(hundredths) / 100.0;
            let lane = Lane::of(width_m);
            assert!(lane.lines().all(|line| lane.has(line)), "{width_m} m");
        }
    }
}
