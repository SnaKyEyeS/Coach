//! What the third independent look found (2026-12-26), at the way out as the second one wrote
//! it: every order of it against the load that the trainer had when it began.

use std::cell::{Cell, RefCell};
use std::time::Duration;

use super::*;
use coach_devices::zwift::trainer::estimated_power;

/// The way out as the trainer and the legs had it.
struct Left {
    run: Run,
    /// The gear and the slope that had reached the trainer when it began.
    gear: f64,
    slope: f64,
    /// The gears that reached it on the way out.
    gears: Vec<f64>,
    /// What the legs gave when it began, the most since then, and at the end, in watts.
    first: f64,
    most: f64,
    last: f64,
    lasted: Duration,
}

/// Runs the script and watches its way out, on which the person pedals on at this cadence.
/// To a deaf trainer nothing of the way out arrives: then `last` is what he had without it.
async fn leave(script: Script, cadence: f64, is_deaf: bool) -> Left {
    let start = tokio::time::Instant::now();
    let begun: Rc<Cell<Option<(usize, Duration)>>> = Rc::default();
    let trainer: Rc<RefCell<Option<SimTransport>>> = Rc::default();
    let mut react = script.react;
    let script = Script {
        react: Box::new({
            let (begun, trainer) = (Rc::clone(&begun), Rc::clone(&trainer));
            move |line, sim, stop| {
                if line == "Leaving." && begun.get().is_none() {
                    begun.set(Some((sim.vendor_writes().len(), start.elapsed())));
                    sim.set_cadence(cadence);
                    if is_deaf {
                        sim.lose_vendor_writes(u32::MAX);
                    }
                    *trainer.borrow_mut() = Some(sim.clone());
                }
                react(line, sim, stop)
            }
        }),
        ..script
    };
    let powers = RefCell::new(Vec::new());
    let watching = async {
        loop {
            if let Some(sim) = &*trainer.borrow() {
                powers.borrow_mut().push(sim.legs().0);
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    };
    let trial = async {
        let run = run(script).await;
        let ended = start.elapsed();
        tokio::time::sleep(Duration::from_secs(15)).await;
        (run, ended)
    };
    let (run, ended) = tokio::select! {
        done = trial => done,
        () = watching => unreachable!(),
    };
    let (writes, at) = begun.get().unwrap();
    let (mut gear, mut slope) = (0.0, 0.0);
    let mut gears = Vec::new();
    for (number, bytes) in run.writes.iter().enumerate() {
        match Command::parse(bytes) {
            Some(Command::Gear { ratio: Some(r), .. }) if number < writes => gear = r.value(),
            Some(Command::Gear { ratio: Some(r), .. }) => gears.push(r.value()),
            Some(Command::Road(road)) if number < writes => slope = road.incline.percent(),
            _ => {}
        }
    }
    let powers = powers.borrow();
    Left {
        run,
        gear,
        slope,
        gears,
        first: powers[0],
        most: powers.iter().copied().fold(0.0, f64::max),
        last: *powers.last().unwrap(),
        lasted: ended - at,
    }
}

/// The same way out, and what he would have had without it.
async fn against_nothing(script: impl Fn() -> Script, cadence: f64) -> (Left, f64) {
    let had = leave(script(), cadence, true).await;
    (leave(script(), cadence, false).await, had.last)
}

/// Does this once, at the first line that holds `text` after one that holds `after`.
fn once(
    after: &'static str,
    text: &'static str,
    mut act: impl FnMut(&SimTransport, &watch::Sender<bool>) + 'static,
) -> React {
    let (mut is_after, mut is_done) = (false, false);
    Box::new(move |line, sim, stop| {
        if is_after && !is_done && line.contains(text) {
            is_done = true;
            act(sim, stop);
        }
        is_after |= line.contains(after);
        agreeable(line)
    })
}

/// With a trainer that reckons with so many times the gear it is told, from the start.
fn with_factor(factor: f64, mut react: React) -> React {
    Box::new(move |line, sim, stop| {
        if line.contains("Step 1:") {
            sim.set_own_gear_factor(factor);
        }
        react(line, sim, stop)
    })
}

fn ctrl_c(_: &SimTransport, stop: &watch::Sender<bool>) {
    stop.send_replace(true);
}

/// Every gear and slope in which a trial can end, as the two lines that lead to it.
const STATES: [(&str, &str); 12] = [
    ("Step 4", " rpm"),
    ("Step 5", "as it is"),
    ("Step 5", EASIER),
    (EASIER, "reads back 2.1"),
    (EASIER, "ratio 2.400"),
    ("ratio 2.400", "reads back 2.4"),
    ("ratio 2.700", "reads back 2.7"),
    (HARDER, "reads back 3.3"),
    ("Step 6b", "reads back 3.3"),
    ("Step 6b", "reads back 3.5"),
    ("Step 8", "a road of +0.50"),
    ("a road of +1.00", " rpm"),
];

// What is right.

#[tokio::test(start_paused = true)]
async fn on_a_trainer_that_obeys_no_order_of_the_way_out_adds_load() {
    type Act = fn(&SimTransport, &watch::Sender<bool>);
    let reasons: [(&str, Act); 6] = [
        ("Ctrl-C", ctrl_c),
        ("the link", |sim, _| sim.drop_link(TRAINER)),
        ("the meter silent", |sim, _| sim.mute(PEDALS, true)),
        ("the meter gone", |sim, _| sim.drop_link(PEDALS)),
        ("the legs", |sim, _| sim.set_cadence(30.0)),
        ("Ctrl-C, two writes lost", |sim, stop| {
            sim.lose_vendor_writes(2);
            stop.send_replace(true);
        }),
    ];
    let mut number = 0;
    for (after, text) in STATES {
        for (reason, act) in reasons {
            number += 1;
            let cadence = if number % 2 == 0 { 60.0 } else { 80.0 };
            let script = Script {
                incline_check: true,
                react: once(after, text, act),
                ..Script::default()
            };
            let left = leave(script, cadence, false).await;
            let when = format!("{after}, {text}, {reason}, {cadence} rpm");
            assert!(
                left.gears.iter().all(|&g| g <= left.gear),
                "{when}: {} then {:?}",
                left.gear,
                left.gears
            );
            let had = estimated_power(left.gear, cadence, 83.0, left.slope);
            assert!(
                left.most <= had.max(left.first) * 1.02 + 3.0,
                "{when}: {had:.0} W, then {:.0}",
                left.most
            );
        }
        // An odd number of reasons in all: the next state has them at the other cadence.
        number += 1;
    }
}

#[tokio::test(start_paused = true)]
async fn a_level_road_after_one_down_brings_no_more_than_neutral_takes() {
    // It comes in one write. 60 rpm: about 33 W, then 85.
    for (factor, least) in [(1.0, 30.0), (10.0, -1.0)] {
        let script = || Script {
            incline_check: true,
            react: Box::new({
                let mut lines = None;
                move |line, sim, stop| {
                    if line.contains("a road of -1.00") {
                        sim.set_own_slope_factor(factor);
                        lines = Some(0);
                    }
                    if let Some(count) = &mut lines {
                        *count += 1;
                        if *count == 7 {
                            stop.send_replace(true);
                        }
                    }
                    agreeable(line)
                }
            }),
            ..Script::default()
        };
        let (left, had) = against_nothing(script, 60.0).await;
        assert!((left.slope + 1.0).abs() < 1e-9, "{}", left.slope);
        assert!(had > least && had < 40.0, "{had}");
        assert!(left.most > 80.0 && left.most < 90.0, "{}", left.most);
    }
}

/// The link comes and goes with every order: each finds none, and waits for it anew.
fn a_link_that_goes_with_every_order(mut react: React) -> React {
    let mut is_leaving = false;
    Box::new(move |line, sim, stop| {
        is_leaving |= line == "Leaving.";
        if is_leaving && line.contains("Writing to") {
            sim.delay_connects(TRAINER, Duration::from_secs(19));
            sim.fail_connects(TRAINER, 2);
            sim.drop_link(TRAINER);
        }
        react(line, sim, stop)
    })
}

#[tokio::test(start_paused = true)]
async fn a_way_out_that_is_cut_short_says_that_the_trainer_was_not_told() {
    let script = Script {
        incline_check: true,
        react: a_link_that_goes_with_every_order(once("a road of +1.00", " rpm", ctrl_c)),
        ..Script::default()
    };
    let left = leave(script, 60.0, false).await;
    assert!(left.lasted <= Duration::from_secs(151), "{:?}", left.lasted);
    let error = left.run.result.unwrap_err();
    assert!(error.starts_with("STOP PEDALLING"), "{error}");
    assert!(error.contains("COULD NOT BE TOLD"), "{error}");
    assert!(error.contains("unplug the trainer"), "{error}");
}

#[tokio::test(start_paused = true)]
async fn legs_that_turn_too_fast_do_not_make_neutral_the_load() {
    // 85 rpm: 213 W, as neutral takes at that cadence. The easiest gear would be a lurch.
    let run = run(Script {
        react: once("Step 4", " rpm", |sim, _| sim.set_cadence(85.0)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("over 200 W"), "{error}");
    assert_eq!(run.ratios().last(), Some(&3.0), "{:?}", run.ratios());
}

#[tokio::test(start_paused = true)]
async fn a_gear_that_was_already_too_much_is_not_the_one_to_go_back_to() {
    // Half as hard again as it is told: 2.1 takes 96 W, 2.4 takes 136 and is too much at once,
    // but the rule asks for three seconds and speaks in 2.7.
    let run = run(Script {
        react: at(EASIER, |sim| sim.set_own_gear_factor(1.5)),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("more than half above"), "{error}");
    let ratios = run.ratios();
    assert!(ratios.contains(&2.7), "{ratios:?}");
    assert_eq!(ratios.last(), Some(&2.1), "{ratios:?}");
}

// What is not.

#[tokio::test(start_paused = true)]
#[ignore = "open: a trainer that follows from the second ratio on is woken by the way out's own"]
async fn the_way_out_does_not_wake_a_trainer_that_had_not_followed_yet() {
    let mut rises = Vec::new();
    for factor in [1.0, 1.5, 2.0] {
        for cadence in [60.0, 80.0] {
            for is_heard in [true, false] {
                let script = || Script {
                    behaviour: Some(OwnGears::ObeysFromTheSecond),
                    react: with_factor(
                        factor,
                        once("Step 4", "Step 5", move |sim, stop| {
                            sim.mute(PEDALS, !is_heard);
                            stop.send_replace(true);
                        }),
                    ),
                    ..Script::default()
                };
                let (left, had) = against_nothing(script, cadence).await;
                rises.push((factor, had, left.most, left.last));
            }
        }
    }
    assert!(
        rises.iter().all(|(_, had, most, _)| *most <= 1.05 * had),
        "{rises:.0?}"
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: the gear before was measured while the trainer did not follow yet"]
async fn the_gear_before_is_not_told_to_a_trainer_that_ignored_it() {
    let mut rises = Vec::new();
    for cadence in [60.0, 80.0] {
        let script = || Script {
            behaviour: Some(OwnGears::ObeysFromTheSecond),
            react: with_factor(2.0, Box::new(|line, _, _| agreeable(line))),
            ..Script::default()
        };
        let (left, had) = against_nothing(script, cadence).await;
        assert!(left.run.result.is_err());
        rises.push((cadence, had, left.most, left.last));
    }
    assert!(
        rises.iter().all(|(_, had, most, _)| *most <= 1.05 * had),
        "{rises:.0?}"
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: the gear that stopped the legs is kept on the way out"]
async fn a_gear_that_stops_the_legs_is_not_the_one_that_is_left() {
    // It takes 0.7 for harder: 66 W at 38 rpm, where neutral takes 29.
    let run = run(Script {
        behaviour: Some(OwnGears::Inverts),
        react: at(EASIER, |sim| sim.set_cadence(38.0)),
        ..Script::default()
    })
    .await;
    // The cadence is judged once the gear is there.
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("the cadence fell"), "{error}");
    assert_eq!(run.ratios().last(), Some(&3.0), "{:#?}", run.ratios());
}

#[tokio::test(start_paused = true)]
#[ignore = "open: q or Ctrl-C because of the load leaves the load, before and after step 4"]
async fn who_leaves_because_it_is_heavy_is_not_left_with_it() {
    // Neutral as 4.05 of which nothing is known yet: 190 W at 60 rpm, no rule for a minute.
    let neutral = || Script {
        react: with_factor(1.35, once("\nStep 4", "    1", ctrl_c)),
        ..Script::default()
    };
    // And an easier gear that is a harder one, at 50 rpm for two seconds.
    let easier = || Script {
        behaviour: Some(OwnGears::Inverts),
        react: Box::new({
            let mut stop_at = once(EASIER, " rpm", ctrl_c);
            move |line, sim, stop| {
                if line.contains(EASIER) {
                    sim.set_cadence(52.0);
                }
                stop_at(line, sim, stop)
            }
        }),
        ..Script::default()
    };
    let mut left = Vec::new();
    for (cadence, script) in [(60.0, &neutral as &dyn Fn() -> Script), (52.0, &easier)] {
        let (out, had) = against_nothing(script, cadence).await;
        let error = out.run.result.as_ref().unwrap_err();
        assert!(error.contains("you asked for it"), "{error}");
        left.push((had, out.last));
    }
    assert!(
        left.iter().all(|(had, last)| *last < 0.7 * had),
        "{left:.0?}"
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: a gear that did not arrive is told on the way out, untried"]
async fn a_gear_that_is_known_not_to_have_arrived_is_not_told_on_the_way_out() {
    // The trainer reads neutral back, and takes 0.7 for harder: 85 W, then 217.
    let mut rises = Vec::new();
    for cadence in [60.0, 80.0] {
        let script = || Script {
            behaviour: Some(OwnGears::Inverts),
            react: at(EASIER, |sim| sim.lose_vendor_writes(1)),
            ..Script::default()
        };
        let (left, had) = against_nothing(script, cadence).await;
        assert!((left.gear - 3.0).abs() < 1e-9);
        rises.push((cadence, had, left.most, left.last));
    }
    assert!(
        rises.iter().all(|(_, had, most, _)| *most <= 1.05 * had),
        "{rises:.0?}"
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: a gear told twice counts as the one before itself"]
async fn a_gear_that_was_told_twice_is_not_the_one_before_it() {
    // It brakes for more than it is told once neutral was measured. Neutral is lost at the end
    // of the climb and told again; then it is too much.
    let run = run(Script {
        react: Box::new({
            let mut lose = once("ratio 2.700", "ratio 3.000", |sim, _| {
                sim.lose_vendor_writes(1);
            });
            move |line, sim, stop| {
                if line.contains(EASIER) {
                    sim.set_own_gear_factor(1.3);
                }
                lose(line, sim, stop)
            }
        }),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("more than half above"), "{error}");
    assert!(
        run.ratios().last().is_some_and(|&gear| gear < 3.0),
        "{:?}",
        run.ratios()
    );
}

/// The slopes that reached the trainer.
fn slopes(run: &Run) -> Vec<f64> {
    let slope = |bytes: &Vec<u8>| match Command::parse(bytes) {
        Some(Command::Road(road)) => Some(road.incline.percent()),
        _ => None,
    };
    run.writes.iter().filter_map(slope).collect()
}

#[tokio::test(start_paused = true)]
#[ignore = "open: the slope goes on rising while nothing is heard"]
async fn no_piece_of_a_slope_is_written_while_the_power_is_not_heard() {
    // A scale ten times off: 600 W at +1 %, which no rule can see.
    let most = Rc::new(Cell::new(0.0_f64));
    let run = run(Script {
        incline_check: true,
        react: Box::new({
            let most = Rc::clone(&most);
            move |line, sim, _| {
                if line.contains("a road of +0.25") {
                    sim.set_own_slope_factor(10.0);
                    sim.mute(PEDALS, true);
                }
                most.set(most.get().max(sim.legs().0));
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    assert!(run.result.is_err());
    let steepest = slopes(&run).into_iter().fold(0.0, f64::max);
    assert!(steepest <= 0.25, "+{steepest} %, {:.0} W", most.get());
}

#[tokio::test(start_paused = true)]
#[ignore = "open: a slope down comes in one write, and nobody knows its sign"]
async fn a_slope_down_comes_in_pieces_as_well() {
    let run = run(Script {
        incline_check: true,
        ..Script::default()
    })
    .await;
    assert_eq!(run.result, Ok(()));
    let slopes = slopes(&run);
    let largest = slopes
        .windows(2)
        .map(|pair| (pair[1] - pair[0]).abs())
        .fold(0.0, f64::max);
    assert!(largest <= 0.25 + 1e-9, "{slopes:?}");
}

#[tokio::test(start_paused = true)]
#[ignore = "open: a level road that was lost on the way out is said to have been told"]
async fn a_level_road_that_is_lost_on_the_way_out_is_told_again() {
    let left = leave(
        Script {
            incline_check: true,
            react: once("a road of +1.00", " rpm", |sim, stop| {
                // The gear and the road.
                sim.lose_vendor_writes(2);
                stop.send_replace(true);
            }),
            ..Script::default()
        },
        60.0,
        false,
    )
    .await;
    let error = left.run.result.as_ref().unwrap_err();
    assert!(
        slopes(&left.run).last() == Some(&0.0) || error.contains("COULD NOT BE TOLD"),
        "{:.0} W: {error}",
        left.last
    );
}

#[tokio::test(start_paused = true)]
#[ignore = "open: before any gear was told it says that the gear ratio 0.00 was left"]
async fn before_any_gear_was_told_none_is_said_to_be_left() {
    let mut prompts = 0;
    let run = run(Script {
        react: Box::new(move |line, _, _| {
            line.contains("Enter").then(|| {
                prompts += 1;
                if prompts == 1 { "" } else { "q" }
            })
        }),
        ..Script::default()
    })
    .await;
    assert!(!run.says("the gear ratio 0.00"), "{:#?}", run.shown.last());
}

#[tokio::test(start_paused = true)]
#[ignore = "open: the way out of step 10 has no limit of its own"]
async fn the_way_out_at_the_end_of_the_trial_is_bounded_too() {
    let start = tokio::time::Instant::now();
    let times: Rc<RefCell<Vec<Duration>>> = Rc::default();
    let run = run(Script {
        react: a_link_that_goes_with_every_order(Box::new({
            let times = Rc::clone(&times);
            move |line, _, _| {
                if line == "Leaving." || line.starts_with("STOP PEDALLING, then pull") {
                    times.borrow_mut().push(start.elapsed());
                }
                agreeable(line)
            }
        })),
        ..Script::default()
    })
    .await;
    assert!(run.result.is_err());
    // From the first word of it to the first word after it failed.
    let times = times.borrow();
    let took = times[1] - times[0];
    assert!(took <= Duration::from_secs(151), "{took:?}");
}
