//! The road model beside what other projects' published formulas give: a tripwire. If the
//! model changes, these say how far it has moved from what others compute.
//!
//! The reference figures (issue 39) come from published formulas and parameter values, restated
//! and worked out again by a separate calculation, not from running those programs. Each test
//! gives this model the other's physical inputs; where the other has a term that this one has
//! not, the term's worth is what is asserted. Every case is without wind.
//!
//! A steady speed is asked for twice: of [`RidingParameters::steady_speed`] and of a
//! [`VirtualBike`] ridden until it settles, which solves the balance of forces on its own.

use super::*;

/// The speed, in km/h, that `watts` come to: the same from both solutions.
fn steady_kmh(own: RidingParameters, watts: i16, gradient: f32) -> f64 {
    let gradient = GradePercent(gradient);
    let solved = own.steady_speed(f64::from(watts), gradient, 0.0);
    let mut bike = VirtualBike::new(own);
    bike.advance(Watts(watts), gradient, Duration::from_secs(1200));
    assert!(
        (bike.speed - solved).abs() < 1e-6,
        "ridden {} m/s, solved {solved} m/s",
        bike.speed
    );
    solved * 3.6
}

fn assert_near(found: f64, expected: f64, tolerance: f64, what: &str) {
    assert!(
        (found - expected).abs() <= tolerance,
        "{what}: {found}, expected {expected} within {tolerance}"
    );
}

/// GoldenCheetah's defaults. A rider of 75 kg at 200 W: 29.62 km/h on the level, 14.82 km/h
/// at 5 %.
///
/// The balance: `P = v (m g (sin θ + Crr cos θ) + 0.1 v + ½ ρ Cd A v²)`, with Crr 0.004,
/// Cd 0.9955 and A 0.5 m².
///
/// The statement of the figures leaves three things open. These reproduce both, and are
/// **assumed**, not read from the source: air at 293.15 K and 101325 Pa (1.2041 kg/m³), no
/// loss in the drivetrain, and 81.5 kg in all (75 of the rider, 4 of the bicycle, 2.5 of the
/// wheels). The mass is fitted: each of the two figures alone gives it, 81.55 and 81.48 kg.
///
/// This model has no counterpart for the rolling term 0.1 v newtons, which takes `0.1 v²`
/// watts: 6.77 W on the level and 1.69 W on the climb. So it is faster, 30.00 and 14.92 km/h,
/// and at their speeds it asks for 200 W less that term. 0.15 W is what the rounding of their
/// speeds to 0.01 km/h (up to 0.1 W) and of the mass to 0.1 kg (0.04 W) leave open.
#[test]
fn golden_cheetah_differs_by_its_rolling_term_in_speed() {
    let own = RidingParameters {
        mass: 81.5,
        rolling_resistance: 0.004,
        drag_area: 0.9955 * 0.5,
        air_density: 101_325.0 / (287.05 * 293.15),
        efficiency: 1.0,
        ..RidingParameters::default()
    };
    for (gradient, theirs, ours) in [(0.0, 29.62, 29.996), (5.0, 14.82, 14.921)] {
        let what = format!("GoldenCheetah at {gradient} %");
        assert_near(steady_kmh(own, 200, gradient), ours, 0.001, &what);
        let speed = theirs / 3.6;
        let asked = own.power_at(speed, GradePercent(gradient), 0.0, 0.0);
        assert_near(asked + 0.1 * speed * speed, 200.0, 0.15, &what);
    }
}

/// A plain model with the same terms as this one: 200 W, 83 kg in all, CdA 0.32 m²,
/// Crr 0.004, air 1.225 kg/m³, 97.5 % of the power at the wheel:
/// `0.975 P = v (m g (sin θ + Crr cos θ) + ½ ρ CdA v²)`.
///
/// 33.94 km/h on the level and 10.07 km/h at 8 %, both reproduced. No term differs, so the
/// tolerance is the rounding of the figures. (With the tangent for the sine the climb would be
/// 10.04 km/h.)
#[test]
fn plain_model_has_the_same_speeds() {
    let own = RidingParameters {
        mass: 83.0,
        rolling_resistance: 0.004,
        drag_area: 0.32,
        air_density: 1.225,
        efficiency: 0.975,
        ..RidingParameters::default()
    };
    for (gradient, theirs) in [(0.0, 33.94), (8.0, 10.07)] {
        let what = format!("plain model at {gradient} %");
        assert_near(steady_kmh(own, 200, gradient), theirs, 0.005, &what);
    }
}

