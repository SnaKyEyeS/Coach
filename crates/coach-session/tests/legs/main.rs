//! **The load never comes all at once**, whatever happens: the promise of the resistance, checked
//! through every layer that has a part in it. [`scene`] says what can happen, [`stage`] plays it
//! through the real session, control and simulated trainer, [`judge`] looks at every load that the
//! trainer was given, by a reckoning of its own, and [`climbs`] measures how a climb comes.
//!
//! What is asserted, and why just that, is at [`Limits`]. What is known to be open is at
//! [`limits`], with its figure: whoever cures it lowers the figure, and nobody can make it worse
//! unseen.
//!
//! ```text
//! cargo test -p coach-session --test legs                          # every pair of events once
//! cargo test -p coach-session --test legs -- --ignored --nocapture # ten times, and 200 long rides
//! LEGS_TABLE=1 ... -- --nocapture                                  # the worst of every cell
//! LEGS_SCENE=1234 ... every_event_after -- --nocapture             # one scene, step by step
//! LEGS_RIDE=12 LEGS_AT=466 ... long_rides -- --nocapture           # a long ride, at that second
//! ```
//!
//! A new event is one line in [`scene::events`], a new trainer one in [`scene::TRAINERS`].
//!
//! Everything here is simulated. The trainer is `RoadPlant`: one gear, a flywheel, a brake with a lag
//! that makes the road it is told. No real trainer has been through this.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod climbs;
mod judge;
mod scene;
mod stage;

use std::collections::BTreeMap;
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Instant;

use judge::{Verdict, judge};
use scene::{Do, Event, Kind, RIDERS, Rider, Scene, TRAINERS, Tells, long_rides, scenes};

/// So many scenes are played side by side.
const THREADS: usize = 6;
/// The seed of the scenes that always run. Those that run on request go on from it.
const SEED: u64 = 1;

/// What a scene may come to.
#[derive(Debug, Clone, Copy)]
struct Limits {
    /// Watts over 60 at once and 60 more a second, at the speed of the wheel that could be known.
    /// None would be right; so much is left of a first cadence, a reading that is a second old and a
    /// wheel that speeds up meanwhile, and nobody tells it from nothing.
    over: f64,
    /// Watts that an order takes more than the road does in that gear at that moment, and a tenth.
    beyond: f64,
    /// Share of the load that has to be there in the end.
    back: f64,
}

/// Requests for control within any five seconds while another app has the trainer: the control's
/// pace is one in five seconds.
const ASKED: f64 = 2.0;
/// He is told that another app has the trainer after two seconds of missing a load, and at the next
/// decision. When the other app takes it back again and again that may begin anew. (Never that it does
/// not respond: not for a moment.)
const NO_WORDS_FOR: f64 = 5.0;

