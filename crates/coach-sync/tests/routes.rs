//! Routes whose length, climbing and gradients are known.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fmt::Write as _;

use coach_core::course::Course;
use coach_core::units::Metres;
use coach_store::{DataDir, Store};
use coach_sync::route::{Route, Smoothing, import_route, open_route, read_gpx};

/// Metres of a degree of longitude on the equator: the semi-major axis of WGS-84
/// times a degree.
const DEGREE_M: f64 = 6_378_137.0 * std::f64::consts::PI / 180.0;

/// A road along the equator with a point every `step` metres.
fn equator(length: f64, step: f64, altitude: impl Fn(f64, usize) -> f64) -> String {
    let mut points = String::new();
    for index in 0..=(length / step).round() as usize {
        let x = index as f64 * step;
        let _ = writeln!(
            points,
            "<trkpt lat=\"0\" lon=\"{:.9}\"><ele>{:.3}</ele></trkpt>",
            x / DEGREE_M,
            altitude(x, index)
        );
    }
    format!(
        "<gpx xmlns=\"http://www.topografix.com/GPX/1/1\"><trk><name>Test</name><trkseg>\n{points}</trkseg></trk></gpx>"
    )
}

fn ride(text: &str) -> Route {
    read_gpx(text, Smoothing::default()).unwrap()
}

fn close(value: f64, expected: f64, tolerance: f64) {
    assert!(
        (value - expected).abs() <= tolerance,
        "{value} is not {expected}"
    );
}

fn steepest(course: &Course) -> f64 {
    let gradients = course.points().windows(2).map(|p| {
        let rise = p[1].altitude.0 - p[0].altitude.0;
        let road = p[1].distance.0 - p[0].distance.0;
        (rise / (road * road - rise * rise).sqrt() * 100.0).abs()
    });
    gradients.fold(0.0, f64::max)
}

