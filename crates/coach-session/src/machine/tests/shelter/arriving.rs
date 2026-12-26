//! Loads that come to legs which did not have them: at a start, after a pause, from a trainer
//! or a meter that is back, on a road that changed while they rested. All of them come under
//! the bound of any load, and nothing that it holds back is forgotten on the way.

use super::*;

/// 60 W at once and 60 more within the second, after whatever happened at `since`.
fn assert_arrives_bounded(bunch: &Bunch, since: f64, of: &str) {
    let (one, within) = bunch.rises_since(since);
    // The bound is kept at the speed that was told last, once a second and not at all by a
    // trainer that is away, and wind is told in steps of 0.01 kg/m.
    let a_step = 0.5 * 0.01 * bunch.fastest.powi(3);
    assert!(
        one < ONE_ORDER * 1.05 + a_step,
        "{one} W in one order, {of}"
    );
    assert!(
        within < A_SECOND + a_step,
        "{within} W within a second, {of}"
    );
}

/// The last road that was told is the one that was asked for before anything happened.
fn assert_all_is_there(bunch: &Bunch, of: &str) {
    let (first, last) = (bunch.whole, bunch.last);
    let force = |road: Option<SimulationParameters>| {
        road.map_or(f64::NAN, |road| power_at(road, 9.0) / 9.0)
    };
    assert!(
        (force(last) - force(first)).abs() < 1.6,
        "{last:?} {first:?}, {of}"
    );
}

/// Somebody who rides steadily, sprints for eight seconds if so, and is at this moment.
fn riding(with_gears: bool, slope: f32, power: f64, sprints: bool, at: f64) -> Outcome<Bunch> {
    riding_with(false, with_gears, slope, power, sprints, at)
}

/// The same in a ride that stops by itself, or does not.
fn riding_with(
    pauses: bool,
    with_gears: bool,
    slope: f32,
    power: f64,
    sprints: bool,
    at: f64,
) -> Outcome<Bunch> {
    let plant = RoadPlantConfig {
        power,
        strength: 110.0,
        ..rider()
    };
    let mut config = in_a_bunch(PlayedShelter::default(), with_gears);
    if pauses {
        config.auto_pause = super::config().auto_pause;
    }
    let mode = RideMode::slope(GradePercent(slope));
    let mut bunch = Bunch::new(PlayedShelter::default(), plant, with_gears)?;
    bunch.bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    bunch.bench.command(RideCommand::Start);
    bunch.bench.command(RideCommand::Shift(2));
    bunch.until(at - 8.0);
    bunch.whole = bunch.last;
    if sprints {
        bunch.plant.config.power = 800.0;
    }
    bunch.until(at);
    bunch.plant.config.power = power;
    Ok(bunch)
}

/// Ten moments of a second, both kinds of gears, a rider on the flat, one who has just sprinted,
/// and one on a climb.
fn each(check: impl FnMut(Bunch, f64, &str) -> TestResult) -> TestResult {
    each_with(false, check)
}

fn each_with(pauses: bool, mut check: impl FnMut(Bunch, f64, &str) -> TestResult) -> TestResult {
    for with_gears in [true, false] {
        for (slope, power, sprints) in
            [(0.0, 200.0, false), (0.0, 200.0, true), (4.0, 250.0, false)]
        {
            for tenth in 0..10 {
                let at = 60.0 + f64::from(tenth) / 10.0;
                let of = format!("gears {with_gears}, {slope} %, sprint {sprints}, at {at}");
                let bunch = riding_with(pauses, with_gears, slope, power, sprints, at)?;
                check(bunch, at, &of)?;
            }
        }
    }
    Ok(())
}

/// He pauses by hand while the wheel turns, and rides on.
#[test]
fn after_a_pause_the_load_arrives_under_the_bound() -> TestResult {
    for pause in [2.0, 4.0, 8.0, 20.0] {
        each(|mut bunch, at, of| {
            bunch.bench.command(RideCommand::Pause);
            bunch.is_coasting = true;
            bunch.until(at + pause);
            bunch.bench.command(RideCommand::Resume);
            bunch.is_coasting = false;
            bunch.until(at + pause + 25.0);
            assert_arrives_bounded(&bunch, at, &format!("{of}, paused for {pause} s"));
            Ok(())
        })?;
    }
    Ok(())
}

