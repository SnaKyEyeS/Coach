//! `coach-host`: the program in the background that the interface talks to.
//!
//! - `coach-host` or `coach-host run` serves a data directory until it is told to stop
//!   or nobody needs it.
//! - `coach-host start` sees to it that one runs, on its own, and returns.
//! - `coach-host launch -- INTERFACE...` does that and becomes the interface: what the
//!   product's icon starts.

use std::ffi::OsString;
use std::io::Write;
use std::os::unix::process::CommandExt;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;
use std::time::Duration;

use clap::{Args, Parser, Subcommand};
use coach_app_core::worlds::WorldsFrom;
use coach_app_core::{DataDir, DeviceSource, Options, RideThread};
use coach_host::coach;
use coach_host::host::{GRACE, Host, HostError, HostOptions};
use coach_host::place::{
    HostAddress, RuntimeDir, STARTERS_VARIABLE, plain, starters_directory, worlds_directory,
};
use coach_host::protocol::Farewell;
use coach_host::service::StartService;
use coach_host::start::{ALREADY_RUNNING, FOR_THE_RIDER, StartHostError, Starter, ensure, find};
use coach_host::{BUILD, log};
use tokio::runtime::{Builder, Runtime};
use tokio::signal::unix::{SignalKind, signal};

type Error = Box<dyn std::error::Error + Send + Sync>;

/// Says to use simulated devices, like `--sim`: an interface that starts a host hands
/// it on without knowing of it.
const SIMULATED: &str = "COACH_SIMULATED";
const DATA_DIR: &str = "COACH_DATA_DIR";
const WORLDS_DIR: &str = "COACH_WORLDS_DIR";
/// Another server for intervals.icu: a stand-in on this machine, for a run of the app on
/// invented data (`godot/soak.sh`). Taken with simulated devices only.
const INTERVALS_SERVER: &str = "COACH_INTERVALS_SERVER";
/// Tells the interface which build of the host it was started with.
const BUILD_VARIABLE: &str = "COACH_BUILD";
/// The exit status of `launch` when it could not become the interface; any other is the
/// interface's own. The launcher tells by it that a graphics card is not to blame
/// (`packaging/launch.sh`).
const NOT_LAUNCHED: u8 = 69;

#[derive(Parser)]
#[command(name = "coach-host", version, about = "Coach's background program")]
struct Cli {
    #[command(flatten)]
    whose: Whose,
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Args)]
struct Whose {
    /// Where everything is kept. Default: `$COACH_DATA_DIR`, else `coach` in the
    /// user's data directory.
    #[arg(long, global = true)]
    data_dir: Option<PathBuf>,
    /// Where the socket goes. Default: `$XDG_RUNTIME_DIR/coach`.
    #[arg(long, global = true)]
    runtime_dir: Option<PathBuf>,
    /// Where the virtual worlds are. Default: `$COACH_WORLDS_DIR`, else
    /// `share/coach/worlds` of the installation.
    #[arg(long, global = true)]
    worlds: Option<PathBuf>,
    /// Use simulated devices. Only with a data directory that was named, so that
    /// invented rides do not get among the rider's.
    #[arg(long, global = true)]
    sim: bool,
    /// How many seconds to stay with nobody to serve and no ride.
    #[arg(long, global = true, default_value_t = GRACE.as_secs())]
    grace: u64,
}

#[derive(Subcommand)]
enum Command {
    /// Serve until told to stop, or until nobody needs it.
    Run {
        /// Leave the terminal: a signal to it is not for this program.
        #[arg(long)]
        detached: bool,
    },
    /// See to it that a host runs in the background, and say where it listens.
    Start,
    /// Do that, then become the interface.
    Launch {
        /// The interface with its arguments.
        #[arg(last = true, required = true)]
        interface: Vec<OsString>,
    },
}

/// What was said on the command line and in the environment.
struct Settled {
    data: DataDir,
    runtime: RuntimeDir,
    worlds: Option<(PathBuf, WorldsFrom)>,
    is_simulated: bool,
    intervals_server: Option<String>,
    grace: u64,
}

impl Settled {
    /// The worlds, if somebody has named them. The packaged ones are found again by
    /// whoever is started, and are to be told apart from those.
    fn given_worlds(&self) -> Option<&PathBuf> {
        let (path, from) = self.worlds.as_ref()?;
        (*from == WorldsFrom::Launch).then_some(path)
    }
}

