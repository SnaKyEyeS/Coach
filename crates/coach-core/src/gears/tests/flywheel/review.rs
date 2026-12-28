//! From the independent review of the learned flywheel (`60b9c8a`), 2026-12-27: what makes a wheel seem lighter
//! than it is, and what an order for a light wheel asks of one that is slower than was thought.

use super::*;

/// What a wheel of so many kg teaches in a minute and a half: he rests for five seconds in every thirty and else
/// gives 200 W. A meter shows so many times that; a trainer pushes with so many newtons while he pedals, and tells
/// so many times its speed.
fn taught(mass: f64, shows: f64, pushes: f64, tells: f64) -> Option<f64> {
    let mut flywheel = Flywheel::new(&trainer());
    let mut speed: f64 = 0.0;
    for second in 1..90_u64 {
        let watts = if second < 4 || second % 30 < 5 {
            0.0
        } else {
            200.0
        };
        let helps = if watts > 0.0 { pushes } else { 0.0 };
        for _ in 0..100 {
            let pushed = watts / speed.max(1.0) - 8.0 + helps;
            speed = (speed + pushed / mass * 0.01).clamp(0.0, 13.0);
        }
        let at = Instant(second * 1000);
        flywheel.turn(MetresPerSecond((tells * speed) as f32), at);
        flywheel.push(Some(Watts::rounded(shows * watts)), at);
    }
    flywheel.at_most()
}

/// **The bound is false where something else gives the wheel energy, or where a sensor is off**: by as much as the
/// meter shows too little, by the square of what the trainer tells too much, and by what a motor adds. Never by more
/// than that.
#[test]
fn what_makes_a_wheel_seem_lighter_than_it_is_and_by_how_much() {
    for mass in [10.0, 20.0, 62.0, 100.0] {
        let of = |shows, pushes, tells| taught(mass, shows, pushes, tells).unwrap_or(f64::NAN);
        let honest = of(1.0, 0.0, 1.0);
        assert!((mass..1.3 * mass).contains(&honest), "{mass}: {honest}");
        for (name, found, least) in [
            ("13 % too little", of(0.87, 0.0, 1.0), 0.87),
            ("half", of(0.5, 0.0, 1.0), 0.5),
            ("1.3 times the speed", of(1.0, 0.0, 1.3), 1.0 / 1.69),
            ("1.6 times the speed", of(1.0, 0.0, 1.6), 1.0 / 2.56),
            ("a motor of 20 N", of(1.0, 20.0, 1.0), 0.5),
        ] {
            assert!(found < honest, "{mass} kg, {name}: {found}");
            assert!(found > 0.95 * least * mass, "{mass} kg, {name}: {found}");
        }
        // The other way round it is no lighter than it is.
        assert!(of(2.0, 0.0, 1.0) > mass);
        let slow = taught(mass, 1.0, 0.0, 0.6);
        assert!(slow.is_none_or(|most| most > mass), "{mass}: {slow:?}");
    }
}

/// An order for a light wheel has less wind, and more slope where the force at the legs' speed is the same. So a
/// wheel that turns out to be *slower* than was thought gets a little more from it than from the one of before:
/// some watts, and no more than may come at once.
#[test]
fn an_order_for_a_light_wheel_is_no_blow_for_a_slower_one() {
    let mut most_more: f64 = 0.0;
    for mass in [5.0, 10.0, 20.0, 62.0] {
        for odd in ODD {
            ride(mass, odd, 160, |gears, on, at| {
                let order = |flywheel: Flywheel| {
                    let mut gears = gears.clone();
                    gears.flywheel = flywheel;
                    (gears.road(on, at), gears.wheel.speed(at))
                };
                let (unknown, speed) = order(Flywheel::new(&trainer()));
                let legs = gears.legs.cadence(at).map(|rpm| gears.wheel_speed(rpm));
                let from = speed.unwrap_or(0.0).max(legs.unwrap_or(0.0));
                for most in [2.5, 6.0, 12.0, 30.0, 61.0] {
                    let (known, _) = order(Flywheel::shown(&trainer(), most));
                    for share in [0.95, 0.9, 0.8, 0.7, 0.6, 0.4] {
                        let slower = share * from;
                        let watts = |road| force(road, slower, 80.0) * slower;
                        let more = watts(&known) - watts(&unknown);
                        let rise = watts(&known) - watts(&gears.asked);
                        let of = format!("{mass} kg, {odd:?}, {at:?}, {most} kg, {share}");
                        assert!(more < 10.0 && rise < AT_ONCE, "{of}: {more} {rise} W");
                        most_more = most_more.max(more);
                    }
                }
            });
        }
    }
    assert!(most_more > 3.0, "{most_more}: says nothing any more");
}

