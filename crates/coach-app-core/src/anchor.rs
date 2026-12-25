//! Where on Earth a virtual world is laid, so that a ride in it has positions.
//!
//! `anchor` in a `world.json` gives a real place for the start of the route. The road is laid
//! from there on the flat, on the ellipsoid of WGS 84, and **north is up**: the top of the
//! plan is the north of the Earth, as on every map the app draws. Over the few kilometres of
//! a world, lengths come out right to a few hundredths of a percent.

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
}

impl Anchor {
    /// Whether it is a place, with a name.
    pub(crate) fn is_usable(&self) -> bool {
        !self.place.trim().is_empty() && self.lat.abs() <= MOST_NORTH && self.lon.abs() <= 180.0
    }

    /// Where a point of the plan is that lies so many metres along x, to the east, and z, to
    /// the south, from the start.
    pub(crate) fn lay(&self, x: f64, z: f64) -> LatLon {
        let (east, north) = (x, -z);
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

    fn at(lat: f64) -> Anchor {
        Anchor {
            place: "Somewhere".to_owned(),
            lat,
            lon: 7.0,
        }
    }

    #[test]
    fn a_kilometre_up_the_plan_is_a_kilometre_to_the_north() {
        let anchor = at(46.0);
        // By the usual series a minute of latitude is 1852.5 m there, and one of longitude
        // 1291.05 m.
        let up = anchor.lay(0.0, -1000.0);
        assert!(((up.latitude - 46.0) * 60.0 * 1852.5 - 1000.0).abs() < 0.5);
        assert_eq!(up.longitude, 7.0);
        let right = anchor.lay(1000.0, 0.0);
        assert!(((right.longitude - 7.0) * 60.0 * 1291.05 - 1000.0).abs() < 0.5);
        assert!((right.latitude - 46.0).abs() < 1e-12);
    }

    #[test]
    fn what_is_no_place_is_not_used() {
        assert!(at(46.0).is_usable());
        for wrong in [at(91.0), at(f64::NAN)] {
            assert!(!wrong.is_usable(), "{wrong:?}");
        }
        let nameless = Anchor {
            place: " ".to_owned(),
            ..at(46.0)
        };
        assert!(!nameless.is_usable());
    }
}
