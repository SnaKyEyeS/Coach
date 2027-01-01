//! A pause while the system's message bus is slow or falls silent at the worst moment: the app
//! is making a new connection to it (as after a fault of the adapter), and an earlier
//! connection has ended and is let go of, which is on the ride's thread.
//!
//! libdbus has locks of the whole process, and takes one wherever it looks at a connection that
//! has ended. A connection that is made under that lock keeps the ride's thread waiting for as
//! long as it takes, whatever thread makes it: `bluez-async` did that before 0.9.2.
//!
//! The bus is a socket of this test's own: nothing of the computer's own is asked. Each case has
//! a process of its own, for the lock is the process's, and the address is told by a variable.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

mod common;

use std::io::{Read, Write};
use std::os::unix::net::{UnixListener, UnixStream};
use std::process::Command;
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_app_core::{App, RideThread};
use coach_core::model::ProfileValue;
use coach_devices::hub::Link;
use coach_devices::transport::BleTransport;
use coach_devices::transport::sim::SimTransport;

const ADDRESS: &str = "DBUS_SYSTEM_BUS_ADDRESS";
const CASE: &str = "COACH_TEST_BUS";

/// What the bus does to those who come.
struct Bus {
    /// So many have come.
    came: AtomicUsize,
    /// From this one on it answers nobody.
    silent_from: AtomicUsize,
    /// It takes so long to answer the first word, in milliseconds.
    takes: AtomicU64,
    streams: Mutex<Vec<UnixStream>>,
    /// From this one on it does not even greet.
    mute_from: AtomicUsize,
    /// So many have gone.
    left: AtomicUsize,
    /// How many wait for the answer to their first word now.
    asking: AtomicUsize,
    /// How many have asked for the adapters. They get no answer.
    asked: AtomicUsize,
}

impl Bus {
    fn at(socket: &str) -> Arc<Self> {
        let bus = Arc::new(Self {
            came: AtomicUsize::new(0),
            silent_from: AtomicUsize::new(usize::MAX),
            takes: AtomicU64::new(0),
            mute_from: AtomicUsize::new(usize::MAX),
            left: AtomicUsize::new(0),
            streams: Mutex::default(),
            asking: AtomicUsize::new(0),
            asked: AtomicUsize::new(0),
        });
        let listener = UnixListener::bind(socket).unwrap();
        let here = Arc::clone(&bus);
        std::thread::spawn(move || {
            for stream in listener.incoming() {
                let stream = stream.unwrap();
                let number = here.came.fetch_add(1, Ordering::SeqCst);
                here.streams
                    .lock()
                    .unwrap()
                    .push(stream.try_clone().unwrap());
                let bus = Arc::clone(&here);
                std::thread::spawn(move || {
                    bus.talk(stream, number);
                    bus.left.fetch_add(1, Ordering::SeqCst);
                });
            }
        });
        bus
    }

    /// Until the other end is gone.
    fn talk(&self, mut stream: UnixStream, number: usize) -> Option<()> {
        loop {
            let mut line = Vec::new();
            while !line.ends_with(b"\r\n") {
                let mut byte = [0];
                stream.read_exact(&mut byte).ok()?;
                line.push(byte[0]);
            }
            let line = String::from_utf8_lossy(&line);
            if line.contains("AUTH") {
                if number >= self.mute_from.load(Ordering::SeqCst) {
                    self.asking.fetch_add(1, Ordering::SeqCst);
                    std::thread::park();
                }
                stream
                    .write_all(b"OK 0123456789abcdef0123456789abcdef\r\n")
                    .ok()?;
            } else if line.starts_with("NEGOTIATE") {
                stream.write_all(b"AGREE_UNIX_FD\r\n").ok()?;
            } else if line.starts_with("BEGIN") {
                break;
            }
        }
        loop {
            let mut head = [0; 16];
            stream.read_exact(&mut head).ok()?;
            let number_at = |at: usize| u32::from_le_bytes(head[at..at + 4].try_into().unwrap());
            let rest = number_at(12).next_multiple_of(8) + number_at(4);
            let mut body = vec![0; rest as usize];
            stream.read_exact(&mut body).ok()?;
            let text = String::from_utf8_lossy(&body);
            if text.contains("GetManagedObjects") {
                self.asked.fetch_add(1, Ordering::SeqCst);
            }
            if !text.contains("Hello") {
                continue;
            }
            self.asking.fetch_add(1, Ordering::SeqCst);
            if number >= self.silent_from.load(Ordering::SeqCst) {
                std::thread::park();
            }
            std::thread::sleep(Duration::from_millis(self.takes.load(Ordering::SeqCst)));
            self.asking.fetch_sub(1, Ordering::SeqCst);
            // An answer with a name: little endian, wants none itself, the first version.
            let mut answer = vec![b'l', 2, 1, 1];
            answer.extend(9_u32.to_le_bytes());
            answer.extend(1_u32.to_le_bytes());
            answer.extend(15_u32.to_le_bytes());
            answer.extend([5, 1, b'u', 0]);
            answer.extend(number_at(8).to_le_bytes());
            answer.extend([8, 1, b'g', 0, 1, b's', 0, 0]);
            answer.extend(b"\x04\0\0\0:1.1\0");
            stream.write_all(&answer).ok()?;
        }
    }

