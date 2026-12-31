//! From the independent read of two changes: how what is shown of the devices is published,
//! and what a ride in progress feels of it; and the start of a ride with a world, asked for
//! once the world is built.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use coach_app_core::ftp_test::FtpProtocol;
use coach_app_core::prepare::{Place, RideChoice};
use coach_app_core::ride::RideAction;
use coach_app_core::{App, DeviceSource};
use coach_core::model::ProfileValue;
use coach_core::model::settings::{SettingValue, VIRTUAL_GEARS};
use coach_core::workout::{Step, Target, Workout};
use coach_devices::control::Load;
use coach_devices::hub::Link;
use coach_devices::transport::sim::{HEART_RATE, SimTransport, TRAINER};
use coach_devices::transport::{Connection, DeviceId, Scan, Transport, TransportError};
use common::{Bench, make_worlds};

fn seconds(seconds: u64) -> Duration {
    Duration::from_secs(seconds)
}

// ---- 1. What is shown of the devices, and a ride in progress ----------------

/// Stops whoever makes the home page, in the middle of it and inside a read of the store: the
/// page asks what day it is. As a disk that is slow, or another program that writes, would.
#[derive(Default)]
struct Hold {
    is_armed: AtomicBool,
    /// When it was held, from and until.
    held: Mutex<Option<(Instant, Option<Instant>)>>,
}

const HELD: Duration = Duration::from_secs(3);

impl Hold {
    fn pass(&self) {
        if !self.is_armed.load(Ordering::SeqCst) {
            return;
        }
        let stack = std::backtrace::Backtrace::force_capture().to_string();
        if !stack.contains("home::load") || !self.is_armed.swap(false, Ordering::SeqCst) {
            return;
        }
        *self.held.lock().unwrap() = Some((Instant::now(), None));
        std::thread::sleep(HELD);
        self.held.lock().unwrap().as_mut().unwrap().1 = Some(Instant::now());
    }

    fn is_held(&self) -> bool {
        matches!(*self.held.lock().unwrap(), Some((_, None)))
    }

    fn is_over(&self) -> bool {
        matches!(*self.held.lock().unwrap(), Some((_, Some(_))))
    }
}

/// Finds what is around again and again, as a real scan does; the simulated one tells it once.
struct Chatty(SimTransport);

#[async_trait::async_trait]
impl Transport for Chatty {
    async fn scan(&self) -> Result<Scan, TransportError> {
        let (sender, receiver) = tokio::sync::mpsc::unbounded_channel();
        let sim = self.0.clone();
        tokio::spawn(async move {
            while !sender.is_closed() {
                let Ok(mut scan) = sim.scan().await else {
                    break;
                };
                tokio::time::sleep(Duration::from_millis(20)).await;
                while let Ok(found) = scan.try_recv() {
                    let _ = sender.send(found);
                }
            }
        });
        Ok(receiver)
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        self.0.connect(id).await
    }
}

/// What goes on besides while the home page is made.
#[derive(Clone, Copy, PartialEq)]
enum Besides {
    Nothing,
    /// A search is asked for.
    SearchAsked,
    /// A search is on and finds devices all the time, the strap's link is lost again and
    /// again, and the rider asks for things that need the store.
    Everything,
}