fn settle(whose: Whose) -> Result<Settled, Error> {
    let is_named = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    let is_simulated = whose.sim || is_named(SIMULATED);
    if is_simulated && whose.data_dir.is_none() && !is_named(DATA_DIR) {
        return Err("simulated devices need a data directory of their own: --data-dir".into());
    }
    let intervals_server = std::env::var_os(INTERVALS_SERVER)
        .filter(|value| !value.is_empty())
        .map(|value| stand_in(&value, is_simulated))
        .transpose()?;
    let data = match whose.data_dir {
        Some(path) => DataDir::at(plain(&std::path::absolute(path)?)),
        None => DataDir::of_user()?,
    };
    let runtime = match whose.runtime_dir {
        Some(path) => RuntimeDir::at(std::path::absolute(path)?),
        None => RuntimeDir::of_user()?,
    };
    let worlds = worlds_directory(
        whose.worlds,
        std::env::var_os(WORLDS_DIR),
        std::env::current_exe().ok().as_deref(),
    );
    // A host in the background stands elsewhere.
    let worlds = worlds
        .map(|(path, from)| std::path::absolute(path).map(|path| (path, from)))
        .transpose()?;
    Ok(Settled {
        data,
        runtime,
        worlds,
        is_simulated,
        intervals_server,
        grace: whose.grace,
    })
}

/// The address of a stand-in for a service, which may only be on this machine, and only for
/// invented data: an account's key goes wherever this says. Anything else is refused rather
/// than left aside, so that nobody takes the real service for the stand-in.
fn stand_in(value: &std::ffi::OsStr, is_simulated: bool) -> Result<String, Error> {
    if !is_simulated {
        return Err(format!("{INTERVALS_SERVER} is taken with simulated devices only").into());
    }
    let address = value.to_str().filter(|address| {
        let port = address.strip_prefix("http://127.0.0.1:");
        port.is_some_and(|port| port.parse::<u16>().is_ok())
    });
    let address = address
        .ok_or_else(|| format!("{INTERVALS_SERVER} must be http://127.0.0.1: and a port"))?;
    Ok(address.to_owned())
}

/// What runs beside the app: a new service gets its line here.
fn services(data: &DataDir) -> Vec<StartService> {
    vec![coach::claude(data.root())]
}

/// Three runtimes, so that what matters more never waits for a thread that something else
/// blocks: this one hears the clients and the signals, `work` carries the app and the services,
/// `rides` the devices and the ride's control loop.
async fn run(settled: Settled, work: &Runtime, rides: &RideThread) -> Result<Farewell, Error> {
    // From the first moment: a signal while it starts is not lost.
    let mut interrupt = signal(SignalKind::interrupt())?;
    let mut terminate = signal(SignalKind::terminate())?;
    let mut hangup = signal(SignalKind::hangup())?;
    // Asked again it is already ending: only a kill is faster than letting go of the
    // trainer.
    let stop = async move {
        tokio::select! {
            _ = interrupt.recv() => {}
            _ = terminate.recv() => {}
            _ = hangup.recv() => {}
        }
    };
    let devices = if settled.is_simulated {
        DeviceSource::Simulated { seed: 0 }
    } else {
        DeviceSource::Bluetooth
    };
    let mut app = Options::new(settled.data.clone(), devices);
    app.rides = Some(rides.handle().clone());
    // A host that was started by another has inherited the variable, if it was set.
    app.starters = starters_directory(
        std::env::var_os(STARTERS_VARIABLE),
        std::env::current_exe().ok().as_deref(),
    )
    // A host in the background stands at the root.
    .map(std::path::absolute)
    .transpose()?;
    app.intervals_server = settled.intervals_server;
    if let Some((worlds, from)) = settled.worlds {
        app.worlds = Some(worlds);
        app.worlds_from = from;
    }
    // What is ridden on simulated devices stays with its data.
    if !settled.is_simulated {
        app.downloads = dirs::download_dir();
    }
    let host = Host::start(HostOptions {
        grace: Duration::from_secs(settled.grace),
        services: services(&settled.data),
        work: Some(work.handle().clone()),
        ..HostOptions::new(app, settled.runtime)
    });
    Ok(host.await?.run(stop).await)
}

/// Has a host run in the background.
async fn start(settled: &Settled) -> Result<HostAddress, Error> {
    let mut arguments: Vec<OsString> = vec!["--grace".into(), settled.grace.to_string().into()];
    if settled.is_simulated {
        arguments.push("--sim".into());
    }
    if let Some(worlds) = settled.given_worlds() {
        arguments.extend(["--worlds".into(), worlds.into()]);
    }
    let starter = Starter {
        program: std::env::current_exe()?,
        arguments,
    };
    // Who was there before: a clone's `./coach` and an installed app share the data,
    // and either takes over from the other. That is said, not done in silence.
    let other = find(&settled.runtime, settled.data.root())
        .await
        .filter(|address| address.build != BUILD)
        .map(|address| (address.pid, program_of(address.pid)));
    let address = ensure(&settled.runtime, settled.data.root(), &starter).await?;
    if let Some((pid, program)) = other
        && address.pid != pid
    {
        let program = program.map_or_else(String::new, |path| format!(", {}", path.display()));
        let _ = writeln!(
            std::io::stderr(),
            "coach: replaced the background program of another build (process {pid}{program}). \
             A window of that build still open is now out of date."
        );
    }
    if address.build != BUILD {
        let _ = writeln!(
            std::io::stderr(),
            "coach: an older core is still running your ride (process {}). It is replaced when \
             Coach is opened after the ride.",
            address.pid
        );
    }
    Ok(address)
}

