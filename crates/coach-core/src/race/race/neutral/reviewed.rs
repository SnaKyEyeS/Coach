//! What an independent reviewer of the roll-out tried on 2026-12-27: riders who do what nobody expects,
//! the race without neutral metres against that of before there were any, and the road across the line.
//! Everything is simulated.

use super::*;

/// The flag drops for whoever pedals at all, and nobody is far from the field then or on the way: for one
/// who stands for five minutes, who sets off after ten, who gives 20 W, who goes on and off, who sprints
/// into the line as the flag drops.
#[test]
fn whatever_he_does_the_flag_drops_and_he_is_there() {
    type Power = fn(&Race, u32) -> i16;
    let riders: [(&str, Power); 5] = [
        ("stands for 5 min", |_, tenth| {
            if (300..3300).contains(&tenth) { 0 } else { 160 }
        }),
        (
            "sets off after 10 min",
            |_, tenth| {
                if tenth < 6000 { 0 } else { 160 }
            },
        ),
        ("gives 20 W", |_, _| 20),
        ("goes on and off", |_, tenth| {
            [0, 900, 60, 0, 300, 12, 2000][(tenth / 41) as usize % 7]
        }),
        ("sprints into the line", |race, _| {
            let is_near = race.roll_out().is_none_or(|car| car.left_m < 40.0);
            if is_near { 1200 } else { 150 }
        }),
    ];
    for (road, course) in [("level", flat()), ("up 6 %", up_to_the_line())] {
        for (name, power) in riders {
            for (bots, seed) in FIELDS {
                let of = format!("{road}, {bots} bots, {name}");
                let mut race = race(&course, bots, 500, seed);
                let mut tenth = 0;
                while race.roll_out().is_some() {
                    race.advance(Watts(power(&race, tenth)), TENTH);
                    tenth += 1;
                    assert!(behind_all(&race) < 9.0, "{of}: {}", behind_all(&race));
                    if let Some(line_m) = line_m(&race) {
                        assert!(race.riders()[0].place.along_m <= line_m, "{of}");
                    }
                    // 500 m at 1.1 km/h, which is what 20 W are on 6 %.
                    assert!(tenth < 18_000, "{of}: no flag");
                }
                assert!(behind_all(&race) < TOGETHER, "{of}: {}", behind_all(&race));
            }
        }
    }
}

/// Who has ridden easily behind the car and then rides his race has not attacked: the start of a race is no
/// attack, from the standstill nor from the pace of the car, and nobody answers it.
#[test]
#[ignore = "an open fault: his first minute counts from the roll-out, so 110 W and then 220 are an attack"]
fn who_begins_to_race_at_the_flag_does_not_attack() {
    for neutral_m in [0, 500] {
        for (bots, seed) in FIELDS {
            let of = format!("{neutral_m} m, {bots} bots");
            let mut race = race(&flat(), bots, neutral_m, seed);
            while race.roll_out().is_some() {
                race.advance(Watts(110), TENTH);
            }
            race.advance(Watts(220), Duration::from_secs(55));
            let attacks = race.events().iter();
            let attacks = attacks.filter(|event| event.kind == EventKind::Attack);
            assert_eq!(attacks.count(), 0, "{of}: {:?}", race.events());
        }
    }
}

/// Without neutral metres it is the race of before there were any, to the last bit: these numbers are those
/// of the code before the roll-out. Whoever changes how a race is ridden on purpose makes them anew. On one
/// kind of computer only, for the functions of another round otherwise.
#[test]
#[cfg(all(target_os = "linux", target_arch = "x86_64"))]
fn without_metres_it_is_the_race_of_before_to_the_last_bit() {
    let hills = [(900.0, 0.0), (600.0, 5.0), (600.0, -5.0), (400.0, 0.0)];
    for (course, laps, bots, seed, expected) in [
        (once(&[(5000.0, 0.0)]), 1, 11, 4, 0xe947_4704_a654_b1d0),
        (once(&hills).repeating(), 2, 20, 6, 0x24b7_d9ca_863c_7e84),
        (
            once(&hills).repeating().on_a_road_of(Metres(3.0)),
            1,
            4,
            7,
            0xddb6_44ae_198f_db5b,
        ),
    ] {
        let preset = Preset {
            level: FieldLevel::Even,
            temper: Temper::Lively,
        };
        let plan = preset.plan(bots, &Laps::new(&course, laps), seed);
        let resolved = plan.resolve(Watts(250), 70.0, &course).unwrap();
        let mut race = Race::new(&resolved, course, human());
        let mut print = 0xcbf2_9ce4_8422_2325_u64;
        for second in 0..600_usize {
            let watts = [200, 200, 330, 180, 0, 700][second / 7 % 6];
            race.advance(Watts(watts), Duration::from_secs(1));
            for rider in race.riders() {
                for number in [rider.place.along_m, rider.place.aside_m, rider.gap_s] {
                    print = (print ^ number.to_bits()).wrapping_mul(0x0100_0000_01b3);
                }
            }
            print = (print ^ race.human().shelter.to_bits()).wrapping_mul(0x0100_0000_01b3);
        }
        assert_eq!(print, expected, "{bots} bots");
    }
}

/// Before the line of a loop the road is that of the end of its lap, metre by metre, and nothing jumps
/// across the line: neither the gradient that the trainer is told nor the altitude.
#[test]
fn nothing_jumps_where_a_loop_begins() {
    let course = up_to_the_line();
    let length = course.length().0;
    let gradient = |at_m: f64| course.gradient_at(Metres(at_m), Metres(20.0)).0;
    let altitude = |at_m: f64| course.altitude_at(Metres(at_m)).0;
    for tenth in -29_990..300 {
        let at_m = f64::from(tenth) / 10.0;
        assert!(
            (gradient(at_m) - gradient(at_m + length)).abs() < 1e-3,
            "{at_m}"
        );
        assert!(
            (altitude(at_m) - altitude(at_m + length)).abs() < 1e-2,
            "{at_m}"
        );
        // From 6 % to 0 over the 20 m that are taken together.
        assert!(
            (gradient(at_m + 0.1) - gradient(at_m)).abs() < 0.07,
            "{at_m}"
        );
    }
}
