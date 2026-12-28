//! From the independent review of what is remembered of a trainer's flywheel (`bb39008`), 2026-12-28: through the whole
//! chain, what a ride leaves to the next one and what it does with journals that are damaged, long or not to be read.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::fs;
use std::sync::{Arc, mpsc};
use std::time::Duration;

use coach_core::gears::GearsConfig;
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::units::{GradePercent, Watts};
use coach_devices::control::Load;
use coach_devices::hub::{DeviceHub, HubOptions, found};
use coach_devices::transport::sim::{PEDALS, SimTransport};
use coach_record::flywheel;
use coach_record::journal::{Body, Entry};
use coach_record::store::{RideDir, RideStore};
use coach_session::{
    Beginning, Resumption, RideCommand, RideConfig, RideMode, Roles, Session, Setup, SleepMeter,
    StartError, WallClock,
};

struct Awake;

impl SleepMeter for Awake {
    fn slept(&self) -> Duration {
        Duration::ZERO
    }
}

async fn seconds(seconds: f64) {
    tokio::time::sleep(Duration::from_secs_f64(seconds)).await;
}

/// A trainer with one gear and a flywheel of so many kg, pedals and a strap, connected.
struct Bench {
    sim: SimTransport,
    hub: DeviceHub,
}

impl Bench {
    async fn new(flywheel: f64) -> Self {
        let sim = SimTransport::new(3).with_one_gear();
        sim.set_plant(RoadPlantConfig {
            flywheel,
            strength: 110.0,
            power: 250.0,
            ..RoadPlantConfig::default()
        });
        let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
        let mut scan = hub.scan().await.unwrap();
        for _ in 0..3 {
            hub.remember(found(&scan.recv().await.unwrap()));
        }
        drop(scan);
        sim.set_cadence(0.0);
        // The sensors tell something every full second. A ride does not begin at the very same moment: then a thread that reads
        // files as it starts would decide what comes first, what they tell or the legs.
        seconds(120.4).await;
        Self { sim, hub }
    }

    fn setup(&self, store: &RideStore, gears: bool, shown: Option<f64>) -> Setup {
        let mut config = RideConfig {
            weight_kg: Some(60.0),
            ftp: Some(Watts(190)),
            gears: gears.then(GearsConfig::default),
            ..RideConfig::default()
        };
        config.resistance.trainer.shown_flywheel = shown;
        Setup {
            beginning: Beginning::New,
            mode: RideMode::slope(GradePercent(1.0)),
            roles: Roles::of(&self.hub.states().borrow()),
            config,
            wall_clock: WallClock {
                now: "2026-12-26T17:00:00Z".parse().unwrap(),
                utc_offset_s: Some(3600),
            },
            sleep: Arc::new(Awake),
            store: store.clone(),
        }
    }

    async fn start(
        &self,
        store: &RideStore,
        gears: bool,
        shown: Option<f64>,
    ) -> Result<Session, StartError> {
        Session::start(&self.hub, self.setup(store, gears, shown)).await
    }
}

/// The ride is broken off as by a crash. Exactly a minute later its trainer is free and its journal is closed.
///
/// The journal is written on a thread of its own, in real time, of which the paused clock knows nothing: while a test only waits
/// for that thread, the clock leaps from one timer to the next, by some milliseconds or by minutes, as the disk is. So the
/// trainer is given its time first, and then the clock stands still until the journal is closed. What follows on the same bench
/// finds the sensors at the same point of their second each time, on which its orders depend.
async fn broken_off(session: Session) -> RideDir {
    let dir = session.dir().clone();
    session.abort();
    seconds(60.0).await;
    let _ = while_the_clock_stands(session.outcome()).await;
    dir
}

