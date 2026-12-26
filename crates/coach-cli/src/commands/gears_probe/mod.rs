//! `coach gears-probe`: a careful first try of a trainer's own gears, on the bike.
//!
//! A development tool. It writes a vendor's unpublished messages that nobody here has tried on
//! a trainer (`docs/load-safety.md`, "A trial of a trainer's own gears"). Nothing of a ride
//! uses any of it.

mod bench;
mod judge;
mod log;
mod rest;
#[cfg(test)]
mod tests;
mod trial;

use std::io::{BufRead, IsTerminal};
use std::path::PathBuf;
use std::sync::Arc;

use clap::{Args, ValueEnum};
use coach_devices::transport::sim::{OwnGears, SimTransport};
use coach_devices::transport::{BleTransport, Transport};
use coach_devices::zwift::trainer::Masses;
use tokio::sync::mpsc;

use self::bench::Bench;
use self::log::Log;
use self::trial::{Options, Person, Trial};
use super::{find_one, last_word, open_log};
use crate::Result;
use crate::interrupt::Interrupt;

/// Before a real trial, from the protocol's note.
const BEFORE: &str = "\
Stop pedalling at any surprise: the cranks are free. If it brakes on, pull the trainer's plug.
Nothing that may change the load is written while your legs turn: every gear is told while
you rest, and you then start in it.
Before:
  - the owner of the trainer has said to go ahead
  - the trainer's firmware version is noted; do not update it for the trial
  - every other app is closed on every device (Zwift, the maker's app, the head unit, the
    app's host)
  - the power meter pedals are connected and zeroed, and given with --power-meter
  - your chainring and sprocket are noted
  - you are on the bike, able to stop
  - you know where the plug is
  - the laptop's lid stays open, its sleep is off, and nobody presses Ctrl-S
  - the trainer is switched off and on after the trial, before the next ride
Stop pedalling, and end it (q and Enter, or Ctrl-C once): a load that comes or changes while
you pedal; more than 200 W at 60 rpm; any answer that is not as described.";

/// A change to try when the gears had no effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub(crate) enum Variation {
    /// A hello with two more bytes, then 41 08 05, after switching the trainer off and on.
    A,
    /// The road before every gear.
    B,
    /// The gear without the masses.
    D,
}

impl Variation {
    fn describe(self) -> &'static str {
        match self {
            Self::A => "variation a, the longer hello after switching the trainer off and on",
            Self::B => "variation b, the road before every gear",
            Self::D => "variation d, the gear without the masses",
        }
    }
}

/// How the simulated trainer behaves.
#[derive(Debug, Clone, Copy, ValueEnum)]
pub(crate) enum Behaviour {
    Obeys,
    Ignores,
    NoService,
    Silent,
    Drops,
}

impl Behaviour {
    fn own_gears(self) -> Option<OwnGears> {
        match self {
            Self::Obeys => Some(OwnGears::Obeys),
            Self::Ignores => Some(OwnGears::Ignores),
            Self::NoService => None,
            Self::Silent => Some(OwnGears::FallsSilent),
            Self::Drops => Some(OwnGears::Drops),
        }
    }
}

#[derive(Args)]
pub(crate) struct ProbeArgs {
    /// Part of its name, or its id.
    trainer: String,
    /// A power meter to judge by, instead of the trainer's own figures. It also says whether
    /// your legs are at rest: without a word of it nothing is written.
    #[arg(long)]
    power_meter: Option<String>,
    /// Judge by the trainer's own figures, knowing that they are part of what is tried, and
    /// that whether you rest is known less surely.
    #[arg(long, conflicts_with = "power_meter")]
    without_power_meter: bool,
    /// Write everything to this file (appended).
    #[arg(long)]
    log: PathBuf,
    /// With --sim: how the simulated trainer behaves.
    #[arg(long, value_enum, default_value = "obeys")]
    sim_trainer: Behaviour,
    /// Required without --sim: you are on the bike and have read what comes before.
    #[arg(long)]
    i_am_on_the_bike: bool,
    /// Step 7, if the gears had no effect: one change.
    #[arg(long, value_enum)]
    variation: Option<Variation>,
    /// Teeth of the chainring, for a trainer that does not say its gear.
    #[arg(long, requires = "sprocket")]
    chainring: Option<u16>,
    /// Teeth of the sprocket on the trainer.
    #[arg(long, requires = "chainring")]
    sprocket: Option<u16>,
    /// Your mass in kg, as the trainer is told it.
    #[arg(long, default_value_t = 75.0)]
    rider_kg: f64,
    /// The bicycle's mass in kg.
    #[arg(long, default_value_t = 8.0)]
    bike_kg: f64,
}

