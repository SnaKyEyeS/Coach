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

/// Standard gravity, m/s²: for the simulated bicycle, and for what a trainer makes of a road.
pub const GRAVITY: f64 = 9.806_65;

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

/// The least that a shelter may be: riding level with others costs drag.
///
/// Measured for one neighbour: N. Barry, J. Sheridan, D. Burton, N. A. T. Brown, "The effect
/// of spatial position on the aerodynamic interactions between cyclists", Procedia Engineering
/// 72 (2014) 774-779, doi 10.1016/j.proeng.2014.06.131, figure 4a: about 7 % more drag with
/// 0.5 m between two riders side by side, read off the figure. With a rider on both sides the
/// true cost is not known; it may be more than this.
pub const LEAST_SHELTER: f64 = -0.07;
/// The most that a shelter may be: no air at all. Nobody comes near it.
pub const MOST_SHELTER: f64 = 1.0;

/// A shelter put within its limits; what is not a number is none.
#[must_use]
pub fn within_limits(shelter: f64) -> f64 {
    if shelter.is_nan() {
        0.0
    } else {
        shelter.clamp(LEAST_SHELTER, MOST_SHELTER)
    }
}

/// The share of the air drag that is left of all behind this shelter. The one place where what
/// is saved becomes what is left: for the speed of a bicycle, and for what a trainer is told.
#[must_use]
pub fn air_left(shelter: f64) -> f64 {
    1.0 - within_limits(shelter)
}

/// Rider and bicycle, in kg: more than twice the heaviest rider of a profile, with luggage.
const HEAVIEST: f64 = 500.0;
/// The air, in kg/m³: at -60 °C at sea level it is 1.66.
const DENSEST_AIR: f64 = 2.0;
/// Rolling resistance coefficient: beyond this one pushes the bicycle; loose sand has some 0.3.
const ROUGHEST_ROAD: f64 = 1.0;
/// Drag area, in m²: ten times that of an upright rider, as with a parachute.
const LARGEST_DRAG_AREA: f64 = 5.0;
/// In m/s: nobody has ridden a bicycle faster, not even behind a car (some 82 m/s).
const FASTEST: f64 = 100.0;
/// In metres, ridden or climbed: 25 times around the earth.
const FURTHEST: f64 = 1e9;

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

    /// The power that a speed takes on this gradient, with this shelter and
    /// while gaining so many m/s every second, in watts. Below 0 it takes brakes: how hard,
    /// [`braking_at`](Self::braking_at) tells.
    #[must_use]
    pub fn power_at(&self, speed: f64, gradient: GradePercent, shelter: f64, gaining: f64) -> f64 {
        self.force_at(speed, gradient, shelter, gaining) * speed / self.efficiency
    }

    /// The force of the brakes, in newtons, that does the same without any power; 0 where
    /// it takes power.
    #[must_use]
    pub fn braking_at(
        &self,
        speed: f64,
        gradient: GradePercent,
        shelter: f64,
        gaining: f64,
    ) -> f64 {
        (-self.force_at(speed, gradient, shelter, gaining)).max(0.0)
    }

    /// The speed that a power comes to in the end, in m/s.
    #[must_use]
    pub fn steady_speed(&self, power_w: f64, gradient: GradePercent, shelter: f64) -> f64 {
        let (mut low, mut high) = (0.0, f64::from(self.max_speed.0));
        for _ in 0..BISECTIONS {
            let middle = f64::midpoint(low, high);
            if self.power_at(middle, gradient, shelter, 0.0) > power_w {
                high = middle;
            } else {
                low = middle;
            }
        }
        low
    }

    /// The work of the legs that takes rider and bicycle so many metres higher, in joules.
    #[must_use]
    pub fn work_to_lift(&self, metres: f64) -> f64 {
        self.mass * GRAVITY * metres / self.efficiency
    }

    /// The force of the air behind this shelter for each (m/s)² of speed, in newtons.
    fn air_resistance(&self, shelter: f64) -> f64 {
        0.5 * self.air_density * self.drag_area * air_left(shelter)
    }

    /// The force of a road at this angle in radians, in newtons: its slope and its rolling
    /// resistance.
    fn road_resistance(&self, slope: f64) -> f64 {
        self.mass * GRAVITY * (slope.sin() + self.rolling_resistance * slope.cos())
    }

    /// What the wheel has to push with, in newtons.
    fn force_at(&self, speed: f64, gradient: GradePercent, shelter: f64, gaining: f64) -> f64 {
        self.road_resistance(angle_of(gradient))
            + self.air_resistance(shelter) * speed * speed
            + (self.mass + self.wheel_mass) * gaining
    }
}

