//! `coach ride`: a ride from start to finish.

mod gather;
mod keys;
mod mode;
mod plan;
mod view;

use std::fs::File;
use std::io::IsTerminal;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

use clap::{Args, ValueEnum};
use coach_app_core::devices::Wanted;
use coach_app_core::prepare::RideOverrides;
use coach_app_core::ride::{RideAction, RideEnd, RideStage, TrainerEnd};
use coach_app_core::{App, DataDir, DeviceSource, Options};
use coach_core::gears::sim::shelter_in_a_bunch;
use coach_core::physics::{DEFAULT_RIDER_MASS, LEAST_SHELTER, MOST_SHELTER};
use coach_core::road_load::PlayedShelter;
use coach_core::units::Watts;
use coach_devices::transport::Transport;
use coach_record::store::RideDir;
use coach_record::summarise;
use coach_session::{Alert, ResumeFrom, Resumption, RideSnapshot};

use super::devices::Recording;
use super::rides::{print_summary, rides_dir};
use super::{ControlArgs, guarded, last_word, open_log, say, unless_interrupted};
use crate::Result;
use crate::interrupt::Interrupt;
use crate::terminal::Live;
use gather::{gather, reference, search};
use keys::{Action, HINTS, Keys, QUESTION};
use mode::{Asked, ModeArgs};

/// How often the view is redrawn, in real time.
const REFRESH: Duration = Duration::from_secs(1);

/// How long the shelter of a bunch is played.
const LONGEST_BUNCH_S: u32 = 4 * 3600;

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
    /// Ride a road without virtual gears.
    #[arg(long)]
    no_gears: bool,
    /// Play a shelter from the wind, to try how the trainer follows it: "bunch" for one that
    /// comes and goes as in a race, or SECONDS:SHARE,SECONDS:SHARE with the share of the air
    /// drag saved, such as 0:0.35,60:0.35,61:0. Speed and distance stay those of a rider on
    /// his own.
    #[arg(long, value_parser = parse_shelter, allow_hyphen_values = true)]
    shelter: Option<PlayedShelter>,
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

fn parse_shelter(text: &str) -> std::result::Result<PlayedShelter, String> {
    if text == "bunch" {
        return Ok(shelter_in_a_bunch(LONGEST_BUNCH_S, 1));
    }
    let point = |point: &str| {
        let (at, share) = point.split_once(':')?;
        let (at, share): (f64, f64) = (at.trim().parse().ok()?, share.trim().parse().ok()?);
        let is_real = at >= 0.0 && at.is_finite();
        (is_real && (LEAST_SHELTER..=MOST_SHELTER).contains(&share)).then_some((at, share))
    };
    let points: Option<Vec<_>> = text.split(',').map(point).collect();
    points.map(PlayedShelter::new).ok_or_else(|| {
        format!(
            "neither \"bunch\" nor SECONDS:SHARE,SECONDS:SHARE with shares from {LEAST_SHELTER} \
             to {MOST_SHELTER}"
        )
    })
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
    let asked = args.mode.asked(args.ftp.map(Watts))?;
    let rides = rides_dir(args.rides_dir.as_deref(), is_simulated)?;
    let log = open_log(args.log.as_deref())?;
    say(&asked.description)?;
    if args.weight.is_none() {
        say(format_args!(
            "no --weight given: speed and distance are those of a rider of {DEFAULT_RIDER_MASS} kg"
        ))?;
    }
    // What is said here counts, not the rider's own data: those are left alone.
    let scratch = tempfile::tempdir()?;
    let app = App::attach(Options {
        control: args.control.settings(),
        keep_awake: !is_simulated,
        index_rides: false,
        ..Options::new(
            DataDir::at(scratch.path()).with_rides(rides),
            DeviceSource::Other(transport),
        )
    })?;
    let result = prepare_and_ride(&app, args, asked, log, interrupt).await;
    let (recording, result) = match result {
        Ok((recording, result)) => (recording, result),
        Err(error) => (None, Err(error)),
    };
    app.close().await;
    let hub = app.hub().clone();
    drop(app);
    if let Some(recording) = recording {
        recording.finish(hub).await;
    }
    result
}