/// For most scenes there is one limit. The others are what is **known to be open**, each with the
/// worst that has been found.
fn limits(scene: &Scene) -> Limits {
    let usual = Limits {
        over: 45.0,
        beyond: 20.0,
        back: 0.85,
    };
    let has = |what: fn(&Do) -> bool| {
        let chained = scene.chain.iter().map(|(_, event)| event);
        let mut events = chained.chain([&scene.first, &scene.second]);
        events.any(|event| event.timeline.iter().any(|(_, one)| what(one)))
    };
    let usual = if has(|what| *what == Do::Take { says: false }) {
        // Nobody says that the trainer was taken, and as long as the road asks for nothing new it is
        // not told anything, and does not refuse it. So the load may be gone for good, and nobody
        // knows. And if the next orders are not answered either, what is put back after that is what
        // was wanted: all of it.
        let is_unanswered = has(|what| matches!(what, Do::Ignore(_)));
        Limits {
            back: 0.0,
            over: if is_unanswered { 2000.0 } else { usual.over },
            ..usual
        }
    } else {
        usual
    };
    let (tells, flywheel) = (scene.trainer.tells, scene.trainer.flywheel);
    let is_real = matches!(scene.kind, Kind::Real | Kind::RaceReal);
    match tells {
        // It brakes for its true speed and tells a lower one that could be true. That is found out
        // after some twenty seconds of riding, and until then a sensor that tells a first cadence too
        // low can agree with it. No such trainer is known.
        Tells::Times(_) => Limits {
            over: usual.over.max(360.0),
            beyond: 120.0,
            ..usual
        },
        // It tells 2 m/s from the first second on, before anything else is known.
        Tells::Two => Limits {
            over: usual.over.max(320.0),
            beyond: 120.0,
            ..usual
        },
        // With real gears no cadence tells how fast the wheel is. A very light flywheel is taken for
        // no lighter than one of 5 kg, and a rider for one who gives what he gave last.
        Tells::Nothing | Tells::Zero => Limits {
            over: usual.over.max(if is_real { 200.0 } else { 110.0 }),
            beyond: 160.0,
            ..usual
        },
        // The trim takes 62 kg for granted: legs that slow down a heavier flywheel read as a trainer
        // that is too light, and the other way round.
        Tells::Its if flywheel > 100.0 => Limits {
            beyond: 100.0,
            back: usual.back.min(0.65),
            ..usual
        },
        Tells::Its if flywheel < 15.0 => Limits {
            beyond: 50.0,
            ..usual
        },
        Tells::Its => usual,
    }
}

fn play(scene: &Scene) -> stage::Seen {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .start_paused(true)
        .build()
        .unwrap();
    let seen = runtime.block_on(stage::play(scene));
    seen.unwrap_or_else(|error| panic!("{scene}: {error}"))
}

/// Plays them all, and what came of each, in their order.
fn play_all(scenes: &[Scene]) -> Vec<Verdict> {
    let next = AtomicUsize::new(0);
    let verdicts = Mutex::new(vec![Verdict::default(); scenes.len()]);
    std::thread::scope(|scope| {
        for _ in 0..THREADS {
            scope.spawn(|| {
                loop {
                    let index = next.fetch_add(1, Ordering::Relaxed);
                    let Some(scene) = scenes.get(index) else {
                        break;
                    };
                    let verdict = judge(scene, &play(scene));
                    verdicts.lock().unwrap()[index] = verdict;
                }
            });
        }
    });
    verdicts.into_inner().unwrap()
}

/// What of the limits it breaks.
fn broken(scene: &Scene, verdict: &Verdict) -> Vec<String> {
    let limits = limits(scene);
    let mut broken = Vec::new();
    let mut check = |is_kept: bool, what: String| {
        if !is_kept {
            broken.push(what);
        }
    };
    let Verdict {
        over,
        beyond,
        back,
        asked,
        wrong_words,
        no_words,
        ..
    } = *verdict;
    check(
        over.much <= limits.over,
        format!("{:.0} W too many at once at {:.2} s", over.much, over.at),
    );
    check(
        beyond.much <= limits.beyond,
        format!(
            "{:.0} W more than the road at {:.2} s",
            beyond.much, beyond.at
        ),
    );
    check(
        back >= limits.back || verdict.is_growing,
        format!("{back:.2} of the load in the end"),
    );
    check(
        asked.much <= ASKED,
        format!("asked {} times within five seconds", asked.much),
    );
    check(
        wrong_words < 0.1,
        format!("\"does not respond\" for {wrong_words:.1} s while it is taken"),
    );
    check(
        no_words <= NO_WORDS_FOR,
        format!("not told for {no_words:.1} s that it is taken"),
    );
    broken
}

