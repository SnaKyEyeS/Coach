//! A course: altitude, and where known the position on the map, along a
//! distance.
//!
//! Distance is measured along the road, as a wheel measures it. Files such as
//! GPX are turned into a [`Course`] by importers outside this crate; a made-up
//! course comes from [`Course::from_gradients`].

mod climbs;

pub use climbs::{Climb, LEAST_AVERAGE, LEAST_GAIN, SHORTEST, Stretch};

use crate::units::{GradePercent, Metres};

/// A position on the map (WGS 84).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct LatLon {
    /// Latitude in degrees, north positive.
    pub latitude: f64,
    /// Longitude in degrees, east positive.
    pub longitude: f64,
}

/// One point of a course.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CoursePoint {
    /// Distance from the start, along the road.
    pub distance: Metres,
    /// Altitude above sea level, or above the start of a made-up course.
    pub altitude: Metres,
    /// Position on the map, if known.
    pub position: Option<LatLon>,
}

/// Why points do not make a course. Points are counted from 0.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum CourseError {
    /// Fewer than two points.
    #[error("a course needs at least two points")]
    TooShort,
    /// The first point is not at distance zero.
    #[error("a course must start at distance zero")]
    DoesNotStartAtZero,
    /// A distance does not increase, or a value is not a number.
    #[error("point {0} is not a number or not further than the one before")]
    InvalidPoint(usize),
    /// The altitude changes by more than the distance along the road.
    #[error("the road to point {0} is steeper than vertical")]
    TooSteep(usize),
}

/// What comes after the last point of a course.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AfterTheEnd {
    /// Nothing: the course is over.
    #[default]
    Over,
    /// The first point, which is the same place: the course is a loop, and goes on
    /// without a jump.
    Loop,
    /// The first point, which is another place: the course starts again there, with
    /// a jump in altitude and position. The gradient never looks across it.
    Again,
}

/// The gradient that a rider feels is the mean over so much road. Without that the trainer would be
/// jerked at every point of a recorded track.
pub const RIDDEN_SMOOTHING: Metres = Metres(20.0);

/// A course, straight between its points.
#[derive(Debug, Clone, PartialEq)]
pub struct Course {
    /// At least two, distances strictly increasing from zero.
    points: Vec<CoursePoint>,
    after: AfterTheEnd,
    /// Where it is narrowest.
    road_width: Metres,
}

/// The width of a road that nothing is known of: two lanes.
pub const ORDINARY_ROAD: Metres = Metres(6.0);

impl Course {
    /// A course through `points`.
    ///
    /// # Errors
    /// [`CourseError`] unless there are at least two points, at finite and
    /// strictly increasing distances from zero.
    pub fn new(points: Vec<CoursePoint>) -> Result<Self, CourseError> {
        let first = points.first().ok_or(CourseError::TooShort)?;
        if points.len() < 2 {
            return Err(CourseError::TooShort);
        }
        if first.distance.0 != 0.0 {
            return Err(CourseError::DoesNotStartAtZero);
        }
        if !first.altitude.0.is_finite() {
            return Err(CourseError::InvalidPoint(0));
        }
        for (index, pair) in points.windows(2).enumerate() {
            let length = pair[1].distance.0 - pair[0].distance.0;
            let rise = pair[1].altitude.0 - pair[0].altitude.0;
            if !(length > 0.0 && length.is_finite() && rise.is_finite()) {
                return Err(CourseError::InvalidPoint(index + 1));
            }
            if rise.abs() >= length {
                return Err(CourseError::TooSteep(index + 1));
            }
        }
        Ok(Self {
            points,
            after: AfterTheEnd::Over,
            road_width: ORDINARY_ROAD,
        })
    }

    /// The same course, which starts again whenever its end is reached. It is a loop
    /// if its last point lies as high as its first one.
    ///
    /// Distances may then be larger than its length: they count every lap.
    #[must_use]
    pub fn repeating(self) -> Self {
        let first = self.points.first().map(|point| point.altitude.0);
        let last = self.points.last().map(|point| point.altitude.0);
        let is_closed = first
            .zip(last)
            .is_some_and(|(first, last)| (first - last).abs() < 0.01);
        Self {
            after: if is_closed {
                AfterTheEnd::Loop
            } else {
                AfterTheEnd::Again
            },
            ..self
        }
    }

    /// The same course on a road of this width, where it is narrowest. Without this it is
    /// [`ORDINARY_ROAD`].
    #[must_use]
    pub fn on_a_road_of(self, road_width: Metres) -> Self {
        Self { road_width, ..self }
    }