/// Waits for what needs none of the test's time. The paused clock does not go on by itself as long as a blocking task runs.
async fn while_the_clock_stands<T>(what: impl Future<Output = T>) -> T {
    let (done, is_done) = mpsc::channel::<()>();
    let stands = tokio::task::spawn_blocking(move || is_done.recv());
    let came = what.await;
    drop(done);
    let _ = stands.await;
    came
}

/// Of each line on the flywheel: who told the power, and the bound; and who is the meter of the ride.
fn lines(dir: &RideDir) -> (Vec<(u32, f64)>, u32) {
    let journal = dir.read_journal().unwrap();
    let pedals = journal
        .header()
        .devices
        .iter()
        .find(|device| device.name.as_deref() == Some(PEDALS));
    let pedals = pedals.unwrap().source;
    let entries: Vec<Entry> = journal.collect::<Result<_, _>>().unwrap();
    let of = entries.into_iter().filter_map(|entry| match entry.body {
        Body::Flywheel(shown) => Some((shown.meter, shown.at_most_kg)),
        _ => None,
    });
    (of.collect(), pedals)
}

fn ids(dir: &RideDir) -> (String, String) {
    let header = dir.read_journal().unwrap().header().clone();
    let of = |name: &str| {
        header
            .devices
            .iter()
            .find(|device| device.name.as_deref() == Some(name))
            .unwrap()
            .id
            .clone()
    };
    (of(coach_devices::transport::sim::TRAINER), of(PEDALS))
}

/// The pedals are gone for some seconds around a start, and the trainer tells the power of its brake in their place, which is far
/// less than what the wheel takes up. What is learned then is put down to whoever is the meter at the moment when it
/// is found, which is up to some seconds later.
#[tokio::test(start_paused = true)]
#[ignore = "figures only"]
async fn what_pedals_that_drop_out_leave_to_the_next_ride() {
    for flywheel in [20.0, 62.0] {
        for whole_turns in [false, true] {
            let (mut rides, mut under) = (0, Vec::new());
            for gone_at in [0.0, 0.5, 1.0, 1.5, 2.0, 3.0, 4.0] {
                for gone_for in [0.0, 1.0, 2.5, 4.0, 6.0] {
                    let root = tempfile::tempdir().unwrap();
                    let store = RideStore::new(root.path());
                    let bench = Bench::new(flywheel).await;
                    if whole_turns {
                        bench.sim.measure_whole_turns(PEDALS);
                    }
                    let session = bench.start(&store, true, None).await.unwrap();
                    session.send(RideCommand::Start);
                    bench.sim.set_cadence(85.0);
                    seconds(40.0).await;
                    bench.sim.set_cadence(0.0);
                    seconds(20.0).await;
                    bench.sim.set_cadence(85.0);
                    seconds(gone_at).await;
                    if gone_for > 0.0 {
                        bench.sim.mute(PEDALS, true);
                        seconds(gone_for).await;
                        bench.sim.mute(PEDALS, false);
                    }
                    seconds(30.0).await;
                    let (all, pedals) = lines(&broken_off(session).await);
                    let least = all
                        .iter()
                        .filter(|(meter, _)| *meter == pedals)
                        .map(|(_, most)| *most)
                        .fold(f64::INFINITY, f64::min);
                    rides += 1;
                    if least < flywheel {
                        under.push((gone_at, gone_for, least));
                    }
                }
            }
            println!(
                "{flywheel} kg, whole turns {whole_turns}: of {rides} rides {} leave less than the wheel weighs under the pedals: {under:?}",
                under.len()
            );
        }
    }
}