/// Finds the devices and rides. The recording of what they say is given back to be
/// finished once they are let go.
async fn prepare_and_ride(
    app: &App,
    args: RideArgs,
    asked: Asked,
    log: Option<File>,
    interrupt: &mut Interrupt,
) -> Result<(Option<Recording>, Result<()>)> {
    let carried_on = carried_on(app, args.carry_on)?;
    let wanted = Wanted {
        selectors: args.devices.clone(),
        needs_trainer: asked.needs_trainer,
        patience: Duration::from_secs(args.wait),
    };
    let Some(found) = unless_interrupted(search(app, &wanted), interrupt).await else {
        return Ok((None, Ok(())));
    };
    let found = found?;
    let recording = Recording::start(app.hub(), log, &found)?;
    let gathered = gather(app.hub(), &found, asked.needs_trainer);
    let result = match unless_interrupted(gathered, interrupt).await {
        Some(Ok(())) => ride_with(app, args, asked, carried_on, interrupt).await,
        Some(Err(error)) => Err(error),
        None => Ok(()),
    };
    Ok((Some(recording), result))
}

/// Rides with the devices that are connected.
async fn ride_with(
    app: &App,
    args: RideArgs,
    asked: Asked,
    carried_on: Option<(String, Resumption)>,
    interrupt: &mut Interrupt,
) -> Result<()> {
    let power_reference = args
        .reference
        .as_deref()
        .map(|selector| reference(&app.hub().states().borrow(), selector))
        .transpose()?;
    app.override_ride(RideOverrides {
        ftp_w: asked.ftp.map(|ftp| ftp.0),
        weight_kg: args.weight,
        matching: args.no_match.then_some(false),
        gears: args.no_gears.then_some(false),
        shelter: args
            .shelter
            .iter()
            .flat_map(PlayedShelter::points)
            .copied()
            .collect(),
        auto_pause: args.no_auto_pause.then_some(false),
        power_reference,
    })
    .await?;
    app.choose_place(asked.place).await?;
    app.choose(asked.ride).await?;
    match carried_on {
        Some((directory, how)) => app.carry_on_as_prepared(&directory, how).await?,
        None => app.start_ride().await?,
    }
    interrupt.set_holds_trainer(true);
    if let Some(note) = args.note {
        app.act(RideAction::Mark(note));
    }
    for notice in app.notices().latest().notices.iter() {
        last_word(format_args!("! {}", notice.text));
    }
    #[cfg(debug_assertions)]
    let panic_after = args.panic_after;
    #[cfg(not(debug_assertions))]
    let panic_after = None;
    let limits = Limits {
        seconds: args.seconds,
        panic_after,
    };
    let shown = guarded(ride(app, interrupt, limits)).await;
    app.act(RideAction::Save);
    last_word("saving the ride and releasing the trainer...");
    let mut stages = app.ride();
    let stage = stages.until(|stage| !stage.is_active()).await;
    interrupt.set_holds_trainer(false);
    let end = match stage.as_deref() {
        Some(RideStage::Over(end)) => conclude(end),
        _ => Err("the ride ended unexpectedly: open the app, which offers to save it".into()),
    };
    end.and(shown)
}

/// The last ride that was interrupted, if it is to go on.
fn carried_on(app: &App, carry_on: Option<From>) -> Result<Option<(String, Resumption)>> {
    let unfinished = &app.launched().latest().unfinished;
    let Some(from) = carry_on else {
        if !unfinished.is_empty() {
            say(format_args!(
                "{} earlier ride(s) were not finished: the app offers to save them, --carry-on \
                 goes on with the last",
                unfinished.len()
            ))?;
        }
        return Ok(None);
    };
    let ride = unfinished
        .first()
        .ok_or("no ride was interrupted: there is nothing to carry on")?;
    say(format_args!("carrying on {}", ride.directory))?;
    let how = Resumption {
        from: match from {
            From::Second => ResumeFrom::SameSecond,
            From::Step => ResumeFrom::StepStart,
        },
        // Without a keyboard nobody could say when.
        pedalling_resumes: !std::io::stdin().is_terminal(),
    };
    Ok(Some((ride.directory.clone(), how)))
}

