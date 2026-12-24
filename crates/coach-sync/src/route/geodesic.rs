//! Distance on the WGS-84 ellipsoid.

use coach_core::course::LatLon;

/// Semi-major axis in metres.
const A: f64 = 6_378_137.0;
/// Flattening.
const F: f64 = 1.0 / 298.257_223_563;
const B: f64 = A * (1.0 - F);
/// Mean radius, for the fallback.
const RADIUS: f64 = 6_371_008.8;

/// The length of the shortest line between two points, in metres: Vincenty's
/// inverse formula, exact to less than a millimetre. For points almost opposite
/// each other on the globe, where it does not converge, the great circle.
pub(crate) fn distance(from: LatLon, to: LatLon) -> f64 {
    let reduced = |latitude: f64| ((1.0 - F) * latitude.to_radians().tan()).atan();
    let (sin_u1, cos_u1) = reduced(from.latitude).sin_cos();
    let (sin_u2, cos_u2) = reduced(to.latitude).sin_cos();
    let l = (to.longitude - from.longitude).to_radians();
    let mut lambda = l;
    for _ in 0..100 {
        let (sin_lambda, cos_lambda) = lambda.sin_cos();
        let sin_sigma = (cos_u2 * sin_lambda).hypot(cos_u1 * sin_u2 - sin_u1 * cos_u2 * cos_lambda);
        if sin_sigma == 0.0 {
            return 0.0;
        }
        let cos_sigma = sin_u1 * sin_u2 + cos_u1 * cos_u2 * cos_lambda;
        let sigma = sin_sigma.atan2(cos_sigma);
        let sin_alpha = cos_u1 * cos_u2 * sin_lambda / sin_sigma;
        let cos2_alpha = 1.0 - sin_alpha * sin_alpha;
        // Along the equator there is no such angle.
        let cos_2m = if cos2_alpha > 1e-12 {
            cos_sigma - 2.0 * sin_u1 * sin_u2 / cos2_alpha
        } else {
            0.0
        };
        let c = F / 16.0 * cos2_alpha * (4.0 + F * (4.0 - 3.0 * cos2_alpha));
        let turn = cos_2m + c * cos_sigma * (2.0 * cos_2m * cos_2m - 1.0);
        let next = l + (1.0 - c) * F * sin_alpha * (sigma + c * sin_sigma * turn);
        let change = (next - lambda).abs();
        lambda = next;
        if change < 1e-12 {
            let u2 = cos2_alpha * (A * A - B * B) / (B * B);
            let big_a = 1.0 + u2 / 16384.0 * (4096.0 + u2 * (-768.0 + u2 * (320.0 - 175.0 * u2)));
            let big_b = u2 / 1024.0 * (256.0 + u2 * (-128.0 + u2 * (74.0 - 47.0 * u2)));
            let m2 = cos_2m * cos_2m;
            let delta = big_b
                * sin_sigma
                * (cos_2m
                    + big_b / 4.0
                        * (cos_sigma * (2.0 * m2 - 1.0)
                            - big_b / 6.0
                                * cos_2m
                                * (4.0 * sin_sigma * sin_sigma - 3.0)
                                * (4.0 * m2 - 3.0)));
            return B * big_a * (sigma - delta);
        }
    }
    great_circle(from, to)
}

fn great_circle(from: LatLon, to: LatLon) -> f64 {
    let half = |a: f64, b: f64| ((b - a).to_radians() / 2.0).sin().powi(2);
    let h = half(from.latitude, to.latitude)
        + from.latitude.to_radians().cos()
            * to.latitude.to_radians().cos()
            * half(from.longitude, to.longitude);
    2.0 * RADIUS * h.sqrt().min(1.0).asin()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(latitude: f64, longitude: f64) -> LatLon {
        LatLon {
            latitude,
            longitude,
        }
    }

    #[test]
    fn known_lengths() {
        // A degree of the equator is an arc of the semi-major axis.
        let degree = A * 1.0_f64.to_radians();
        // A quarter of a meridian of WGS-84: 10 001 965.729 m.
        for (from, to, expected) in [
            (at(0.0, 0.0), at(0.0, 1.0), degree),
            (at(0.0, 179.5), at(0.0, -179.5), degree),
            (at(0.0, 10.0), at(90.0, 10.0), 10_001_965.729),
            (at(50.0, 4.0), at(50.0, 4.0), 0.0),
        ] {
            let found = distance(from, to);
            assert!((found - expected).abs() < 1e-3, "{found} is not {expected}");
            assert!((distance(to, from) - found).abs() < 1e-6);
        }
    }

    #[test]
    fn short_steps_add_up() {
        // On a meridian, which is itself a shortest line.
        let sum: f64 = (0..10_000)
            .map(|i| f64::from(i) * 1e-4)
            .map(|lat| distance(at(50.0 + lat, 3.0), at(50.0 + lat + 1e-4, 3.0)))
            .sum();
        let whole = distance(at(50.0, 3.0), at(51.0, 3.0));
        assert!((sum - whole).abs() < 0.01, "{sum} {whole}");
    }

    #[test]
    fn opposite_points_have_a_distance_all_the_same() {
        let found = distance(at(0.0, 0.0), at(0.5, 179.7));
        assert!((19.8e6..20.1e6).contains(&found), "{found}");
    }
}