/// Whatever is in the folder of the rides, a ride starts, and begins with what can be read.
#[tokio::test(start_paused = true)]
async fn no_journal_keeps_a_ride_from_starting() {
    let root = tempfile::tempdir().unwrap();
    let store = RideStore::new(root.path().join("rides"));
    let ride = async || {
        let bench = Bench::new(8.0).await;
        let session = bench.start(&store, true, None).await.unwrap();
        session.send(RideCommand::Start);
        bench.sim.set_cadence(85.0);
        seconds(40.0).await;
        broken_off(session).await
    };
    let first = ride().await;
    let (trainer, meter) = ids(&first);
    let seen = || flywheel::shown(&store, &trainer, &meter).collect::<Vec<_>>();
    let known = seen();
    assert_eq!(known.len(), 1, "{known:?}");
    let good = fs::read_to_string(first.journal_path()).unwrap();
    let mut lines: Vec<&str> = good.lines().collect();
    let line = *lines
        .iter()
        .rfind(|line| line.contains(r#""k":"flywheel""#))
        .unwrap();
    let at = line.find("at_most_kg").unwrap();
    let with = |most: &str| format!("{}at_most_kg\":{most}}}", &line[..at]);
    // What no ride writes, one after the other in a journal of its own.
    let odd = [
        with("null"),
        with("1e999"),
        with("\"9\""),
        with("-3.0"),
        with("0.0"),
        line[..at].to_owned(),
        "\u{0}".repeat(500),
    ];
    for (n, odd) in odd.iter().enumerate() {
        let dir = root.path().join(format!("rides/2026-12-27T10-00-0{n}Z"));
        fs::create_dir_all(&dir).unwrap();
        lines.retain(|line| !line.contains(r#""k":"flywheel""#));
        fs::write(
            dir.join("journal.jsonl"),
            [&lines.join("\n"), odd.as_str(), ""].join("\n"),
        )
        .unwrap();
    }
    for (name, bytes) in [
        ("a", &b""[..]),
        ("b", b"\n\n\n"),
        ("c", b"{}"),
        ("d", &[0xff; 3000]),
    ] {
        let dir = root.path().join(format!("rides/2026-12-28T10-00-0{name}Z"));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("journal.jsonl"), bytes).unwrap();
    }
    // A bound that no wheel has is none: what the good ride has shown is remembered. (At the time of the review it was less
    // than any other, stood for all of the five, and was no memory.)
    let all = seen();
    assert_eq!(all, known);
    assert_eq!(
        coach_core::flywheel::remembered(all),
        known.first().copied()
    );
    ride().await;
}

/// A damaged line changes no order: the next ride is told, order for order, what it is told if the good line stands alone. And a
/// journal of which nothing but the damaged line is left is as none. (Second look, 2026-12-28.)
#[tokio::test(start_paused = true)]
async fn a_damaged_line_changes_no_order() {
    let mut told = Vec::new();
    for damaged in [None, Some("0.0"), Some("-3.0"), Some("2.4")] {
        for keeps_the_good in [true, false] {
            let root = tempfile::tempdir().unwrap();
            let store = RideStore::new(root.path());
            let mut second = Vec::new();
            for ride in 0..2 {
                let bench = Bench::new(8.0).await;
                let mut setup = bench.setup(&store, true, None);
                // A soft rider, down a little: there the first orders tell whether the wheel is thought to be a light one.
                bench.sim.set_plant(RoadPlantConfig {
                    flywheel: 8.0,
                    ..RoadPlantConfig::default()
                });
                setup.mode = RideMode::slope(GradePercent(-1.0));
                let session = Session::start(&bench.hub, setup).await.unwrap();
                let begun = tokio::time::Instant::now();
                session.send(RideCommand::Start);
                for (rides, rests) in [(30.0, 5.0), (30.0, 0.0)] {
                    bench.sim.set_cadence(85.0);
                    seconds(rides).await;
                    bench.sim.set_cadence(0.0);
                    seconds(rests).await;
                }
                let dir = broken_off(session).await;
                if ride == 1 {
                    let loads = bench.sim.loads().into_iter();
                    second = loads
                        .map(|held| (held.at.duration_since(begun), held.load))
                        .collect();
                    continue;
                }
                let text = fs::read_to_string(dir.journal_path()).unwrap();
                let is_bound = |line: &&str| line.contains(r#""k":"flywheel""#);
                let bound = text.lines().rfind(is_bound).unwrap();
                let at = bound.find("at_most_kg").unwrap();
                let mut lines: Vec<String> = text
                    .lines()
                    .filter(|line| keeps_the_good || !is_bound(line))
                    .map(str::to_owned)
                    .collect();
                lines.extend(damaged.map(|most| format!("{}at_most_kg\":{most}}}", &bound[..at])));
                fs::write(dir.journal_path(), lines.join("\n") + "\n").unwrap();
            }
            told.push((keeps_the_good, damaged, second));
        }
    }
    assert!(
        told[0].2 != told[1].2,
        "what is remembered changes nothing here"
    );
    for (keeps_the_good, damaged, second) in &told {
        let as_if = usize::from(!keeps_the_good);
        assert!(*second == told[as_if].2, "{damaged:?}, {keeps_the_good}");
    }
}

/// A ride that is carried on after a crash begins with what its own first part has shown: every order is the one of a ride that is
/// told so, and not the one of a ride that is told of a usual wheel.
#[tokio::test(start_paused = true)]
async fn a_ride_carried_on_begins_with_its_own_first_part() {
    let mut told = Vec::new();
    let mut shown = None;
    for how in 0..3 {
        let root = tempfile::tempdir().unwrap();
        let store = RideStore::new(root.path());
        let bench = Bench::new(8.0).await;
        let set_off = tokio::time::Instant::now();
        let session = bench.start(&store, true, None).await.unwrap();
        session.send(RideCommand::Start);
        for (rides, rests) in [(30.0, 5.0), (30.0, 0.0)] {
            bench.sim.set_cadence(85.0);
            seconds(rides).await;
            bench.sim.set_cadence(0.0);
            seconds(rests).await;
        }
        let (all, _) = lines(&broken_off(session).await);
        shown = shown.or(all.last().map(|(_, most)| *most));
        let ride = store.unfinished().unwrap().remove(0);
        let set = [None, shown, Some(80.0)][how];
        let mut setup = bench.setup(&store, true, set);
        setup.beginning = Beginning::CarryOn {
            ride,
            how: Resumption::default(),
        };
        setup.wall_clock.now = "2026-12-26T17:10:00Z".parse().unwrap();
        let begun = tokio::time::Instant::now();
        let session = Session::start(&bench.hub, setup).await.unwrap();
        bench.sim.set_cadence(85.0);
        seconds(20.0).await;
        let _ = broken_off(session).await;
        let loads = bench.sim.loads().into_iter();
        let later = loads.filter(|held| held.at >= begun);
        // Since the first part began: also the moment at which it is carried on has to be the same.
        let later = later.map(|held| (held.at.duration_since(set_off), held.load));
        told.push(later.collect::<Vec<_>>());
    }
    assert!(shown.is_some_and(|most| most < 20.0), "{shown:?}");
    assert!(told[0].len() > 5, "{told:?}");
    assert_eq!(told[0], told[1]);
    assert_ne!(told[0], told[2]);
}

/// With real gears nothing changes, whatever is remembered.
#[tokio::test(start_paused = true)]
async fn a_memory_is_nothing_to_real_gears() {
    let mut told = Vec::new();
    for shown in [None, Some(3.0), Some(30.0)] {
        let root = tempfile::tempdir().unwrap();
        let bench = Bench::new(10.0).await;
        let session = bench
            .start(&RideStore::new(root.path()), false, shown)
            .await
            .unwrap();
        let begun = tokio::time::Instant::now();
        session.send(RideCommand::Start);
        for (rides, rests) in [(20.0, 4.0), (30.0, 8.0), (20.0, 0.0)] {
            bench.sim.set_cadence(85.0);
            seconds(rides).await;
            bench.sim.set_cadence(0.0);
            seconds(rests).await;
        }
        let _ = broken_off(session).await;
        let loads: Vec<(Duration, Option<Load>)> = bench
            .sim
            .loads()
            .into_iter()
            .map(|held| (held.at.duration_since(begun), held.load))
            .collect();
        assert!(loads.len() > 5);
        told.push(loads);
    }
    assert_eq!(told[0], told[1]);
    assert_eq!(told[0], told[2]);
}

/// How long the last thirty rides take to be read: three hours each, a line for every sample of three devices.
#[test]
#[ignore = "figures only"]
fn how_long_the_last_rides_take_to_be_read() {
    let root = tempfile::tempdir_in("/var/tmp").unwrap();
    let store = RideStore::new(root.path());
    let line = |second: u32, n: u32| match n {
        0 => format!(
            r#"{{"t":{},"k":"power","src":1,"w":{}}}"#,
            second * 1000,
            150 + second % 90
        ),
        1 => format!(
            r#"{{"t":{},"k":"cadence","src":1,"rpm":{}.0}}"#,
            second * 1000 + 3,
            80 + second % 9
        ),
        2 => format!(
            r#"{{"t":{},"k":"speed","src":0,"mps":{}.25}}"#,
            second * 1000 + 130,
            7 + second % 4
        ),
        3 => format!(
            r#"{{"t":{},"k":"power","src":0,"w":{}}}"#,
            second * 1000 + 131,
            150 + second % 90
        ),
        4 => format!(
            r#"{{"t":{},"k":"heart_rate","src":2,"bpm":{}}}"#,
            second * 1000 + 500,
            120 + second % 40
        ),
        5 => format!(
            r#"{{"t":{},"k":"position","distance_m":{}.5,"altitude_m":120.25,"speed_mps":8.125}}"#,
            second * 1000 + 600,
            second * 8
        ),
        6 => format!(
            r#"{{"t":{},"k":"command","road":{{"wind":0.0,"grade":1.25,"rolling":0.004,"resistance":0.51}}}}"#,
            second * 1000 + 700
        ),
        _ => format!(
            r#"{{"t":{},"k":"race_place","place":{},"of":21,"ahead_m":12.5,"behind_m":3.75}}"#,
            second * 1000 + 800,
            second % 21
        ),
    };
    let athlete = coach_record::journal::Athlete {
        ftp_w: 200,
        weight_kg: None,
    };
    let header = coach_record::journal::Header::new(
        "test",
        "2026-11-01T17:00:00Z".parse().unwrap(),
        athlete,
    );
    let (first, writer) = store.create(&header).unwrap();
    drop(writer);
    let header = fs::read_to_string(first.journal_path())
        .unwrap()
        .trim_end()
        .to_owned();
    first.delete().unwrap();
    let mut bytes = 0;
    for ride in 0..30 {
        let dir = root
            .path()
            .join(format!("2026-11-{:02}T17-00-00Z", ride + 1));
        fs::create_dir_all(&dir).unwrap();
        let mut text = header.clone();
        for second in 0..3 * 3600 {
            for n in 0..8 {
                text.push('\n');
                text.push_str(&line(second, n));
            }
        }
        bytes += text.len();
        fs::write(dir.join("journal.jsonl"), text).unwrap();
    }
    println!("in {}", root.path().display());
    for cached in [true, true, false, false] {
        if !cached {
            for ride in store.rides().unwrap() {
                let of = format!("of={}", ride.journal_path().display());
                let done = std::process::Command::new("dd")
                    .args([
                        "if=/dev/null",
                        &of,
                        "oflag=nocache",
                        "conv=notrunc,fdatasync",
                        "count=0",
                    ])
                    .output();
                assert!(done.unwrap().status.success());
            }
        }
        let begins = std::time::Instant::now();
        let count = flywheel::shown(&store, "a", "m").count();
        println!(
            "cached {cached}: {count} found in {} MB: {:?}",
            bytes / 1_000_000,
            begins.elapsed()
        );
    }
}