fn check(scenes: &[Scene]) {
    let begun = Instant::now();
    let verdicts = play_all(scenes);
    let seconds = begun.elapsed().as_secs_f64();
    println!("{} scenes in {seconds:.1} s", scenes.len());
    if std::env::var_os("LEGS_TABLE").is_some() {
        show(scenes, &verdicts);
    }
    let all = scenes.iter().zip(&verdicts).enumerate();
    let bad: Vec<String> = all
        .filter_map(|(number, (scene, verdict))| {
            let broken = broken(scene, verdict);
            (!broken.is_empty()).then(|| format!("#{number} {scene}: {}", broken.join("; ")))
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{} scenes break the promise:\n{}",
        bad.len(),
        bad.join("\n")
    );
}

/// One scene by its number, if that is asked for.
fn is_shown(scenes: &[Scene], variable: &str) -> bool {
    let Ok(number) = std::env::var(variable) else {
        return false;
    };
    let scene = &scenes[number.parse::<usize>().unwrap()];
    let seen = play(scene);
    let verdict = judge(scene, &seen);
    let at = std::env::var("LEGS_AT").map_or(verdict.over.at, |at| at.parse().unwrap());
    let table = judge::table(&seen, at - 8.0, at + 4.0);
    println!("{scene}\n{verdict:.1?}\n{table}");
    true
}

fn how_often(or: usize) -> usize {
    std::env::var("LEGS_TIMES").map_or(or, |times| times.parse().unwrap())
}

/// Every event followed by every other one, once, each time by another rider on another road and
/// trainer.
#[test]
fn every_event_after_every_other() {
    let scenes = scenes(how_often(1), SEED);
    if !is_shown(&scenes, "LEGS_SCENE") {
        check(&scenes);
    }
}

/// The same ten times over.
#[test]
#[ignore = "takes five minutes"]
fn every_event_after_every_other_ten_times() {
    let scenes = scenes(how_often(10), SEED + 1);
    if !is_shown(&scenes, "LEGS_SCENE") {
        check(&scenes);
    }
}

/// A quarter of an hour over hills, with something happening every few seconds.
#[test]
fn long_rides_over_hills() {
    let scenes = long_rides(24);
    if !is_shown(&scenes, "LEGS_RIDE") {
        check(&scenes);
    }
}

/// Fifty hours of it.
#[test]
#[ignore = "takes half a minute"]
fn many_long_rides_over_hills() {
    let scenes = long_rides(200);
    if !is_shown(&scenes, "LEGS_RIDE") {
        check(&scenes);
    }
}

// ---- What has been found before --------------------------------------------------------------

fn event(name: &str) -> Event {
    let found = scene::events().into_iter().find(|event| event.name == name);
    found.unwrap_or_else(|| panic!("no event {name}"))
}

fn rider(watts: f64, stays: Option<i8>) -> Rider {
    Rider {
        name: "",
        watts,
        stays,
    }
}

/// Every moment of a second in steps of a tenth: the worst of them.
fn worst(scene: &Scene) -> Verdict {
    let moments: Vec<Scene> = (0..10)
        .map(|tenth| Scene {
            phase: 0.05 + 0.1 * f64::from(tenth),
            ..scene.clone()
        })
        .collect();
    let verdicts = play_all(&moments).into_iter();
    verdicts
        .max_by(|a, b| a.over.much.total_cmp(&b.over.much))
        .unwrap()
}

/// The holes that reviewers have found by hand, by their own figures: in watts, the largest single
/// order as they told it or as it was on `f94613c`, where they could still be had.
#[test]
fn the_holes_that_were_known() {
    let quiet = |kind, road| Scene::quiet(kind, road);
    let nothing = TRAINERS[6];
    assert_eq!((nothing.tells, nothing.flywheel), (Tells::Nothing, 62.0));
    let mut table = BTreeMap::new();
    let mut hole = |name: &'static str, most: f64, scene: Scene| {
        let verdict = worst(&scene);
        // A very light flywheel gains so much speed between two readings that an order of 60 W is more
        // by the time it is there.
        let most = if scene.trainer.flywheel < 30.0 {
            2.0 * most
        } else {
            most
        };
        let most_yet = table.entry(name).or_insert(0.0_f64);
        *most_yet = most_yet.max(verdict.one.much);
        assert!(
            verdict.one.much < most && verdict.over.much < 15.0,
            "{name}: {:.0} W in one order, {:.0} too many, at {:.2} s",
            verdict.one.much,
            verdict.over.much,
            verdict.over.at
        );
    };
    // A dropped link at the wrong moment: everything silent just after a descent has ended, and he
    // pedals. 577 to 701 W as it was found, 705 W here on `f94613c`; 742 W if his legs rest or hardly
    // push in the silence.
    for (name, silent) in [
        ("silent as a descent ends", "all silent 3.5 s"),
        ("silent as a descent ends", "all silent 5 s"),
        ("silent as a descent ends", "all silent 9 s"),
        (
            "silent and soft as a descent ends",
            "soft and all silent, 5 s",
        ),
    ] {
        for (road, gears) in [((-6.0, 0.0), 20), ((-10.0, -2.0), 20), ((-10.0, -2.0), 4)] {
            for after in [0.0, 0.5, 1.5, 3.0] {
                for trainer in &TRAINERS[..5] {
                    hole(
                        name,
                        100.0,
                        Scene {
                            rider: rider(230.0, Some(gears)),
                            trainer: *trainer,
                            first: event(silent),
                            after_the_road: after,
                            ..quiet(Kind::Virtual, road)
                        },
                    );
                }
            }
        }
    }
    // He rests on a climb in a hard gear while its load is still growing: told with more slope and
    // less wind, the same load was more by as much as the wheel was slower. 212 to 269 W in whole
    // hilly races.
    for (gears, name) in [(4, "rests 4 s"), (20, "rests 9 s: it pauses by itself")] {
        for trainer in &TRAINERS[..5] {
            hole(
                "rests on a climb in a hard gear",
                100.0,
                Scene {
                    rider: rider(300.0, Some(gears)),
                    trainer: *trainer,
                    first: event(name),
                    after_the_road: 5.0,
                    ..quiet(Kind::Virtual, (0.0, 9.0))
                },
            );
        }
    }
    // No speed is ever told, a hard gear on the flat, and a first cadence that counts the stop: 403 W
    // at 50 rpm, where it was 101 at 49. On a trainer that is light and dumb that is every start.
    for name in [4, 20, 45, 49, 50, 65].map(|rpm| format!("first cadence {rpm} rpm")) {
        for trainer in &TRAINERS[6..10] {
            hole(
                "the cliff at 50 rpm",
                80.0,
                Scene {
                    rider: rider(220.0, Some(6)),
                    trainer: *trainer,
                    first: event(&name),
                    ..quiet(Kind::Virtual, (0.0, 0.0))
                },
            );
        }
    }
    // The control puts back a light load and the ride adds its next step 0.1 s later: 105 and 121 W
    // together, and 104 W in the first order with real gears after a refusal.
    for kind in [Kind::Virtual, Kind::Real, Kind::Erg] {
        for (name, what) in [
            ("taken for 12 s", "taken 12 s"),
            ("refused, then taken", "refused, then taken 1 s"),
            ("taken without a word", "taken 12 s without a word"),
            ("taken, and the link drops", "taken, and the link drops"),
        ] {
            hole(
                name,
                80.0,
                Scene {
                    first: event(what),
                    second: event("one gear up"),
                    apart: 1.0,
                    ..quiet(kind, (6.0, 6.0))
                },
            );
        }
    }
    // What the hill itself may bring in one order at 72 km/h; what counts is what is too many.
    const BY_THE_ROAD: f64 = 330.0;
    // Real gears, and the foot of the climb comes while the link is down, or while a slow trainer has
    // not answered to the first load after a pause: he has not ridden into it. 327 and 197 W.
    for after in [0.0, 0.5] {
        hole(
            "a climb begins while the link is down",
            BY_THE_ROAD,
            Scene {
                first: event("link lost 0.5 s"),
                after_the_road: after,
                ..quiet(Kind::RaceReal, (0.0, 6.0))
            },
        );
    }
    for after in [-3.0, -1.0] {
        hole(
            "a climb begins as a slow trainer is resumed",
            BY_THE_ROAD,
            Scene {
                first: event("answers after 1.5 s, for 12 s"),
                second: event("pause 3 s, rests"),
                after_the_road: after,
                ..quiet(Kind::RaceReal, (0.0, 6.0))
            },
        );
    }
    // He pushes on against nothing for 15 s: 201 W at 550 W.
    let pushes_on = Event {
        name: "taken for 15 s while he pushes on",
        timeline: vec![(0.0, Do::Take { says: true }), (15.0, Do::LetGo)],
    };
    for trainer in &TRAINERS[..6] {
        hole(
            "taken for 15 s while he pushes on",
            80.0,
            Scene {
                rider: RIDERS[2],
                trainer: *trainer,
                first: pushes_on.clone(),
                ..quiet(Kind::Virtual, (0.0, 0.0))
            },
        );
    }
    println!("{table:.0?}");
}

