//! The gears among other riders: a shelter that changes all the time.

use super::super::sim::shelter_in_a_bunch;
use super::*;

/// How often a wheel is lost is what the races' own simulation showed.
#[test]
fn the_bunch_loses_wheels_as_often_as_in_a_race() {
    for seed in 0..5 {
        let shelter = shelter_in_a_bunch(3600, seed);
        let falls = |by: f64| {
            let (mut count, mut at) = (0, 0.0);
            while at < 3600.0 {
                if shelter.at(at) - shelter.at(at + 1.0) > by {
                    count += 1;
                    at += 5.0;
                }
                at += 0.1;
            }
            count
        };
        let (fifth, third) = (falls(0.2), falls(0.3));
        assert!((40..=54).contains(&fifth), "{fifth}");
        assert!((20..=30).contains(&third), "{third}");
    }
}

/// The wind comes back while the legs slow down: it waits for them. When they are steady it is
/// there, and legs that turn very slowly are relieved as ever.
#[test]
fn the_wind_of_a_lost_wheel_waits_for_legs_that_slow_down() {
    let mut gears = VirtualGears::new(GearsConfig::default(), riding(), Instant(0));
    let mut at = 0;
    let mut tell = |rpm: f32, shelter: f64| {
        at += 1000;
        gears.cadence(Rpm(rpm), Instant(at));
        let load = RoadLoad {
            gradient: GradePercent(0.0),
            shelter,
        };
        let on = Riding {
            load,
            is_light: false,
            is_pending: false,
        };
        gears.road(on, Instant(at))
    };
    for _ in 0..20 {
        tell(90.0, 0.35);
    }
    let held = tell(90.0, 0.35);
    for rpm in [85.0, 80.0, 75.0, 70.0] {
        let road = tell(rpm, 0.0);
        assert!(power_at(&road, rpm) <= power_at(&held, rpm) + 1.0, "{rpm}");
    }
    for _ in 0..6 {
        tell(70.0, 0.0);
    }
    let whole = tell(70.0, 0.0);
    assert!(power_at(&whole, 70.0) > power_at(&held, 70.0) * 1.3);
    for _ in 0..6 {
        tell(35.0, 0.0);
    }
    let eased = tell(35.0, 0.0);
    assert!(power_at(&eased, 35.0) < power_at(&whole, 35.0) * 0.55);
}