/// When the ride is to end other than by the rider, in seconds ridden.
struct Limits {
    seconds: Option<u64>,
    /// For the tests.
    panic_after: Option<u64>,
}

/// Shows the ride and passes the keys on until it is over.
async fn ride(app: &App, interrupt: &mut Interrupt, limits: Limits) {
    // None if it is over already.
    let Some(mut snapshots) = app.session_snapshots() else {
        return;
    };
    let live_ride = app.live_ride();
    let zones = || {
        let live = live_ride.latest();
        let ride = live.ride.as_ref();
        ride.map_or_else(view::Zones::default, |ride| view::Zones {
            target: ride.target_zone,
            power: ride.power_zone,
        })
    };
    let mut screen = match Live::open() {
        Ok(Some(live)) => Screen::Live(live),
        // Without a terminal, or one that cannot do this: lines of text.
        Ok(None) | Err(_) => Screen::Plain {
            explained: Vec::new(),
        },
    };
    let mut keys = Keys::default();
    let mut is_stopping = false;
    let mut shown_at: Option<Instant> = None;
    loop {
        let mut is_due = shown_at.is_none_or(|at| at.elapsed() >= REFRESH);
        tokio::select! {
            () = interrupt.wait(), if !is_stopping => {
                is_stopping = true;
                screen.keep();
                app.act(RideAction::Save);
            }
            key = screen.key() => {
                match keys.press(key, &Arc::clone(&snapshots.borrow())) {
                    Action::None => {}
                    Action::Ride(action) => app.act(action),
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
        let ridden = snapshots.borrow().elapsed;
        let is_enough = |limit| ridden >= Duration::from_secs(limit);
        if limits.seconds.is_some_and(is_enough) && !is_stopping {
            is_stopping = true;
            app.act(RideAction::Save);
        }
        if is_due {
            shown_at = Some(Instant::now());
            let snapshot = Arc::clone(&snapshots.borrow_and_update());
            let is_over = |limit| snapshot.elapsed >= Duration::from_secs(limit);
            assert!(
                !limits.panic_after.is_some_and(is_over),
                "asked for by a test"
            );
            if screen.show(&snapshot, zones(), &keys).is_err() && !is_stopping {
                // Nobody is watching any more: the terminal was closed.
                is_stopping = true;
                app.act(RideAction::Save);
            }
        }
    }
    // Leave the last state on the screen.
    let _ = screen.show(&Arc::clone(&snapshots.borrow()), zones(), &Keys::default());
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

    fn show(
        &mut self,
        snapshot: &RideSnapshot,
        zones: view::Zones,
        keys: &Keys,
    ) -> std::io::Result<()> {
        match self {
            Self::Live(live) => {
                let mut lines = view::lines(snapshot, zones, Live::width());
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
fn conclude(end: &RideEnd) -> Result<()> {
    match &end.trainer {
        TrainerEnd::ReleasedBy(step) => last_word(format_args!("trainer released ({step})")),
        TrainerEnd::WasFree => last_word("trainer released (it was not held)"),
        // Among the problems.
        TrainerEnd::NotReleased => {}
    }
    match &end.directory {
        Some(directory) => {
            let ride = RideDir::open(directory);
            print_summary(&summarise(ride.read_journal()?)?);
            last_word(format_args!("ride saved in {directory}"));
            last_word(format_args!("FIT file: {}", ride.fit_path().display()));
        }
        None if end.problems.is_empty() => last_word("no ride saved"),
        None => {}
    }
    if end.problems.is_empty() {
        Ok(())
    } else {
        Err(end.problems.join("; ").into())
    }
}