/// What stays: with real gears a hill keeps the road's own pace of 2 % a second for legs that drive
/// the wheel, and that is 200 W and more at speed. On and off every one and a half seconds is no
/// rest, and a meter that says nothing while they turn softly tells nobody. The trainer is one of
/// 62 kg; on a lighter one 2 % a second is harsher than a road.
#[test]
fn a_hill_at_the_roads_own_pace_is_no_blow() {
    for name in ["soft every 1.5 s", "pedals silent 3.5 s", "nothing"] {
        let verdict = worst(&Scene {
            first: event(name),
            ..Scene::quiet(Kind::Real, (-6.0, 0.0))
        });
        assert!(verdict.one.much < 330.0, "{name}: {:?}", verdict.one);
        assert!(verdict.over.much < 15.0, "{name}: {:?}", verdict.over);
    }
}

/// The yardstick for how late a climb comes with virtual gears, which is not cured here, and the
/// measure of the hills on lighter flywheels.
#[test]
fn climbs_against_the_road() {
    let table = std::env::var_os("LEGS_TABLE").is_some();
    let stays = |watts| rider(watts, Some(0));
    for kind in [Kind::Virtual, Kind::Real] {
        for trainer in &TRAINERS[..10] {
            for (road, watts) in [
                ((0.0, 3.0), 150.0),
                ((0.0, 6.0), 250.0),
                ((-3.0, 3.0), 180.0),
                ((-6.0, 6.0), 250.0),
                ((4.0, 10.0), 250.0),
            ] {
                let scene = climbs::into(road, stays(watts), *trainer, kind);
                let climb = climbs::look(&scene, &play(&scene)).unwrap();
                if table {
                    println!(
                        "{kind:?}, {:<20} {:>3} to {:>2} %, {watts} W: {climb}",
                        trainer.name, road.0, road.1
                    );
                }
                let of = format!("{kind:?}, {}, {road:?} %: {climb}", trainer.name);
                // The road is no slower than twenty metres of it. With real gears it is there within
                // seconds; with virtual ones half of the largest takes half a minute, as it did.
                let half = climb.half.unwrap_or(f64::INFINITY);
                let most = if kind == Kind::Real { 5.0 } else { 45.0 };
                assert!(half < most, "{of}");
                // What the masses make of it: 80 of the road by those of the flywheel. A lighter one
                // than 62 kg is harsher with real gears than any road (finding 21), and one lighter
                // than 35 also with virtual ones where the climb is gentle.
                let least = if kind == Kind::Real { 62.0 } else { 35.0 };
                if trainer.flywheel >= least {
                    assert!(climb.falls < 80.0 / 62.0, "{of}");
                }
            }
        }
    }
}

