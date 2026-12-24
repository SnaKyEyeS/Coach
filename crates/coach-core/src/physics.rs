//! How fast a rider would go outdoors: speed, distance and climbing from power
//! and gradient, for free rides and virtual routes.
//!
//! The model is the standard one (J. C. Martin et al., "Validation of a
//! Mathematical Model for Road Cycling Power", *Journal of Applied
//! Biomechanics* 14, 1998), without wind and bearing friction:
//!
//! ```text
//! efficiency · P / v = m g sin θ + m g Crr cos θ + ½ ρ CdA v² + (m + m_w) dv/dt
//! ```
//!
//! with θ the slope angle and `m_w` the mass equivalent to the spinning wheels.

use core::time::Duration;

use crate::units::{GradePercent, Metres, MetresPerSecond, Watts};

/// Standard gravity, m/s².
const GRAVITY: f64 = 9.806_65;

/// Longest integration step. Steady speeds do not depend on it; it only sets
/// how finely an acceleration is followed.
const MAX_STEP: Duration = Duration::from_millis(100);

/// Halvings of the speed interval when solving a step: 40 m/s / 2⁴⁰ is far
/// below anything visible.
const BISECTIONS: u32 = 40;

/// Mass of the rider unless told otherwise, in kg.
pub const DEFAULT_RIDER_MASS: f64 = 70.0;

/// Mass of everything else that rolls along, in kg: a road bicycle of 8 kg,
/// shoes, clothes and a bottle.
pub const EQUIPMENT_MASS: f64 = 10.0;

/// Rider, bicycle and air.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RidingParameters {
    /// Mass of rider, bicycle and equipment, in kg. Default
    /// [`DEFAULT_RIDER_MASS`] and [`EQUIPMENT_MASS`].
    pub mass: f64,
    /// Rolling resistance coefficient. Default 0.004, a good road tyre on
    /// asphalt.
    pub rolling_resistance: f64,
    /// Drag area, in m². Default 0.32, hands on the hoods.
    pub drag_area: f64,
    /// Density of the air, in kg/m³. Default 1.225, sea level at 15 °C.
    pub air_density: f64,
    /// Share of the power that reaches the road. Default 0.976 (Martin et al.).
    pub efficiency: f64,
    /// Mass equivalent to the rotation of the wheels, in kg. Default 1.4
    /// (Martin et al.: 0.14 kg·m² at a radius of 0.311 m).
    pub wheel_mass: f64,
    /// Highest speed. Stands for the brakes on a descent, which the model does
    /// not have. Default 22 m/s, about 80 km/h.
    pub max_speed: MetresPerSecond,
}

impl Default for RidingParameters {
    fn default() -> Self {
        Self {
            mass: DEFAULT_RIDER_MASS + EQUIPMENT_MASS,
            rolling_resistance: 0.004,
            drag_area: 0.32,
            air_density: 1.225,
            efficiency: 0.976,
            wheel_mass: 1.4,
            max_speed: MetresPerSecond(22.0),
        }
    }
}

impl RidingParameters {
    /// The same for a rider of this mass, in kg.
    #[must_use]
    pub fn with_rider(self, mass: f64) -> Self {
        Self {
            mass: mass + EQUIPMENT_MASS,
            ..self
        }
    }
}

/// The simulated bicycle: its speed, and how far and how high it has come.
#[derive(Debug, Clone, PartialEq)]
pub struct VirtualBike {
    parameters: RidingParameters,
    speed: f64,
    distance: f64,
    climbed: f64,
}

impl VirtualBike {
    /// A bicycle standing still.
    #[must_use]
    pub fn new(parameters: RidingParameters) -> Self {
        Self {
            parameters,
            speed: 0.0,
            distance: 0.0,
            climbed: 0.0,
        }
    }

    /// A bicycle on the move, which has covered and climbed something already: to
    /// carry a ride on. A speed out of range is put within it.
    #[must_use]
    pub fn moving(
        parameters: RidingParameters,
        speed: MetresPerSecond,
        distance: Metres,
        climbed: Metres,
    ) -> Self {
        let speed = if speed.0.is_finite() { speed.0 } else { 0.0 };
        Self {
            speed: f64::from(speed.clamp(0.0, parameters.max_speed.0.max(0.0))),
            distance: distance.0,
            climbed: climbed.0,
            parameters,
        }
    }

    /// Present speed.
    #[must_use]
    pub fn speed(&self) -> MetresPerSecond {
        MetresPerSecond(self.speed as f32)
    }

    /// Distance covered since the start.
    #[must_use]
    pub fn distance(&self) -> Metres {
        Metres(self.distance)
    }