    /// The width of its road, where it is narrowest.
    #[must_use]
    pub fn road_width(&self) -> Metres {
        self.road_width
    }

    /// What comes after its end.
    #[must_use]
    pub fn after_the_end(&self) -> AfterTheEnd {
        self.after
    }

    /// Whether this distance is past the end of a course that does not repeat.
    #[must_use]
    pub fn is_over_at(&self, distance: Metres) -> bool {
        self.after == AfterTheEnd::Over && distance.0 >= self.length().0
    }

    /// The lap this distance is in, from 0, and how far into it: 0 and the distance
    /// itself, at most the length, on a course that does not repeat. Before the start
    /// it is 0 and the distance, which is below 0.
    #[must_use]
    pub fn lap_at(&self, distance: Metres) -> (u32, Metres) {
        let length = self.length().0;
        if self.after == AfterTheEnd::Over || distance.0.is_nan() || distance.0 < 0.0 {
            return (0, Metres(distance.0.min(length)));
        }
        let lap = (distance.0 / length).floor();
        // Rounding may give the length itself.
        (
            lap as u32,
            Metres((distance.0 - lap * length).clamp(0.0, length)),
        )
    }

    /// A made-up course: stretches of road of constant gradient, starting at
    /// altitude zero.
    ///
    /// # Errors
    /// [`CourseError`] if there is no stretch, or one has no length or an
    /// impossible gradient.
    pub fn from_gradients(stretches: &[(Metres, GradePercent)]) -> Result<Self, CourseError> {
        let mut point = CoursePoint {
            distance: Metres(0.0),
            altitude: Metres(0.0),
            position: None,
        };
        let mut points = vec![point];
        for (length, gradient) in stretches {
            point.distance.0 += length.0;
            point.altitude.0 += length.0 * (f64::from(gradient.0) / 100.0).atan().sin();
            points.push(point);
        }
        Self::new(points)
    }

    /// The points, in order.
    #[must_use]
    pub fn points(&self) -> &[CoursePoint] {
        &self.points
    }

    /// Total length, of one lap if it repeats.
    #[must_use]
    pub fn length(&self) -> Metres {
        self.points.last().map_or(Metres(0.0), |last| last.distance)
    }

    /// Total climbing: the sum of all rises between points. Noisy recorded
    /// altitudes make it too large; smoothing them is up to the importer.
    #[must_use]
    pub fn ascent(&self) -> Metres {
        Metres(
            self.points
                .windows(2)
                .map(|pair| (pair[1].altitude.0 - pair[0].altitude.0).max(0.0))
                .sum(),
        )
    }

    /// The climbing from this distance to the end, as [`ascent`](Self::ascent) counts it.
    #[must_use]
    pub fn ascent_from(&self, from: Metres) -> Metres {
        let mut low = self.altitude_at(from).0;
        let mut gained = 0.0;
        let ahead = self.points.iter().filter(|point| point.distance.0 > from.0);
        for point in ahead {
            gained += (point.altitude.0 - low).max(0.0);
            low = point.altitude.0;
        }
        Metres(gained)
    }

    /// The gradients of the steepest 100 m down and up between two distances of one lap, the
    /// first at most 0 and the second at least 0; of all of the stretch if it is shorter.
    /// Before the start of a loop is the end of the lap before.
    #[must_use]
    pub fn steepest_between(&self, from: Metres, to: Metres) -> (GradePercent, GradePercent) {
        climbs::steepest_between(self, from.0, to.0)
    }

    /// Its climbs, in order. On a loop one may go on past the seam: its end is then past
    /// the length of a lap.
    #[must_use]
    pub fn climbs(&self) -> Vec<Climb> {
        climbs::find(self)
    }

    /// The gradient of its steepest 100 m uphill; of all of it if it is shorter.
    #[must_use]
    pub fn steepest(&self) -> GradePercent {
        climbs::steepest(self)
    }

    /// Altitude at a distance. Past the end of a course that does not repeat it is that of the
    /// end, and before the start that of the start; but before the start of a loop is the end of
    /// the lap before.
    #[must_use]
    pub fn altitude_at(&self, distance: Metres) -> Metres {
        let (from, to, share) = self.locate(distance);
        Metres(between(from.altitude.0, to.altitude.0, share))
    }