// ---- To be read ------------------------------------------------------------------------------

fn show(scenes: &[Scene], verdicts: &[Verdict]) {
    let all: Vec<_> = scenes.iter().zip(verdicts).collect();
    // The worst of each event, whether it comes first or second, by the kind of ride, on trainers
    // that tell their speed and on others.
    println!("\nWatts too many at once, the worst; one order at most, in brackets");
    println!(
        "{:<34}{:>14}{:>14}{:>14}{:>14}{:>14}",
        "", "virtual", "no speed told", "real", "no speed told", "power target"
    );
    for event in scene::events() {
        let has = |s: &Scene| {
            let chained = s.chain.iter().any(|(_, other)| other.name == event.name);
            chained
                || [&s.first, &s.second]
                    .iter()
                    .any(|other| other.name == event.name)
        };
        let cells = [
            (true, true, false),
            (true, false, false),
            (false, true, false),
            (false, false, false),
            (false, true, true),
        ];
        let cells = cells.map(|(gears, tells, erg)| {
            let of = all.iter().filter(|(s, _)| {
                let is_erg = s.kind == Kind::Erg;
                let is_told = s.trainer.tells == Tells::Its;
                has(s)
                    && is_erg == erg
                    && (erg || (s.kind.has_gears() == gears && is_told == tells))
            });
            let worst = of.fold((0.0_f64, 0.0_f64), |(over, one), (_, v)| {
                (over.max(v.over.much), one.max(v.one.much))
            });
            format!("{:.0} ({:.0})", worst.0, worst.1)
        });
        println!(
            "{:<34}{:>14}{:>14}{:>14}{:>14}{:>14}",
            event.name, cells[0], cells[1], cells[2], cells[3], cells[4]
        );
    }
    let top =
        |name: &str, count: usize, from: f64, of: &dyn Fn(&Scene, &Verdict) -> Option<f64>| {
            let mut found: Vec<_> = all
                .iter()
                .enumerate()
                .filter_map(|(n, (s, v))| Some((of(s, v)?, *s, *v, n)))
                .collect();
            found.sort_by(|a, b| b.0.total_cmp(&a.0));
            let many = found.iter().filter(|f| f.0 > from).count();
            println!("\n{name}: {many} of {} over {from}", found.len());
            for (much, scene, v, n) in found.iter().take(count).filter(|f| f.0 > from) {
                println!(
                    "{much:7.1} (one {:4.0}, second {:4.0}; {:.2} s) #{n} {scene}",
                    v.one.much, v.second.much, v.over.at
                );
            }
        };
    for trainer in TRAINERS {
        top(trainer.name, 8, 10.0, &|s, v| {
            (s.trainer == trainer).then_some(v.over.much)
        });
    }
    println!(
        "\nThe largest single order at the wheel's true speed, virtual gears, and within a second"
    );
    for trainer in TRAINERS {
        let of = all.iter().enumerate();
        let of = of.filter(|(_, (s, _))| s.trainer == trainer && s.kind.has_gears());
        let worst = of.max_by(|a, b| a.1.1.one.much.total_cmp(&b.1.1.one.much));
        if let Some((number, (scene, v))) = worst {
            let (one, second) = (v.one.much, v.second.much);
            let at = v.one.at;
            println!(
                "{:<24} {one:4.0} {second:4.0}, at {at:.2} s of #{number} {scene}",
                trainer.name
            );
        }
    }
    top("Watts beyond the road", 12, 10.0, &|_, v| {
        Some(v.beyond.much)
    });
    let missing = |v: &Verdict| {
        if v.is_growing {
            0.0
        } else {
            100.0 - 100.0 * v.back
        }
    };
    top(
        "Percent of the load not back in the end",
        12,
        5.0,
        &|_, v| Some(missing(v)),
    );
    top("Requests in five seconds", 3, 1.5, &|_, v| {
        Some(v.asked.much)
    });
    top("Seconds without a word", 3, 2.0, &|_, v| Some(v.no_words));
}
