//! The fourth independent look: is there a way to the trainer around the rule that nothing is
//! written under turning legs, can "at rest" be wrong, and what is met in spite of it. The legs
//! and the sensors here are nearer to real ones: he takes ten seconds up to 60 rpm, as he is
//! told, and pedals measure whole turns.

use std::f64::consts::TAU;
use std::sync::Mutex;

use coach_core::gatt::{characteristic as ch, service as svc};
use coach_core::sample::Capability;
use coach_devices::transport::sim::Written;
use coach_devices::transport::{CharacteristicId, Transport, WriteKind};
use coach_devices::zwift::trainer::{Info, Road, estimated_power, find, is_request};
use tokio::time::Instant;

use super::super::rest::at_rest_only;
use super::*;

/// Half the length of a bicycle's cranks together, in metres.
const CRANK: f64 = 0.1725;
const PLUG: &str = "pull the trainer's plug.";

/// The mean force along the pedals' way, in newtons. Its peak in a turn is about twice as much.
fn on_the_pedal(watts: f64, rpm: f64) -> f64 {
    watts / (rpm / 60.0 * TAU * CRANK)
}

fn is_vendors_request(written: &Written) -> bool {
    written.is_vendors && matches!(Command::parse(&written.data), Some(Command::Request(_)))
}

/// Every write that may change the load.
fn loads(run: &Run) -> Vec<Written> {
    let mut written = run.sim.written(TRAINER);
    written.retain(|w| !is_vendors_request(w));
    written
}

/// Those that met turning legs.
fn under_turning_legs(run: &Run) -> Vec<Written> {
    let mut written = loads(run);
    written.retain(|w| w.cadence > 0.0);
    written
}

/// From rest evenly up to this cadence in this time, unless he is told something else.
fn speed_up(sim: &SimTransport, told: &Arc<AtomicU64>, to: f64, seconds: f64) {
    let (sim, last) = (sim.clone(), Arc::clone(told));
    let mine = told.load(Ordering::Relaxed);
    let steps = (seconds * 10.0).max(1.0) as u32;
    sim.set_cadence(to / f64::from(steps));
    tokio::spawn(async move {
        for step in 2..=steps {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if last.load(Ordering::Relaxed) != mine {
                return;
            }
            sim.set_cadence(to * f64::from(step) / f64::from(steps));
        }
    });
}

// 1. The door.

/// Of all that has up to three bytes, and of all numbers of two bytes, only the three requests
/// pass, and those only to the maker's commands. (What a firmware makes of them is not known.)
#[tokio::test(start_paused = true)]
async fn nothing_but_the_three_requests_passes_unasked() {
    let sim = SimTransport::new(1).with_own_gears(OwnGears::Obeys);
    let trainer = sim.connect(&DeviceId(TRAINER_ADDRESS.to_owned())).await;
    let vendor = find(&trainer.unwrap().services()).unwrap().commands;
    let ftms = CharacteristicId::standard(svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_CONTROL_POINT);
    let mut passed = Vec::new();
    let mut ask = |data: &[u8]| {
        assert!(!is_request(ftms, data), "{data:02x?}");
        if is_request(vendor, data) {
            passed.push(data.to_vec());
        }
    };
    ask(&[]);
    for a in 0..=u8::MAX {
        ask(&[a]);
        for b in 0..=u8::MAX {
            ask(&[a, b]);
            ask(&[0, a, b]);
            ask(&[4, a, b]);
            ask(&[0, 8, a, b]);
            ask(&[0, 8, a, b, 0]);
        }
    }
    passed.sort();
    let requests = [Info::General, Info::Ratio, Info::Settings];
    let mut expected: Vec<_> = requests.map(|i| Command::Request(i).encode()).to_vec();
    expected.sort();
    assert_eq!(passed, expected);
}