/// Auuki's test vector: 200 W on the level, 85 kg, Crr 0.0033, CdA 0.5 m², air 1.225 kg/m³,
/// 2 % lost (and a wheel of 2105 mm, which has no part in a steady speed).
///
/// **Their 29.251 km/h is not reproduced.** The balance `0.98 P = v (m g Crr + ½ ρ CdA v²)`
/// with these numbers gives 29.774 km/h, 0.52 km/h more. At their speed it would take 1.15 N
/// more resistance than these terms give, and what that is has not been found: their source
/// was not read for this. So this holds the model to the balance with their stated numbers,
/// not to their result. The 0.001 km/h covers their g, if it is 9.81 (0.0004 km/h).
#[test]
fn auuki_inputs_give_the_speed_of_the_plain_balance() {
    let own = RidingParameters {
        mass: 85.0,
        rolling_resistance: 0.0033,
        drag_area: 0.5,
        air_density: 1.225,
        efficiency: 0.98,
        ..RidingParameters::default()
    };
    let what = "Auuki's inputs, on the level";
    assert_near(steady_kmh(own, 200, 0.0), 29.774, 0.001, what);
}

/// The model equation of J. C. Martin et al., "Validation of a Mathematical Model for Road
/// Cycling Power", J. Appl. Biomech. 14 (1998) 276-291, without wind:
///
/// `P = v (½ ρ (CdA + Fw) v² + m g (sin θ + Crr cos θ) + (91 + 8.7 v) / 1000
///      + (m + I / r²) dv/dt) / Ec`
///
/// with θ = atan of the grade, Fw = 0.0044 m² for the spokes turning in the air,
/// `91 + 8.7 v` thousandths of a newton of friction in the wheel bearings, I = 0.14 kg m² and
/// r = 0.311 m for the wheels, and Ec = 0.97698. Written from memory of the paper, which was
/// not at hand: **unverified** against its text. None of its measured values is used.
///
/// This model has no counterpart for Fw and the bearings. They are worth 5.77 W at 11 m/s on
/// the level, 1.03 W at 5 m/s on 7 %, and 3.57 W at 9 m/s on 2 %; all the rest is the same.
/// (The model's defaults round I / r² = 1.447 kg to 1.4 and have 0.976 for Ec.)
#[test]
fn martin_equation_differs_by_spokes_and_bearings() {
    let (mass, drag_area, density, crr) = (80.0, 0.32, 1.225, 0.004);
    let wheel_mass = 0.14 / (0.311 * 0.311);
    let efficiency = 0.976_98;
    let own = RidingParameters {
        mass,
        rolling_resistance: crr,
        drag_area,
        air_density: density,
        efficiency,
        wheel_mass,
        ..RidingParameters::default()
    };
    let cases: [(f64, f32, f64, f64); 3] = [
        (11.0, 0.0, 0.0, 5.7737),
        (5.0, 7.0, 0.0, 1.0332),
        (9.0, 2.0, 0.3, 3.5705),
    ];
    for (speed, gradient, gaining, unmodelled) in cases {
        let slope = (f64::from(gradient) / 100.0).atan();
        let martin = speed
            * (0.5 * density * (drag_area + 0.0044) * speed * speed
                + mass * 9.806_65 * (slope.sin() + crr * slope.cos())
                + (91.0 + 8.7 * speed) / 1000.0
                + (mass + wheel_mass) * gaining)
            / efficiency;
        let ours = own.power_at(speed, GradePercent(gradient), 0.0, gaining);
        let what = format!("Martin's equation at {speed} m/s on {gradient} %");
        assert_near(martin - ours, unmodelled, 1e-4, &what);
    }
}
