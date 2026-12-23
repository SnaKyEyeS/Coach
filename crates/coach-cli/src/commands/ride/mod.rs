//! `coach ride`: a workout from start to finish.

mod gather;
mod keys;
mod plan;
mod view;

use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::Args;
use coach_core::physics::DEFAULT_RIDER_MASS;
use coach_core::units::Watts;
use coach_devices::device::DeviceEvent;
use coach_devices::transport::Transport;
use coach_record::store::RideStore;
use coach_session::{
    Alert, Gathered, KeepAwake, Outcome, RideCommand, RideConfig, RideSnapshot, Roles, Session,
    Setup, SystemSleep, WallClock,
};
use tokio::sync::mpsc;

use super::rides::{print_summary, store};
use super::{ControlArgs, capture, describe_release, guarded, last_word, open_log, record, say};
use crate::Result;
use crate::interrupt::Interrupt;
use crate::terminal::Live;
use gather::{Wanted, gather, reference};
use keys::{Action, HINTS, Keys, QUESTION};

/// How often the view is redrawn, in real time.
const REFRESH: Duration = Duration::from_secs(1);

/// Options of `coach ride`.
#[derive(Args)]
pub(crate) struct RideArgs {
    /// A session of the plan (SS1, T1, OU, ...), or a file with an intervals.icu
    /// workout_doc.
    workout: String,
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
    let workout = plan::load(&args.workout, args.ftp.map(Watts))?;
    let store = store(args.rides_dir.as_deref(), is_simulated)?;
    let log = open_log(args.log.as_deref())?;
    say(format_args!(
        "{}, {} min at an FTP of {} W",
        workout.name(),
        workout.duration().as_secs() / 60,
        workout.ftp().0
    ))?;
    if args.weight.is_none() {
        say(format_args!(
            "no --weight given: speed and distance are those of a rider of {DEFAULT_RIDER_MASS} kg"
        ))?;
    }
    hint_at_unfinished(&store)?;

    let wanted = Wanted {
        selectors: &args.devices,
        trainer: plan::needs_trainer(&workout),
        patience: Duration::from_secs(args.wait),
        control: args.control.settings(),
    };
    let Some(mut gathered) = gather(transport, &wanted, interrupt).await? else {
        return Ok(());
    };
    let roles = match prepare(&mut gathered, &args, log) {
        Ok(roles) => roles,
        Err(error) => {
            for connected in gathered.devices {
                connected.device.close().await;
            }
            return Err(error);
        }
    };
    let mut config = RideConfig {
        matching: !args.no_match,
        weight_kg: args.weight,
        ..RideConfig::default()
    };
    if args.no_auto_pause {
        config.auto_pause = None;
    }
    let session = Session::start(Setup {
        workout,
        gathered,
        roles,
        config,
        wall_clock: WallClock::read(),
        sleep: Arc::new(SystemSleep),
        store,
    })
    .await?;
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
    let shown = guarded(ride(&session, interrupt, panic_after)).await;
    session.send(RideCommand::Finish);
    last_word("saving the ride and releasing the trainer...");
    let outcome = session.outcome().await;
    interrupt.set_holds_trainer(false);
    conclude(outcome).and(shown)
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

/// Mentions rides that a crash left behind.
fn hint_at_unfinished(store: &RideStore) -> Result<()> {
    let count = store.unfinished()?.len();
    if count > 0 {
        say(format_args!(
            "{count} earlier ride(s) were not finished: `coach recover` saves them"
        ))?;
    }
    Ok(())
}

/// Settles the roles and starts the capture.
fn prepare(gathered: &mut Gathered, args: &RideArgs, log: Option<std::fs::File>) -> Result<Roles> {
    let power_reference = args
        .reference
        .as_deref()
        .map(|selector| reference(&gathered.devices, selector))
        .transpose()?;
    if log.is_some() {
        tee(gathered, log)?;
    }
    Ok(Roles {
        power_reference,
        ..Roles::default()
    })
}

/// Has every event written to the capture on its way to the session.
fn tee(gathered: &mut Gathered, log: Option<std::fs::File>) -> Result<()> {
    let ids: Vec<String> = gathered.devices.iter().map(|d| d.id.clone()).collect();
    let names = gathered
        .devices
        .iter()
        .map(|d| (d.id.clone(), d.name.clone()));
    let mut capture = capture(log, names)?;
    let (sender, receiver) = mpsc::unbounded_channel::<DeviceEvent>();
    let mut incoming = std::mem::replace(&mut gathered.events, receiver);
    tokio::spawn(async move {
        while let Some(event) = incoming.recv().await {
            let index = usize::try_from(event.source().0).unwrap_or(usize::MAX);
            if let Some(id) = ids.get(index)
                && let Err(error) = record(capture.as_mut(), id, &event)
            {
                // The ride matters more than its capture.
                last_word(error);
                capture = None;
            }
            // Goes on after the session: the release belongs in the capture.
            let _ = sender.send(event);
        }
    });
    Ok(())
}

/// Shows the ride and passes the keys on until it is over.
async fn ride(session: &Session, interrupt: &mut Interrupt, panic_after: Option<u64>) {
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
                let in_progress = session.snapshot().is_in_progress();
                match keys.press(key, in_progress) {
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
        if is_due {
            shown_at = Some(Instant::now());
            let snapshot = Arc::clone(&snapshots.borrow_and_update());
            let is_over = |limit| snapshot.elapsed >= Duration::from_secs(limit);
            assert!(!panic_after.is_some_and(is_over), "asked for by a test");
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
