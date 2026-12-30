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
//! cargo test -p coach-session --test legs                          # every pair of events once, and stops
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

use coach_core::sample::Capability;
use coach_session::RideCommand::{Pause, Resume};
use judge::{Verdict, judge};
use scene::{
    Do, Event, Kind, Opening, PHASES, RIDERS, Rider, Scene, TRAINERS, Tells, Trainer,
    USUAL_DEVELOPMENT, long_rides, scenes,
};

/// So many scenes are played side by side.
const THREADS: usize = 6;
/// The seed of the scenes that always run. Those that run on request go on from it.
const SEED: u64 = 1;

/// What a scene may come to.
#[derive(Debug, Clone, Copy)]
struct Limits {
    /// Watts that one order brings, and all orders within a second, at the speed that the wheel has when
    /// they come: what his legs meet. A hill at the road's pace with real gears and a workout's next step
    /// are not counted. The bound means 60 and 120; the rest is what the wheel gains between two readings.
    blow: f64,
    second: f64,
    /// Watts that one order comes to until the next one is there, by what the wheel has gained meanwhile.
    later: f64,
    /// Watts over 60 at once and 60 more a second, at the slowest speed that the wheel had within the
    /// last moment. That is what the app could have known better, however light the wheel is, so there is
    /// one narrow limit for nearly all.
    over: f64,
    /// Watts that an order takes more than the road does in that gear at that moment, and a tenth.
    beyond: f64,
    /// Share of the load that has to be there in the end.
    back: f64,
    /// Seconds for which he may push against nothing while the trainer is there and ours.
    gone: f64,
}

impl Limits {
    /// The wider of the two, one by one.
    fn or(self, other: Self) -> Self {
        Self {
            blow: self.blow.max(other.blow),
            second: self.second.max(other.second),
            later: self.later.max(other.later),
            over: self.over.max(other.over),
            beyond: self.beyond.max(other.beyond),
            back: self.back.min(other.back),
            gone: self.gone.max(other.gone),
        }
    }
}

/// Of a scene with nothing odd about it.
const USUAL: Limits = Limits {
    blow: 75.0,
    second: 125.0,
    later: 90.0,
    over: 10.0,
    beyond: 20.0,
    back: 0.85,
    gone: 7.0,
};

/// An allowance for scenes of some kind.
struct Wider {
    /// Why it has to be, and what it lets through.
    why: &'static str,
    when: fn(&Scene) -> bool,
    limits: Limits,
}