/// The longest that the ride's session showed nothing new, before the home page was held and
/// while it was. On a runtime as the host's: two threads for all that is not a job.
fn longest_silence_of_a_ride(besides: Besides) -> (Duration, Duration) {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let hold = Arc::new(Hold::default());
    let sim = SimTransport::new(3).with_shifters();
    let result = runtime.block_on(async {
        let root = tempfile::tempdir().unwrap();
        let mut options = common::options(&root, &sim, common::clock(common::TODAY));
        options.devices = DeviceSource::Other(Arc::new(Chatty(sim.clone())));
        let (clock, held) = (Arc::clone(&options.clock), Arc::clone(&hold));
        options.clock = Arc::new(move || {
            held.pass();
            clock()
        });
        let app = App::attach(options).unwrap();
        for value in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
            app.set_figure(value, None).await.unwrap();
        }
        app.search_devices().await.unwrap();
        let mut devices = app.devices();
        for name in ["SIM Trainer", "SIM Pedals", "SIM HR Strap"] {
            let found = devices.until(|state| state.nearby.iter().any(|near| near.name == name));
            let found = found.await.unwrap();
            let near = found.nearby.iter().find(|near| near.name == name);
            let address = near.unwrap().address.clone();
            app.remember_device(address).await.unwrap();
        }
        app.stop_search().await.unwrap();
        let mut states = app.hub().states();
        let there = |states: &Arc<[coach_devices::hub::DeviceState]>| {
            states.iter().filter(|s| s.link == Link::Connected).count() == 3
        };
        states.wait_for(there).await.unwrap();
        app.choose(RideChoice::Slope(3.0)).await.unwrap();
        app.start_ride().await.unwrap();
        tokio::time::sleep(seconds(4)).await;

        let mut snapshots = app.session_snapshots().unwrap();
        let (done, is_done) = std::sync::mpsc::channel::<()>();
        let watched = Arc::clone(&hold);
        // A thread of its own: it sees also when the runtime stands still.
        let watcher = std::thread::spawn(move || {
            let (mut before, mut during) = (Duration::ZERO, Duration::ZERO);
            let mut last = Instant::now();
            while is_done.try_recv().is_err() {
                if snapshots.has_changed().unwrap_or(false) {
                    snapshots.borrow_and_update();
                    last = Instant::now();
                }
                let silence = if watched.is_held() {
                    &mut during
                } else {
                    &mut before
                };
                *silence = (*silence).max(last.elapsed());
                if watched.is_over() {
                    break;
                }
                std::thread::sleep(Duration::from_millis(2));
            }
            (before, during)
        });
        tokio::time::sleep(seconds(3)).await;
        if besides == Besides::Everything {
            app.search_devices().await.unwrap();
            // The shifters are around and not remembered.
            let found = devices.until(|state| !state.nearby.is_empty()).await;
            assert!(found.is_some());
        }
        hold.is_armed.store(true, Ordering::SeqCst);
        // The rider's weight is on that page.
        let figure = app.set_figure(ProfileValue::Weight(61.0), None);
        let started = Instant::now();
        while !hold.is_held() {
            assert!(started.elapsed() < seconds(20), "the page is not made");
            std::thread::sleep(Duration::from_millis(1));
        }
        let mut asked = Vec::new();
        match besides {
            Besides::Nothing => {}
            Besides::SearchAsked => asked.push(app.search_devices()),
            Besides::Everything => {
                while hold.is_held() {
                    sim.drop_link(HEART_RATE);
                    asked.push(app.choose(RideChoice::Free));
                    std::thread::sleep(Duration::from_millis(50));
                }
            }
        }
        // Not a wait of tokio's: it may be standing still.
        let silences = watcher.join().unwrap();
        for asked in asked {
            asked.await.unwrap();
        }
        drop(done);
        figure.await.unwrap();
        app.close().await;
        silences
    });
    runtime.shutdown_timeout(seconds(5));
    result
}

/// The control loop tells the trainer what to hold, and shares the host's two threads with
/// every other task. None of them may stand still on such a thread: with two that did,
/// nothing of the ride ran for as long as the page was made.
fn a_ride_keeps_its_pace(besides: Besides) {
    let (before, during) = longest_silence_of_a_ride(besides);
    println!("silent for {before:?} before, {during:?} while the home page was made");
    // Its pace is a quarter of a second.
    assert!(during < seconds(1), "{before:?} before, {during:?} during");
}

#[test]
fn a_ride_does_not_wait_while_the_home_page_is_made() {
    a_ride_keeps_its_pace(Besides::Nothing);
}

#[test]
fn a_ride_does_not_wait_while_the_home_page_is_made_and_devices_are_searched() {
    a_ride_keeps_its_pace(Besides::SearchAsked);
}

#[test]
fn a_ride_does_not_wait_while_everything_else_is_busy_and_the_store_is_slow() {
    a_ride_keeps_its_pace(Besides::Everything);
}