/// He rolls along with a few watts and then pushes, and the pedals tell of it a second after the trainer does: what
/// he gave in that second counts, else the wheel would seem half as heavy as it is.
#[test]
fn a_meter_that_is_a_second_late_when_he_pushes_makes_no_wheel_lighter() {
    for (mass, watts) in [(20.0, 200.0), (62.0, 400.0), (62.0, 600.0)] {
        for pushes in 3..8 {
            let mut flywheel = Flywheel::new(&trainer());
            let (mut speed, mut before): (f64, f64) = (4.0, 30.0);
            for second in 1..40_u64 {
                let gives = if (20..20 + pushes).contains(&second) {
                    watts
                } else {
                    30.0
                };
                for _ in 0..100 {
                    speed += (gives / speed - 7.5) / mass * 0.01;
                }
                let at = Instant(second * 1000);
                flywheel.turn(MetresPerSecond(speed as f32), at);
                flywheel.push(Some(Watts::rounded(before)), at);
                before = gives;
            }
            let found = flywheel.at_most();
            let of = format!("{mass} kg, {watts} W for {pushes} s: {found:?}");
            assert!(found.is_some_and(|most| most >= mass), "{of}");
        }
    }
}

/// He sprints while nobody tells what he gives, and only rolls along when it is told again. The speed that he gained
/// meanwhile says nothing of the wheel: by what he gives now it would be a very light one.
#[test]
fn a_sprint_that_nobody_told_of_makes_no_wheel_lighter() {
    for silent in 2..7 {
        let mut flywheel = Flywheel::new(&trainer());
        let mut speed: f64 = 4.0;
        for second in 1..40_u64 {
            let sprints = (20..20 + silent).contains(&second);
            let gives: f64 = if sprints { 600.0 } else { 60.0 };
            for _ in 0..100 {
                speed += (gives / speed - 8.0) / 62.0 * 0.01;
            }
            let at = Instant(second * 1000);
            flywheel.turn(MetresPerSecond(speed as f32), at);
            flywheel.push((!sprints).then(|| Watts::rounded(gives)), at);
        }
        let found = flywheel.at_most();
        assert!(
            found.is_none_or(|most| most >= 62.0),
            "{silent} s: {found:?}"
        );
    }
}

/// A stop of minutes does not make him forget how fast he turns: who rode at 105 rpm may have the wheel there again
/// with his first turns, and a tenth beyond. (Second review, 2026-12-28: a memory of ten seconds was noticed by no
/// test but the numbers of a race.)
#[test]
fn after_a_stop_of_minutes_he_may_turn_as_fast_as_before_it() {
    let mut legs = Legs::default();
    let mut second = |second: u64, rpm: f32, watts: i16| {
        legs.turn(Rpm(rpm), Instant(second * 1000));
        legs.push(Watts(watts), Instant(second * 1000));
        let turns = legs.may_turn(Rpm(85.0), Instant(second * 1000));
        turns.map(|rpm| rpm.0.round())
    };
    for at in 0..30 {
        second(at, 105.0, 200);
    }
    for at in 30..270 {
        assert_eq!(second(at, 0.0, 0), Some(116.0), "{at} s");
    }
    assert_eq!(second(270, 20.0, 120), Some(116.0));
}

