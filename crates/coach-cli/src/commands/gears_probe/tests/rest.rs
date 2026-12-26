//! The one thing that holds whatever the firmware, the legs and the sensors do: nothing that
//! may change the load reaches the trainer while the cranks turn. It is asked of what the
//! simulated trainer had, with what the legs did at that moment, not of what the trial meant.

use coach_core::sample::Capability;
use coach_devices::control::TrainerControl;
use coach_devices::transport::sim::Written;
use coach_devices::zwift::trainer::{Info, Road};

use super::super::trial::WAY_OUT;
use super::*;

/// What a trainer may make of the gears: how it behaves, and how many times the gear that it
/// is told it reckons with.
const TRAINERS: [(Option<OwnGears>, f64); 11] = [
    (None, 1.0),
    (Some(OwnGears::Obeys), 1.0),
    (Some(OwnGears::Obeys), 1.5),
    (Some(OwnGears::Obeys), 2.0),
    (Some(OwnGears::Ignores), 1.0),
    (Some(OwnGears::ObeysFromTheSecond), 1.0),
    (Some(OwnGears::ObeysFromTheSecond), 2.0),
    (Some(OwnGears::Inverts), 1.0),
    (Some(OwnGears::Inverts), 2.0),
    (Some(OwnGears::FallsSilent), 1.0),
    (Some(OwnGears::Drops), 1.0),
];
const VARIATIONS: [Option<Variation>; 4] = [
    None,
    Some(Variation::A),
    Some(Variation::B),
    Some(Variation::D),
];
/// Longer than any trial takes in which every key is pressed at once.
const LONGEST: Duration = Duration::from_secs(40 * 60);

/// What happens to a trial, once.
#[derive(Debug, Clone, Copy)]
enum Event {
    Nothing,
    CtrlC,
    Q,
    /// The power meter says nothing more, its link staying up.
    MeterSilent,
    MeterGone,
    /// It repeats what it said last.
    MeterStuck,
    LinkLost,
    /// So many writes never arrive.
    Lost(u32),
    /// A message that does not decode.
    Garbled,
}

/// Where in a trial.
#[derive(Debug, Clone, Copy)]
enum Moment {
    /// The line of this number.
    Line(usize),
    /// The so manyeth line of this kind after a step began.
    InStep(&'static str, &'static str, usize),
}

#[derive(Debug, Clone, Copy)]
struct Case {
    trainer: (Option<OwnGears>, f64),
    variation: Option<Variation>,
    legs: Legs,
    has_meter: bool,
    event: Event,
    moment: Moment,
}

fn happens(event: Event, sim: &SimTransport, stop: &watch::Sender<bool>) -> Option<&'static str> {
    match event {
        Event::Nothing => {}
        Event::CtrlC => {
            stop.send_replace(true);
        }
        Event::Q => return Some("q"),
        Event::MeterSilent => sim.mute(PEDALS, true),
        Event::MeterGone => sim.drop_link(PEDALS),
        Event::MeterStuck => sim.stick(PEDALS, true),
        Event::LinkLost => sim.drop_link(TRAINER),
        Event::Lost(count) => sim.lose_vendor_writes(count),
        Event::Garbled => sim.send_vendor_event(&[0x03, 0x08]),
    }
    None
}

/// Whether the trial may have changed the load with it.
fn may_change_the_load(written: &Written) -> bool {
    // The vendor's requests are the only thing that is known not to.
    !(written.is_vendors && matches!(Command::parse(&written.data), Some(Command::Request(_))))
}

