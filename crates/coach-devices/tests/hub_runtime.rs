//! Where the devices are reached from: the runtime that the hub was made in, whoever asks
//! for what from where. The first to need the system's Bluetooth decides where its connection
//! lives, and a trainer is released by nobody else's thread.

#![allow(clippy::unwrap_used, clippy::panic, clippy::expect_used)]

use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use coach_devices::hub::{DeviceHub, HubOptions, Link, found};
use coach_devices::transport::sim::{SimTransport, TRAINER};
use coach_devices::transport::{
    CharacteristicId, Connection, DeviceId, LinkState, Notifications, Scan, Service, Transport,
    TransportError, WriteKind,
};
use tokio::sync::oneshot;

/// What was done to devices, and on which thread.
#[derive(Clone, Default)]
struct Noted(Arc<Mutex<BTreeSet<(&'static str, String)>>>);

impl Noted {
    fn note(&self, what: &'static str) {
        let thread = std::thread::current();
        let name = thread.name().unwrap_or("nameless").to_owned();
        self.0.lock().unwrap().insert((what, name));
    }
}

struct Watched<T>(T, Noted);

#[async_trait]
impl Transport for Watched<SimTransport> {
    async fn scan(&self) -> Result<Scan, TransportError> {
        self.1.note("scan");
        self.0.scan().await
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        self.1.note("connect");
        let connection = self.0.connect(id).await?;
        Ok(Box::new(Watched(connection, self.1.clone())))
    }
}

#[async_trait]
impl Connection for Watched<Box<dyn Connection>> {
    fn services(&self) -> Vec<Service> {
        self.0.services()
    }

    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        self.1.note("read");
        self.0.read(id).await
    }

    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        kind: WriteKind,
    ) -> Result<(), TransportError> {
        self.1.note("write");
        self.0.write(id, data, kind).await
    }

    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError> {
        self.1.note("subscribe");
        self.0.subscribe(id).await
    }

    async fn disconnect(&self) -> Result<(), TransportError> {
        self.1.note("disconnect");
        self.0.disconnect().await
    }

    fn link(&self) -> LinkState {
        self.0.link()
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn the_devices_are_reached_from_where_the_hub_was_made_whoever_asks() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let home = runtime.handle().clone();
    let (goes_on, ended) = oneshot::channel::<()>();
    let thread = std::thread::Builder::new()
        .name("home".to_owned())
        .spawn(move || runtime.block_on(ended).is_err())
        .unwrap();

    let noted = Noted::default();
    let transport = Watched(SimTransport::new(1), noted.clone());
    let hub = {
        let _there = home.enter();
        DeviceHub::new(Arc::new(transport), HubOptions::default())
    };
    let mut scan = hub.scan().await.unwrap();
    let trainer = loop {
        let discovery = scan.recv().await.unwrap();
        if discovery.name.as_deref() == Some(TRAINER) {
            break found(&discovery);
        }
    };
    // From a thread that knows of no runtime at all.
    let asked = hub.clone();
    let source = std::thread::spawn(move || asked.remember(trainer));
    let source = source.join().unwrap();
    let mut states = hub.states();
    let there = states.wait_for(|states| states.iter().all(|s| s.link == Link::Connected));
    drop(there.await.unwrap());
    // Something to release, by one who only lets go of it.
    let lease = hub.lease(source).await.unwrap();
    lease.control().assume_held();
    lease.release().await.unwrap();
    hub.close().await;

    let noted = noted.0.lock().unwrap().clone();
    for what in ["scan", "connect", "subscribe", "write", "disconnect"] {
        assert!(noted.contains(&(what, "home".to_owned())), "{noted:?}");
    }
    assert!(noted.iter().all(|(_, on)| on == "home"), "{noted:?}");
    drop(goes_on);
    assert!(thread.join().unwrap());
}