/// Whether a trial may start: a real one only at the person's word.
fn may_start(is_simulated: bool, is_on_the_bike: bool) -> std::result::Result<(), &'static str> {
    if is_simulated || is_on_the_bike {
        Ok(())
    } else {
        Err("this commands a real trainer: read the list above, then add --i-am-on-the-bike")
    }
}

/// Whether what judges the steps was chosen: a real trainer is judged by its own figures
/// only if the person asks for that.
fn may_judge(is_simulated: bool, has_meter: bool, is_without: bool) -> Result<()> {
    if is_simulated || has_meter || is_without {
        Ok(())
    } else {
        Err(
            "give --power-meter. Without one the trainer's own figures judge every step, and \
             they are part of what is tried: a load that they do not show is seen by no stop \
             rule. If you accept that, add --without-power-meter"
                .into(),
        )
    }
}

/// What the simulated person does about a line: he does as he is told.
fn pedal_as_told(sim: &SimTransport, line: &str) {
    if line.trim_start().starts_with(trial::STOP) {
        sim.set_cadence(0.0);
    } else if line.trim_start().starts_with(trial::PEDAL) {
        sim.set_cadence(judge::CADENCE);
    }
}

/// Lines typed, as they come. A thread of its own: a read cannot be given up.
fn keys() -> mpsc::UnboundedReceiver<String> {
    let (sender, receiver) = mpsc::unbounded_channel();
    std::thread::spawn(move || {
        for line in std::io::stdin().lock().lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    receiver
}

pub(crate) async fn run(args: ProbeArgs, sim: bool, interrupt: &mut Interrupt) -> Result<()> {
    if !sim {
        last_word(BEFORE);
    }
    // Before anything of Bluetooth.
    may_start(sim, args.i_am_on_the_bike)?;
    may_judge(sim, args.power_meter.is_some(), args.without_power_meter)?;
    let masses = Masses::new(args.bike_kg, args.rider_kg)
        .ok_or("a mass that no bicycle or rider has (bicycle 5 to 25 kg, rider 30 to 150)")?;
    let file = open_log(Some(&args.log))?.ok_or("a log is needed")?;
    let mut simulated = None;
    let transport: Arc<dyn Transport> = if sim {
        let mut sim = SimTransport::new(0);
        if let Some(behaviour) = args.sim_trainer.own_gears() {
            sim = sim.with_own_gears(behaviour);
        }
        sim.set_cadence(0.0);
        simulated = Some(sim.clone());
        Arc::new(sim)
    } else {
        Arc::new(BleTransport::new().await?)
    };
    let Some(trainer) = find_one(transport.scan().await?, &args.trainer, interrupt).await? else {
        return Ok(());
    };
    let meter = match &args.power_meter {
        Some(selector) => {
            let Some(found) = find_one(transport.scan().await?, selector, interrupt).await? else {
                return Ok(());
            };
            if found.id == trainer.id {
                return Err("the power meter and the trainer are the same device".into());
            }
            Some(found.id)
        }
        None => None,
    };
    let (bench, incoming) = Bench::new(transport, trainer.id, meter);
    let person = Person {
        say: Box::new(move |line| {
            last_word(line);
            if let Some(sim) = &simulated {
                pedal_as_told(sim, line);
            }
        }),
        keys: keys(),
        stop: interrupt.subscribe(),
    };
    let options = Options {
        variation: args.variation,
        teeth: args.chainring.zip(args.sprocket),
        masses,
        forget_typeahead: std::io::stdin().is_terminal(),
    };
    let trial = Trial::new(bench, incoming, Log::new(file, sim), person, options);
    // A second Ctrl-C must not cut the way out short, which may connect again.
    interrupt.set_holds_own_gears();
    let result = trial.run().await;
    interrupt.set_holds_trainer(false);
    Ok(result?)
}
