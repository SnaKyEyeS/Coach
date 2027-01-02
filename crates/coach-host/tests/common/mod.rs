//! What the tests do with a host: getting ready, riding, talking to it byte by byte.

// Each test binary uses its own part of this.
#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::time::Duration;

use coach_app_core::command::{Answer, Command};
use coach_app_core::prepare::RideChoice;
use coach_app_core::ride::{LiveRide, Progress, RideEnd, RideStage};
use coach_app_core::wire::{Area, AreaState, Snapshot};
use coach_core::model::ProfileValue;
use coach_host::client::Client;
use coach_host::place::HostAddress;
use coach_host::protocol::{FromHost, Hello, PROTOCOL, ToHost};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
use tokio::net::UnixStream;
use tokio::net::unix::{OwnedReadHalf, OwnedWriteHalf};
use tokio::time::timeout;

/// Longer than anything here should take on a busy machine.
pub const PATIENCE: Duration = Duration::from_secs(30);

/// Whether a process still runs. One that is gone does not, nor one that has ended and
/// waits to be collected by whoever started it (a zombie). Asked of `ps`, which Linux and
/// macOS both have, so that nothing here reads `/proc`.
pub fn is_running(pid: u32) -> bool {
    let asked = std::process::Command::new("ps")
        .args(["-o", "stat=", "-p", &pid.to_string()])
        .output()
        .expect("ps");
    let state = String::from_utf8_lossy(&asked.stdout);
    let state = state.trim();
    !state.is_empty() && !state.starts_with('Z')
}

pub async fn soon<T>(what: impl Future<Output = T>) -> T {
    timeout(PATIENCE, what).await.expect("it takes too long")
}

/// Gives the app a rider and its three simulated devices.
pub async fn get_ready(client: &mut Client) {
    client.subscribe(Area::ALL);
    for value in [ProfileValue::Ftp(190), ProfileValue::Weight(60.0)] {
        let command = Command::SetFigure { value, from: None };
        assert_eq!(client.send(command).await.unwrap(), Answer::Done);
    }
    client.send(Command::SearchDevices).await.unwrap();
    let found = soon(client.until(|states| match states.get(Area::Devices)? {
        AreaState::Devices(devices) if devices.nearby.len() == 3 => {
            let addresses = devices.nearby.iter().map(|d| d.address.to_string());
            Some(addresses.collect::<Vec<_>>())
        }
        _ => None,
    }));
    for address in found.await.unwrap() {
        client
            .send(Command::RememberDevice { address })
            .await
            .unwrap();
    }
    client.send(Command::StopSearch).await.unwrap();
}

/// Starts a free ride and waits until it is under way.
pub async fn start_ride(client: &mut Client) {
    let ride = RideChoice::Free;
    client
        .send(Command::Choose { ride, place: None })
        .await
        .unwrap();
    let is_ready = client.until(|states| match states.get(Area::Preparation)? {
        AreaState::Preparation(preparation) => preparation.can_start.then_some(()),
        _ => None,
    });
    soon(is_ready).await.unwrap();
    client.send(Command::StartRide).await.unwrap();
    ride_until(client, Duration::from_secs(2)).await;
}

pub async fn ride_until(client: &mut Client, time: Duration) -> LiveRide {
    let ridden = client.until(|states| {
        let AreaState::LiveRide(live) = states.get(Area::LiveRide)? else {
            return None;
        };
        let ride = live.ride.clone()?;
        (ride.progress == Progress::Riding && ride.elapsed.time() >= time).then_some(ride)
    });
    soon(ridden).await.unwrap()
}

pub async fn end_of_ride(client: &mut Client) -> RideEnd {
    let end = client.until(|states| match states.get(Area::Ride)? {
        AreaState::Ride(stage) => match &**stage {
            RideStage::Over(end) => Some(RideEnd::clone(end)),
            _ => None,
        },
        _ => None,
    });
    soon(end).await.unwrap()
}

/// A client without manners: it says what it is told to say.
pub struct Raw {
    pub reader: BufReader<OwnedReadHalf>,
    pub writer: OwnedWriteHalf,
}

impl Raw {
    pub async fn connect(address: &HostAddress) -> Self {
        let stream = UnixStream::connect(&address.socket).await.unwrap();
        let (reader, writer) = stream.into_split();
        Self {
            reader: BufReader::new(reader),
            writer,
        }
    }

    /// One that has been let in.
    pub async fn welcomed(address: &HostAddress) -> Self {
        let mut raw = Self::connect(address).await;
        raw.say(&hello(address)).await;
        assert!(matches!(raw.hear().await, Some(FromHost::Welcome(_))));
        raw
    }

    pub async fn say(&mut self, message: &ToHost) {
        self.say_text(&serde_json::to_string(message).unwrap())
            .await;
    }

    pub async fn say_text(&mut self, line: &str) {
        self.writer.write_all(line.as_bytes()).await.unwrap();
        self.writer.write_all(b"\n").await.unwrap();
    }

    /// The next message that is not only a sign of life; `None` at the end.
    pub async fn hear(&mut self) -> Option<FromHost> {
        loop {
            let mut line = String::new();
            // A host that has given up may leave the socket with something unread, or
            // with a line it had only half sent: one without its end is no message.
            let read = soon(self.reader.read_line(&mut line)).await.unwrap_or(0);
            if read == 0 || !line.ends_with('\n') {
                return None;
            }
            match serde_json::from_str(&line).unwrap() {
                FromHost::Alive => {}
                message => return Some(message),
            }
        }
    }
}

impl Raw {
    /// The states of just these areas, as they come after a `subscribe` that asks for them.
    /// What was on its way before that is passed over: the app looks through its data while
    /// the first clients come, and tells what it finds when it finds it.
    pub async fn hear_states_of(&mut self, wanted: &[Area]) -> Vec<Snapshot> {
        loop {
            match self.hear().await {
                Some(FromHost::States(states))
                    if states
                        .iter()
                        .map(|s| s.state.area())
                        .eq(wanted.iter().copied()) =>
                {
                    return states;
                }
                Some(FromHost::States(_)) => {}
                other => panic!("no states of {wanted:?}: {other:?}"),
            }
        }
    }
}

pub fn hello(address: &HostAddress) -> ToHost {
    ToHost::Hello(Hello {
        protocol: PROTOCOL,
        secret: address.secret.clone(),
        client: "test".to_owned(),
    })
}

/// The coach as the host has him, but that no program of this computer's is looked for:
/// none of the rider's is then started by a test.
pub fn coach_of_no_program(data: &std::path::Path) -> coach_host::service::StartService {
    let folder = coach_chat::coach_folder(data);
    let entry = coach_chat::builtin_agents().unwrap().remove(0);
    let installer = coach_chat::Installer::new(&folder).searching(Vec::new());
    let agent = coach_chat::Agent::new(entry, installer, folder);
    coach_host::coach::with_desk(coach_chat::Desk::new(vec![std::sync::Arc::new(agent)]))
}