/// The door by itself, with nobody heard: every kind of message to the maker's service, and
/// whatever a control point can be told, control asked for and let go among it.
#[tokio::test(start_paused = true)]
async fn the_door_is_shut_to_every_kind_of_message_to_either_service() {
    let sim = SimTransport::new(1).with_own_gears(OwnGears::Obeys);
    let trainer = sim.connect(&DeviceId(TRAINER_ADDRESS.to_owned())).await;
    let door = at_rest_only(Arc::from(trainer.unwrap()), Arc::default());
    let vendor = find(&door.services()).unwrap().commands;
    let ftms = CharacteristicId::standard(svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_CONTROL_POINT);
    let masses = Masses::new(8.0, 75.0);
    let ratio = Some(Ratio::LEAST);
    let kinds = [
        Command::Hello { with_tail: false },
        Command::Hello { with_tail: true },
        Command::LogLevel,
        Command::Road(Road::LEVEL),
        Command::Gear {
            ratio,
            masses: None,
        },
        Command::Gear {
            ratio: None,
            masses,
        },
        Command::Gear { ratio, masses },
    ];
    let to_vendor = kinds.map(|command| (vendor, command.encode()));
    let to_ftms = (0..=u8::MAX).map(|code| (ftms, vec![code, 0, 0]));
    for (id, data) in to_vendor.into_iter().chain(to_ftms) {
        let written = door.write(id, &data, WriteKind::WithResponse).await;
        assert!(written.is_err(), "{data:02x?}");
    }
    assert!(sim.written(TRAINER).is_empty());
}

