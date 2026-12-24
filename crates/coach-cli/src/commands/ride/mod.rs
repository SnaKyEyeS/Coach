//! `coach ride`: a ride from start to finish.

mod gather;
mod keys;
mod mode;
mod plan;
mod view;

use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::{Args, ValueEnum};
use coach_core::physics::DEFAULT_RIDER_MASS;
use coach_core::units::Watts;
use coach_devices::hub::{DeviceHub, HubOptions};
use coach_devices::transport::Transport;
use coach_record::store::RideStore;
use coach_session::{
    Alert, Beginning, KeepAwake, Outcome, ResumeFrom, Resumption, RideCommand, RideConfig,
    RideMode, RideSnapshot, Roles, Session, Setup, SystemSleep, WallClock,
};

use super::devices::Recording;
use super::rides::{print_summary, store};
use super::{ControlArgs, describe_release, guarded, last_word, open_log, say, unless_interrupted};
use crate::Result;
use crate::interrupt::Interrupt;
use crate::terminal::Live;
use gather::{Wanted, gather, reference, search};
use keys::{Action, HINTS, Keys, QUESTION};
use mode::ModeArgs;

/// How often the view is redrawn, in real time.
const REFRESH: Duration = Duration::from_secs(1);

/// Options of `coach ride`.
#[derive(Args)]
pub(crate) struct RideArgs {
    #[command(flatten)]
    mode: ModeArgs,
    /// Functional threshold power in watts. Default: the one in the file.
    #[arg(long, value_parser = clap::value_parser!(i16).range(1..=2000))]
    ftp: Option<i16>,
    /// Part of a name, or an id; repeat for several. Default: the one trainer,
    /// power meter and heart-rate sensor around.
    #[arg(long = "device")]
    devices: Vec<String>,
    /// The power that counts: "trainer", or part of a device's name. Default: a
    /// power meter that is not the trainer, if there is one.
    #[arg(long)]
    reference: Option<String>,
    /// Do not correct the trainer to the power reference.
    #[arg(long)]
    no_match: bool,
    /// Do not stop the timer when the legs stop.
    #[arg(long)]
    no_auto_pause: bool,
    /// Your body mass in kg: speed and distance are computed from it and the
    /// power.
    #[arg(long, value_parser = parse_weight)]
    weight: Option<f32>,
    /// End the ride after so many seconds ridden.
    #[arg(long)]
    seconds: Option<u64>,
    /// Carry on the last ride that was interrupted, in the same second or at the
    /// start of the interrupted step. The other options must be those it was
    /// started with.
    #[arg(long, value_enum, num_args = 0..=1, default_missing_value = "second")]
    carry_on: Option<From>,
    /// A note for the ride file, such as a setting that is being tried.
    #[arg(long)]
    note: Option<String>,
    /// Where rides are kept. Default: coach/rides in the user's data directory.
    #[arg(long)]
    rides_dir: Option<PathBuf>,
    /// How many seconds to wait for devices to show up.
    #[arg(long, default_value_t = 60)]
    wait: u64,
    /// Append all the Bluetooth traffic to this capture file.
    #[arg(long)]
    log: Option<PathBuf>,
    /// With --sim: run this many times faster than real time.
    #[arg(long, value_parser = parse_speed)]
    speed: Option<f64>,
    #[command(flatten)]
    control: ControlArgs,
    /// For the tests: a defect in the display after so many seconds ridden.
    #[cfg(debug_assertions)]
    #[arg(long, hide = true)]
    panic_after: Option<u64>,
}

/// Where an interrupted ride goes on.
#[derive(Debug, Clone, Copy, ValueEnum)]
enum From {
    Second,
    Step,
}

fn parse_weight(text: &str) -> std::result::Result<f32, String> {
    text.parse()
        .ok()
        .filter(|weight| (30.0..=200.0).contains(weight))
        .ok_or_else(|| "not a number from 30 to 200".to_owned())
}

fn parse_speed(text: &str) -> std::result::Result<f64, String> {
    text.parse()
        .ok()
        .filter(|speed| (0.1..=3600.0).contains(speed))
        .ok_or_else(|| "not a number from 0.1 to 3600".to_owned())
}

impl RideArgs {
    /// How much faster than real time to run, if at all.
    pub(crate) fn speed(&self) -> Option<f64> {
        self.speed
    }
}