/// The devices found by a search and the interrupted rides, under stress; that an older look
/// is never published over a newer one is tested step by step in `devices.rs`. Devices come and go while pages are made; in the end each says what
/// the hub does. A device that is remembered while it is being found is at no moment among
/// those found. (One that is forgotten may be in both lists until that is shown: it is
/// found anew before its card goes.)
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn what_a_search_found_and_an_interrupted_ride_end_with_the_devices_as_they_are() {
    let bench = Bench::ready().await;
    bench.app.choose(RideChoice::Free).await.unwrap();
    bench.app.start_ride().await.unwrap();
    bench.ride_for(seconds(3)).await;
    let root = bench.crashed();
    bench.app.act(RideAction::Discard);
    bench.end().await;
    bench.app.close().await;

    let sim = SimTransport::new(3).with_shifters();
    let app = common::open(&root, &sim, common::clock(common::TODAY));
    let mut launched = app.launched();
    let is_offered = |state: &coach_app_core::launch::LaunchState| {
        let ride = state.unfinished.first();
        ride.is_some_and(|ride| ride.carrying_on.is_some())
    };
    launched.until(is_offered).await.unwrap();
    let known = app.hub().known();
    // Not the trainer: it is being freed of the ride that was interrupted.
    let pedals = known.iter().find(|d| d.name == "SIM Pedals").unwrap();
    let (is_over, mut devices) = (Arc::new(AtomicBool::new(false)), app.devices());
    let over = Arc::clone(&is_over);
    // From when the forgotten pedals are shown as forgotten, until it is forgotten again.
    let is_watched = Arc::new(AtomicBool::new(false));
    let watched = Arc::clone(&is_watched);
    let looker = tokio::spawn(async move {
        let mut looks = 0;
        while !over.load(Ordering::SeqCst) {
            let was_watched = watched.load(Ordering::SeqCst);
            let shown = devices.latest();
            if was_watched && watched.load(Ordering::SeqCst) {
                for near in shown.nearby.iter() {
                    let mut cards = shown.remembered.iter();
                    assert!(cards.all(|card| card.address != near.address), "{near:?}");
                }
                looks += 1;
            }
            let _ = tokio::time::timeout(Duration::from_millis(5), devices.changed()).await;
        }
        looks
    });
    let mut shown = app.devices();
    for round in 0..60_u32 {
        app.search_devices().await.unwrap();
        is_watched.store(false, Ordering::SeqCst);
        // The same device is forgotten and used again, and its link is lost.
        app.forget_device(&*pedals.address).await.unwrap();
        let is_gone = shown.until(|state| {
            let mut cards = state.remembered.iter();
            cards.all(|card| card.address != pedals.address)
        });
        is_gone.await.unwrap();
        is_watched.store(true, Ordering::SeqCst);
        let weight = app.set_figure(ProfileValue::Weight(60.0 + f64::from(round % 7)), None);
        tokio::time::sleep(Duration::from_millis(u64::from(round % 5))).await;
        app.hub().remember(pedals.clone());
        sim.drop_link(TRAINER);
        weight.await.unwrap();
        tokio::time::sleep(Duration::from_millis(u64::from(round % 30))).await;
    }
    is_over.store(true, Ordering::SeqCst);
    assert!(looker.await.unwrap() > 60);
    app.stop_search().await.unwrap();
    // All that is said of the devices comes to rest once they are connected.
    let deadline = Instant::now() + seconds(30);
    loop {
        let states = Arc::clone(&app.hub().states().borrow());
        let connected = states.iter().filter(|s| s.link == Link::Connected).count();
        let shown = app.launched().latest();
        let on = shown.unfinished[0].carrying_on.as_ref().unwrap();
        let cards = app.devices().latest();
        let is_right = connected == states.len()
            && cards.remembered.len() == states.len()
            && on.missing.is_empty()
            && app.preparation().latest().devices.iter().all(|device| {
                let same = |other: &&coach_app_core::prepare::DeviceReadiness| {
                    other.role == device.role
                        && other.device == device.device
                        && other.connection == device.connection
                };
                on.devices.iter().any(|other| same(&other))
            });
        if is_right {
            break;
        }
        assert!(
            Instant::now() < deadline,
            "{:#?}\n{:#?}",
            on.devices,
            app.preparation().latest().devices
        );
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    app.close().await;
}

// ---- 2. A start that waits for the world ------------------------------------

/// A bench with the small worlds and the three devices, the legs at rest or turning.
async fn before_a_ride(ride: RideChoice, place: Option<Place>, gears: bool, legs: f64) -> Bench {
    let sim = SimTransport::new(3).with_one_gear();
    let mut bench = Bench::with(|root, options| {
        options.devices = DeviceSource::Other(Arc::new(sim.clone()));
        let worlds = root.path().join("worlds");
        make_worlds(&worlds);
        options.worlds = Some(worlds);
    });
    bench.sim = sim;
    bench.sim.set_cadence(legs);
    bench.set_rider(190).await;
    bench.connect().await;
    let gears = SettingValue::Bool(gears);
    let key = VIRTUAL_GEARS.spec.key;
    bench.app.set_setting(key, gears).await.unwrap();
    bench.app.choose(ride).await.unwrap();
    if let Some(place) = place {
        bench.app.choose_place(place).await.unwrap();
    }
    bench
}

fn round_hill() -> Option<Place> {
    Some(Place::World("round_hill".to_owned()))
}

/// Between the start and the first pedal stroke the trainer is told nothing at all, not even
/// that it is wanted: a start that is asked for later takes nothing from the rider.
#[tokio::test(start_paused = true)]
async fn a_trainer_is_told_nothing_until_the_legs_turn() {
    let steps = Workout::new("Steps").step(Step::new(seconds(600), Target::percent(90.0)));
    for (ride, place) in [
        (RideChoice::Free, round_hill()),
        (RideChoice::Race, round_hill()),
        (RideChoice::Slope(6.0), None),
        (RideChoice::Given(Box::new(steps)), round_hill()),
    ] {
        let bench = before_a_ride(ride.clone(), place, true, 0.0).await;
        bench.app.start_ride().await.unwrap();
        tokio::time::sleep(seconds(90)).await;
        assert_eq!(bench.sim.written(TRAINER).len(), 0, "{ride:?}");
        assert_eq!(bench.sim.load(), None, "{ride:?}");
        bench.sim.set_cadence(85.0);
        bench.ride_for(seconds(10)).await;
        assert!(bench.sim.load().is_some(), "{ride:?}");
        bench.app.act(RideAction::Save);
        bench.end().await;
        bench.app.close().await;
    }
}

/// What the trainer holds in the first half minute after the start, by the time from the
/// start on: the milliseconds, and the load in one figure (watts, or percent of slope).
async fn held_after_the_start(
    ride: RideChoice,
    place: Option<Place>,
    gears: bool,
    pedalled: Duration,
) -> Vec<(u64, f64)> {
    let bench = before_a_ride(ride, place, gears, 85.0).await;
    // In the wait for a world the legs turn a trainer that holds nothing.
    tokio::time::sleep(pedalled).await;
    assert_eq!(bench.sim.written(TRAINER).len(), 0);
    let started = tokio::time::Instant::now();
    let before = bench.sim.loads().len();
    bench.app.start_ride().await.unwrap();
    let mut held = Vec::new();
    let mut last = None;
    while started.elapsed() < seconds(30) {
        let load = bench.sim.load();
        if load != last {
            let figure = match load {
                Some(Load::Power(watts)) => f64::from(watts.0),
                Some(Load::Road(road)) => f64::from(road.grade.0),
                Some(Load::Level(_)) | None => 0.0,
            };
            held.push((started.elapsed().as_millis() as u64, figure));
            last = load;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
    assert!(bench.sim.loads().len() > before);
    bench.app.act(RideAction::Save);
    bench.end().await;
    bench.app.close().await;
    held
}

/// The largest load by each second after the start.
fn by_second(held: &[(u64, f64)]) -> Vec<f64> {
    let until = |second: u64| {
        let so_far = held.iter().filter(|(at, _)| *at <= second * 1000);
        so_far.map(|(_, load)| *load).fold(0.0, f64::max)
    };
    (1..=30).map(until).collect()
}

/// A rider who pedals while the world is built comes to the start with a wheel that turns
/// fast. What he is given then is no larger and comes no sooner than for one who presses
/// "Start" and pedals at once. Up to three seconds are left for the noise of the meters: on a
/// road that rises, one who is a wheel's turn further is there sooner.
#[tokio::test(start_paused = true)]
async fn legs_that_turned_during_the_wait_meet_no_larger_a_load() {
    let steps = Workout::new("Steps").step(Step::new(seconds(600), Target::percent(90.0)));
    let mut worse = Vec::new();
    for (name, ride, place, gears) in [
        ("free, gears", RideChoice::Free, round_hill(), true),
        ("free", RideChoice::Free, round_hill(), false),
        ("race, gears", RideChoice::Race, round_hill(), true),
        ("slope 6", RideChoice::Slope(6.0), None, false),
        (
            "workout",
            RideChoice::Given(Box::new(steps)),
            round_hill(),
            true,
        ),
    ] {
        let at_once =
            held_after_the_start(ride.clone(), place.clone(), gears, Duration::ZERO).await;
        let at_once = by_second(&at_once);
        for wait in [15, 60] {
            let waited = held_after_the_start(ride.clone(), place.clone(), gears, seconds(wait));
            let waited = by_second(&waited.await);
            println!("{name}, {wait} s\n  at once {at_once:.1?}\n  waited  {waited:.1?}");
            for (second, now) in waited.iter().enumerate() {
                let then = at_once[(second + 3).min(at_once.len() - 1)];
                if *now > then + 0.5 {
                    worse.push(format!(
                        "{name} after {wait} s, second {second}: {now} > {then}"
                    ));
                }
            }
        }
    }
    assert!(worse.is_empty(), "{worse:#?}");
}

// ---- A ramp that was stopped ------------------------------------------------

/// Rides the ramp for so long after a start at some fraction of a second, with a pause of
/// the legs in the second minute if wanted. The FTP that it gives.
async fn ramp_stopped_after(ridden: Duration, offset: Duration, rests: bool) -> Option<i16> {
    let test = RideChoice::FtpTest(FtpProtocol::Ramp);
    let bench = before_a_ride(test, None, false, 85.0).await;
    tokio::time::sleep(offset).await;
    bench.app.start_ride().await.unwrap();
    if rests {
        bench.ride_for(seconds(390)).await;
        bench.app.ask(RideAction::Pause).await.unwrap();
        tokio::time::sleep(Duration::from_millis(20_400)).await;
        bench.app.ask(RideAction::Resume).await.unwrap();
    }
    bench.ride_for(ridden).await;
    bench.app.act(RideAction::Save);
    let end = bench.end().await;
    bench.app.open_ride(end.ride.unwrap()).await.unwrap();
    let review = serde_json::to_value(&*bench.app.review().latest()).unwrap();
    assert!(review.to_string().contains("Ramp test"));
    let ftp = find(&review, "ftp_w");
    bench.app.close().await;
    ftp
}

/// The first figure of this name in an FTP test's result.
fn find(value: &serde_json::Value, name: &str) -> Option<i16> {
    match value {
        serde_json::Value::Object(fields) => {
            if fields.contains_key("best_w") {
                return fields.get(name)?.as_i64().map(|ftp| ftp as i16);
            }
            fields.values().find_map(|field| find(field, name))
        }
        serde_json::Value::Array(items) => items.iter().find_map(|item| find(item, name)),
        _ => None,
    }
}

/// A minute that was ridden whole is counted as one, wherever in a second the ride began and
/// though it was paused: the rule never takes a result from a test that went past it.
#[tokio::test(start_paused = true)]
async fn three_whole_minutes_of_a_ramp_always_count() {
    let warm_up = 300;
    let mut wrong = Vec::new();
    for offset in [0, 130, 250, 370, 510, 640, 770, 990] {
        for rests in [false, true] {
            let offset = Duration::from_millis(offset);
            let enough = ramp_stopped_after(seconds(warm_up + 182), offset, rests).await;
            if enough.is_none() {
                wrong.push(format!("{offset:?}, rests {rests}: no result"));
            }
        }
        let short =
            ramp_stopped_after(seconds(warm_up + 175), Duration::from_millis(offset), false);
        if let Some(ftp) = short.await {
            wrong.push(format!("{offset} ms: {ftp} W of 2:55"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