/// Sensors that measure whole turns or do not count them, a trainer that tells no cadence, slow
/// answers, and two failures in one trial.
#[tokio::test(start_paused = true)]
async fn nothing_is_written_to_who_goes_on_with_other_sensors_and_two_failures() {
    let mut chance = Chance(11);
    let mut writes = 0;
    for number in 0..500 {
        let behaviour = [
            OwnGears::Obeys,
            OwnGears::ObeysFromTheSecond,
            OwnGears::Inverts,
            OwnGears::Ignores,
            OwnGears::Drops,
        ][chance.between(0, 5) as usize];
        let factor = [1.0, 1.35, 2.0][chance.between(0, 3) as usize];
        let (meter, sensor) = (chance.share() < 0.7, chance.between(0, 3));
        let (is_hushed, delay) = (chance.share() < 0.3, chance.between(20, 3_000));
        let legs = [Legs::AsTold, Legs::NeverStop][chance.between(0, 2) as usize];
        let most = if chance.share() < 0.5 { 70 } else { 500 };
        let events = [(); 2].map(|()| (chance.between(1, most) as usize, chance.between(0, 8)));
        let mut lines = 0;
        let run = run(Script {
            behaviour: Some(behaviour),
            meter,
            variation: [None, Some(Variation::A), Some(Variation::B)]
                [chance.between(0, 3) as usize],
            legs,
            teeth: Some((42, 14)),
            react: Box::new(move |line, sim, stop| {
                lines += 1;
                if lines == 1 {
                    sim.set_own_gear_factor(factor);
                    sim.delay_responses(TRAINER, Duration::from_millis(delay));
                    // Without a meter the trainer's cadence is all that is known of slow legs.
                    sim.hush(TRAINER, Capability::Cadence, is_hushed && meter);
                    match sensor {
                        0 => sim.measure_whole_turns(PEDALS),
                        1 => sim.hush(PEDALS, Capability::Cadence, true),
                        _ => {}
                    }
                }
                for (at, event) in events {
                    if at != lines {
                        continue;
                    }
                    match event {
                        0 => return Some("q"),
                        1 => drop(stop.send_replace(true)),
                        2 => sim.drop_link(TRAINER),
                        3 => sim.lose_vendor_writes(4),
                        4 => sim.send_vendor_event(&[0x03, 0x08]),
                        5 => sim.mute(if meter { PEDALS } else { TRAINER }, true),
                        6 => sim.revoke_control(TRAINER),
                        _ => sim.refuse_control(TRAINER, 3),
                    }
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        let met = under_turning_legs(&run);
        assert!(met.is_empty(), "{number}: {met:?}");
        writes += loads(&run).len();
    }
    assert!(writes > 1_000, "{writes}");
}

// 2. Whether they are at rest.

/// What a write brought to turning legs.
#[derive(Debug, Default)]
struct Met {
    writes: usize,
    met: usize,
    longest: Duration,
    rpm: f64,
    watts: f64,
    newtons: f64,
}

impl Met {
    /// The load is that of a trainer that reckons with twice the gear.
    fn take(&mut self, run: &Run) {
        let mut gear = 0.0;
        for write in loads(run) {
            self.writes += 1;
            if let Some(Command::Gear { ratio: Some(r), .. }) = Command::parse(&write.data) {
                gear = 2.0 * r.value();
            }
            if write.cadence <= 0.0 {
                continue;
            }
            self.met += 1;
            self.longest = self.longest.max(write.turning_for);
            self.rpm = self.rpm.max(write.cadence);
            let watts = estimated_power(gear, write.cadence, 83.0, 0.0);
            self.watts = self.watts.max(watts);
            self.newtons = self.newtons.max(on_the_pedal(watts, write.cadence));
        }
    }
}

/// Told to keep still he starts again by himself, up to 60 rpm in so many seconds, before pedals
/// that measure whole turns.
async fn starts_by_himself(seconds: f64, tells_cadence: bool) -> Met {
    let mut met = Met::default();
    for seed in 0..150 {
        let mut chance = Chance(seed * 7 + 3);
        let told = Arc::new(AtomicU64::new(0));
        let run = run(Script {
            react: Box::new(move |line, sim, _| {
                if line.contains("Step 1:") {
                    sim.measure_whole_turns(PEDALS);
                    sim.hush(TRAINER, Capability::Cadence, !tells_cadence);
                }
                if line.starts_with(PEDAL) || line.starts_with(STOP) {
                    told.fetch_add(1, Ordering::Relaxed);
                }
                if line.starts_with(STOP) {
                    let mine = told.load(Ordering::Relaxed);
                    let wait = Duration::from_millis(chance.between(1_500, 11_000));
                    let (sim, told) = (sim.clone(), Arc::clone(&told));
                    tokio::spawn(async move {
                        tokio::time::sleep(wait).await;
                        if told.load(Ordering::Relaxed) == mine {
                            speed_up(&sim, &told, judge::CADENCE, seconds);
                        }
                    });
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        met.take(&run);
    }
    met
}

/// Pedals that measure whole turns tell a start only when the first turn has ended: up to 60 rpm
/// in ten seconds, as he is told to, that takes 4.5 s, in three seconds 2.5, and the word for it
/// up to one more. A start against his instructions is not seen sooner. By then he turns at up to
/// 28 or 50 rpm, and what a write brings is what a start in that gear would have brought him.
#[tokio::test(start_paused = true)]
async fn a_start_by_himself_is_seen_when_the_first_turn_has_ended_and_no_later() {
    for (seconds, most) in [(3.0, 3_600), (10.0, 5_600)] {
        let met = starts_by_himself(seconds, false).await;
        println!("up to speed in {seconds} s: {met:.2?}");
        assert!(met.met > 0 && met.writes > 500);
        assert!(met.longest <= Duration::from_millis(most), "{met:?}");
    }
    // A trainer that says at once that the cranks turn shuts the door as it does.
    let met = starts_by_himself(10.0, true).await;
    println!("with the trainer's cadence: {met:.2?}");
    assert!(met.longest <= Duration::from_millis(1_100), "{met:?}");
}

/// The slowest turning that is not taken for rest. Under it a write brings what the hardest gear
/// is there, also on a trainer that reckons with twice the gear.
#[tokio::test(start_paused = true)]
async fn only_turning_under_twelve_rpm_is_taken_for_rest() {
    let mut fastest: f64 = 0.0;
    for rpm in 5..=24 {
        let rpm = f64::from(rpm);
        let run = run(Script {
            react: Box::new(move |line, sim, _| {
                if line.contains("Step 1:") {
                    sim.measure_whole_turns(PEDALS);
                    sim.hush(TRAINER, Capability::Cadence, true);
                }
                if line.starts_with(STOP) {
                    sim.set_cadence(rpm);
                }
                agreeable(line)
            }),
            ..Script::default()
        })
        .await;
        if !under_turning_legs(&run).is_empty() {
            fastest = fastest.max(rpm);
        }
    }
    let watts = estimated_power(7.0, fastest, 83.0, 0.0);
    let newtons = on_the_pedal(watts, fastest);
    println!("up to {fastest} rpm: {watts:.0} W, {newtons:.0} N");
    assert!((8.0..=12.0).contains(&fastest), "{fastest}");
    assert!(watts < 20.0 && newtons < 100.0, "{watts} W, {newtons} N");
}

/// He is told to pedal and has begun his first turn, of which pedals say nothing yet, when one
/// of their messages arrives cut short. That is no word that he was heard to turn.
#[tokio::test(start_paused = true)]
#[ignore = "open: a message of the meter that cannot be read counts as having heard him pedal"]
async fn a_message_that_cannot_be_read_is_not_taken_for_turning() {
    let told = Arc::new(AtomicU64::new(0));
    let mut is_set = false;
    let run = run(Script {
        react: Box::new(move |line, sim, _| {
            if line.contains("Step 1:") {
                sim.measure_whole_turns(PEDALS);
                sim.hush(TRAINER, Capability::Cadence, true);
            }
            is_set |= line.contains(HARDER);
            if line.starts_with(PEDAL) {
                told.fetch_add(1, Ordering::Relaxed);
                // Slowly, for it is heavy; and he does not stop at once when he is told.
                if is_set {
                    sim.garble(PEDALS, 1);
                    speed_up(sim, &told, judge::CADENCE, 15.0);
                }
            }
            agreeable(line)
        }),
        ..Script::default()
    })
    .await;
    let met = under_turning_legs(&run);
    assert!(met.is_empty(), "{met:?}");
}

// 3. What the rule does not cover.

/// What he meets while he pedals: in the first two seconds, and at all.
#[derive(Debug, Default, Clone, Copy)]
struct Felt {
    first_watts: f64,
    first_newtons: f64,
    most_watts: f64,
    most_newtons: f64,
}

/// A trial with these legs: up to 60 rpm in so many seconds. The true power of the legs, ten
/// times a second.
async fn felt(
    behaviour: OwnGears,
    factor: f64,
    gain: f64,
    lag: u64,
    seconds: f64,
) -> (Felt, String) {
    let told = Arc::new(AtomicU64::new(0));
    let begun: Arc<Mutex<Option<Instant>>> = Arc::default();
    let felt: Arc<Mutex<Felt>> = Arc::default();
    let run = run(Script {
        behaviour: Some(behaviour),
        react: Box::new({
            let felt = Arc::clone(&felt);
            move |line, sim, _| {
                if line.contains("Step 1:") {
                    sim.measure_whole_turns(PEDALS);
                    sim.set_own_gear_factor(factor);
                    sim.set_harder_gear_gain(gain);
                    sim.set_own_gear_lag(Duration::from_secs(lag));
                    let (sim, begun, felt) = (sim.clone(), Arc::clone(&begun), Arc::clone(&felt));
                    tokio::spawn(async move {
                        for _ in 0..24_000 {
                            tokio::time::sleep(Duration::from_millis(100)).await;
                            let (watts, rpm) = sim.legs();
                            let Some(at) = *begun.lock().unwrap() else {
                                continue;
                            };
                            if rpm < 1.0 {
                                continue;
                            }
                            let newtons = on_the_pedal(watts, rpm);
                            let mut felt = felt.lock().unwrap();
                            felt.most_watts = felt.most_watts.max(watts);
                            felt.most_newtons = felt.most_newtons.max(newtons);
                            if at.elapsed() <= Duration::from_secs(2) {
                                felt.first_watts = felt.first_watts.max(watts);
                                felt.first_newtons = felt.first_newtons.max(newtons);
                            }
                        }
                    });
                }
                if line.starts_with(PEDAL) || line.starts_with(STOP) {
                    told.fetch_add(1, Ordering::Relaxed);
                }
                if line.starts_with(PEDAL) {
                    *begun.lock().unwrap() = Some(Instant::now());
                    speed_up(sim, &told, judge::CADENCE, seconds);
                }
                agreeable(line)
            }
        }),
        ..Script::default()
    })
    .await;
    assert!(under_turning_legs(&run).is_empty());
    let felt = *felt.lock().unwrap();
    (felt, run.result.err().unwrap_or_default())
}

/// Who starts gently, as he is told, meets little in the first two seconds of any gear on any
/// trainer here. Who stamps on it meets all of it, and the rule of 200 W speaks after it.
#[tokio::test(start_paused = true)]
async fn the_first_push_in_a_gear_is_light_for_who_starts_gently() {
    for (behaviour, factor, gain, lag) in [
        (OwnGears::Obeys, 1.0, 1.0, 1),
        (OwnGears::Obeys, 1.2, 1.0, 1),
        (OwnGears::Obeys, 2.0, 1.0, 1),
        (OwnGears::Obeys, 1.0, 5.0, 1),
        (OwnGears::Inverts, 1.2, 1.0, 1),
        (OwnGears::Inverts, 2.0, 1.0, 1),
        (OwnGears::Obeys, 2.0, 1.0, 5),
        (OwnGears::Obeys, 2.0, 1.0, 20),
        (OwnGears::Obeys, 1.0, 5.0, 20),
    ] {
        for (seconds, first) in [(10.0, 30.0), (1.0, 1_000.0)] {
            let (felt, error) = felt(behaviour, factor, gain, lag, seconds).await;
            println!(
                "{behaviour:?} x{factor}, harder x{gain}, {lag} s late, up in {seconds} s: \
                 {felt:.0?} {error:.60}"
            );
            assert!(felt.first_watts <= first, "{felt:?}");
        }
    }
}

// 4. The ends.

/// Whatever ends it, and whatever he does with his legs: the trainer is told level road and a
/// gear that was found right, at rest; or nothing, and he is told of the plug.
#[tokio::test(start_paused = true)]
async fn every_end_is_told_at_rest_or_says_the_plug() {
    for legs in [Legs::AsTold, Legs::NeverStop] {
        for end in [
            "q",
            "ctrl-c twice",
            "terminal",
            "link",
            "unplugged",
            "defect",
        ] {
            for step in ["Step 4:", "Step 6a:", "Step 8:"] {
                let (mut is_step, mut is_done) = (false, false);
                let run = run(Script {
                    legs,
                    react: Box::new(move |line, sim, stop| {
                        is_step |= line.contains(step);
                        // Again and again on the way out.
                        if is_done && end == "ctrl-c twice" {
                            stop.send_replace(true);
                        }
                        let is_now = line.starts_with(PEDAL) || line.starts_with("\nStep 8:");
                        if is_step && !is_done && is_now {
                            is_done = true;
                            match end {
                                "q" => return Some("q"),
                                "ctrl-c twice" | "terminal" => drop(stop.send_replace(true)),
                                "link" => sim.drop_link(TRAINER),
                                "unplugged" => {
                                    sim.fail_connects(TRAINER, u32::MAX);
                                    sim.drop_link(TRAINER);
                                }
                                _ => panic!("asked for by a test"),
                            }
                        }
                        agreeable(line)
                    }),
                    ..Script::default()
                })
                .await;
                let what = format!("{legs:?} {end} {step}: {:?}", run.result);
                assert!(under_turning_legs(&run).is_empty(), "{what}");
                // Never a power, a resistance or a start: control asked for, a level road.
                for told in &run.control {
                    let is_level = told[..] == [0x11, 0, 0, 0, 0, 0, 0];
                    assert!(told[..] == [0x00] || is_level, "{what} {told:02x?}");
                }
                let is_released = run.control.last().is_some_and(|told| told[0] == 0x11);
                let says_plug = run.shown.iter().any(|l| l.ends_with(PLUG));
                assert!(is_released || says_plug, "{what}");
                assert!(!run.sim.is_connected(TRAINER), "{what}");
            }
        }
    }
}

/// Step 9 greets the trainer once more after it was switched off and on: whatever a hello does
/// is done again, and the gear may be stored. So the last word has to be to switch it off again.
#[tokio::test(start_paused = true)]
#[ignore = "open: after step 9 it is not said that the trainer has to be switched off once more"]
async fn the_last_word_is_to_switch_the_trainer_off_and_on_once_more() {
    let run = run(Script::default()).await;
    let is_done = |line: &String| line.contains("The trial is done");
    let last = run.shown.iter().position(is_done).unwrap();
    let said = run.shown[last..].join(" ");
    assert!(said.contains("off and on"), "{said}");
}