/// Runs a case, and gives back every write that may have changed the load. It has to end in
/// its time, and to have told the person what to do if it could not leave as it should.
async fn writes_of(case: Case) -> Vec<Written> {
    let started = tokio::time::Instant::now();
    let leaving = Rc::new(std::cell::Cell::new(None));
    let run = run(Script {
        behaviour: case.trainer.0,
        meter: case.has_meter,
        variation: case.variation,
        legs: case.legs,
        // A trainer that falls silent does not say its gear.
        teeth: Some((42, 14)),
        react: Box::new({
            let leaving = Rc::clone(&leaving);
            let (mut lines, mut is_in_step, mut of_kind) = (0, false, 0);
            let mut is_done = false;
            move |line, sim, stop| {
                lines += 1;
                if lines == 1 && case.trainer.0.is_some() {
                    sim.set_own_gear_factor(case.trainer.1);
                }
                if line.contains("Leaving: ") {
                    leaving.set(Some(started.elapsed()));
                }
                let is_now = match case.moment {
                    Moment::Line(number) => lines == number,
                    Moment::InStep(step, kind, number) => {
                        is_in_step |= line.contains(step);
                        of_kind += usize::from(is_in_step && line.contains(kind));
                        !is_done && of_kind == number
                    }
                };
                if is_now {
                    is_done = true;
                    if let Some(key) = happens(case.event, sim, stop) {
                        return Some(key);
                    }
                }
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    let took = started.elapsed();
    assert!(took < LONGEST, "{case:?}: {took:?}");
    if let Some(at) = leaving.get() {
        // What comes after a way out that was taken is at rest, and has its own limits.
        let after = if run.says("Step 9") { LONGEST } else { WAY_OUT };
        assert!(took - at <= after + Duration::from_secs(1), "{case:?}");
    }
    if let Err(error) = &run.result {
        let is_told = !error.contains("COULD NOT BE TOLD");
        let is_released = run
            .control
            .last()
            .is_some_and(|w| [0x11, 0x08].contains(&w[0]));
        assert!(
            !is_told || is_released || run.writes.is_empty(),
            "{case:?}: {error}"
        );
        assert!(is_told || error.ends_with("pull the trainer's plug."));
    }
    let written = run.sim.written(TRAINER);
    written.into_iter().filter(may_change_the_load).collect()
}

/// No write that may change the load while the cranks turn.
async fn assert_only_at_rest(case: Case) -> usize {
    let writes = writes_of(case).await;
    for write in &writes {
        assert!(
            write.cadence == 0.0,
            "{case:?}: {:02x?} at {} rpm",
            write.data,
            write.cadence
        );
    }
    writes.len()
}

fn cases() -> impl Iterator<Item = Case> {
    TRAINERS.into_iter().flat_map(|trainer| {
        VARIATIONS.into_iter().map(move |variation| Case {
            trainer,
            variation,
            legs: Legs::AsTold,
            has_meter: true,
            event: Event::Nothing,
            moment: Moment::Line(0),
        })
    })
}

#[tokio::test(start_paused = true)]
async fn nothing_changes_the_load_under_turning_legs_whatever_the_trainer_and_the_legs_do() {
    let mut writes = 0;
    for case in cases() {
        for has_meter in [true, false] {
            for legs in [Legs::AsTold, Legs::NeverStop] {
                writes += assert_only_at_rest(Case {
                    legs,
                    has_meter,
                    ..case
                })
                .await;
            }
            // Nothing at all to somebody who pedals before it has begun.
            let legs = Legs::NeverRest;
            let case = Case {
                legs,
                has_meter,
                ..case
            };
            assert_eq!(assert_only_at_rest(case).await, 0, "{case:?}");
        }
    }
    // It is about something.
    assert!(writes > 1_000, "{writes}");
}

#[tokio::test(start_paused = true)]
async fn nothing_changes_the_load_under_turning_legs_whatever_fails_and_whenever() {
    let mut chance = Chance(5);
    for case in cases() {
        for event in [
            Event::MeterSilent,
            Event::MeterSilent,
            Event::MeterGone,
            Event::MeterStuck,
            Event::MeterStuck,
            Event::LinkLost,
            Event::LinkLost,
            Event::Lost(1),
            Event::Lost(3),
            Event::Lost(u32::MAX),
            Event::Garbled,
            Event::CtrlC,
            Event::Q,
        ] {
            let legs = if chance.share() < 0.5 {
                Legs::AsTold
            } else {
                Legs::NeverStop
            };
            // A trial that ends early shows some fifty lines, a whole one some six hundred.
            let most = if chance.share() < 0.5 { 60 } else { 600 };
            let moment = Moment::Line(chance.between(12, most) as usize);
            assert_only_at_rest(Case {
                legs,
                event,
                moment,
                ..case
            })
            .await;
        }
    }
}

/// At its prompt, at a write, as he starts, as he holds 60 rpm, as he stops.
const MOMENTS: [(&str, usize); 5] = [
    ("Enter", 1),
    ("Writing to", 1),
    (PEDAL, 1),
    (" W, ", 12),
    ("Feet still.", 1),
];

/// He leaves at each step, at the moments of these numbers.
async fn leaves_at_each_step(trainer: (Option<OwnGears>, f64), legs: Legs, moments: &[usize]) {
    for step in [
        "Step 1:", "Step 2:", "Step 3:", "Step 4:", "Step 5:", "Step 6a:", "Step 6b:", "Step 7:",
        "Step 8:", "Step 9:",
    ] {
        for event in [Event::Q, Event::CtrlC] {
            for &moment in moments {
                let (kind, number) = MOMENTS[moment];
                assert_only_at_rest(Case {
                    trainer,
                    variation: (step == "Step 7:").then_some(Variation::A),
                    legs,
                    has_meter: true,
                    event,
                    moment: Moment::InStep(step, kind, number),
                })
                .await;
            }
        }
    }
}

#[tokio::test(start_paused = true)]
async fn nothing_changes_the_load_under_turning_legs_when_he_leaves_at_any_step() {
    // Every moment, with a trainer that gets to every step but the variation, and one that
    // gets to that.
    for behaviour in [OwnGears::Obeys, OwnGears::Ignores] {
        leaves_at_each_step((Some(behaviour), 1.0), Legs::AsTold, &[0, 1, 2, 3, 4]).await;
    }
}

#[tokio::test(start_paused = true)]
async fn nor_when_he_leaves_and_does_not_stop() {
    for (number, trainer) in TRAINERS.into_iter().enumerate() {
        leaves_at_each_step(trainer, Legs::NeverStop, &[2 + number % 3]).await;
    }
}

// What the rule does not cover.

/// Legs that start again by themselves cannot be seen before a sensor tells: the simulated
/// ones tell once a second, and at once. So much of a start may a write meet, and no more.
#[tokio::test(start_paused = true)]
async fn legs_that_start_again_by_themselves_meet_a_write_only_as_they_start() {
    let mut latest = Duration::ZERO;
    let (mut met, mut writes) = (0, 0);
    for (seed, case) in (0..).zip(cases().chain(cases()).chain(cases())) {
        let legs = Legs::Restless(seed);
        for write in writes_of(Case { legs, ..case }).await {
            writes += 1;
            met += usize::from(write.cadence > 0.0);
            latest = latest.max(write.turning_for);
        }
    }
    println!("{met} of {writes} writes, at most {latest:?} into a start");
    assert!(
        met > 0 && latest <= Duration::from_millis(300),
        "{latest:?}"
    );
}

/// A power meter that goes on saying 0 W while he pedals: also with a trainer that does not
/// tell the cadence it is found out, because he was told to pedal and it never said that he did.
#[tokio::test(start_paused = true)]
async fn a_meter_that_is_stuck_at_zero_is_not_believed() {
    for has_cadence in [true, false] {
        let mut is_told = false;
        let run = run(Script {
            react: Box::new(move |line, sim, _| {
                // At rest in the easier gear, the last time that it measures.
                is_told |= line.contains(EASIER);
                if is_told && line.contains("reads back 2.1") {
                    sim.stick(PEDALS, true);
                    sim.hush(TRAINER, Capability::Cadence, !has_cadence);
                }
                // And from then on he does not stop.
                if is_told && line.starts_with(STOP) {
                    sim.set_cadence(judge::CADENCE);
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        let error = run.result.clone().unwrap_err();
        assert!(error.contains("COULD NOT BE TOLD"), "{error}");
        let mut written = run.sim.written(TRAINER).into_iter();
        assert!(written.all(|w| !may_change_the_load(&w) || w.cadence == 0.0));
        assert_eq!(run.ratios().last(), Some(&2.1));
    }
}

/// A brake that follows a gear long after it was told changes under turning legs without a
/// write. The stop rules are all there is: he meets no more than they let pass.
#[tokio::test(start_paused = true)]
async fn a_brake_that_follows_late_is_stopped_by_the_rules() {
    for seconds in [5, 10, 20] {
        let run = run(Script {
            react: at("Step 1:", move |sim| {
                sim.set_own_gear_factor(2.0);
                sim.set_own_gear_lag(Duration::from_secs(seconds));
            }),
            ..Script::default()
        })
        .await;
        assert!(run.result.is_err());
        let samples = run.entries("sample");
        let powers = samples.iter().filter_map(|e| e["power"].as_f64());
        let most = powers.fold(0.0, f64::max);
        println!("{seconds} s: {most:.0} W");
        // The last second before he is told to stop.
        assert!((200.0..260.0).contains(&most), "{most:.0} W");
    }
}

/// Not only the trial waits: the connection refuses, whoever writes.
#[tokio::test(start_paused = true)]
async fn the_connection_refuses_every_write_but_a_request_while_the_legs_turn() {
    let sim = SimTransport::new(1).with_own_gears(OwnGears::Obeys);
    let (mut bench, _incoming) = Bench::new(
        Arc::new(sim.clone()),
        DeviceId(TRAINER_ADDRESS.to_owned()),
        Some(DeviceId(PEDALS_ADDRESS.to_owned())),
    );
    let mut log = Log::new(tempfile::tempfile().unwrap(), true);
    bench.connect_trainer(&mut log).await.unwrap();
    bench.connect_meter(&mut log).await.unwrap();
    let gear = Command::Gear {
        ratio: Ratio::new(3.0),
        masses: None,
    };
    let hello = Command::Hello { with_tail: false };
    sim.set_cadence(judge::CADENCE);
    tokio::time::sleep(Duration::from_secs(10)).await;
    for command in [hello, Command::LogLevel, gear, Command::Road(Road::LEVEL)] {
        let error = bench.write(&command.encode()).await.unwrap_err();
        assert!(error.contains("not known to be at rest"), "{error}");
    }
    bench.ftms.assume_held();
    assert!(bench.ftms.release().await.is_err());
    assert!(sim.written(TRAINER).is_empty());
    let request = Command::Request(Info::Ratio);
    assert_eq!(bench.write(&request.encode()).await, Ok(()));
    sim.set_cadence(0.0);
    tokio::time::sleep(Duration::from_secs(10)).await;
    for command in [hello, gear] {
        assert_eq!(bench.write(&command.encode()).await, Ok(()));
    }
    bench.ftms.assume_held();
    assert!(bench.ftms.release().await.is_ok());
}
