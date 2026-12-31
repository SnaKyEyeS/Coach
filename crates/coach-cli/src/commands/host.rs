//! `coach host …`: the host process from a terminal; and what `--host` makes of the
//! commands that are about the app's data and not about bytes and one device.

use std::path::Path;
use std::time::Duration;

use clap::Subcommand;
use coach_app_core::DataDir;
use coach_app_core::command::Command;
use coach_app_core::wire::{Area, AreaState};
use coach_host::client::{Client, States};
use coach_host::place::RuntimeDir;
use coach_host::start::{Starter, ensure, find};
use rustix::process::{Pid, Signal, kill_process};
use serde_json::Value;

use super::{say, time_limit, unless_interrupted};
use crate::Result;
use crate::interrupt::Interrupt;

/// How long a host may take to end: it may have a trainer to let go of.
const ENDING: Duration = Duration::from_secs(50);
const LOOK: Duration = Duration::from_millis(50);

/// The commands about the host itself, and its protocol by hand.
#[derive(Subcommand)]
pub(crate) enum HostCommand {
    /// Say whether one runs, and where.
    Status,
    /// See to it that one runs in the background.
    Start,
    /// End it, and a ride with it: that is saved and the trainer released.
    Stop,
    /// Print areas of the state as JSON.
    State {
        /// Which, such as `live_ride`. Default: all.
        #[arg(value_parser = parse_area)]
        areas: Vec<Area>,
        /// Go on printing each change, one on a line, until Ctrl-C.
        #[arg(long)]
        watch: bool,
    },
    /// Have a command carried out and print the answer as JSON.
    Send {
        /// A word, `start_ride`, or JSON, `{"choose":{"ride":"free"}}`.
        command: String,
    },
}

fn parse_area(name: &str) -> std::result::Result<Area, String> {
    serde_json::from_value(Value::String(name.to_owned())).map_err(|error| error.to_string())
}

/// The user's data directory, whose host is meant.
struct Place {
    data: DataDir,
    runtime: RuntimeDir,
}

impl Place {
    fn of_user() -> Result<Self> {
        Ok(Self {
            data: DataDir::of_user()?,
            runtime: RuntimeDir::of_user()?,
        })
    }

    fn data(&self) -> &Path {
        self.data.root()
    }

    async fn connect(&self) -> Result<Client> {
        let address = find(&self.runtime, self.data()).await.ok_or_else(|| {
            format!(
                "no host runs on {}: `coach host start`",
                self.data().display()
            )
        })?;
        Ok(Client::connect(&address, "command line").await?)
    }
}

pub(crate) async fn run(
    command: HostCommand,
    is_simulated: bool,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let place = Place::of_user()?;
    match command {
        HostCommand::Status => status(&place).await,
        HostCommand::Start => {
            let mut starter = Starter::usual();
            if is_simulated {
                starter.arguments.push("--sim".into());
            }
            ensure(&place.runtime, place.data(), &starter).await?;
            status(&place).await
        }
        HostCommand::Stop => stop(&place).await,
        HostCommand::State { areas, watch } => {
            let mut client = place.connect().await?;
            let areas = if areas.is_empty() { Area::ALL } else { &areas };
            client.subscribe(areas);
            let shown = print_states(&mut client, areas, watch);
            unless_interrupted(shown, interrupt).await.unwrap_or(Ok(()))
        }
        HostCommand::Send { command } => {
            let json: Value =
                serde_json::from_str(&command).unwrap_or_else(|_| Value::String(command.clone()));
            let command: Command = serde_json::from_value(json)?;
            let answer = place.connect().await?.send(command).await?;
            Ok(say(serde_json::to_string_pretty(&answer)?)?)
        }
    }
}

async fn status(place: &Place) -> Result<()> {
    let data = place.data().display();
    let Some(address) = find(&place.runtime, place.data()).await else {
        say(format_args!("no host runs on {data}"))?;
        return Ok(());
    };
    say(format_args!(
        "process {} serves {data} at {}",
        address.pid,
        address.socket.display()
    ))?;
    Ok(())
}

async fn stop(place: &Place) -> Result<()> {
    let Some(address) = find(&place.runtime, place.data()).await else {
        return status(place).await;
    };
    let pid = i32::try_from(address.pid).ok().and_then(Pid::from_raw);
    kill_process(
        pid.ok_or("the address file names no process")?,
        Signal::TERM,
    )?;
    let ended = async {
        // The lock is the last thing it lets go of.
        while std::fs::File::open(place.data().join("host.lock"))?
            .try_lock_shared()
            .is_err()
        {
            tokio::time::sleep(LOOK).await;
        }
        std::io::Result::Ok(())
    };
    tokio::time::timeout(ENDING, ended)
        .await
        .map_err(|_| "it does not end")??;
    say("it has ended")?;
    Ok(())
}

async fn print_states(client: &mut Client, areas: &[Area], watch: bool) -> Result<()> {
    let mut printed = std::collections::BTreeMap::new();
    let all = |states: &States| {
        let is_there = areas.iter().all(|area| states.get(*area).is_some());
        is_there.then(|| states.clone())
    };
    let mut states = client.until(all).await?;
    loop {
        for snapshot in states.iter() {
            let last = printed.insert(snapshot.state.area(), snapshot.revision);
            if last != Some(snapshot.revision) {
                say(serde_json::to_string(snapshot)?)?;
            }
        }
        if !watch {
            return Ok(());
        }
        states = client.changed().await?;
    }
}

/// `coach --host monitor`: what the host's devices measure.
pub(crate) async fn monitor(seconds: Option<u64>, interrupt: &mut Interrupt) -> Result<()> {
    let mut client = Place::of_user()?.connect().await?;
    client.subscribe(&[Area::Readings]);
    let shown = async {
        loop {
            let states = client.changed().await?;
            let Some(AreaState::Readings(readings)) = states.get(Area::Readings) else {
                continue;
            };
            let values = readings
                .devices
                .iter()
                .map(|device| format!("{} {}", device.address, device.text));
            say(values.collect::<Vec<_>>().join("  "))?;
        }
    };
    tokio::select! {
        () = interrupt.wait() => Ok(()),
        () = time_limit(seconds) => Ok(()),
        ended = shown => ended,
    }
}

/// `coach --host demo`: fills the host's data directory.
pub(crate) async fn demo() -> Result<()> {
    let client = Place::of_user()?.connect().await?;
    say("riding the example rides...")?;
    client.send(Command::FillWithDemo).await?;
    let data = &client.welcome().data_directory;
    say(format_args!(
        "a plan, a rider and rides are in {}",
        data.display()
    ))?;
    Ok(())
}