    /// Position on the map at a distance, if both neighbouring points have one.
    /// Interpolated in degrees, which is exact enough between the points of a
    /// recorded track; courses across the 180° meridian are not supported.
    #[must_use]
    pub fn position_at(&self, distance: Metres) -> Option<LatLon> {
        let (from, to, share) = self.locate(distance);
        let (from, to) = (from.position?, to.position?);
        Some(LatLon {
            latitude: between(from.latitude, to.latitude, share),
            longitude: between(from.longitude, to.longitude, share),
        })
    }

    /// Gradient at a distance, averaged over `smoothing` metres of road centred
    /// there. Without smoothing the trainer would be jerked at every point of a
    /// recorded track. Near the ends the stretch is cut short; zero smoothing
    /// gives the gradient between the two neighbouring points.
    #[must_use]
    pub fn gradient_at(&self, distance: Metres, smoothing: Metres) -> GradePercent {
        let length = self.length().0;
        let half = smoothing.0.max(0.0) / 2.0;
        let here = self.on_the_lap(distance);
        let (start, end) = match self.after {
            // Across the seam as anywhere else; at the start into the lap before.
            AfterTheEnd::Loop => (here.0 + length - half, here.0 + length + half),
            AfterTheEnd::Over | AfterTheEnd::Again => (
                (here.0 - half).clamp(0.0, length),
                (here.0 + half).clamp(0.0, length),
            ),
        };
        let (road, rise) = if end - start > 1e-3 {
            let altitude = |at: f64| {
                // The end itself, and not the start of the next lap.
                if at == length && self.after == AfterTheEnd::Again {
                    self.points.last().map_or(0.0, |last| last.altitude.0)
                } else {
                    self.altitude_at(Metres(at)).0
                }
            };
            let rise = altitude(end) - altitude(start);
            (end - start, rise)
        } else {
            let (from, to, _) = self.locate(distance);
            (
                to.distance.0 - from.distance.0,
                to.altitude.0 - from.altitude.0,
            )
        };
        // From rise per road length (a sine) to rise per horizontal length.
        GradePercent(((rise / road).asin().tan() * 100.0) as f32)
    }

    /// The gradient as it is ridden, alone or in a race, and beforehand to see how far a workout
    /// gets: the mean over [`RIDDEN_SMOOTHING`], and level past the end of a course that does not
    /// repeat.
    #[must_use]
    pub fn ridden_gradient(&self, at: Metres) -> GradePercent {
        if self.is_over_at(at) {
            GradePercent(0.0)
        } else {
            self.gradient_at(at, RIDDEN_SMOOTHING)
        }
    }

    /// Where on a lap this distance is. Before the start of a loop is the end of the lap before;
    /// before that of any other course there is nothing, and it is the distance itself.
    #[must_use]
    pub fn on_the_lap(&self, distance: Metres) -> Metres {
        let length = self.length().0;
        if self.after == AfterTheEnd::Loop && distance.0 < 0.0 {
            return Metres(distance.0.rem_euclid(length).min(length));
        }
        self.lap_at(distance).1
    }

    /// The points around a distance, and how far between them it is (0 to 1).
    fn locate(&self, distance: Metres) -> (&CoursePoint, &CoursePoint, f64) {
        let distance = self.on_the_lap(distance);
        let next = self
            .points
            .partition_point(|point| point.distance.0 <= distance.0)
            .clamp(1, self.points.len() - 1);
        let (from, to) = (&self.points[next - 1], &self.points[next]);
        let share = (distance.0 - from.distance.0) / (to.distance.0 - from.distance.0);
        (from, to, share.clamp(0.0, 1.0))
    }
}

