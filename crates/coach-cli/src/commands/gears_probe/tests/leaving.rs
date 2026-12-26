//! The way out: what the trainer is left with, and what the person is told.

use std::cell::Cell;

use futures::FutureExt;

use super::super::trial::WAY_OUT;
use super::*;

const PLUG: &str = "Stop pedalling, then pull the trainer's plug.";

/// Ctrl-C while he pedals in the harder gear, and this as it begins to leave.
fn leaving_the_harder_gear(mut act: impl FnMut(&SimTransport) + 'static) -> React {
    let mut stop_at = pedalling(HARDER, 8, |_, stop| {
        stop.send_replace(true);
    });
    Box::new(move |line, sim, stop| {
        if line.contains("Leaving: ") {
            act(sim);
        }
        stop_at(line, sim, stop)
    })
}

#[tokio::test(start_paused = true)]
async fn the_gear_is_told_before_the_release_and_both_at_rest() {
    let run = run(Script {
        react: leaving_the_harder_gear(|_| {}),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("you asked for it"), "{error}");
    assert!(error.contains("has the gear ratio 3.00 stored"), "{error}");
    assert!(error.contains("Switch it off and on"), "{error}");
    let written = run.sim.written(TRAINER);
    let last = |is_vendors| written.iter().rposition(|w| w.is_vendors == is_vendors);
    assert!(last(true) < last(false));
    run.assert_left();
}

#[tokio::test(start_paused = true)]
async fn a_gear_that_is_lost_on_the_way_out_is_told_again_and_at_last_said() {
    for (lost, is_told) in [(1, true), (u32::MAX, false)] {
        let run = run(Script {
            react: leaving_the_harder_gear(move |sim| sim.lose_vendor_writes(lost)),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(run.says("the gear was NOT read back"));
        assert_eq!(!error.contains("COULD NOT BE TOLD"), is_told, "{error}");
        assert_eq!(error.ends_with(PLUG), !is_told, "{error}");
        // The usual release does not wait for the maker's service.
        assert_eq!(run.control.last().unwrap(), &[0x11, 0, 0, 0, 0, 0, 0]);
    }
}

#[tokio::test(start_paused = true)]
async fn who_does_not_stop_is_written_nothing_and_told_to_pull_the_plug() {
    for legs in [Legs::AsTold, Legs::NeverStop] {
        let run = run(Script {
            legs,
            react: pedalling("Step 4", 20, |_, stop| {
                stop.send_replace(true);
            }),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        let is_told = legs == Legs::AsTold;
        assert_eq!(run.control.is_empty(), !is_told);
        assert_eq!(error.ends_with(PLUG), !is_told, "{error}");
        assert_eq!(run.says("NOTHING is written"), !is_told);
    }
}

/// Neutral is no way out where it was too much; the easiest gear that was right is.
#[tokio::test(start_paused = true)]
async fn only_a_gear_that_was_found_right_is_left() {
    // From the start: over 200 W, too much for half a minute, too heavy to turn.
    for (factor, rpm) in [(2.0, 60.0), (1.35, 60.0), (2.0, 36.0)] {
        let run = run(Script {
            react: Box::new(move |line, sim, _| {
                if line.contains("Step 1:") {
                    sim.set_own_gear_factor(factor);
                }
                if line.starts_with(PEDAL) {
                    sim.set_cadence(rpm);
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains("no gear was found right"), "{error}");
        assert!(error.contains("Pull its plug"), "{error}");
        // It keeps what it had: nothing that nobody pedalled is told.
        assert_eq!(run.ratios(), [2.85, 3.0], "{factor} {rpm}");
        assert_eq!(run.control.last().unwrap(), &[0x11, 0, 0, 0, 0, 0, 0]);
    }
    // From the second time at neutral on: 0.7 of it was right.
    let mut is_easier = false;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            is_easier |= line.contains(EASIER);
            if is_easier && line.contains("the gear ratio 3.000") {
                sim.set_own_gear_factor(1.35);
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    let error = run.result.clone().unwrap_err();
    assert!(error.contains("more than half above"), "{error}");
    assert_eq!(run.ratios().last(), Some(&2.1));
}

#[tokio::test(start_paused = true)]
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
    assert_eq!(run.result, Ok(()));
    assert!(run.says("The trainer was told no gear and is released"));
    assert!(!run.says("ratio 0.00"));
}

#[tokio::test(start_paused = true)]
async fn a_q_leaves_at_once_and_so_does_one_typed_in_haste() {
    for typed in ["q", "qq", "quit", "q q"] {
        let run = run(Script {
            react: Box::new({
                let is_typed = Rc::new(Cell::new(false));
                let mut watch = pedalling(HARDER, 8, {
                    let is_typed = Rc::clone(&is_typed);
                    move |_, _| is_typed.set(true)
                });
                move |line, sim, stop| {
                    let answer = watch(line, sim, stop);
                    if is_typed.replace(false) {
                        return Some(typed);
                    }
                    answer
                }
            }),
            ..Script::default()
        })
        .await;
        assert_eq!(run.result, Ok(()), "{typed}");
        assert!(run.says("Left at your word"), "{typed}");
        let samples = run.entries("sample");
        let last = samples
            .iter()
            .rfind(|e| e["power"] != 0.0 && e["device"] == "power-meter");
        let stopped = run.entries("stop")[0]["t_ms"].as_u64().unwrap();
        assert!(last.unwrap()["t_ms"].as_u64().unwrap() <= stopped + 1_000);
        run.assert_left();
    }
}

#[tokio::test(start_paused = true)]
async fn a_link_that_is_gone_is_said_at_once_with_what_to_do() {
    let started = tokio::time::Instant::now();
    let lost: Rc<Cell<Option<Duration>>> = Rc::default();
    let said: Rc<Cell<Option<Duration>>> = Rc::default();
    let run = run(Script {
        react: Box::new({
            let (lost, said) = (Rc::clone(&lost), Rc::clone(&said));
            let mut lose = pedalling(HARDER, 8, {
                let lost = Rc::clone(&lost);
                move |sim, _| {
                    lost.set(Some(started.elapsed()));
                    // It does not come back: out of reach, or taken by another app.
                    sim.delay_connects(TRAINER, Duration::from_secs(60));
                    sim.drop_link(TRAINER);
                }
            });
            move |line, sim, stop| {
                if lost.get().is_some() && said.get().is_none() && line.contains("plug") {
                    said.set(Some(started.elapsed()));
                }
                lose(line, sim, stop)
            }
        }),
        ..Script::default()
    })
    .await;
    let error = run.result.unwrap_err();
    assert!(error.ends_with(PLUG), "{error}");
    let after = said.get().unwrap() - lost.get().unwrap();
    assert!(after < Duration::from_secs(3), "after {after:?}");
}

/// The link comes and goes with every order, also at the regular end.
#[tokio::test(start_paused = true)]
async fn the_way_out_is_bounded_wherever_it_begins() {
    for step in ["Step 5", "Step 8"] {
        let started = tokio::time::Instant::now();
        let begun = Rc::new(Cell::new(None));
        let run = run(Script {
            react: Box::new({
                let begun = Rc::clone(&begun);
                let mut is_step = false;
                move |line, sim, stop| {
                    is_step |= line.contains(step);
                    if is_step && line.starts_with(PEDAL) {
                        stop.send_replace(true);
                    }
                    if line.contains("Leaving: ") {
                        assert_eq!(begun.replace(Some(started.elapsed())), None);
                    }
                    if begun.get().is_some() && line.contains("riting to the trainer: the") {
                        sim.delay_connects(TRAINER, Duration::from_secs(19));
                        sim.fail_connects(TRAINER, 2);
                        sim.silence_control(TRAINER, true);
                        sim.drop_link(TRAINER);
                    }
                    agreeable(line)
                }
            }),
            ..Script::default()
        })
        .await;
        let error = run.result.unwrap_err();
        assert!(error.ends_with(PLUG), "{error}");
        let took = started.elapsed() - begun.get().unwrap();
        assert!(took <= WAY_OUT + Duration::from_secs(1), "{step}: {took:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_defect_in_the_program_at_any_moment_leaves_as_every_stop_does() {
    for number in (1..=120).step_by(7) {
        let mut lines = 0;
        let run = run(Script {
            react: Box::new(move |line, _, _| {
                lines += 1;
                assert_ne!(lines, number, "asked for by a test");
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains("a defect in the program"), "{error}");
        let release = vec![0x11, 0, 0, 0, 0, 0, 0];
        // As he starts it is not known whether he does.
        let is_left = run.control.last() == Some(&release) || error.ends_with(PLUG);
        assert!(run.writes.is_empty() || is_left, "{error}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_defect_on_the_way_out_still_says_to_pull_the_plug() {
    let mut is_done = false;
    let script = Script {
        react: leaving_the_harder_gear(move |_| {
            assert!(std::mem::replace(&mut is_done, true), "asked for by a test");
        }),
        ..Script::default()
    };
    let ended = std::panic::AssertUnwindSafe(run(script))
        .catch_unwind()
        .await;
    let run = ended.unwrap_or_else(|_| panic!("the program ended with the harder gear set"));
    assert!(run.result.clone().unwrap_err().contains("plug"));
    // And it was tried once more.
    run.assert_left();
}