/// Noise that is the same every time: evenly spread in ±1.
fn noise(index: usize) -> f64 {
    let mut x = index as u64 ^ 0x9e37_79b9_7f4a_7c15;
    for _ in 0..3 {
        x = (x ^ (x >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        x ^= x >> 27;
    }
    (x % 20_001) as f64 / 10_000.0 - 1.0
}

#[test]
fn a_flat_road_has_its_geodesic_length() {
    let route = ride(&equator(10_000.0, 25.0, |_, _| 12.0));
    close(route.course.length().0, 10_000.0, 0.01);
    close(route.course.ascent().0, 0.0, 1e-6);
    assert_eq!(route.name.as_deref(), Some("Test"));
    assert!(steepest(&route.course) < 1e-6);
}

#[test]
fn an_even_climb_keeps_its_gradient_climbing_and_road_length() {
    let route = ride(&equator(5_000.0, 12.5, |x, _| x * 0.08));
    close(route.course.ascent().0, 400.0, 0.1);
    // Along the road, not along the map.
    close(route.course.length().0, 5_000.0 * 1.0064_f64.sqrt(), 0.1);
    for at in [0.0, 1.0, 2_500.0, 5_010.0] {
        close(
            route.course.gradient_at(Metres(at), Metres(0.0)).0.into(),
            8.0,
            0.01,
        );
    }
}

#[test]
fn hills_climb_what_their_wave_says() {
    // Five waves of 2 km, 50 m from trough to top.
    let wave = |x: f64| 25.0 * (1.0 - (x * std::f64::consts::PI / 1000.0).cos());
    let route = ride(&equator(10_000.0, 10.0, |x, _| wave(x)));
    close(route.course.ascent().0, 250.0, 2.0);
    // The slope at its steepest: 25 π / 1000.
    close(steepest(&route.course), 7.854, 0.1);
    let position = route.course.position_at(Metres(5_000.0)).unwrap();
    close(position.latitude, 0.0, 1e-12);
}

#[test]
fn noise_of_the_receiver_makes_no_walls_and_no_mountains() {
    // Three metres of error on a flat road, a point every ten metres: raw
    // gradients of up to 60 %, and kilometres of false climbing.
    let text = equator(20_000.0, 10.0, |_, i| 100.0 + 3.0 * noise(i));
    let raw = Smoothing {
        reach_m: 0.0,
        steepest_percent: 100.0,
        ..Smoothing::default()
    };
    let raw = read_gpx(&text, raw).unwrap();
    assert!(steepest(&raw.course) > 40.0 && raw.course.ascent().0 > 1000.0);
    let route = ride(&text);
    assert!(steepest(&route.course) < 6.0, "{}", steepest(&route.course));
    assert!(
        route.course.ascent().0 < raw.course.ascent().0 / 10.0,
        "{}",
        route.course.ascent().0
    );
    // More smoothing, less of it.
    let more = Smoothing {
        reach_m: 150.0,
        ..Smoothing::default()
    };
    let more = read_gpx(&text, more).unwrap();
    assert!(steepest(&more.course) < 2.5 && more.course.ascent().0 < 20.0);

    // The same noise on a real climb leaves the climb.
    let climb = ride(&equator(5_000.0, 10.0, |x, i| x * 0.07 + 3.0 * noise(i)));
    close(climb.course.ascent().0, 350.0, 10.0);
    let middle = climb.course.gradient_at(Metres(2_500.0), Metres(500.0));
    close(middle.0.into(), 7.0, 0.7);
}

#[test]
fn a_wild_point_is_taken_out_and_a_cliff_cut_down() {
    let spike = ride(&equator(
        2_000.0,
        10.0,
        |_, i| if i == 100 { 180.0 } else { 50.0 },
    ));
    assert!(steepest(&spike.course) < 1e-6 && spike.course.ascent().0 < 1e-6);
    // A step of 60 m, as between two sources of altitude.
    let cliff = ride(&equator(2_000.0, 10.0, |x, _| {
        if x < 1_000.0 { 0.0 } else { 60.0 }
    }));
    assert!(
        steepest(&cliff.course) <= 25.0 + 1e-6,
        "{}",
        steepest(&cliff.course)
    );
    close(cliff.course.ascent().0, 60.0, 0.5);
}

#[test]
fn standing_still_adds_no_distance() {
    let mut text = equator(1_000.0, 10.0, |_, _| 5.0);
    let knot: String = (0..500)
        .map(|i| {
            format!(
                "<trkpt lat=\"{}\" lon=\"0\"><ele>5</ele></trkpt>\n",
                5e-6 * noise(i)
            )
        })
        .collect();
    text = text.replacen("<trkseg>\n", &format!("<trkseg>\n{knot}"), 1);
    close(ride(&text).course.length().0, 1_000.0, 3.0);
}

#[test]
fn a_route_without_altitudes_is_flat_and_says_so() {
    let text =
        "<gpx><rte><name>R</name><rtept lat='50' lon='3'/><rtept lat='50.01' lon='3'/></rte></gpx>";
    let route = ride(text);
    assert!(!route.has_altitude);
    assert!(route.left_out[0].to_string().contains("no altitudes"));
    // A hundredth of a degree of the meridian at 50° N: 1112.3 m.
    close(route.course.length().0, 1_112.3, 0.5);
    // One known altitude in the middle is taken for the whole.
    let one = text.replacen("lon='3'/>", "lon='3'><ele>40</ele></rtept>", 1);
    close(ride(&one).course.altitude_at(Metres(900.0)).0, 40.0, 1e-9);
}

#[test]
fn only_the_first_track_is_taken_and_the_other_is_named() {
    let one = equator(500.0, 10.0, |_, _| 0.0);
    let two = one.replace("</trk></gpx>", "</trk><trk><trkseg><trkpt lat='1' lon='1'/><trkpt lat='1' lon='1.1'/></trkseg></trk></gpx>");
    let route = ride(&two);
    close(route.course.length().0, 500.0, 0.01);
    assert_eq!(route.left_out.len(), 1);
}

#[test]
fn a_wrong_file_says_where() {
    let error = |text: &str| match read_gpx(text, Smoothing::default()) {
        Ok(route) => panic!("was read: {route:?}"),
        Err(problems) => problems.to_string(),
    };
    let track = |points: &str| {
        error(&format!(
            "<gpx><trk><trkseg>\n{points}\n</trkseg></trk></gpx>"
        ))
    };
    let good = "<trkpt lat='50' lon='3'/>";
    assert!(error("").contains("is not XML"));
    assert!(error("<gpx><trk>").contains("is not XML"));
    assert!(error("<kml/>").contains("must be <gpx>"));
    assert!(error("<gpx/>").contains("no track or route"));
    assert!(track(good).contains("no track or route"));
    assert!(track(&format!("{good}\n<trkpt lat='95' lon='3'/>")).contains("line 3, <trkpt>.lat"));
    assert!(track(&format!("{good}\n<trkpt lon='3'/>")).contains("line 3, <trkpt>.lat"));
    assert!(
        track(&format!(
            "{good}\n<trkpt lat='50.001' lon='3'><ele>high</ele></trkpt>"
        ))
        .contains("not \"high\"")
    );
    assert!(
        track(&format!("{good}\n<trkpt lat='0' lon='0'/>")).contains("at point 2: that is no road")
    );
    assert!(track(&format!("{good}\n{good}")).contains("0 m long"));
    // Entities that grow without end are not expanded.
    assert!(error("<!DOCTYPE gpx [<!ENTITY a 'aaaa'>]><gpx/>").contains("is not XML"));
}

#[test]
fn a_route_is_kept_once_and_read_again() {
    let root = tempfile::tempdir().unwrap();
    let store = Store::open(DataDir::at(root.path())).unwrap();
    let text = equator(3_000.0, 10.0, |x, _| x * 0.05);
    let (record, route) = import_route(&store, text.as_bytes(), "file").unwrap();
    assert_eq!(record.data.name, "Test");
    close(record.data.ascent_m, 150.0, 0.1);
    assert_eq!(open_route(&store, &record.data).unwrap(), route);
    let (again, _) = import_route(&store, text.as_bytes(), "other").unwrap();
    assert_eq!(again.id, record.id);
    let kept = std::fs::read(store.data_dir().courses().join(&record.data.file)).unwrap();
    assert_eq!(kept, text.as_bytes());
}

/// 160 km with a point every ten metres, as the owner's goal event has. Looking up the line
/// of every point made the time go with the square of the length: 13 s here instead of a tenth of one.
#[test]
fn a_long_route_is_read_at_once() {
    use std::fmt::Write;
    let mut text = "<gpx><trk><trkseg>\n".to_owned();
    for index in 0..16_000 {
        let (x, up) = (f64::from(index), index % 300);
        let latitude = 50.0 + x * 0.000_09;
        let altitude = 20.0 + 0.4 * f64::from(up.min(300 - up));
        writeln!(
            text,
            "<trkpt lat=\"{latitude}\" lon=\"3.6\"><ele>{altitude}</ele></trkpt>"
        )
        .unwrap();
    }
    text += "</trkseg></trk></gpx>";
    let started = std::time::Instant::now();
    let route = read_gpx(&text, Smoothing::default()).unwrap();
    assert!((route.course.length().0 - 160_200.0).abs() < 400.0);
    assert!(started.elapsed().as_secs() < 5, "{:?}", started.elapsed());

    // One wrong point is still told with its line.
    let wrong = text.replacen("<ele>20</ele>", "<ele>much</ele>", 1);
    let error = read_gpx(&wrong, Smoothing::default())
        .unwrap_err()
        .to_string();
    assert!(
        error.starts_with("line 2, <trkpt>.ele: must be metres"),
        "{error}"
    );
}

/// Bergs as those of Flanders are built, in stretches of `(metres, percent)`: a steep ramp in
/// the middle, false flats, a dip. Lengths and averages are about those that are published;
/// the stretches are made up. No recording of the real road was at hand.
const BERGS: [(&str, &[(f64, f64)]); 7] = [
    // 2.2 km at 4 %: steep on the cobbles, then a long false flat.
    (
        "Oude Kwaremont",
        &[(300.0, 3.5), (700.0, 7.0), (400.0, 2.0), (800.0, 2.2)],
    ),
    // 360 m at 12.9 %.
    ("Paterberg", &[(80.0, 8.0), (200.0, 16.0), (80.0, 10.0)]),
    // 600 m at 11.6 %.
    ("Koppenberg", &[(150.0, 7.0), (250.0, 17.0), (200.0, 8.3)]),
    // 530 m at 6.6 %.
    ("Taaienberg", &[(150.0, 5.0), (150.0, 12.0), (230.0, 4.1)]),
    // 1 km at 5 % with a flat piece in it.
    ("Eikenberg", &[(500.0, 7.0), (150.0, 0.0), (350.0, 5.0)]),
    // 1.9 km at 5 % in two parts, with a small dip between them.
    ("Kruisberg", &[(900.0, 6.5), (200.0, -1.5), (800.0, 5.0)]),
    // 460 m at 7 %.
    ("Molenberg", &[(160.0, 5.0), (100.0, 14.0), (200.0, 5.0)]),
];

#[test]
fn the_bergs_of_flanders_are_found_through_noisy_altitudes() {
    // 4 km between them: down, a flat road that rolls by 6 m, and 800 m at 2.7 %.
    let mut road: Vec<(f64, f64)> = Vec::new();
    let mut feet = Vec::new();
    for (name, berg) in BERGS {
        let rise: f64 = berg
            .iter()
            .map(|(length, grade)| length * grade / 100.0)
            .sum();
        // The approach is just not steep enough to be a climb itself.
        road.extend([
            (400.0, 1.5),
            (400.0, -1.5),
            (400.0, 1.5),
            (400.0, -1.5),
            (800.0, 2.7),
        ]);
        let foot: f64 = road.iter().map(|stretch| stretch.0).sum();
        feet.push((
            name,
            foot,
            foot + berg.iter().map(|stretch| stretch.0).sum::<f64>(),
            rise,
        ));
        road.extend(berg);
        road.push((1600.0, -(rise + 21.6) / 16.0));
    }
    let altitude = |x: f64| {
        let mut left = x;
        let mut altitude = 20.0;
        for (length, grade) in &road {
            altitude += left.clamp(0.0, *length) * grade / 100.0;
            left -= length;
        }
        altitude
    };
    let length: f64 = road.iter().map(|stretch| stretch.0).sum();
    // As a barometer has it, and as a satellite receiver does.
    for error in [0.3, 2.0] {
        let route = ride(&equator(length, 10.0, |x, i| {
            altitude(x) + error * noise(i)
        }));
        let climbs = route.course.climbs();
        let found: Vec<_> = climbs
            .iter()
            .map(|climb| {
                (
                    climb.start.0.round(),
                    climb.end.0.round(),
                    climb.gain.0.round(),
                )
            })
            .collect();
        assert_eq!(climbs.len(), feet.len(), "{error}: {found:?}");
        for (climb, (name, foot, top, rise)) in climbs.iter().zip(&feet) {
            let is_near = |at: f64, expected: f64, by: f64| (at - expected).abs() <= by;
            assert!(
                is_near(climb.start.0, *foot, 200.0)
                    && is_near(climb.end.0, *top, 150.0)
                    && is_near(climb.gain.0, *rise, 6.0),
                "{error}: {name} is from {foot:.0} to {top:.0}, {rise:.0} m, and found: {found:?}"
            );
        }
    }
}