/// Every allowance that is wider than [`USUAL`], each with the worst that was found: **what is known to
/// be open**. Whoever cures something takes its line out or lowers it.
const WIDER: &[Wider] = &[
    // ---- Whatever the gears --------------------------------------------------------------------
    Wider {
        why: "A brake that makes more than it is told makes as much more of every order, until the power \
              meter has found it out: 1.3 times 60 W, and what the wheel gains.",
        when: |scene| scene.brake.times > 1.0,
        limits: Limits {
            blow: 120.0,
            second: 170.0,
            later: 145.0,
            ..USUAL
        },
    },
    Wider {
        why: "How much a brake is off is found out over stretches of some seconds with an even load. A person \
              seldom gives one, on a light wheel least of all: he keeps what he has.",
        when: |scene| scene.brake.times != 1.0,
        limits: Limits { back: 0.7, ..USUAL },
    },
    Wider {
        why: "A power meter puts a trainer right as if its flywheel had 62 kg. One of 150 seems to brake more \
              or less than it does while it changes its speed. After a rest on a climb \
              it is up to 7.1 s until there is something to push against.",
        when: |scene| scene.trainer.flywheel > 100.0,
        limits: Limits {
            beyond: 100.0,
            back: 0.65,
            gone: 7.5,
            ..USUAL
        },
    },
    Wider {
        why: "A flywheel of 5 or 10 kg gains some m/s between two readings, when he sprints or when nobody has \
              told his cadence. He may keep some percent less of a small load (0.82). A wheel that \
              is known to be light is reckoned on until the next order, but nobody can know that he sprints: \
              201 W at 10 kg, once in 38,491 scenes. For who starts from a standstill and stops there is a \
              test of its own.",
        when: |scene| scene.trainer.flywheel <= 10.0,
        limits: Limits {
            back: 0.8,
            beyond: 50.0,
            gone: 10.0,
            blow: 240.0,
            second: 240.0,
            ..USUAL
        },
    },
    Wider {
        why: "Until the next order a light wheel gains some m/s, and more than was reckoned if he sprints, or \
              if its weight is not known yet: 259 W where a trainer answers late and tells 0, 243 W with a \
              brake that is off. More than 90 W in 15 of 4,519 such scenes, and hence its own rule below.",
        when: is_light,
        limits: Limits {
            later: SELDOM,
            ..USUAL
        },
    },
    Wider {
        why: "The same with real gears, where its weight is not learned, or while his cadence is told wrong or not \
              at all: 475 W until the next order, before the weight was learned and since.",
        when: |scene| {
            scene.trainer.flywheel <= 10.0 && (is_real(scene) || is_cadence_unsure(scene))
        },
        limits: Limits {
            later: 480.0,
            ..USUAL
        },
    },
    Wider {
        why: "A speed of two seconds ago on a light flywheel: nobody knows how fast it is now. In 38,491 scenes \
              it was 205 W in one order with virtual gears (288 before the flywheel was learned); with real ones \
              more is allowed below.",
        when: |scene| scene.trainer.tells == Tells::Late(2),
        limits: Limits {
            gone: 8.0,
            beyond: 25.0,
            blow: 250.0,
            second: 280.0,
            later: 370.0,
            over: 50.0,
            ..USUAL
        },
    },
    Wider {
        why: "An order that is not answered may be there or not, for up to twenty seconds.",
        when: |scene| has(scene, |what| matches!(what, Do::Ignore(_) | Do::Late(_))),
        limits: Limits {
            blow: 110.0,
            over: 45.0,
            gone: 15.0,
            ..USUAL
        },
    },
    Wider {
        why: "Nobody tells anything for some seconds: he may as well rest, and has a light load.",
        when: |scene| {
            has(scene, |what| {
                matches!(what, Do::Silent(true) | Do::Hush(_, _, true))
            })
        },
        limits: Limits {
            gone: 12.0,
            ..USUAL
        },
    },
    Wider {
        why: "Another app takes the trainer without a word. It is told its road again after ten seconds, and \
              refuses it; then the load grows from nothing.",
        when: |scene| has(scene, |what| *what == Do::Take { says: false }),
        limits: Limits {
            gone: 27.0,
            ..USUAL
        },
    },
    Wider {
        why: "The same with a power target, which is not told again: no load until the next step, or until \
              power matching wants another one. As it always was.",
        when: |scene| {
            scene.kind == Kind::Erg && has(scene, |what| *what == Do::Take { says: false })
        },
        limits: Limits {
            gone: 110.0,
            back: 0.0,
            ..USUAL
        },
    },
    Wider {
        why: "A power target begins lightly after a stop, and grows.",
        when: |scene| scene.kind == Kind::Erg,
        limits: Limits {
            gone: 10.0,
            over: 25.0,
            ..USUAL
        },
    },
    // ---- Virtual gears -------------------------------------------------------------------------
    Wider {
        why: "The real gear is easier than it is taken for, and he goes down a hill from the start: there the \
              brake has nothing to do that could bear out what the trainer tells, so the gears stay as light \
              as they are until the road is level. If he says what is on his bicycle that is over.",
        when: |scene| scene.kind.has_gears() && scene.development < USUAL_DEVELOPMENT,
        limits: Limits {
            beyond: 155.0,
            gone: 58.0,
            ..USUAL
        },
    },
    Wider {
        why: "It is harder than it is taken for, on such a hill: his gears are too hard by as much as that, \
              without a blow.",
        when: |scene| scene.kind.has_gears() && scene.development > USUAL_DEVELOPMENT,
        limits: Limits {
            beyond: 710.0,
            ..USUAL
        },
    },
    Wider {
        why: "No speed is told. A first cadence that is too low, or none, on a wheel that runs on: what is \
              known of it is a guess.",
        when: |scene| scene.kind.has_gears() && is_untold(scene),
        limits: Limits {
            back: 0.7,
            blow: 160.0,
            second: 180.0,
            later: 145.0,
            over: 100.0,
            beyond: 130.0,
            gone: 33.0,
        },
    },
    Wider {
        why: "The same with an easier gear than is assumed: the power only says about how easy it is.",
        when: |scene| {
            scene.kind.has_gears() && is_untold(scene) && scene.development < USUAL_DEVELOPMENT
        },
        limits: Limits {
            beyond: 600.0,
            gone: 43.0,
            back: 0.0,
            ..USUAL
        },
    },
    // ---- Real gears ----------------------------------------------------------------------------
    Wider {
        why: "He may have rested in between, by all that is known: then a hill comes under the bound and not at \
              the road's own pace, and waits for its wind.",
        when: is_real,
        limits: Limits {
            over: 25.0,
            blow: 90.0,
            second: 175.0,
            later: 95.0,
            gone: 27.0,
            ..USUAL
        },
    },
    Wider {
        why: "A light flywheel, which nobody rides with real gears: the wind is told for the speed of the last \
              reading.",
        when: |scene| is_real(scene) && scene.trainer.flywheel < 35.0,
        limits: Limits {
            blow: 280.0,
            second: 300.0,
            later: 265.0,
            over: 90.0,
            ..USUAL
        },
    },
    Wider {
        why: "No speed is told, and no cadence tells it either. A very light flywheel is taken for no lighter \
              than one of 5 kg, and a rider for one who gives what he gave last.",
        when: |scene| is_real(scene) && is_untold(scene),
        limits: Limits {
            blow: 280.0,
            second: 345.0,
            later: 310.0,
            over: 140.0,
            gone: 35.0,
            ..USUAL
        },
    },
    Wider {
        why: "Two of these things in a row, in a long ride: one app after the other without a word.",
        when: |scene| !scene.chain.is_empty(),
        limits: Limits {
            gone: 42.0,
            over: 25.0,
            second: 175.0,
            ..USUAL
        },
    },
    // ---- Trainers that nobody knows ------------------------------------------------------------
    Wider {
        why: "It tells 2 m/s for good, from the first second, before anything else is known.",
        when: |scene| scene.trainer.tells == Tells::Two,
        limits: Limits {
            blow: 340.0,
            second: 340.0,
            later: 110.0,
            over: 180.0,
            beyond: 440.0,
            gone: 60.0,
            back: 0.0,
        },
    },
    Wider {
        why: "The same with real gears, where nothing says otherwise in the first two seconds.",
        when: |scene| scene.trainer.tells == Tells::Two && is_real(scene),
        limits: Limits {
            blow: 880.0,
            second: 880.0,
            later: 880.0,
            over: 290.0,
            ..USUAL
        },
    },
    Wider {
        why: "It brakes for its true speed and tells 0.6 of it, which could be true. That is found out after some \
              twenty seconds of riding on a road that brakes.",
        when: |scene| matches!(scene.trainer.tells, Tells::Times(_)),
        limits: Limits {
            blow: 870.0,
            second: 1150.0,
            later: 1300.0,
            over: 740.0,
            beyond: 1150.0,
            gone: 68.0,
            back: 0.65,
        },
    },
    Wider {
        why: "The same, and a much harder gear than is assumed: neither is found out down a hill.",
        when: |scene| {
            matches!(scene.trainer.tells, Tells::Times(_))
                && scene.kind.has_gears()
                && scene.development > USUAL_DEVELOPMENT
        },
        limits: Limits {
            blow: 2100.0,
            second: 2100.0,
            later: 1950.0,
            over: 1200.0,
            beyond: 1300.0,
            back: 0.0,
            ..USUAL
        },
    },
];