/// The angle of a gradient, in radians. One that is not a finite number counts as flat, for
/// everything here.
fn angle_of(gradient: GradePercent) -> f64 {
    if gradient.0.is_finite() {
        (f64::from(gradient.0) / 100.0).atan()
    } else {
        0.0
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

    /// All there is to know of it.
    #[must_use]
    pub fn state(&self) -> BikeState {
        let p = &self.parameters;
        BikeState {
            mass_kg: p.mass,
            rolling_resistance: p.rolling_resistance,
            drag_area_m2: p.drag_area,
            air_density_kg_m3: p.air_density,
            efficiency: p.efficiency,
            wheel_mass_kg: p.wheel_mass,
            max_speed_mps: p.max_speed.0,
            speed_mps: self.speed,
            distance_m: self.distance,
            climbed_m: self.climbed,
        }
    }

    /// The bicycle that [`state`](Self::state) told of.
    ///
    /// # Errors
    /// [`NoBicycle`] if there cannot be such a one: a mass, a density, an efficiency or a
    /// highest speed that is not above 0, any other number but the distance below 0, one above
    /// its limit ([`HEAVIEST`] and those after it), a speed above the highest, or anything that
    /// is not a finite number.
    pub fn from_state(state: BikeState) -> Result<Self, NoBicycle> {
        let most = f64::from(state.max_speed_mps);
        let above_zero = [
            (state.mass_kg, HEAVIEST),
            (state.air_density_kg_m3, DENSEST_AIR),
            (state.efficiency, 1.0),
            (most, FASTEST),
        ];
        let at_least_zero = [
            (state.rolling_resistance, ROUGHEST_ROAD),
            (state.drag_area_m2, LARGEST_DRAG_AREA),
            (state.wheel_mass_kg, HEAVIEST),
            (state.climbed_m, FURTHEST),
            (state.speed_mps, most),
            (state.distance_m.abs(), FURTHEST),
        ];
        // What is not a number is within no limits.
        let is_one = above_zero
            .into_iter()
            .all(|(value, limit)| value > 0.0 && value <= limit)
            && at_least_zero
                .into_iter()
                .all(|(value, limit)| (0.0..=limit).contains(&value));
        if !is_one {
            return Err(NoBicycle);
        }
        Ok(Self {
            parameters: RidingParameters {
                mass: state.mass_kg,
                rolling_resistance: state.rolling_resistance,
                drag_area: state.drag_area_m2,
                air_density: state.air_density_kg_m3,
                efficiency: state.efficiency,
                wheel_mass: state.wheel_mass_kg,
                max_speed: MetresPerSecond(state.max_speed_mps),
            },
            speed: state.speed_mps,
            distance: state.distance_m,
            climbed: state.climbed_m,
        })
    }

    /// Rider, bicycle and air.
    #[must_use]
    pub fn parameters(&self) -> &RidingParameters {
        &self.parameters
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
        self.ride(power, gradient, 0.0, 0.0, duration);
    }

    /// The same among other riders and with brakes.
    ///
    /// `shelter` is the share of the air drag that the others save him: 0 alone, 0.35 close
    /// behind a wheel. It may be a little below 0, for level with another rider one feels more
    /// drag than alone; it goes from [`LEAST_SHELTER`] to [`MOST_SHELTER`]. One out of range
    /// is put within it, and what is not a number counts as 0.
    ///
    /// `braking_n` is the force of the brakes in newtons. It acts against the motion. It only
    /// ever takes speed off, down to a standstill and never below, and there it holds the
    /// bicycle on a slope as far as it is strong enough. One that is negative or not a finite
    /// number counts as 0.
    pub fn advance_sheltered(
        &mut self,
        power: Watts,
        gradient: GradePercent,
        shelter: f64,
        braking_n: f64,
        duration: Duration,
    ) {
        let braking_n = if braking_n.is_finite() {
            braking_n.max(0.0)
        } else {
            0.0
        };
        self.ride(power, gradient, shelter, braking_n, duration);
    }

    /// Rides on, step by step.
    fn ride(
        &mut self,
        power: Watts,
        gradient: GradePercent,
        shelter: f64,
        braking_n: f64,
        duration: Duration,
    ) {
        let slope = angle_of(gradient);
        let steps = duration.div_duration_f64(MAX_STEP).ceil();
        if steps == 0.0 {
            return;
        }
        let dt = duration.as_secs_f64() / steps;
        for _ in 0..steps as u64 {
            let before = self.speed;
            let power = power.as_f64().max(0.0);
            self.speed = self.speed_after(power, slope, shelter, braking_n, dt);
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
    /// gradient makes it unstable. The brakes are a force of their own in it, of
    /// the same size at every speed.
    fn speed_after(&self, power: f64, slope: f64, shelter: f64, braking_n: f64, dt: f64) -> f64 {
        let p = &self.parameters;
        let constant = p.road_resistance(slope) + braking_n;
        let drag = p.air_resistance(shelter);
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

/// A [`VirtualBike`] to the last bit, to be saved: read back it goes on as if nothing had
/// been. [`VirtualBike::moving`] knows the speed with the precision of an f32 only.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BikeState {
    /// [`RidingParameters::mass`].
    pub mass_kg: f64,
    /// [`RidingParameters::rolling_resistance`].
    pub rolling_resistance: f64,
    /// [`RidingParameters::drag_area`].
    pub drag_area_m2: f64,
    /// [`RidingParameters::air_density`].
    pub air_density_kg_m3: f64,
    /// [`RidingParameters::efficiency`].
    pub efficiency: f64,
    /// [`RidingParameters::wheel_mass`].
    pub wheel_mass_kg: f64,
    /// [`RidingParameters::max_speed`].
    pub max_speed_mps: f32,
    /// Present speed.
    pub speed_mps: f64,
    /// Distance covered since the start.
    pub distance_m: f64,
    /// Metres climbed since the start.
    pub climbed_m: f64,
}

/// Why a [`BikeState`] is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("there is no bicycle with these numbers")]
pub struct NoBicycle;

impl serde::Serialize for VirtualBike {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.state().serialize(serializer)
    }
}

impl<'de> serde::Deserialize<'de> for VirtualBike {
    fn deserialize<D: serde::Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        let state = BikeState::deserialize(deserializer)?;
        Self::from_state(state).map_err(serde::de::Error::custom)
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

    fn bits(bike: &VirtualBike) -> [u64; 3] {
        [bike.speed, bike.distance, bike.climbed].map(f64::to_bits)
    }

    fn at_speed(speed: f32) -> VirtualBike {
        VirtualBike::moving(
            RidingParameters::default(),
            MetresPerSecond(speed),
            Metres(0.0),
            Metres(0.0),
        )
    }

    #[test]
    fn a_shelter_against_a_hand_calculation() {
        // At 10 m/s: rolling 3.138 N, air 0.7 · 19.6 = 13.72 N; 16.858 N · 10 m/s /
        // 0.976 = 172.73 W, where alone it takes 233 W.
        let mut bike = at_speed(0.0);
        let flat = GradePercent(0.0);
        bike.advance_sheltered(Watts(173), flat, 0.3, 0.0, 10 * MINUTE);
        // 0.27 W more is 0.27 · 0.976 / (3.138 + 3 · 13.72) = 0.006 m/s more.
        assert!((bike.speed - 10.006).abs() < 0.001, "{}", bike.speed);
        assert_eq!(bike.parameters, RidingParameters::default());
    }

    #[test]
    fn brakes_against_a_hand_calculation() {
        // Without air: (400 + 3.138) N / 81.4 kg = 4.9526 m/s², so 10 m/s is gone after
        // 2.019 s and v is 5.047 m/s after one.
        let second = Duration::from_secs(1);
        let mut bike = at_speed(10.0);
        bike.advance_sheltered(Watts(0), GradePercent(0.0), 1.0, 400.0, second);
        assert!((bike.speed - 5.0474).abs() < 1e-3, "{}", bike.speed);
        // On a slope of 10 % the weight, 78.06 N, takes its part and no more.
        let mut bike = at_speed(10.0);
        bike.advance_sheltered(Watts(0), GradePercent(-10.0), 1.0, 400.0, second);
        // 10 - (400 + 3.122 - 78.064) / 81.4
        assert!((bike.speed - 6.0066).abs() < 1e-3, "{}", bike.speed);
    }

    #[test]
    fn a_brake_stops_the_bicycle_and_holds_it() {
        for gradient in [-10.0, 0.0, 10.0] {
            let mut bike = at_speed(15.0);
            let gradient = GradePercent(gradient);
            bike.advance_sheltered(Watts(0), gradient, 0.0, 300.0, MINUTE);
            assert_eq!(bike.speed, 0.0);
            let stopped_at = bike.distance;
            assert!(stopped_at > 0.0);
            bike.advance_sheltered(Watts(0), gradient, 0.0, 300.0, MINUTE);
            assert_eq!((bike.speed, bike.distance), (0.0, stopped_at));
        }
    }

    #[test]
    fn what_is_no_shelter_and_no_force_changes_nothing() {
        let ride = |shelter, braking| {
            let mut bike = at_speed(8.0);
            let gradient = GradePercent(1.0);
            bike.advance_sheltered(Watts(200), gradient, shelter, braking, MINUTE);
            bits(&bike)
        };
        let alone = ride(0.0, 0.0);
        assert_eq!(ride(f64::NAN, 0.0), alone);
        for braking in [f64::NAN, f64::INFINITY, -100.0] {
            assert_eq!(ride(0.0, braking), alone);
        }
        for much in [9.0, f64::INFINITY] {
            assert_eq!(ride(much, 0.0), ride(MOST_SHELTER, 0.0));
            assert_eq!(ride(-much, 0.0), ride(LEAST_SHELTER, 0.0));
        }
        // Saving drag is faster than riding alone, and that is faster than level with others.
        let speed = |shelter| f64::from_bits(ride(shelter, 0.0)[0]);
        assert!(speed(0.35) > speed(0.0) && speed(0.0) > speed(LEAST_SHELTER));
    }

    proptest! {
        #[test]
        fn alone_and_without_brakes_it_is_advance(
            speed in 0.0_f32..22.0,
            inputs in proptest::collection::vec(
                (any::<i16>(), any::<f32>(), 0_u64..3000), 1..20
            ),
        ) {
            let (mut plain, mut sheltered) = (at_speed(speed), at_speed(speed));
            for (watts, gradient, millis) in inputs {
                let (power, gradient) = (Watts(watts), GradePercent(gradient));
                let duration = Duration::from_millis(millis);
                plain.advance(power, gradient, duration);
                sheltered.advance_sheltered(power, gradient, 0.0, 0.0, duration);
                prop_assert_eq!(bits(&plain), bits(&sheltered));
                prop_assert_eq!(sheltered.parameters, RidingParameters::default());
            }
        }

        #[test]
        fn whatever_is_asked_it_never_goes_backwards(
            inputs in proptest::collection::vec(
                (any::<i16>(), any::<f32>(), any::<f64>(), any::<f64>(), 0_u64..3000), 1..20
            ),
        ) {
            let mut bike = at_speed(12.0);
            let mut distance = 0.0;
            for (watts, gradient, shelter, braking, millis) in inputs {
                bike.advance_sheltered(
                    Watts(watts),
                    GradePercent(gradient),
                    shelter,
                    braking,
                    Duration::from_millis(millis),
                );
                prop_assert!((0.0..=22.0).contains(&bike.speed));
                prop_assert!(bike.distance >= distance && bike.distance.is_finite());
                prop_assert!(bike.climbed.is_finite());
                distance = bike.distance;
            }
        }

        #[test]
        fn less_drag_is_never_slower_and_more_brake_never_faster(
            watts in 0_i16..600,
            gradient in -10.0_f32..10.0,
            shelter in 0.0_f64..1.0,
            braking in 0.0_f64..500.0,
        ) {
            let ride = |shelter, braking| {
                let mut bike = at_speed(8.0);
                let gradient = GradePercent(gradient);
                bike.advance_sheltered(Watts(watts), gradient, shelter, braking, MINUTE);
                bike.distance
            };
            let alone = ride(0.0, 0.0);
            prop_assert!(ride(shelter, 0.0) >= alone - 1e-6);
            prop_assert!(ride(0.0, braking) <= alone + 1e-6);
        }
    }

    #[test]
    fn what_a_speed_takes_against_a_hand_calculation() {
        let own = RidingParameters::default();
        let flat = GradePercent(0.0);
        // As above: 233 W at 10 m/s alone, 172.7 W with 0.7 of the air.
        assert!((own.power_at(10.0, flat, 0.0, 0.0) - 232.97).abs() < 0.02);
        assert!((own.power_at(10.0, flat, 0.3, 0.0) - 172.73).abs() < 0.02);
        // Gaining 0.1 m/s every second: 8.14 N more, which is 83.4 W.
        assert!((own.power_at(10.0, flat, 0.0, 0.1) - 316.37).abs() < 0.02);
        // Losing 1 m/s every second: 81.4 N less 22.738 N.
        assert!((own.braking_at(10.0, flat, 0.0, -1.0) - 58.662).abs() < 0.01);
        assert_eq!(own.braking_at(10.0, flat, 0.0, 0.0), 0.0);
        assert!((own.steady_speed(233.0, flat, 0.0) - 10.0).abs() < 0.001);
        // 784.532 N · 10 m / 0.976
        assert!((own.work_to_lift(10.0) - 8038.2).abs() < 0.1);
        assert!(own.steady_speed(0.0, GradePercent(5.0), 0.0) < 1e-6);
        assert!(own.steady_speed(300.0, GradePercent(-20.0), 0.0) > 21.999);
    }

    #[test]
    fn a_gradient_that_is_no_number_is_flat_for_forces_too() {
        let own = RidingParameters::default();
        let flat = GradePercent(0.0);
        for gradient in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY].map(GradePercent) {
            assert_eq!(
                own.power_at(10.0, gradient, 0.3, 0.1),
                own.power_at(10.0, flat, 0.3, 0.1)
            );
            assert_eq!(
                own.braking_at(10.0, gradient, 0.0, -2.0),
                own.braking_at(10.0, flat, 0.0, -2.0)
            );
            assert_eq!(
                own.steady_speed(200.0, gradient, 0.0),
                own.steady_speed(200.0, flat, 0.0)
            );
        }
    }

    #[test]
    fn a_state_that_makes_no_sense_is_refused() {
        let good = at_speed(7.0).state();
        assert_eq!(VirtualBike::from_state(good), Ok(at_speed(7.0)));
        type Damage = fn(&mut BikeState, f64);
        let above_zero: [Damage; 4] = [
            |state, value| state.mass_kg = value,
            |state, value| state.air_density_kg_m3 = value,
            |state, value| state.efficiency = value,
            |state, value| state.max_speed_mps = value as f32,
        ];
        let at_least_zero: [Damage; 5] = [
            |state, value| state.rolling_resistance = value,
            |state, value| state.drag_area_m2 = value,
            |state, value| state.wheel_mass_kg = value,
            |state, value| state.climbed_m = value,
            |state, value| state.speed_mps = value,
        ];
        let refuses = |damage: Damage, value| {
            let mut state = good;
            damage(&mut state, value);
            VirtualBike::from_state(state).is_err()
        };
        for value in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -1.0] {
            assert!(
                above_zero
                    .iter()
                    .chain(&at_least_zero)
                    .all(|damage| refuses(*damage, value))
            );
        }
        assert!(above_zero.iter().all(|damage| refuses(*damage, 0.0)));
        assert!(!at_least_zero.iter().any(|damage| refuses(*damage, 0.0)));
        // Everything has a limit.
        for value in [1e10, 1e300] {
            assert!(
                above_zero
                    .iter()
                    .chain(&at_least_zero)
                    .all(|damage| refuses(*damage, value))
            );
        }
        assert!(refuses(|state, value| state.distance_m = value, -1e10));
        assert!(refuses(|state, value| state.efficiency = value, 1.01));
        assert!(refuses(|state, value| state.speed_mps = value, 22.1));
        assert!(refuses(|state, value| state.distance_m = value, f64::NAN));
        // And as it is read from a file.
        let json = serde_json::to_string(&good).unwrap_or_default();
        let json = json.replace("\"mass_kg\":80.0", "\"mass_kg\":-80.0");
        assert!(serde_json::from_str::<VirtualBike>(&json).is_err());
    }

    proptest! {
        #[test]
        fn read_back_it_goes_on_to_the_last_bit(
            before in proptest::collection::vec((0_i16..900, -9.0_f32..9.0, 1_u64..3000), 1..20),
            after in proptest::collection::vec((0_i16..900, -9.0_f32..9.0, 1_u64..3000), 1..20),
        ) {
            let ride = |bike: &mut VirtualBike, inputs: &[(i16, f32, u64)]| {
                for &(watts, gradient, millis) in inputs {
                    let duration = Duration::from_millis(millis);
                    bike.advance(Watts(watts), GradePercent(gradient), duration);
                }
            };
            let mut bike = at_speed(7.0);
            ride(&mut bike, &before);
            let json = serde_json::to_string(&bike).unwrap_or_default();
            let read = serde_json::from_str::<VirtualBike>(&json);
            prop_assert_eq!(read.as_ref().ok(), Some(&bike));
            if let Ok(mut read) = read {
                ride(&mut bike, &after);
                ride(&mut read, &after);
                prop_assert_eq!(bits(&bike), bits(&read));
            }
        }
    }

    /// One call: gradient, power, starting speed and milliseconds.
    type Call = (f32, i16, f32, u64);

    /// Speed, distance and climbing as bits, after one call of `advance`.
    fn after((gradient, watts, speed, millis): Call) -> [u64; 3] {
        let mut bike = at_speed(speed);
        let duration = Duration::from_millis(millis);
        bike.advance(Watts(watts), GradePercent(gradient), duration);
        bits(&bike)
    }

    /// Without brakes and shelter it rides to the last bit as it did before it had them. The
    /// values were taken from the code of then (2026-12-24); the sines are those of the
    /// platform, so another one may differ in the last bits.
    #[test]
    fn it_rides_as_before_it_had_brakes() {
        let expected: [(Call, [u64; 3]); 12] = [
            (
                (-15.0, 0, 20.0, 7300),
                [
                    0x4036_0000_0000_0000,
                    0x4063_5e69_34b0_ebfe,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (-7.5, 180, 0.0, 1000),
                [
                    0x4003_2e0b_04be_1000,
                    0x3ff7_15b1_b78f_3800,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (-3.0, 1200, 12.3, 250),
                [
                    0x4029_1d61_d2e5_f000,
                    0x4008_dbdc_6efa_73ff,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (-0.4, 90, 7.0, 7300),
                [
                    0x401c_ddbc_ea67_e800,
                    0x4049_f8c5_4e1b_7f27,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (0.0, 0, 12.3, 1000),
                [
                    0x4027_d1d6_b5a4_4000,
                    0x4028_34c3_6138_b8ce,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (0.0, 250, 0.0, 100),
                [
                    0x3fe1_750c_c31d_0000,
                    0x3f9b_ee7a_d1c8_0000,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (0.0, 1200, 20.0, 37),
                [
                    0x4033_fd56_d616_a600,
                    0x3fe7_ac81_3b28_0829,
                    0x0000_0000_0000_0000,
                ],
            ),
            (
                (2.0, 180, 7.0, 1000),
                [
                    0x401b_d7d3_7f30_1000,
                    0x401b_eba7_e4a4_a334,
                    0x3fc1_dd95_c997_2243,
                ],
            ),
            (
                (2.0, 600, 1.5, 250),
                [
                    0x4002_8a73_4e62_e000,
                    0x3fde_edcc_3f94_b555,
                    0x3f83_ca60_a059_3c40,
                ],
            ),
            (
                (6.5, 250, 7.0, 7300),
                [
                    0x4014_dab6_b326_3000,
                    0x4045_d913_d5b2_e2ce,
                    0x4006_ac8d_27cb_9737,
                ],
            ),
            (
                (15.0, 0, 1.5, 1000),
                [
                    0x3f9f_536e_1fa0_0000,
                    0x3fe8_79ff_473c_b999,
                    0x3fbd_0c01_c2cf_43d5,
                ],
            ),
            (
                (15.0, 600, 0.0, 7300),
                [
                    0x4012_3dd5_7812_a800,
                    0x403b_51f5_b51d_69e8,
                    0x4010_35f2_db0d_6154,
                ],
            ),
        ];
        for (call, bits) in expected {
            assert_eq!(after(call), bits, "{call:?}");
        }
        // Many more, taken together into one number.
        let mut digest: u64 = 0xcbf2_9ce4_8422_2325;
        for gradient in [-15.0, -7.5, -3.0, -0.4, 0.0, 2.0, 6.5, 15.0] {
            for watts in [0, 90, 180, 250, 600, 1200] {
                for speed in [0.0, 1.5, 7.0, 12.3, 20.0] {
                    for millis in [37, 100, 250, 1000, 7300] {
                        for bits in after((gradient, watts, speed, millis)) {
                            digest = (digest ^ bits).wrapping_mul(0x0000_0100_0000_01b3);
                            digest = digest.rotate_left(29);
                        }
                    }
                }
            }
        }
        assert_eq!(digest, 0xeae6_314a_df2f_8d58);
    }
}

#[cfg(test)]
mod reference_figures;
