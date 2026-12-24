//! Where on Earth a virtual world is laid, so that a ride in it has positions.
//!
//! `anchor` in a `world.json` gives a real place for the start of the route, and the compass
//! bearing of the plan's top. The road is laid from there on the flat, on the ellipsoid of
//! WGS 84. Over the few kilometres of a world, lengths come out right to a few hundredths of
//! a percent.

use coach_core::course::LatLon;
use serde::Deserialize;

/// The ellipsoid: its radius at the equator in metres, and its eccentricity squared.
const RADIUS: f64 = 6_378_137.0;
const ECCENTRICITY: f64 = 0.006_694_379_990_14;
/// Nearer to a pole, east and west mean little.
const MOST_NORTH: f64 = 80.0;

/// A real place for the start of a world's route.
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub(crate) struct Anchor {
    /// Its name: "Bourg-Saint-Pierre, Great St Bernard".
    pub(crate) place: String,
    lat: f64,
    lon: f64,
    /// Compass bearing of the plan's -z, in degrees.
    north_deg: f64,
}

impl Anchor {
    /// Whether it is a place, with a name.
    pub(crate) fn is_usable(&self) -> bool {
        !self.place.trim().is_empty()
            && self.lat.abs() <= MOST_NORTH
            && self.lon.abs() <= 180.0
            && self.north_deg.is_finite()
    }

    /// Where a point of the plan is that lies so many metres along x and z from the start.
    pub(crate) fn lay(&self, x: f64, z: f64) -> LatLon {
        let (sin, cos) = self.north_deg.to_radians().sin_cos();
        let (east, north) = (x * cos - z * sin, -z * cos - x * sin);
        let shape = |latitude: f64| 1.0 - ECCENTRICITY * latitude.sin().powi(2);
        let from = self.lat.to_radians();
        let along_meridian = RADIUS * (1.0 - ECCENTRICITY) / shape(from).powf(1.5);
        let latitude = from + north / along_meridian;
        let middle = f64::midpoint(from, latitude);
        let along_parallel = RADIUS / shape(middle).sqrt() * middle.cos();
        LatLon {
            latitude: latitude.to_degrees(),
            longitude: self.lon + (east / along_parallel).to_degrees(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(lat: f64, north_deg: f64) -> Anchor {
        Anchor {
            place: "Somewhere".to_owned(),
            lat,
            lon: 7.0,
            north_deg,
        }
    }

    #[test]
    fn the_top_of_the_plan_points_where_it_is_told_to() {
        // A kilometre up the plan, and one to its right.
        for (bearing, up, right) in [
            (0.0, (1.0, 0.0), (0.0, 1.0)),
            (90.0, (0.0, 1.0), (-1.0, 0.0)),
            (200.0, (-0.939_69, -0.342_02), (0.342_02, -0.939_69)),
        ] {
            let anchor = at(46.0, bearing);
            for ((x, z), (north, east)) in [((0.0, -1000.0), up), ((1000.0, 0.0), right)] {
                let place = anchor.lay(x, z);
                // By the usual series a minute of latitude is 1852.5 m there, and one of
                // longitude 1291.05 m.
                let km_north = (place.latitude - 46.0) * 60.0 * 1.852_5;
                let km_east = (place.longitude - 7.0) * 60.0 * 1.291_05;
                assert!((km_north - north).abs() < 5e-4, "{bearing} {km_north}");
                assert!((km_east - east).abs() < 5e-4, "{bearing} {km_east}");
            }
        }
    }

    #[test]
    fn what_is_no_place_is_not_used() {
        assert!(at(46.0, -10.0).is_usable());
        for wrong in [at(91.0, 0.0), at(f64::NAN, 0.0), at(46.0, f64::INFINITY)] {
            assert!(!wrong.is_usable(), "{wrong:?}");
        }
        let nameless = Anchor {
            place: " ".to_owned(),
            ..at(46.0, 0.0)
        };
        assert!(!nameless.is_usable());
    }
}
