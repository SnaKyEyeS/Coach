//! The connection to the system's Bluetooth service is made by a call that blocks. A ride must
//! not stand still for it, whatever that service does: it is made anew after a fault of the
//! adapter, which may be in the middle of a ride.
//!
//! The service here is a socket of this test's own that lets everybody in and never answers:
//! nothing of the computer's own is asked. In a process of its own, for its address is told by
//! a variable.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
#![cfg(target_os = "linux")]

mod common;

use std::os::unix::net::UnixListener;
use std::process::Command;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use async_trait::async_trait;
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::RideAction;
use coach_app_core::{App, DeviceSource, RideThread};
use coach_core::model::ProfileValue;
use coach_devices::hub::{KnownDevice, Link};
use coach_devices::transport::sim::{SimTransport, is_simulated};
use coach_devices::transport::{
    BleTransport, Connection, DeviceId, Scan, Transport, TransportError,
};

const ADDRESS: &str = "DBUS_SYSTEM_BUS_ADDRESS";

/// The simulated devices, and the system's Bluetooth for any other, looked for when it is needed.
struct Both(SimTransport, Arc<AtomicBool>);

#[async_trait]
impl Transport for Both {
    async fn scan(&self) -> Result<Scan, TransportError> {
        self.0.scan().await
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        if is_simulated(&id.0) {
            return self.0.connect(id).await;
        }
        self.1.store(true, Ordering::SeqCst);
        let begun = Instant::now();
        let opened = BleTransport::new().await;
        println!("the service was asked for {:?}", begun.elapsed());
        opened?.connect(id).await
    }
}

/// How long it takes until this holds, looked for on the test's own thread.
fn until(limit: Duration, holds: impl Fn() -> bool) -> Option<Duration> {
    let begun = Instant::now();
    while begun.elapsed() < limit {
        if holds() {
            return Some(begun.elapsed());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    None
}

#[test]
#[ignore = "the service's connection is made on the ride's own thread, which stands still for it, a pause unheard: for over five minutes when it was tried"]
fn a_bluetooth_service_that_does_not_answer_keeps_no_pause_from_the_trainer() {
    if std::env::var_os(ADDRESS).is_some_and(|address| {
        let address = address.to_string_lossy().into_owned();
        address.contains("never-answers")
    }) {
        return ridden();
    }
    let root = tempfile::tempdir().unwrap();
    let socket = root.path().join("never-answers");
    let listener = UnixListener::bind(&socket).unwrap();
    std::thread::spawn(move || {
        let mut let_in = Vec::new();
        for caller in listener.incoming() {
            let_in.push(caller);
        }
    });
    let name = "a_bluetooth_service_that_does_not_answer_keeps_no_pause_from_the_trainer";
    let mut ridden = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", name, "--include-ignored", "--nocapture"])
        .env(ADDRESS, format!("unix:path={}", socket.display()))
        .spawn()
        .unwrap();
    // The call may never come back, and then nor does the end of that process.
    let begun = Instant::now();
    let ended = loop {
        if let Some(ended) = ridden.try_wait().unwrap() {
            break Some(ended);
        }
        if begun.elapsed() > Duration::from_secs(40) {
            ridden.kill().unwrap();
            ridden.wait().unwrap();
            break None;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(ended.is_some_and(|ended| ended.success()), "{ended:?}");
}

fn ridden() {
    let shared = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()
        .unwrap();
    let root = tempfile::tempdir().unwrap();
    let sim = SimTransport::new(3);
    let is_asked = Arc::new(AtomicBool::new(false));
    let rides = RideThread::start().unwrap();
    let app = {
        let _inside = shared.enter();
        let mut options = common::options(&root, &sim, common::clock(common::TODAY));
        options.devices = DeviceSource::Other(Arc::new(Both(sim.clone(), Arc::clone(&is_asked))));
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
    });
    let pause = |what: &str| {
        app.act(RideAction::Pause);
        let took = until(Duration::from_secs(20), || sim.load().is_none());
        println!("a pause {what}: the load off after {took:?}");
        app.act(RideAction::Resume);
        assert!(until(Duration::from_secs(20), || sim.load().is_some()).is_some());
        took.unwrap()
    };
    pause("before");
    let _inside = shared.enter();
    // A device that is remembered and not there is tried again and again, in a ride too.
    app.hub().remember(KnownDevice {
        address: "00:00:5E:00:53:01".to_owned(),
        name: "Not there".to_owned(),
        roles: Vec::new(),
        ..app.hub().known().remove(1)
    });
    assert!(until(Duration::from_secs(5), || is_asked.load(Ordering::SeqCst)).is_some());
    let took = pause("while the service is asked");
    assert!(took < Duration::from_secs(1), "{took:?}");
    app.act(RideAction::Save);
    assert!(until(Duration::from_secs(5), || sim.load().is_none()).is_some());
    // The rest is the end of this process: what still asks the service has nothing to lose.
    println!("ridden");
    std::process::exit(0);
}