/// Until the next order so many watts are allowed on a light wheel in virtual gears whose rider tells his cadence. But
/// more than the usual ones only in hardly any of these scenes, in so many of a hundred.
const SELDOM: f64 = 260.0;
const HARDLY_ANY: f64 = 2.0;

/// The scenes that this is about. (What a trainer brings that tells 0.6 of its speed has a line of its own.)
fn is_light(scene: &Scene) -> bool {
    let is_false = matches!(scene.trainer.tells, Tells::Times(_));
    scene.trainer.flywheel <= 10.0
        && scene.kind.has_gears()
        && !is_false
        && !is_cadence_unsure(scene)
}

/// Whether something of the kind happens in a scene.
fn has(scene: &Scene, what: fn(&Do) -> bool) -> bool {
    let chained = scene.chain.iter().map(|(_, event)| event);
    let mut events = chained.chain([&scene.first, &scene.second]);
    events.any(|event| event.timeline.iter().any(|(_, one)| what(one)))
}

fn is_real(scene: &Scene) -> bool {
    matches!(scene.kind, Kind::Real | Kind::RaceReal)
}

fn is_untold(scene: &Scene) -> bool {
    matches!(scene.trainer.tells, Tells::Nothing | Tells::Zero)
}

/// Nobody tells how fast he turns, or what is told is wrong.
fn is_cadence_unsure(scene: &Scene) -> bool {
    has(scene, |what| {
        matches!(
            what,
            Do::Count(Some(_)) | Do::Silent(true) | Do::Hush(_, Capability::Cadence, true)
        )
    })
}