/// Which program a process runs, where the system tells.
fn program_of(pid: u32) -> Option<PathBuf> {
    std::fs::read_link(format!("/proc/{pid}/exe")).ok()
}

/// Hands the terminal, the surroundings and the process to the interface, which starts
/// a host itself if this one ends.
fn become_interface(settled: &Settled, interface: &[OsString]) -> Result<(), Error> {
    let [program, arguments @ ..] = interface else {
        return Err("no interface was named".into());
    };
    let mut command = std::process::Command::new(program);
    command
        .args(arguments)
        .env(DATA_DIR, settled.data.root())
        .env("COACH_HOST", std::env::current_exe()?)
        .env(BUILD_VARIABLE, BUILD);
    if let Some(worlds) = settled.given_worlds() {
        command.env(WORLDS_DIR, worlds);
    }
    if settled.is_simulated {
        command.env(SIMULATED, "1");
    }
    // Returns only if it fails.
    let error = command.exec();
    Err(format!("{} cannot be started: {error}", program.display()).into())
}

fn threads(name: &str, count: usize) -> std::io::Result<Runtime> {
    let mut builder = Builder::new_multi_thread();
    builder.worker_threads(count).thread_name(name);
    builder.enable_all().build()
}

fn carry_out(cli: Cli) -> Result<ExitCode, Error> {
    let settled = settle(cli.whose)?;
    // Before there is any thread.
    if let Some(Command::Run { detached: true }) = cli.command {
        // Fails if this process leads a session already, which is as good.
        let _ = rustix::process::setsid();
        std::env::set_current_dir("/")?;
    }
    let runtime = threads("coach-host", 1)?;
    match cli.command {
        None | Some(Command::Run { .. }) => {
            // Nothing a rider sets. If it is in his environment all the same, every service
            // "cannot be reached", and this is where it says why.
            if coach_sync::net::is_loopback_only() {
                log(format_args!(
                    "{} is set: nothing but this computer is reached",
                    coach_sync::net::LOOPBACK_ONLY
                ));
            }
            // Outlives everything that is told here to let go of the trainer.
            let rides = RideThread::start()?.with_log(Arc::new(|line| log(line)));
            let work = threads("coach-work", 2)?;
            let farewell = runtime.block_on(run(settled, &work, &rides));
            // Whatever still blocks has nothing to lose: the app is closed.
            work.shutdown_background();
            runtime.shutdown_background();
            let farewell = farewell?;
            Ok(match farewell {
                Farewell::Defect => ExitCode::FAILURE,
                Farewell::Idle | Farewell::Stopped => ExitCode::SUCCESS,
            })
        }
        Some(Command::Start) => {
            let address = runtime.block_on(start(&settled))?;
            let file = settled.runtime.address_file(settled.data.root());
            let _ = writeln!(
                std::io::stdout(),
                "process {} listens at {}\naddress file: {}",
                address.pid,
                address.socket.display(),
                file.display()
            );
            Ok(ExitCode::SUCCESS)
        }
        Some(Command::Launch { interface }) => {
            let started = runtime.block_on(start(&settled));
            drop(runtime);
            match started.and_then(|_| become_interface(&settled, &interface)) {
                Ok(()) => Ok(ExitCode::SUCCESS),
                Err(error) => {
                    let _ = writeln!(std::io::stderr(), "error: {error}");
                    Ok(ExitCode::from(NOT_LAUNCHED))
                }
            }
        }
    }
}

fn main() -> ExitCode {
    match carry_out(Cli::parse()) {
        Ok(code) => code,
        Err(error) => {
            let mut errors = std::io::stderr();
            // A sentence for the rider already: the interface shows it as it is.
            let _ = if error.is::<StartHostError>() {
                writeln!(errors, "{error}")
            } else {
                writeln!(errors, "error: {error}")
            };
            if let Some(said) = error.downcast_ref().and_then(HostError::for_the_rider) {
                let _ = writeln!(errors, "{FOR_THE_RIDER}{said}");
            }
            match error.downcast_ref() {
                Some(HostError::AlreadyRunning { .. }) => ExitCode::from(ALREADY_RUNNING),
                _ => ExitCode::FAILURE,
            }
        }
    }
}