/// The same, and his legs rest again a few seconds after: what had not come yet does not come
/// then.
#[test]
fn legs_that_rest_after_a_pause_are_given_nothing() -> TestResult {
    for rides in [1.0, 2.0, 5.0] {
        each(|mut bunch, at, of| {
            bunch.bench.command(RideCommand::Pause);
            bunch.is_coasting = true;
            bunch.until(at + 4.0);
            bunch.bench.command(RideCommand::Resume);
            bunch.is_coasting = false;
            bunch.until(at + 4.0 + rides);
            bunch.is_coasting = true;
            bunch.until(at + 20.0);
            let of = format!("{of}, rests {rides} s after a pause");
            assert_arrives_bounded(&bunch, at, &of);
            let (one, _) = bunch.rises_since(at + 6.1 + rides);
            // No more than what legs may have that rest: the light load of a start.
            assert!(one < 12.0, "{one} W while he rests, {of}");
            bunch.is_coasting = false;
            bunch.until(at + 40.0);
            assert_arrives_bounded(&bunch, at + 20.0, &of);
            Ok(())
        })?;
    }
    Ok(())
}

/// The trainer is gone while he rides, and back after some seconds. What it is told on its
/// return is light.
#[test]
fn from_a_trainer_that_is_back_the_load_arrives_under_the_bound() -> TestResult {
    for gone in [2.0, 6.0, 12.0, 20.0] {
        // His legs turn on without a load, or rest from then on, or did so already.
        for rests in [None, Some(0.0), Some(2.0)] {
            each(|mut bunch, at, of| {
                let lost = at + rests.unwrap_or(0.0);
                bunch.is_coasting = rests.is_some();
                bunch.until(lost);
                bunch.lose_the_trainer();
                bunch.plant.config.power = 40.0;
                bunch.until(lost + gone);
                bunch.has_the_trainer_back();
                bunch.plant.config.power = 200.0;
                bunch.is_coasting = false;
                bunch.until(lost + gone + 25.0);
                let of = format!("{of}, gone for {gone} s, rests {rests:?}");
                assert_arrives_bounded(&bunch, at, &of);
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// Nothing tells his power and cadence for a while: the ride stops by itself after some seconds,
/// or goes on if it is not to.
#[test]
fn when_the_meters_are_back_the_load_arrives_under_the_bound() -> TestResult {
    for pauses in [true, false] {
        for silent in [3.0, 5.0, 8.0, 15.0] {
            each_with(pauses, |mut bunch, at, of| {
                bunch.is_silent = true;
                bunch.until(at + silent);
                bunch.is_silent = false;
                bunch.until(at + silent + 25.0);
                let of = format!("{of}, silent for {silent} s, stops {pauses}");
                assert_arrives_bounded(&bunch, at, &of);
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// The road changes while he coasts: the end of a descent, a climb. While he rests the load does
/// not rise, but for what a start takes; when he pedals again it arrives under the bound.
#[test]
fn a_road_that_changed_while_he_coasted_arrives_under_the_bound() -> TestResult {
    for with_gears in [true, false] {
        for (from, to) in [
            (0.0, 4.0),
            (0.0, 9.0),
            (-5.0, 0.0),
            (-5.0, 4.0),
            (-7.0, 6.0),
            (3.0, 8.0),
        ] {
            for rests in [3.0, 6.0, 12.0] {
                for tenth in 0..10 {
                    let at = 60.0 + f64::from(tenth) / 10.0;
                    let of = format!("gears {with_gears}, {from} to {to} %, rests {rests} s, {at}");
                    let mut bunch = riding(with_gears, from, 200.0, false, at)?;
                    bunch.is_coasting = true;
                    bunch.until(at + 1.6);
                    bunch.bench.command(RideCommand::AdjustSlope(to - from));
                    bunch.until(at + rests);
                    let (_, resting) = bunch.rises_since(at);
                    assert!(resting < 56.0, "{resting} W while he rests, {of}");
                    bunch.is_coasting = false;
                    bunch.until(at + rests + 25.0);
                    assert_arrives_bounded(&bunch, at + rests, &of);
                }
            }
        }
    }
    Ok(())
}

/// While the load arrives he pauses again, shifts, rests: what is still held back stays so, and
/// all of it is there in the end.
#[test]
fn nothing_held_back_is_forgotten_on_the_way() -> TestResult {
    type Event = (&'static str, fn(&mut Bunch, f64));
    let events: [Event; 5] = [
        ("a second pause", |bunch, at| {
            bunch.bench.command(RideCommand::Pause);
            bunch.until(at + 1.0);
            bunch.bench.command(RideCommand::Resume);
        }),
        ("a shift up and, later, down", |bunch, at| {
            bunch.bench.command(RideCommand::Shift(1));
            bunch.until(at + 6.0);
            bunch.bench.command(RideCommand::Shift(-1));
        }),
        ("a shift down and up", |bunch, at| {
            bunch.bench.command(RideCommand::Shift(-1));
            bunch.until(at + 1.0);
            bunch.bench.command(RideCommand::Shift(1));
        }),
        ("a coast", |bunch, at| {
            bunch.is_coasting = true;
            bunch.until(at + 2.5);
            bunch.is_coasting = false;
        }),
        ("a trainer that is gone for a moment", |bunch, at| {
            bunch.lose_the_trainer();
            bunch.until(at + 1.5);
            bunch.has_the_trainer_back();
        }),
    ];
    for (what, happens) in events {
        for after in [1.0, 2.5] {
            each(|mut bunch, at, of| {
                bunch.bench.command(RideCommand::Pause);
                bunch.is_coasting = true;
                bunch.until(at + 4.0);
                bunch.bench.command(RideCommand::Resume);
                bunch.is_coasting = false;
                bunch.until(at + 4.0 + after);
                happens(&mut bunch, at + 4.0 + after);
                bunch.until(at + 60.0);
                let of = format!("{of}, {what} after {after} s");
                assert_arrives_bounded(&bunch, at, &of);
                assert_all_is_there(&bunch, &of);
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// Another app takes the trainer, and its control takes it back. What was held before is not
/// put back: his legs had something else since.
#[test]
fn from_a_trainer_that_was_taken_the_load_arrives_under_the_bound() -> TestResult {
    for with_gears in [true, false] {
        for tenth in 0..10 {
            let at = 60.0 + f64::from(tenth) / 10.0;
            let of = format!("gears {with_gears}, taken at {at}");
            let mut bunch = riding(with_gears, 0.0, 200.0, false, at)?;
            bunch.bench.notice(TRAINER, Notice::ControlLost);
            bunch.last = None;
            bunch.until(at + 3.0);
            bunch.bench.notice(TRAINER, Notice::ControlRestored);
            bunch.until(at + 25.0);
            assert!(
                bunch
                    .given
                    .iter()
                    .any(|(given, ..)| *given as f64 > at * 1000.0)
            );
            assert_arrives_bounded(&bunch, at, &of);
            assert_all_is_there(&bunch, &of);
        }
    }
    Ok(())
}

/// A free step of a workout ends in another while the load still arrives after a pause.
#[test]
fn a_step_that_begins_does_not_bring_what_is_held_back() -> TestResult {
    for tenth in 0..10 {
        let at = 58.0 + f64::from(tenth) / 10.0;
        let of = format!("a new step after a pause at {at}");
        let free = |seconds| workout::Step::new(Duration::from_secs(seconds), Target::FreeRide);
        let workout = Workout::new("free").step(free(60)).step(free(300));
        let mut bunch = riding(true, 0.0, 200.0, false, 1.0)?;
        let config = in_a_bunch(PlayedShelter::default(), true);
        bunch.bench = Bench::with(&workout, devices(), Roles::default(), config)?;
        (bunch.seen, bunch.last) = (0, None);
        bunch.given.clear();
        bunch.bench.command(RideCommand::Start);
        bunch.until(at);
        bunch.whole = bunch.last;
        bunch.bench.command(RideCommand::Pause);
        bunch.is_coasting = true;
        bunch.until(at + 4.0);
        bunch.bench.command(RideCommand::Resume);
        bunch.is_coasting = false;
        bunch.until(at + 40.0);
        assert_arrives_bounded(&bunch, at, &of);
        assert_all_is_there(&bunch, &of);
    }
    Ok(())
}

/// He stops pedalling where a climb begins, nobody pauses the ride, and he pedals on with real
/// gears. After a second it is as if he had not stopped: the climb comes at the road's pace.
/// After three it comes as to any legs that did not have it.
#[test]
fn legs_that_rested_get_a_climb_under_the_bound() -> TestResult {
    let climb = |rests: f64, tenth: u32| -> Outcome<(f64, f64)> {
        let at = 60.0 + f64::from(tenth) / 10.0;
        let mut bunch = riding(false, 0.0, 300.0, false, at)?;
        bunch.is_coasting = true;
        bunch.until(at + rests * 0.8);
        bunch.bench.command(RideCommand::AdjustSlope(6.0));
        bunch.until(at + rests);
        bunch.is_coasting = false;
        bunch.until(at + rests + 25.0);
        let roads = bunch.roads();
        let mut there = roads.iter().filter(|(_, road)| road.grade.0 > 5.9);
        let there = there.next().ok_or("no climb")?.0 as f64 / 1000.0 - at - rests;
        Ok((bunch.rises_since(at + rests).0, there))
    };
    for tenth in 0..10 {
        let (one, there) = climb(1.0, tenth)?;
        assert!(
            one > 100.0 && there < 4.5,
            "{one} W, {there} s after one second"
        );
        let (one, there) = climb(3.0, tenth)?;
        let of = format!("{one} W, {there} s after three seconds");
        assert!(
            one < ONE_ORDER * 1.05 && (5.0..12.0).contains(&there),
            "{of}"
        );
    }
    Ok(())
}

/// A power target is asked for in watts, and has a ramp of its own: from 50 W, all of it after
/// five seconds. It begins again whenever the trainer has held nothing, whatever took it off.
#[test]
fn a_power_target_begins_lightly_again() -> TestResult {
    type Event = (&'static str, fn(&mut Bench));
    let events: [Event; 3] = [
        ("a pause", |bench| {
            bench.command(RideCommand::Pause);
            bench.run(4);
            bench.command(RideCommand::Resume);
        }),
        ("a trainer that was gone", |bench| {
            bench.lose(TRAINER);
            bench.run(6);
            bench.trainer = Some((200, 85.0));
            bench.notice(TRAINER, Notice::Reconnected);
        }),
        ("one that another app took", |bench| {
            bench.notice(TRAINER, Notice::ControlLost);
            // Before its control has it back.
            assert_eq!(
                bench.orders().last(),
                Some(&Order::Hold(Load::Power(Watts(50))))
            );
            bench.notice(TRAINER, Notice::ControlRestored);
        }),
    ];
    for (what, happens) in events {
        let step = workout::Step::new(minutes(5), Target::percent(150.0));
        let workout = Workout::new("one").step(step);
        let mut bench = Bench::with(&workout, devices(), Roles::default(), config())?;
        bench.command(RideCommand::Start);
        bench.run(40);
        bench.new_orders();
        happens(&mut bench);
        bench.run(12);
        let orders = bench.new_orders().into_iter();
        let watts: Vec<i16> = orders
            .filter_map(|order| match order {
                Order::Hold(Load::Power(watts)) => Some(watts.0),
                _ => None,
            })
            .collect();
        assert!(
            watts.first().is_some_and(|first| *first <= 50),
            "{what}: {watts:?}"
        );
        assert!(
            watts.windows(2).all(|pair| pair[1] - pair[0] <= 60),
            "{what}: {watts:?}"
        );
        assert_eq!(watts.last(), Some(&300), "{what}: {watts:?}");
    }
    Ok(())
}

/// How somebody lets the wheel run ahead of his legs, and what is known of it.
#[derive(Debug, Clone, Copy)]
enum Loose {
    /// His legs turn at so many rpm, and the meters say so many watts.
    Soft(f32, i16),
    /// He rests, and nothing tells a cadence, then or later.
    Untold,
    /// He rests, and the sensor says it late.
    Late,
}

const LOOSE: [Loose; 7] = [
    Loose::Soft(40.0, 0),
    Loose::Soft(40.0, 4),
    Loose::Soft(40.0, 20),
    Loose::Soft(60.0, 4),
    Loose::Soft(60.0, 15),
    Loose::Untold,
    Loose::Late,
];

/// He pedals softly down a descent, or rests in ways that are not told well, and the road
/// changes. Legs that do not drive the wheel have let go, whatever their cadence: what came
/// meanwhile arrives under the bound when they push.
#[test]
fn legs_that_do_not_drive_the_wheel_have_let_go() -> TestResult {
    for with_gears in [true, false] {
        for (from, to) in [(-6.0, 0.0), (-6.0, 5.0), (0.0, 6.0)] {
            for loose in LOOSE {
                for tenth in 0..10 {
                    let at = 60.0 + f64::from(tenth) / 10.0;
                    let of = format!("gears {with_gears}, {from} to {to} %, {loose:?}, {at}");
                    let mut bunch = riding(with_gears, from, 200.0, false, at)?;
                    match loose {
                        Loose::Soft(rpm, watts) => bunch.soft = Some((rpm, watts)),
                        Loose::Untold => {
                            (bunch.is_coasting, bunch.has_no_cadence) = (true, true);
                        }
                        Loose::Late => {
                            (bunch.is_coasting, bunch.keeps_cadence_ms) = (true, 2500);
                        }
                    }
                    bunch.until(at + 4.0);
                    bunch.bench.command(RideCommand::AdjustSlope(to - from));
                    bunch.until(at + 6.0);
                    (bunch.soft, bunch.is_coasting) = (None, false);
                    bunch.until(at + 30.0);
                    assert_arrives_bounded(&bunch, at + 4.0, &of);
                }
            }
        }
    }
    Ok(())
}

/// He pauses by hand, the trainer is gone meanwhile or never tells its speed, and he goes on
/// before anybody can say how fast its wheel is. It turns, and nobody takes it to stand.
#[test]
fn a_wheel_of_which_nothing_is_known_is_not_taken_to_stand() -> TestResult {
    for (goes, tells, waits) in [
        (true, true, 0.0),
        (true, true, 0.3),
        (true, true, 0.8),
        (true, true, 1.2),
        (false, false, 0.0),
        (true, false, 0.3),
    ] {
        for pause in [4.0, 10.0] {
            each(|mut bunch, at, of| {
                bunch.speedometer = if tells {
                    Speedometer::Right
                } else {
                    Speedometer::Silent
                };
                bunch.has_no_cadence = !tells;
                bunch.bench.command(RideCommand::Pause);
                bunch.is_coasting = true;
                bunch.until(at + 1.0);
                if goes {
                    bunch.lose_the_trainer();
                }
                bunch.until(at + pause);
                if goes {
                    bunch.has_the_trainer_back();
                }
                bunch.until(at + pause + waits);
                bunch.bench.command(RideCommand::Resume);
                bunch.is_coasting = false;
                bunch.until(at + pause + 40.0);
                let (one, within) = bunch.rises_since(at + 1.0);
                let of = format!("{of}, goes {goes}, tells {tells}, {waits} s after {pause} s");
                // It is reckoned on through the pause, so even a trainer that never tells its speed
                // brings no more than a tenth over the bound, also without a cadence.
                if !goes {
                    assert!(one < 75.0, "{one} W, {of}");
                }
                // Gone and back, it is taken for a usual one, and he may be faster.
                assert!(one < 110.0 && within < 160.0, "{one} and {within} W, {of}");
                Ok(())
            })?;
        }
    }
    Ok(())
}

/// The trainer refuses an order, as one does that another app is taking, and then it is taken.
/// After a failure orders wait for a while; the light load does not.
#[test]
fn a_refusal_does_not_hold_the_light_load_back() -> TestResult {
    for with_gears in [true, false] {
        for sprints in [true, false] {
            for before in [0.3, 1.0, 1.8] {
                let mut bunch = riding(with_gears, 0.0, 200.0, sprints, 60.0)?;
                let last = bunch.last.ok_or("no road")?;
                let order = Order::Hold(Load::Road(last));
                let refused = Reply::Failed("not permitted".to_owned());
                bunch.bench.answers_with(order, refused);
                bunch.until(60.0 + before);
                bunch.bench.notice(TRAINER, Notice::ControlLost);
                let told = bunch.bench.orders().last().copied();
                let Some(Order::Hold(Load::Road(road))) = told else {
                    return Err("nothing told".into());
                };
                let watts = power_at(road, bunch.speed());
                let of = format!("gears {with_gears}, sprint {sprints}, {before} s after");
                assert!(watts < 61.0, "{watts} W are put back, {of}");
            }
        }
    }
    Ok(())
}

/// Another app takes the trainer again and again. As long as it does the ride stays light and says
/// so, without a word in between that the trainer is back.
#[test]
fn while_two_apps_want_the_trainer_the_rider_is_told() -> TestResult {
    let step = workout::Step::new(minutes(5), Target::percent(150.0));
    let workout = Workout::new("one").step(step);
    let mut bench = Bench::with(&workout, devices(), Roles::default(), config())?;
    bench.command(RideCommand::Start);
    bench.run(40);
    for round in 0..6 {
        // Its control keeps what it is told, and does not tell it.
        bench.answers = Answers::ByHand;
        bench.notice(TRAINER, Notice::ControlLost);
        let light = *bench.orders().last().ok_or("no order")?;
        bench.answers_with(light, Reply::Kept);
        bench.run(5);
        bench.answers = Answers::AtOnce;
        assert_eq!(
            bench.orders().last(),
            Some(&Order::Hold(Load::Power(Watts(50))))
        );
        bench.notice(TRAINER, Notice::ControlRestored);
        let expected = if round == 0 {
            Alert::TrainerTakenBack
        } else {
            Alert::TrainerTaken
        };
        assert_eq!(bench.alerts(), [expected], "round {round}");
    }
    // It gives up.
    bench.run(10);
    assert_eq!(bench.alerts(), [Alert::TrainerTakenBack]);
    assert_eq!(
        bench.orders().last(),
        Some(&Order::Hold(Load::Power(Watts(300))))
    );
    bench.run(20);
    let is_said = |alert: &Alert| matches!(alert, Alert::TrainerTaken | Alert::TrainerTakenBack);
    assert!(!bench.alerts().iter().any(is_said));
    Ok(())
}

/// Another app takes the trainer while nothing is held, and the trainer is slow to say anything to
/// what Coach wants of it after that. That it was taken is enough to know why no load comes; he is
/// told as soon as he misses it, and not if it is there within a moment.
#[test]
fn a_loss_while_nothing_is_held_is_known_when_a_load_is_wanted() -> TestResult {
    type Case = (
        &'static str,
        fn() -> Result<Bench, Box<dyn core::error::Error>>,
    );
    let cases: [Case; 2] = [
        ("in a pause", || {
            let step = workout::Step::new(minutes(5), Target::percent(150.0));
            let workout = Workout::new("one").step(step);
            let mut bench = Bench::with(&workout, devices(), Roles::default(), config())?;
            bench.command(RideCommand::Start);
            bench.run(40);
            bench.command(RideCommand::Pause);
            bench.run(2);
            bench.notice(TRAINER, Notice::ControlLost);
            bench.run(2);
            bench.answers = Answers::ByHand;
            bench.command(RideCommand::Resume);
            Ok(bench)
        }),
        // Such a step lets the trainer go, whoever has it: that does not make it ours.
        ("before a free step", || {
            let free = workout::Step::new(minutes(1), Target::FreeRide);
            let step = workout::Step::new(minutes(5), Target::percent(150.0));
            let workout = Workout::new("two").step(free).step(step);
            let mut bench = Bench::with(&workout, devices(), Roles::default(), config())?;
            bench.notice(TRAINER, Notice::ControlLost);
            bench.command(RideCommand::Start);
            bench.run(30);
            assert_eq!(bench.orders(), [Order::Release]);
            bench.answers = Answers::ByHand;
            bench.command(RideCommand::SkipStep);
            Ok(bench)
        }),
    ];
    let light = Order::Hold(Load::Power(Watts(50)));
    for (when, taken) in cases {
        for is_back_soon in [true, false] {
            let of = format!("{when}, back soon {is_back_soon}");
            let mut bench = taken()?;
            assert_eq!(bench.orders().last(), Some(&light), "{of}");
            assert_eq!(bench.alerts(), [], "{of}");
            bench.run(1);
            assert_eq!(bench.alerts(), [], "{of}");
            if !is_back_soon {
                bench.run(3);
                assert_eq!(bench.alerts(), [Alert::TrainerTaken], "{of}");
            }
            bench.notice(TRAINER, Notice::ControlRestored);
            let told: &[Alert] = if is_back_soon {
                &[]
            } else {
                &[Alert::TrainerTakenBack]
            };
            assert_eq!(bench.alerts(), told, "{of}");
            assert_eq!(bench.orders().last(), Some(&light), "{of}");
        }
    }
    Ok(())
}

/// Another app has had the trainer since before the ride began. Nobody says so but its control,
/// which keeps what it is told; and it may have been given back before that was heard, so it is
/// told once more.
#[test]
fn an_order_that_is_kept_tells_that_another_app_has_the_trainer() -> TestResult {
    let step = workout::Step::new(minutes(5), Target::percent(150.0));
    let workout = Workout::new("one").step(step);
    let workout = RideMode::workout(workout.resolve(Watts(200), &Limits::default())?);
    let climb = RideMode::slope(GradePercent(5.0));
    for (mode, with_gears) in [(workout, false), (climb.clone(), false), (climb, true)] {
        let of = format!("{mode:?}, gears {with_gears}");
        for is_back in [false, true] {
            let config = in_a_bunch(PlayedShelter::default(), with_gears);
            let mut bench = Bench::in_mode(mode.clone(), devices(), Roles::default(), config)?;
            bench.answers = Answers::ByHand;
            bench.command(RideCommand::Start);
            let orders = bench.new_orders();
            let &[light @ Order::Hold(_)] = &orders[..] else {
                return Err(format!("{orders:?}, {of}").into());
            };
            bench.answers_with(light, Reply::Kept);
            assert_eq!(bench.alerts(), [], "nothing was taken from him, {of}");
            if is_back {
                // That it takes the order is the only sign.
                bench.answers = Answers::AtOnce;
                bench.run(15);
                let orders = bench.new_orders();
                assert!(orders.len() > 3, "the load grows: {orders:?}, {of}");
                assert_eq!(bench.alerts(), [], "{of}");
            } else {
                bench.run(1);
                let orders = bench.new_orders();
                let &[again @ Order::Hold(_)] = &orders[..] else {
                    return Err(format!("not told once more: {orders:?}, {of}").into());
                };
                bench.answers_with(again, Reply::Kept);
                bench.run(10);
                // Once more if the gears hear of the cadence meanwhile.
                let orders = bench.new_orders();
                assert!(orders.len() <= 1, "again and again: {orders:?}, {of}");
                assert_eq!(bench.alerts(), [Alert::TrainerTaken], "{of}");
            }
        }
    }
    Ok(())
}

/// He pauses while another app has the trainer. Once it is let go by a step that it accepts it is
/// ours, and there is nothing to tell any more; that nothing was held does not say so.
#[test]
fn a_release_that_the_trainer_accepts_ends_a_take_over() -> TestResult {
    for how in [Some("reset"), None] {
        let mut bench = in_state(RideState::Riding)?;
        bench.run(5);
        bench.answers = Answers::ByHand;
        bench.notice(TRAINER, Notice::ControlLost);
        bench.command(RideCommand::Pause);
        assert_eq!(bench.orders().last(), Some(&Order::Release));
        assert_eq!(bench.alerts(), [Alert::TrainerTaken]);
        bench.answers_with(Order::Release, Reply::Done(how));
        let told: &[Alert] = if how.is_some() {
            &[]
        } else {
            &[Alert::TrainerTaken]
        };
        assert_eq!(bench.alerts(), told, "{how:?}");
    }
    Ok(())
}

/// A pause in a workout, a minute and a half long, in which he turns on lightly: what power matching
/// has learned stays as it was, and the target is asked for as before.
#[test]
fn power_matching_learns_nothing_in_a_pause() -> TestResult {
    let step = workout::Step::new(minutes(20), Target::percent(100.0));
    let workout = Workout::new("one").step(step);
    let mut bench = Bench::with(&workout, devices(), Roles::default(), config())?;
    bench.command(RideCommand::Start);
    let ride = |bench: &mut Bench, seconds: u64| {
        for _ in 0..seconds {
            // The pedals read a tenth less than the trainer.
            let asked = match bench.orders().last() {
                Some(Order::Hold(Load::Power(watts))) => watts.0,
                _ => 150,
            };
            bench.trainer = Some((asked, 88.0));
            bench.pedals = Some((asked - asked / 10, 88.0));
            bench.run(1);
        }
    };
    ride(&mut bench, 400);
    let before = *bench.orders().last().ok_or("no order")?;
    assert!(
        matches!(before, Order::Hold(Load::Power(watts)) if watts.0 > 212),
        "{before:?}"
    );
    bench.command(RideCommand::Pause);
    bench.trainer = Some((40, 60.0));
    bench.pedals = Some((60, 60.0));
    bench.run(90);
    bench.command(RideCommand::Resume);
    ride(&mut bench, 12);
    let after = *bench.orders().last().ok_or("no order")?;
    let watts = |order| match order {
        Order::Hold(Load::Power(watts)) => watts.0,
        _ => 0,
    };
    assert!(
        (watts(after) - watts(before)).abs() <= 3,
        "{before:?} {after:?}"
    );
    Ok(())
}

/// He turns on lightly for a minute and a half in which the gears are not ridden, in a pause or in
/// an easy step of a workout. The same gear on the same road is as hard after it as before.
#[test]
fn the_gears_are_as_hard_after_a_pause_and_an_easy_step() -> TestResult {
    let free = |seconds| workout::Step::new(Duration::from_secs(seconds), Target::FreeRide);
    let easy = workout::Step::new(Duration::from_secs(90), Target::percent(50.0));
    let workout = Workout::new("two free ones");
    let workout = workout.step(free(120)).step(easy).step(free(600));
    for pauses in [true, false] {
        let mut bunch = riding(true, 0.0, 200.0, false, 1.0)?;
        if !pauses {
            let config = in_a_bunch(PlayedShelter::default(), true);
            bunch.bench = Bench::with(&workout, devices(), Roles::default(), config)?;
            (bunch.seen, bunch.last) = (0, None);
            bunch.bench.command(RideCommand::Start);
        }
        bunch.until(119.0);
        bunch.whole = bunch.last;
        if pauses {
            bunch.bench.command(RideCommand::Pause);
            bunch.soft = Some((60.0, 40));
        } else {
            bunch.plant.config.power = 100.0;
        }
        bunch.until(210.0);
        if pauses {
            bunch.bench.command(RideCommand::Resume);
        }
        bunch.soft = None;
        bunch.plant.config.power = 200.0;
        for seconds in [20.0, 40.0, 90.0] {
            bunch.until(210.0 + seconds);
            assert_all_is_there(&bunch, &format!("{seconds} s after, a pause {pauses}"));
        }
    }
    Ok(())
}

/// A free step of a workout is paused after a sprint, on a trainer that never tells its speed and
/// with nothing that tells a cadence. How fast the wheel runs on is reckoned there as in a free
/// ride.
#[test]
fn in_the_pause_of_a_free_step_the_wheel_is_reckoned_on() -> TestResult {
    for tenth in 0..10 {
        let at = 60.0 + f64::from(tenth) / 10.0;
        let free = workout::Step::new(minutes(20), Target::FreeRide);
        let workout = Workout::new("free").step(free);
        let mut bunch = riding(true, 0.0, 200.0, false, 1.0)?;
        let config = in_a_bunch(PlayedShelter::default(), true);
        bunch.bench = Bench::with(&workout, devices(), Roles::default(), config)?;
        (bunch.seen, bunch.last) = (0, None);
        bunch.given.clear();
        (bunch.speedometer, bunch.has_no_cadence) = (Speedometer::Silent, true);
        bunch.bench.command(RideCommand::Start);
        bunch.bench.command(RideCommand::Shift(2));
        bunch.until(at - 8.0);
        bunch.plant.config.power = 800.0;
        bunch.until(at);
        bunch.plant.config.power = 200.0;
        bunch.bench.command(RideCommand::Pause);
        bunch.is_coasting = true;
        bunch.until(at + 10.0);
        bunch.bench.command(RideCommand::Resume);
        bunch.is_coasting = false;
        bunch.until(at + 40.0);
        let (one, _) = bunch.rises_since(at);
        let whole = bunch.last.map_or(0.0, |road| power_at(road, 9.0));
        let back = bunch.roads().into_iter().find(|(given, road)| {
            *given as f64 > (at + 10.0) * 1000.0 && power_at(*road, 9.0) > whole * 0.9
        });
        let back = back.ok_or("no load")?.0 as f64 / 1000.0 - at - 10.0;
        // A wheel that began anew would be taken for a very fast one, and a load for a dear one:
        // it took half a minute. As long as nobody tells it is taken to be as fast as that of the
        // lightest trainer after his sprint, which costs him some ten seconds.
        assert!(
            one < 75.0 && back < 20.0,
            "{one} W, back after {back} s, {at}"
        );
    }
    Ok(())
}