/// Who has only rolled along at 50 rpm for the whole ride, down a hill in the hardest gear, and stops, may go off at
/// a usual cadence even so: his first order holds up to the speed of the wheel at 85 rpm and a tenth more. (Second
/// review: 60 rpm in place of 85 was noticed by no test.)
#[test]
fn who_has_rolled_along_slowly_may_go_off_at_a_usual_cadence() {
    let on = |is_light| Riding {
        load: alone(-4.0),
        is_light,
        is_pending: false,
    };
    for most in [3.0, 6.0, 17.0, 40.0] {
        let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
        gears.begin(alone(-4.0), MetresPerSecond(0.0), Instant(0));
        gears.shift(30);
        // One that stops within three seconds, whatever it is taken for after that.
        gears.flywheel = Flywheel::shown(&trainer(), 6.0);
        let rides = (1..60).map(|second| (second, 50.0, 80, 6.25));
        let stops = [(60, 0.0, 0, 3.0), (61, 0.0, 0, 0.0)];
        let stands = (62..120).map(|second| (second, 0.0, 0, 0.0));
        for (second, rpm, watts, speed) in rides.chain(stops).chain(stands) {
            let at = Instant(second * 1000);
            gears.cadence(Rpm(rpm), at);
            gears.effort(Watts(watts), at);
            gears.trainer_speed(MetresPerSecond(speed), at);
            gears.road(on(watts == 0), at);
            gears.road_taken();
        }
        assert!(gears.wheel.stands(Instant(119_500)), "{most} kg");
        gears.flywheel = Flywheel::shown(&trainer(), most);
        // He had paused the ride.
        gears.begin(alone(-4.0), MetresPerSecond(0.0), Instant(119_000));
        let before = gears.asked;
        let at = Instant(120_000);
        gears.cadence(Rpm(14.0), at);
        gears.effort(Watts(110), at);
        gears.trainer_speed(MetresPerSecond(1.7), at);
        let order = gears.road(on(false), at);
        for tenth in 0..=116 {
            let speed = 0.1 * f64::from(tenth);
            let more = force(&order, speed, 80.0) - force(&before, speed, 80.0);
            let watts = more * speed.max(SLOW);
            assert!(
                watts < AT_ONCE + 5.0,
                "{most} kg, {speed:.1} m/s: {watts:.0} W"
            );
        }
    }
}

/// He lets go for two seconds only, and the wheel runs on nearly as fast as he ever turns. Then his cadence leaves it
/// little room, but the energy does: on a light wheel the order holds beyond the speed of his legs as well. (Second
/// review: the cadence in place of the energy, instead of the larger of the two, was noticed by no test.)
#[test]
fn a_fast_light_wheel_may_get_faster_than_his_legs_were() {
    let on = |is_light| Riding {
        load: alone(-1.0),
        is_light,
        is_pending: false,
    };
    let mut gears = VirtualGears::new(GearsConfig::default(), trainer(), riding(), Instant(0));
    gears.begin(alone(-1.0), MetresPerSecond(0.0), Instant(0));
    gears.shift(30);
    gears.flywheel = Flywheel::shown(&trainer(), 6.0);
    let rides = (1..60).map(|second| (second, 85.0, 300, 10.6));
    let rests = [(60, 0.0, 0, 11.4), (61, 0.0, 0, 11.4)];
    for (second, rpm, watts, speed) in rides.chain(rests) {
        let at = Instant(second * 1000);
        gears.cadence(Rpm(rpm), at);
        gears.effort(Watts(watts), at);
        gears.trainer_speed(MetresPerSecond(speed), at);
        gears.road(on(watts == 0), at);
        gears.road_taken();
    }
    // The trainer holds nothing any more, so that nothing holds him.
    gears.let_go();
    let at = Instant(62_000);
    gears.cadence(Rpm(91.0), at);
    gears.effort(Watts(110), at);
    gears.trainer_speed(MetresPerSecond(11.4), at);
    gears.roll_on(at);
    let span = gears.span(gears.legs.cadence(at), &gears.had(false), at);
    // His legs may have it at 11.7 m/s, and 300 W make it a good deal faster than that.
    assert!((11.0..12.0).contains(&span.runs), "{:.1} m/s", span.runs);
    assert!(span.fastest > 13.0, "{:.1} m/s", span.fastest);
}