    /// Metres climbed since the start; descents do not count back.
    #[must_use]
    pub fn climbed(&self) -> Metres {
        Metres(self.climbed)
    }

    /// Rides for `duration` at constant power and gradient. Without power on a
    /// climb the bicycle stops; it never rolls backwards. A gradient that is not
    /// a number counts as flat.
    pub fn advance(&mut self, power: Watts, gradient: GradePercent, duration: Duration) {
        let slope = if gradient.0.is_finite() {
            (f64::from(gradient.0) / 100.0).atan()
        } else {
            0.0
        };
        let steps = duration.div_duration_f64(MAX_STEP).ceil();
        if steps == 0.0 {
            return;
        }
        let dt = duration.as_secs_f64() / steps;
        for _ in 0..steps as u64 {
            let before = self.speed;
            self.speed = self.speed_after(power.as_f64().max(0.0), slope, dt);
            let covered = f64::midpoint(before, self.speed) * dt;
            self.distance += covered;
            self.climbed += (covered * slope.sin()).max(0.0);
        }
    }

    /// Solves one implicit step for the speed at its end.
    ///
    /// The force of the pedals, P / v, is infinite at a standstill, so an
    /// explicit step cannot start from there. Taken at the end of the step
    /// instead, the balance of forces grows steadily with the speed tried:
    /// there is one solution, bisection always finds it, and no step length or
    /// gradient makes it unstable.
    fn speed_after(&self, power: f64, slope: f64, dt: f64) -> f64 {
        let p = &self.parameters;
        let constant = p.mass * GRAVITY * (slope.sin() + p.rolling_resistance * slope.cos());
        let drag = 0.5 * p.air_density * p.drag_area;
        let inertia = (p.mass + p.wheel_mass) / dt;
        let drive = p.efficiency * power;
        // Times the speed, to stay finite at zero.
        let is_too_fast = |speed: f64| {
            (inertia * (speed - self.speed) + constant + drag * speed * speed) * speed > drive
        };
        let (mut low, mut high) = (0.0, f64::from(p.max_speed.0));
        if !is_too_fast(high) {
            return high;
        }
        for _ in 0..BISECTIONS {
            let middle = f64::midpoint(low, high);
            if is_too_fast(middle) {
                high = middle;
            } else {
                low = middle;
            }
        }
        // Without drive a standstill is a solution, approached from above.
        if high < 1e-6 { 0.0 } else { low }
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn bike() -> VirtualBike {
        VirtualBike::new(RidingParameters::default())
    }

    fn steady_speed(watts: i16, gradient: f32) -> f64 {
        let mut bike = bike();
        bike.advance(Watts(watts), GradePercent(gradient), 10 * MINUTE);
        bike.speed
    }

    #[test]
    fn flat_road_against_a_hand_calculation() {
        // At 10 m/s: rolling 80 · 9.80665 · 0.004 = 3.138 N; air 0.5 · 1.225 ·
        // 0.32 · 100 = 19.6 N; 22.738 N · 10 m/s / 0.976 = 232.97 W.
        assert!((steady_speed(233, 0.0) - 10.0).abs() < 0.001);
    }

    /// What a rider of 60 kg knows from the road. Drag area 0.32 m², rolling
    /// resistance 0.004, 70 kg in all.
    #[test]
    fn flat_speeds_are_those_of_a_road_rider() {
        let speeds = [100, 150, 200, 250].map(|watts| {
            let parameters = RidingParameters::default().with_rider(60.0);
            let mut bike = VirtualBike::new(parameters);
            bike.advance(Watts(watts), GradePercent(0.0), 10 * MINUTE);
            let kmh = bike.speed * 3.6;
            println!("{watts} W: {kmh:.1} km/h");
            kmh
        });
        for (kmh, expected) in speeds.into_iter().zip([26.0, 30.5, 34.0, 37.0]) {
            assert!((kmh - expected).abs() < 1.0, "{speeds:?}");
        }
    }

    #[test]
    fn climb_against_a_hand_calculation() {
        // 8 % at 4 m/s: sin θ = 0.079745, cos θ = 0.996815. Weight 62.562 N,
        // rolling 3.128 N, air 0.196 · 16 = 3.136 N; 68.826 N · 4 / 0.976 =
        // 282.07 W.
        assert!((steady_speed(282, 8.0) - 4.0).abs() < 0.002);
    }

    #[test]
    fn coasting_downhill_reaches_terminal_speed() {
        // -4 %: 784.532 N · (0.039968 - 0.004 · 0.999201) = 28.221 N against
        // 0.196 v²: v = 12.0 m/s.
        assert!((steady_speed(0, -4.0) - 12.0).abs() < 0.01);
    }

    #[test]
    fn a_steep_descent_is_capped() {
        assert_eq!(steady_speed(300, -20.0), 22.0);
    }

    #[test]
    fn accelerates_from_a_standstill() {
        // Without resistance v = √(2 η P t / m) = √(2 · 0.976 · 200 · 2 / 81.4)
        // = 3.10 m/s after 2 s; the resistances take a little.
        let mut bike = bike();
        bike.advance(Watts(200), GradePercent(0.0), Duration::from_secs(2));
        assert!((2.9..3.1).contains(&bike.speed), "{}", bike.speed);
    }

    #[test]
    fn stays_put_without_power() {
        for gradient in [0.0, 5.0, -0.3] {
            let mut bike = bike();
            bike.advance(Watts(0), GradePercent(gradient), MINUTE);
            assert_eq!((bike.speed, bike.distance), (0.0, 0.0), "{gradient}");
        }
        // Steeper than the rolling resistance it starts by itself.
        assert!(steady_speed(0, -1.0) > 1.0);
    }

    #[test]
    fn comes_to_a_stop_on_a_climb() {
        let mut bike = bike();
        bike.advance(Watts(250), GradePercent(0.0), MINUTE);
        bike.advance(Watts(0), GradePercent(10.0), MINUTE);
        assert_eq!(bike.speed, 0.0);
        let stopped_at = bike.distance;
        bike.advance(Watts(0), GradePercent(10.0), MINUTE);
        assert_eq!(bike.distance, stopped_at);
    }

    #[test]
    fn counts_metres_climbed_and_not_descended() {
        let mut bike = bike();
        bike.advance(Watts(250), GradePercent(6.0), 10 * MINUTE);
        let climbed = bike.climbed;
        // sin(atan 0.06) = 0.059892
        assert!((climbed - bike.distance * 0.059_892).abs() < 0.01);
        bike.advance(Watts(250), GradePercent(-6.0), 10 * MINUTE);
        assert_eq!(bike.climbed, climbed);
    }

    #[test]
    fn how_often_it_is_called_hardly_matters() {
        let mut coarse = bike();
        coarse.advance(Watts(200), GradePercent(2.0), MINUTE);
        let mut fine = bike();
        for _ in 0..600 {
            fine.advance(Watts(200), GradePercent(2.0), Duration::from_millis(100));
        }
        assert!((coarse.distance - fine.distance).abs() < 1e-6);
        let mut finer = bike();
        for _ in 0..6000 {
            finer.advance(Watts(200), GradePercent(2.0), Duration::from_millis(10));
        }
        assert!((coarse.distance - finer.distance).abs() < 1.0);
    }

    proptest! {
        #[test]
        fn always_finite_and_within_bounds(
            inputs in proptest::collection::vec(
                (any::<i16>(), -40.0_f32..40.0, 0_u64..3000), 1..50
            ),
        ) {
            let mut bike = bike();
            let mut distance = 0.0;
            for (watts, gradient, millis) in inputs {
                bike.advance(Watts(watts), GradePercent(gradient), Duration::from_millis(millis));
                prop_assert!((0.0..=22.0).contains(&bike.speed));
                prop_assert!(bike.distance >= distance && bike.distance.is_finite());
                prop_assert!(bike.climbed <= bike.distance);
                distance = bike.distance;
            }
        }
    }

    #[test]
    fn a_bicycle_on_the_move_goes_on_as_if_never_stopped() {
        let parameters = RidingParameters::default();
        let climb = GradePercent(3.0);
        let ride = |bike: &mut VirtualBike| {
            bike.advance(Watts(200), climb, Duration::from_secs(60));
        };
        let mut whole = VirtualBike::new(parameters);
        ride(&mut whole);
        // The speed is told with the precision of an f32.
        let mut resumed =
            VirtualBike::moving(parameters, whole.speed(), whole.distance(), whole.climbed());
        ride(&mut whole);
        ride(&mut resumed);
        assert!((whole.distance().0 - resumed.distance().0).abs() < 1e-3);
        assert!((whole.climbed().0 - resumed.climbed().0).abs() < 1e-3);
        for (given, speed) in [(-1.0, 0.0), (f32::NAN, 0.0), (99.0, 22.0)] {
            let zero = Metres(0.0);
            let bike = VirtualBike::moving(parameters, MetresPerSecond(given), zero, zero);
            assert_eq!(bike.speed().0, speed);
        }
    }
}