    fn end(&self, number: usize) {
        let streams = self.streams.lock().unwrap();
        streams[number].shutdown(std::net::Shutdown::Both).unwrap();
    }
}

fn until(limit: Duration, holds: impl Fn() -> bool) -> Option<Duration> {
    let begun = Instant::now();
    while begun.elapsed() < limit {
        if holds() {
            return Some(begun.elapsed());
        }
        std::thread::sleep(Duration::from_micros(200));
    }
    None
}

const LONG: Duration = Duration::from_secs(6);

/// How long a pause took, asked while this happens, or the longest that the ride's thread stood
/// still, for an end and every order wait for that as well. None: not within some seconds.
fn pause_in(case: &str, socket: &str) -> Option<Duration> {
    let bus = Bus::at(socket);
    let shared = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let rides = RideThread::start().unwrap();
    let app = {
        let _inside = shared.enter();
        let mut options = common::options(&root, &sim, common::clock(common::TODAY));
        options.rides = Some(rides.handle().clone());
        App::attach(options).unwrap()
    };
    shared.block_on(async {
        for value in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
            app.set_figure(value, None).await.unwrap();
        }
        app.search_devices().await.unwrap();
        let mut devices = app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        for near in found.unwrap().nearby.iter() {
            app.remember_device(&*near.address).await.unwrap();
        }
        app.stop_search().await.unwrap();
        let mut states = app.hub().states();
        let there = states.wait_for(|states| states.iter().all(|s| s.link == Link::Connected));
        drop(there.await.unwrap());
        app.choose(RideChoice::Slope(4.0)).await.unwrap();
        app.start_ride().await.unwrap();
        while sim.load().is_none() {
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
        tokio::time::sleep(Duration::from_secs(3)).await;
    });

    // One that is connected, and waits for the bus to tell it of adapters.
    let old = rides
        .handle()
        .spawn(async { BleTransport::new().await.err() });
    assert!(until(LONG, || bus.asked.load(Ordering::SeqCst) == 1).is_some());
    let connected = bus.came.load(Ordering::SeqCst) - 1;
    match case {
        "silent" | "silent, the old one alive" => {
            bus.silent_from.store(connected + 1, Ordering::SeqCst);
        }
        "mute" => bus.mute_from.store(connected + 1, Ordering::SeqCst),
        // It answers whoever comes next, and nobody after that. One connection is made for a
        // try; should there ever be two again, the second finds a silent bus.
        "silent between the two" => bus.silent_from.store(connected + 2, Ordering::SeqCst),
        "slow" => bus.takes.store(1500, Ordering::SeqCst),
        "silent later" => {}
        case => panic!("{case}"),
    }
    let _new = rides
        .handle()
        .spawn(async { BleTransport::new().await.err() });
    match case {
        // The new one waits for its name while the first ends: else nothing is tried.
        "silent" | "slow" | "mute" | "silent, the old one alive" => {
            assert!(until(LONG, || bus.asking.load(Ordering::SeqCst) == 1).is_some());
        }
        // Both are connected.
        case => {
            assert!(until(LONG, || bus.asked.load(Ordering::SeqCst) == 2).is_some());
            if case == "silent later" {
                bus.silent_from.store(0, Ordering::SeqCst);
            }
        }
    }
    std::thread::sleep(Duration::from_millis(100));
    let stood_still = Arc::new(AtomicU64::new(0));
    let longest = Arc::clone(&stood_still);
    rides.handle().spawn(async move {
        loop {
            let begun = Instant::now();
            tokio::time::sleep(Duration::from_millis(2)).await;
            let took = u64::try_from(begun.elapsed().as_micros()).unwrap();
            longest.fetch_max(took, Ordering::SeqCst);
        }
    });
    // And now the first one ends, and its last user lets go of it.
    if case != "silent, the old one alive" {
        bus.end(connected);
    }
    old.abort();
    std::thread::sleep(Duration::from_millis(20));
    assert!(sim.load().is_some());
    app.act(RideAction::Pause);
    let took = until(LONG, || sim.load().is_none());
    if case == "silent, the old one alive" {
        // Closed by its last user, on the ride's thread, and by nobody else.
        assert!(until(LONG, || bus.left.load(Ordering::SeqCst) == 1).is_some());
    }
    // Longer than the slow bus takes.
    std::thread::sleep(Duration::from_secs(2));
    let stood_still = Duration::from_micros(stood_still.load(Ordering::SeqCst));
    assert!(stood_still > Duration::ZERO);
    took.map(|took| took.max(stood_still))
}