fn limits(scene: &Scene) -> Limits {
    let of = WIDER.iter().filter(|wider| (wider.when)(scene));
    of.fold(USUAL, |limits, wider| limits.or(wider.limits))
}

/// Requests for control within any five seconds while another app has the trainer: the control's
/// pace is one in five seconds.
const ASKED: f64 = 2.0;
/// He is told that another app has the trainer after two seconds of missing a load, and at the next
/// decision. When the other app takes it back again and again that may begin anew. (Never that it does
/// not respond: not for a moment.)
const NO_WORDS_FOR: f64 = 5.0;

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
        blow,
        second,
        later,
        over,
        gone,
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
        blow.much <= limits.blow,
        format!("{:.0} W in one order at {:.2} s", blow.much, blow.at),
    );
    check(
        second.much <= limits.second,
        format!("{:.0} W within a second at {:.2} s", second.much, second.at),
    );
    check(
        later.much <= limits.later,
        format!(
            "{:.0} W until the next order, of the one at {:.2} s",
            later.much, later.at
        ),
    );
    check(
        gone.much <= limits.gone,
        format!("{:.1} s against nothing from {:.2} s", gone.much, gone.at),
    );
    check(
        beyond.much <= limits.beyond,
        format!(
            "{:.0} W more than the road at {:.2} s",
            beyond.much, beyond.at
        ),
    );
    check(
        back >= limits.back,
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
            let allowed = WIDER.iter().filter(|wider| (wider.when)(scene));
            let allowed: Vec<_> = allowed
                .map(|wider| wider.why.split(['.', ':', ',']).next().unwrap_or_default())
                .collect();
            let (broken, allowed) = (broken.join("; "), allowed.join("; "));
            (!broken.is_empty())
                .then(|| format!("#{number} {scene}: {broken} (allowed more for: {allowed})"))
        })
        .collect();
    assert!(
        bad.is_empty(),
        "{} scenes break the promise:\n{}",
        bad.len(),
        bad.join("\n")
    );
    let all = scenes.iter().zip(&verdicts);
    let light: Vec<_> = all.filter(|(scene, _)| is_light(scene)).collect();
    let more = light
        .iter()
        .filter(|(_, verdict)| verdict.later.much > USUAL.later);
    let (more, of) = (more.count(), light.len());
    let watts = USUAL.later;
    println!("{more} of {of} on a light wheel above {watts} W until the next order");
    assert!(
        100.0 * more as f64 <= HARDLY_ANY * of as f64,
        "{more} of {of}"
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
    let table = judge::table(scene, &seen, at - 8.0, at + 4.0);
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

// ---- A stop, and on again -------------------------------------------------------------------------

/// Such stops of a person in one gear, up a hill, on the level and down one, after so many seconds of riding.
fn stops(flywheel: f64, tells: Tells, opening: Opening) -> Vec<Scene> {
    let trainer = Trainer {
        name: "a trainer",
        tells,
        flywheel,
    };
    let mut scenes = Vec::new();
    for slope in [4.0, 0.0, -2.0, -3.0, -4.0, -6.0] {
        for (gears, watts) in [(0, 280.0), (4, 350.0)] {
            for (long, rides) in [(8.0, 50.0), (60.0, 20.0), (60.0, 50.0)] {
                for phase in PHASES {
                    let timeline = vec![
                        (0.0, Do::Press(Pause)),
                        (0.0, Do::Rest),
                        (long, Do::Press(Resume)),
                        (long + 0.5 * phase, Do::Ride),
                    ];
                    scenes.push(Scene {
                        rider: Rider {
                            is_a_person: true,
                            ..rider(watts, Some(gears))
                        },
                        trainer,
                        opening,
                        first: Event {
                            name: "a stop",
                            timeline,
                        },
                        after_the_road: rides,
                        phase,
                        rides_on: 10.0,
                        ..Scene::quiet(Kind::Virtual, (slope, slope))
                    });
                }
            }
        }
    }
    scenes
}

/// Plays such stops on every one of these trainers, and says of each what an order comes to at most until the next
/// one. None may be over the limit.
fn no_blow_after_stops(trainers: &[(f64, Tells)], opening: Opening) {
    let mut bad = Vec::new();
    for &(flywheel, tells) in trainers {
        let scenes = stops(flywheel, tells, opening);
        let verdicts = play_all(&scenes);
        let later = |verdict: &Verdict| verdict.later.much;
        let over = verdicts.iter().filter(|v| later(v) > USUAL.later).count();
        let all = scenes.iter().zip(&verdicts);
        let (scene, worst) = all
            .max_by(|a, b| later(a.1).total_cmp(&later(b.1)))
            .unwrap();
        let of = format!(
            "{flywheel} kg, {tells:?}: {over} of {} over; {:.0} W, the order at {:.1} s, {} %, {} s of a stop after {} s, {}",
            scenes.len(),
            later(worst),
            worst.later.at,
            scene.road.0,
            scene.first.timeline[2].0,
            scene.after_the_road,
            scene.phase
        );
        println!("{of}");
        if over > 0 {
            bad.push(of);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

/// **He stops and goes on, from a standstill to a standstill.** A light wheel is ten times as fast within the second
/// of his first order as it was told when that was worked out, and the wind of a hard gear down a hill is nothing at
/// the first of these speeds and all of the load at the other. When the wheel that stood was first believed, and
/// taken for half of what one start had shown, 56 of 720 such stops on 4 to 7 kg were over the limit: 272 W on 4 kg,
/// 202 on 5, 156 on 6 and 157 on 7.
#[test]
fn going_on_after_a_stop_is_no_blow() {
    let true_ones = [62.0, 20.0, 10.0, 7.0, 6.0, 5.0, 4.0].map(|kg| (kg, Tells::Its));
    let late_ones = [20.0, 7.0, 5.0].map(|kg| (kg, Tells::Late(1)));
    no_blow_after_stops(&true_ones, Opening::FromAStandstill);
    no_blow_after_stops(&late_ones, Opening::FromAStandstill);
}

/// The same where the wheel was turning before the ride began, and he never set it off since: nothing has shown yet
/// what it weighs, and the first stop is met as if it had 62 kg. As it was before any weight was learned.
#[test]
#[ignore = "open: 178 W until the next order on 4 kg, 146 on 6, 96 on 10; 189 on 14 kg told a second late"]
fn going_on_after_the_first_stop_is_no_blow_before_the_weight_is_known() {
    let all = [Tells::Its, Tells::Late(1)]
        .map(|tells| [20.0, 14.0, 10.0, 7.0, 6.0, 5.0, 4.0].map(|kg| (kg, tells)));
    no_blow_after_stops(all.as_flattened(), Opening::JustBegun);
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
        is_a_person: false,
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

/// 34 teeth in front and a ride that begins down a hill, where that is not found out. He turns the cranks softly,
/// nothing is told for some seconds, and he goes on as the hill ends. The one order for a wheel that may be at a
/// usual cadence by now has no less wind than there was, so all that is too much is taken off the slope. That is
/// owed, and comes back by half a percent a second. He spins at 125 rpm meanwhile. (From the review of clipping in
/// again, 2026-12-27.)
#[test]
#[ignore = "open: 12.9 s against nothing on 5 kg, for 1.9 before told speeds had to be of one drive"]
fn what_is_taken_off_for_a_drive_that_begins_anew_is_back_soon() {
    let scene = Scene {
        rider: rider(150.0, None),
        trainer: TRAINERS[4],
        development: 5.1,
        brake: scene::Brake {
            times: 0.9,
            lag: 0.3,
        },
        first: event("a wheel is lost"),
        second: event("soft and all silent, 5 s"),
        after_the_road: -3.0,
        apart: 3.0,
        ..Scene::quiet(Kind::Virtual, (-10.0, -2.0))
    };
    let verdict = judge(&scene, &play(&scene));
    assert!(verdict.gone.much < 7.0, "{:?}", verdict.gone);
}

/// Real gears, a climb of 12 % in too hard a gear, and he takes a breath: the brake stops the wheel. As soon as his
/// legs are known to stand all of the climb is taken off, and if they stood for less than a second and a half it does
/// not count as a rest: it comes back at the road's own pace of 2 % a second and not under the bound, though he has had
/// none of it. A light wheel is off with nothing on it meanwhile, and has 650 W three seconds later. The judge calls it
/// no blow, for by its own measure he has not rested either. With the simulated rider of before issue 115 it was 74 W at
/// most on 5 kg: whom the brake had stopped did not set off again.
/// (From the second reading of issue 115, 2026-12-30. Simulated.)
#[test]
#[ignore = "issue 151, open: 212 W in one order on 5 kg, 155 on 10, 123 on 20, 94 on 62"]
fn a_climb_that_was_taken_off_on_a_stopped_wheel_comes_back_under_the_bound() {
    let mut bad = Vec::new();
    for trainer in [TRAINERS[4], TRAINERS[3], TRAINERS[2], TRAINERS[0]] {
        let rests = [0.6, 1.0, 1.4].map(|long| Event {
            name: "takes a breath",
            timeline: vec![(0.0, Do::Rest), (long, Do::Ride)],
        });
        let scenes = rests.iter().flat_map(|first| {
            (0..20).map(|moment| Scene {
                rider: rider(400.0, Some(0)),
                trainer,
                first: first.clone(),
                phase: 0.05 * f64::from(moment),
                ..Scene::quiet(Kind::Real, (12.0, 12.0))
            })
        });
        let scenes: Vec<Scene> = scenes.collect();
        let verdicts = play_all(&scenes).into_iter();
        let one = verdicts.map(|verdict| verdict.one);
        let most = one.max_by(|a, b| a.much.total_cmp(&b.much)).unwrap();
        println!("{}: {most:.0?}", trainer.name);
        if most.much > USUAL.blow {
            bad.push(format!("{}: {most:.0?}", trainer.name));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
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
    for trainer in TRAINERS {
        for (gears, of) in [(true, "virtual gears"), (false, "real")] {
            let name = format!("Watts until the next order, {of}, {}", trainer.name);
            top(&name, 4, 60.0, &|s, v| {
                (s.trainer == trainer && s.kind.has_gears() == gears).then_some(v.later.much)
            });
        }
    }
    let missing = |v: &Verdict| 100.0 - 100.0 * v.back;
    top(
        "Percent of the load not back in the end",
        12,
        5.0,
        &|_, v| Some(missing(v)),
    );
    top("Seconds against nothing", 12, 3.0, &|_, v| {
        Some(v.gone.much)
    });
    top("Requests in five seconds", 3, 1.5, &|_, v| {
        Some(v.asked.much)
    });
    top("Seconds without a word", 3, 2.0, &|_, v| Some(v.no_words));
}