pub(crate) async fn run(
    transport: Arc<dyn Transport>,
    args: RideArgs,
    is_simulated: bool,
    interrupt: &mut Interrupt,
) -> Result<()> {
    if args.speed.is_some() && !is_simulated {
        return Err("--speed only works with --sim".into());
    }
    // Everything that can be wrong without a device is found out first.
    let ftp = args.ftp.map(Watts);
    let (mode, needs_trainer) = args.mode.mode(ftp)?;
    let store = store(args.rides_dir.as_deref(), is_simulated)?;
    let log = open_log(args.log.as_deref())?;
    say(mode::describe(&mode, ftp))?;
    if args.weight.is_none() {
        say(format_args!(
            "no --weight given: speed and distance are those of a rider of {DEFAULT_RIDER_MASS} kg"
        ))?;
    }
    let beginning = beginning(&store, args.carry_on)?;

    let wanted = Wanted {
        selectors: &args.devices,
        trainer: needs_trainer,
        patience: Duration::from_secs(args.wait),
    };
    let hub = DeviceHub::new(
        transport,
        HubOptions {
            control: args.control.settings(),
        },
    );
    let Some(found) = unless_interrupted(search(&hub, &wanted), interrupt).await else {
        return Ok(());
    };
    let found = found?;
    let recording = Recording::start(&hub, log, &found)?;
    let result = match unless_interrupted(gather(&hub, &found, &wanted), interrupt).await {
        Some(Ok(())) => {
            let what = (mode, beginning, store);
            ride_with(&hub, what, args, is_simulated, interrupt).await
        }
        Some(Err(error)) => Err(error),
        None => Ok(()),
    };
    recording.finish(hub).await;
    result
}

/// Rides with the devices of the hub.
async fn ride_with(
    hub: &DeviceHub,
    (mode, beginning, store): (RideMode, Beginning, RideStore),
    args: RideArgs,
    is_simulated: bool,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let roles = Roles {
        power_reference: args
            .reference
            .as_deref()
            .map(|selector| reference(&hub.states().borrow(), selector))
            .transpose()?,
        ..Roles::default()
    };
    let mut config = RideConfig {
        matching: !args.no_match,
        weight_kg: args.weight,
        ftp: args.ftp.map(Watts),
        ..RideConfig::default()
    };
    if args.no_auto_pause {
        config.auto_pause = None;
    }
    let setup = Setup {
        beginning,
        mode,
        roles,
        config,
        wall_clock: WallClock::read(),
        sleep: Arc::new(SystemSleep),
        store,
    };
    let session = Session::start(hub, setup).await?;
    interrupt.set_holds_trainer(true);
    if let Some(note) = args.note {
        session.send(RideCommand::Mark(note));
    }
    let _awake = if is_simulated {
        None
    } else {
        keep_awake().await
    };
    #[cfg(debug_assertions)]
    let panic_after = args.panic_after;
    #[cfg(not(debug_assertions))]
    let panic_after = None;
    let limits = Limits {
        seconds: args.seconds,
        panic_after,
    };
    let shown = guarded(ride(&session, interrupt, limits)).await;
    session.send(RideCommand::Finish);
    last_word("saving the ride and releasing the trainer...");
    let outcome = session.outcome().await;
    interrupt.set_holds_trainer(false);
    conclude(outcome).and(shown)
}

/// A new ride, or the last one that was interrupted.
fn beginning(store: &RideStore, carry_on: Option<From>) -> Result<Beginning> {
    let mut unfinished = store.unfinished()?;
    let Some(from) = carry_on else {
        if !unfinished.is_empty() {
            say(format_args!(
                "{} earlier ride(s) were not finished: `coach recover` saves them, --carry-on \
                 goes on with the last",
                unfinished.len()
            ))?;
        }
        return Ok(Beginning::New);
    };
    let ride = unfinished
        .pop()
        .ok_or("no ride was interrupted: there is nothing to carry on")?;
    say(format_args!("carrying on {}", ride.path().display()))?;
    Ok(Beginning::CarryOn {
        ride,
        how: Resumption {
            from: match from {
                From::Second => ResumeFrom::SameSecond,
                From::Step => ResumeFrom::StepStart,
            },
            // Without a keyboard nobody could say when.
            pedalling_resumes: !std::io::stdin().is_terminal(),
        },
    })
}

/// Keeps the computer from sleeping during the ride, or says that it may.
async fn keep_awake() -> Option<KeepAwake> {
    match KeepAwake::start().await {
        Ok(awake) => {
            last_word(if awake.covers_lid() {
                "the computer stays awake during the ride, also with the lid closed"
            } else {
                "the computer stays awake during the ride, but NOT with the lid closed"
            });
            Some(awake)
        }
        Err(error) => {
            last_word(format_args!(
                "! the computer cannot be kept awake ({error}): leave the lid open, and see that \
                 it does not go to sleep"
            ));
            None
        }
    }
}