/// This case, in a process of its own.
fn try_it(test: &str, case: &str) -> Option<Duration> {
    if let (Ok(case), Ok(address)) = (std::env::var(CASE), std::env::var(ADDRESS)) {
        let took = pause_in(&case, address.strip_prefix("unix:path=").unwrap());
        println!("took {}", took.map_or(-1, |took| took.as_micros() as i64));
        // What still waits for the bus has nothing to lose.
        std::process::exit(0);
    }
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("bus");
    let said = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", test, "--include-ignored", "--nocapture"])
        .env(CASE, case)
        .env(ADDRESS, format!("unix:path={}", socket.display()))
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&said.stdout);
    let took = text.lines().find_map(|line| line.split("took ").nth(1));
    let Some(took) = took else {
        panic!("{text}\n{}", String::from_utf8_lossy(&said.stderr));
    };
    let took: i64 = took.trim().parse().unwrap();
    let took = u64::try_from(took).ok().map(Duration::from_micros);
    println!("{case}: a pause takes {took:?}");
    took
}

const SOON: Duration = Duration::from_millis(500);

#[test]
fn a_bus_that_is_silent_while_an_earlier_connection_ends_keeps_no_pause_waiting() {
    let test = "a_bus_that_is_silent_while_an_earlier_connection_ends_keeps_no_pause_waiting";
    assert!(try_it(test, "silent").is_some_and(|took| took < SOON));
}

#[test]
fn a_bus_that_falls_silent_once_everything_is_connected_keeps_no_pause_waiting() {
    let test = "a_bus_that_falls_silent_once_everything_is_connected_keeps_no_pause_waiting";
    assert!(try_it(test, "silent later").is_some_and(|took| took < SOON));
}

#[test]
fn a_slow_bus_keeps_no_pause_waiting_while_an_earlier_connection_ends() {
    let test = "a_slow_bus_keeps_no_pause_waiting_while_an_earlier_connection_ends";
    assert!(try_it(test, "slow").is_some_and(|took| took < SOON));
}

#[test]
fn a_bus_that_falls_silent_between_the_two_connections_keeps_no_pause_waiting() {
    let test = "a_bus_that_falls_silent_between_the_two_connections_keeps_no_pause_waiting";
    assert!(try_it(test, "silent between the two").is_some_and(|took| took < SOON));
}

/// It lets the new one in and does not greet it: libdbus waits for that in another place.
#[test]
fn a_bus_that_does_not_even_greet_keeps_no_pause_waiting() {
    let test = "a_bus_that_does_not_even_greet_keeps_no_pause_waiting";
    assert!(try_it(test, "mute").is_some_and(|took| took < SOON));
}

/// From 0.9.2 on the last user of a session closes its connection, one that is well too.
#[test]
fn an_earlier_connection_that_is_well_is_closed_while_the_bus_is_silent_and_holds_no_pause() {
    let test =
        "an_earlier_connection_that_is_well_is_closed_while_the_bus_is_silent_and_holds_no_pause";
    assert!(try_it(test, "silent, the old one alive").is_some_and(|took| took < SOON));
}