fn between(from: f64, to: f64, share: f64) -> f64 {
    from + (to - from) * share
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn past_its_end_a_road_is_ridden_level_unless_it_goes_on() -> Result<(), CourseError> {
        let climb = Course::from_gradients(&[
            (Metres(100.0), GradePercent(0.0)),
            (Metres(100.0), GradePercent(6.0)),
        ])?;
        let ridden = |course: &Course, at: f64| course.ridden_gradient(Metres(at)).0;
        // Half of the twenty metres are on the climb.
        assert!((ridden(&climb, 100.0) - 3.0).abs() < 0.01);
        assert!((ridden(&climb, 199.9) - 6.0).abs() < 0.01);
        assert_eq!(ridden(&climb, 200.0).to_bits(), 0.0_f32.to_bits());
        assert!((ridden(&climb.repeating(), 350.0) - 6.0).abs() < 0.01);
        Ok(())
    }

    /// By hand, for the ride, the race and what is said beforehand of a workout all share it. In the
    /// middle of a kink any length gives the same: beside it the length shows.
    #[test]
    fn a_road_is_ridden_as_the_mean_over_twenty_metres() -> Result<(), CourseError> {
        let climb = Course::from_gradients(&[
            (Metres(100.0), GradePercent(0.0)),
            (Metres(100.0), GradePercent(6.0)),
        ])?;
        // Of ten metres ahead and ten behind so many are on the climb.
        for (at, metres) in [
            (89.0, 0.0),
            (92.0, 2.0),
            (95.0, 5.0),
            (105.0, 15.0),
            (110.5, 20.0),
        ] {
            let ridden = climb.ridden_gradient(Metres(at)).0;
            let by_hand = 6.0 * metres / 20.0;
            assert!((ridden - by_hand).abs() < 0.01, "{at} m: {ridden} %");
        }
        Ok(())
    }

    fn point(distance: f64, altitude: f64) -> CoursePoint {
        CoursePoint {
            distance: Metres(distance),
            altitude: Metres(altitude),
            position: None,
        }
    }

    /// 1 km flat, 1 km at 10 %, 1 km at -5 %.
    fn hill() -> Result<Course, CourseError> {
        Course::from_gradients(&[
            (Metres(1000.0), GradePercent(0.0)),
            (Metres(1000.0), GradePercent(10.0)),
            (Metres(1000.0), GradePercent(-5.0)),
        ])
    }

    fn assert_close(value: f64, expected: f64) {
        assert!((value - expected).abs() < 1e-3, "{value} is not {expected}");
    }

    #[test]
    fn a_made_up_course_has_the_gradients_asked_for() -> Result<(), CourseError> {
        let course = hill()?;
        assert_eq!(course.length(), Metres(3000.0));
        // sin(atan 0.1) = 0.0995037
        assert_close(course.ascent().0, 99.5037);
        assert_close(course.altitude_at(Metres(1500.0)).0, 49.7519);
        for (distance, gradient) in [(500.0, 0.0), (1500.0, 10.0), (2500.0, -5.0)] {
            for smoothing in [0.0, 50.0] {
                let found = course.gradient_at(Metres(distance), Metres(smoothing));
                assert_close(f64::from(found.0), gradient);
            }
        }
        Ok(())
    }

    #[test]
    fn smoothing_blends_the_gradients_around_a_change() -> Result<(), CourseError> {
        let course = hill()?;
        // Half flat, half 10 %: a rise of 0.0497519 per metre of road.
        let gradient = course.gradient_at(Metres(1000.0), Metres(100.0));
        assert_close(f64::from(gradient.0), 4.9814);
        // Exactly at a point, the road ahead counts.
        assert_close(
            f64::from(course.gradient_at(Metres(1000.0), Metres(0.0)).0),
            10.0,
        );
        Ok(())
    }

    #[test]
    fn beyond_the_ends_the_course_goes_on_as_at_its_ends() -> Result<(), CourseError> {
        let course = hill()?;
        assert_eq!(course.altitude_at(Metres(-10.0)), Metres(0.0));
        assert_eq!(
            course.altitude_at(Metres(9000.0)),
            course.altitude_at(Metres(3000.0))
        );
        for smoothing in [0.0, 50.0] {
            let gradient = course.gradient_at(Metres(3000.0), Metres(smoothing));
            assert_close(f64::from(gradient.0), -5.0);
            assert!(
                course
                    .gradient_at(Metres(9000.0), Metres(smoothing))
                    .0
                    .is_finite()
            );
        }
        Ok(())
    }

    #[test]
    fn interpolates_the_position() -> Result<(), CourseError> {
        let at = |distance, latitude, longitude| CoursePoint {
            position: Some(LatLon {
                latitude,
                longitude,
            }),
            ..point(distance, 0.0)
        };
        let course = Course::new(vec![
            at(0.0, 50.0, 3.0),
            at(100.0, 50.2, 3.4),
            point(200.0, 0.0),
        ])?;
        let middle = course.position_at(Metres(50.0));
        assert!(
            middle.is_some_and(
                |p| (p.latitude - 50.1).abs() < 1e-9 && (p.longitude - 3.2).abs() < 1e-9
            )
        );
        assert_eq!(course.position_at(Metres(150.0)), None);
        Ok(())
    }

    #[test]
    fn refuses_points_that_are_no_course() {
        let cases = [
            (vec![], CourseError::TooShort),
            (vec![point(0.0, 0.0)], CourseError::TooShort),
            (
                vec![point(5.0, 0.0), point(10.0, 0.0)],
                CourseError::DoesNotStartAtZero,
            ),
            (
                vec![point(0.0, 0.0), point(10.0, 0.0), point(10.0, 1.0)],
                CourseError::InvalidPoint(2),
            ),
            (
                vec![point(0.0, 0.0), point(10.0, f64::NAN)],
                CourseError::InvalidPoint(1),
            ),
            (
                vec![point(0.0, 0.0), point(f64::INFINITY, 0.0)],
                CourseError::InvalidPoint(1),
            ),
            (
                vec![point(0.0, 0.0), point(10.0, 11.0)],
                CourseError::TooSteep(1),
            ),
        ];
        for (points, error) in cases {
            assert_eq!(Course::new(points), Err(error));
        }
        assert_eq!(Course::from_gradients(&[]), Err(CourseError::TooShort));
    }

    proptest! {
        #[test]
        fn lookups_stay_within_the_course(
            stretches in proptest::collection::vec((1.0_f64..5000.0, -25.0_f32..25.0), 1..30),
            distance in -1e4_f64..2e5,
            smoothing in 0.0_f64..500.0,
        ) {
            let stretches: Vec<_> = stretches
                .into_iter()
                .map(|(length, gradient)| (Metres(length), GradePercent(gradient)))
                .collect();
            let course = Course::from_gradients(&stretches);
            prop_assert!(course.is_ok());
            if let Ok(course) = course {
                let gradient = course.gradient_at(Metres(distance), Metres(smoothing)).0;
                prop_assert!(gradient.abs() < 25.01, "{}", gradient);
                let altitude = course.altitude_at(Metres(distance)).0;
                let altitudes = course.points().iter().map(|point| point.altitude.0);
                prop_assert!(altitude >= altitudes.clone().fold(f64::MAX, f64::min) - 1e-9);
                prop_assert!(altitude <= altitudes.fold(f64::MIN, f64::max) + 1e-9);
            }
        }
    }

    #[test]
    fn a_loop_goes_on_without_a_jump() -> Result<(), CourseError> {
        // Up 50 m and down again, a kilometre each.
        let hill = [
            (Metres(1000.0), GradePercent(5.0)),
            (Metres(1000.0), GradePercent(-5.0)),
        ];
        let course = Course::from_gradients(&hill)?.repeating();
        assert_eq!(course.after_the_end(), AfterTheEnd::Loop);
        assert_eq!(course.length(), Metres(2000.0));
        for at in [0.0, 1.0, 500.0, 1999.0] {
            for lap in 1..4 {
                let later = Metres(at + 2000.0 * f64::from(lap));
                assert_eq!(course.lap_at(later), (lap, Metres(at)));
                let difference = course.altitude_at(later).0 - course.altitude_at(Metres(at)).0;
                assert!(difference.abs() < 1e-9);
            }
        }
        // Metre by metre over the seam: no step in altitude or gradient.
        let mut before = course.altitude_at(Metres(1980.0));
        let mut steepness = course.gradient_at(Metres(1980.0), Metres(20.0)).0;
        for at in 1981..2020 {
            let at = Metres(f64::from(at));
            let (altitude, gradient) = (
                course.altitude_at(at),
                course.gradient_at(at, Metres(20.0)).0,
            );
            assert!((altitude.0 - before.0).abs() < 0.051);
            assert!((gradient - steepness).abs() < 0.51, "{at:?}: {gradient}");
            (before, steepness) = (altitude, gradient);
        }
        assert!((steepness - 5.0).abs() < 1e-3);
        assert!(!course.is_over_at(Metres(1e6)));
        Ok(())
    }

    #[test]
    fn an_open_road_starts_again_and_the_jump_is_no_gradient() -> Result<(), CourseError> {
        let climb = [(Metres(1000.0), GradePercent(6.0))];
        let once = Course::from_gradients(&climb)?;
        assert!(once.is_over_at(Metres(1000.0)));
        assert_eq!(once.lap_at(Metres(1500.0)), (0, Metres(1000.0)));
        let course = once.repeating();
        assert_eq!(course.after_the_end(), AfterTheEnd::Again);
        assert_eq!(course.lap_at(Metres(1500.0)), (1, Metres(500.0)));
        for at in [990.0, 999.9, 1000.0, 1005.0, 1990.0] {
            let gradient = course.gradient_at(Metres(at), Metres(20.0)).0;
            assert!((gradient - 6.0).abs() < 1e-3, "{at}: {gradient}");
        }
        Ok(())
    }
}