/// When the ride is to end other than by the rider, in seconds ridden.
struct Limits {
    seconds: Option<u64>,
    /// For the tests.
    panic_after: Option<u64>,
}

/// Shows the ride and passes the keys on until it is over.
async fn ride(session: &Session, interrupt: &mut Interrupt, limits: Limits) {
    let mut screen = match Live::open() {
        Ok(Some(live)) => Screen::Live(live),
        // Without a terminal, or one that cannot do this: lines of text.
        Ok(None) | Err(_) => Screen::Plain {
            explained: Vec::new(),
        },
    };
    let mut keys = Keys::default();
    let mut snapshots = session.snapshots();
    let mut is_stopping = false;
    let mut shown_at: Option<Instant> = None;
    loop {
        let mut is_due = shown_at.is_none_or(|at| at.elapsed() >= REFRESH);
        tokio::select! {
            () = interrupt.wait(), if !is_stopping => {
                is_stopping = true;
                screen.keep();
                session.send(RideCommand::Finish);
            }
            key = screen.key() => {
                match keys.press(key, &session.snapshot()) {
                    Action::None => {}
                    Action::Ride(command) => session.send(command),
                    Action::Interrupt => interrupt.press(),
                }
                is_due = true;
            }
            changed = snapshots.changed() => {
                if changed.is_err() {
                    break;
                }
            }
        }
        let ridden = session.snapshot().elapsed;
        let is_enough = |limit| ridden >= Duration::from_secs(limit);
        if limits.seconds.is_some_and(is_enough) && !is_stopping {
            is_stopping = true;
            session.send(RideCommand::Finish);
        }
        if is_due {
            shown_at = Some(Instant::now());
            let snapshot = Arc::clone(&snapshots.borrow_and_update());
            let is_over = |limit| snapshot.elapsed >= Duration::from_secs(limit);
            assert!(
                !limits.panic_after.is_some_and(is_over),
                "asked for by a test"
            );
            if screen.show(&snapshot, &keys).is_err() && !is_stopping {
                // Nobody is watching any more: the terminal was closed.
                is_stopping = true;
                session.send(RideCommand::Finish);
            }
        }
    }
    // Leave the last state on the screen.
    let _ = screen.show(&session.snapshot(), &Keys::default());
}

enum Screen {
    Live(Live),
    Plain {
        /// What was explained already, in full.
        explained: Vec<Alert>,
    },
}

impl Screen {
    async fn key(&mut self) -> crossterm::event::KeyEvent {
        match self {
            Self::Live(live) => live.key().await,
            Self::Plain { .. } => std::future::pending().await,
        }
    }

    fn keep(&mut self) {
        if let Self::Live(live) = self {
            live.keep();
        }
    }

    fn show(&mut self, snapshot: &RideSnapshot, keys: &Keys) -> std::io::Result<()> {
        match self {
            Self::Live(live) => {
                let mut lines = view::lines(snapshot, Live::width());
                let last = if keys.is_asking() { QUESTION } else { HINTS };
                lines.push(last.to_owned());
                live.draw(&lines)
            }
            Self::Plain { explained } => {
                for alert in snapshot.alerts.iter() {
                    if !explained.contains(alert) {
                        say(view::alert(alert))?;
                        explained.push(alert.clone());
                    }
                }
                say(view::line(snapshot))
            }
        }
    }
}

/// Says what came of the ride and of the trainer: each may have failed.
fn conclude(outcome: Outcome) -> Result<()> {
    let mut problems = Vec::new();
    match outcome.trainer {
        Ok(released) => last_word(describe_release(released)),
        // First: it matters most to somebody on the bike.
        Err(error) => problems.push(format!(
            "THE TRAINER MAY STILL HOLD THE LAST POWER, it could not be released: {error}. Unplug \
             it for a moment"
        )),
    }
    match outcome.ride {
        Ok(Some(ride)) => {
            print_summary(&ride.finalised.summary);
            last_word(format_args!("ride saved in {}", ride.dir.path().display()));
            last_word(format_args!("FIT file: {}", ride.dir.fit_path().display()));
        }
        Ok(None) => last_word("no ride saved"),
        Err(error) => problems.push(error.to_string()),
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(problems.join("; ").into())
    }
}
