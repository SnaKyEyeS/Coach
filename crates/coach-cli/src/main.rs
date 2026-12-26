//! `coach`: find, inspect, watch and command training devices from a terminal,
//! ride workouts and manage the rides.

mod commands;
mod describe;
mod fast_forward;
mod interrupt;
mod terminal;

use std::io::Write;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use clap::{Parser, Subcommand};
use coach_devices::transport::sim::SimTransport;
use coach_devices::transport::{BleTransport, Transport};

/// Errors are only reported, so their types do not matter here.
type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Parser)]
#[command(name = "coach", version, about)]
struct Cli {
    /// Use simulated devices instead of Bluetooth.
    #[arg(long, global = true)]
    sim: bool,
    /// Have the running host do it, on the app's own data (`COACH_DATA_DIR` names
    /// another). For `rides`, `recover`, `monitor` and `demo`.
    #[arg(long, global = true)]
    host: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// List the peripherals around.
    Scan {
        /// How long to listen.
        #[arg(long, default_value_t = 8)]
        seconds: u64,
    },
    /// Print every service and characteristic of a device.
    Dump {
        /// Part of its name, or its id.
        device: String,
        /// How long to listen to what it notifies (0 to skip).
        #[arg(long, default_value_t = 10)]
        listen: u64,
        /// Append all the traffic to this capture file.
        #[arg(long)]
        log: Option<PathBuf>,
    },
    /// Show live values from several devices.
    Monitor {
        /// Part of a name, or an id; repeat for several. Default: every
        /// heart-rate, power and trainer device found.
        #[arg(long = "device")]
        devices: Vec<String>,
        /// Append all the traffic and link events to this capture file.
        #[arg(long)]
        log: Option<PathBuf>,
        /// Stop after this long (default: until Ctrl-C).
        #[arg(long)]
        seconds: Option<u64>,
    },
    /// Make a trainer hold a power.
    Erg {
        /// Part of its name, or its id.
        trainer: String,
        /// Target power.
        #[arg(value_parser = clap::value_parser!(i16).range(0..=2000))]
        watts: i16,
        /// Stop after this long (default: until Ctrl-C).
        #[arg(long)]
        seconds: Option<u64>,
        /// After the release stay connected for this many seconds and show the
        /// power, to feel whether the resistance is really gone.
        #[arg(long, default_value_t = 0)]
        after: u64,
        /// Append all the traffic and link events to this capture file.
        #[arg(long)]
        log: Option<PathBuf>,
        #[command(flatten)]
        control: commands::ControlArgs,
    },
    /// Development only: try a trainer's own gears step by step, on the bike. Writes a
    /// vendor's unpublished messages that are untried on hardware, and only while your legs
    /// are at rest: every gear is told first and pedalled then.
    GearsProbe(Box<commands::gears_probe::ProbeArgs>),
    /// Ride: a workout, a slope, a course or just so. Live values, everything
    /// recorded.
    Ride(Box<commands::ride::RideArgs>),
    #[command(flatten)]
    Files(commands::rides::FilesCommand),
    /// Fill a directory with example data: a plan under way, a rider, a course and
    /// some weeks of rides. For work on the app without devices.
    Demo {
        /// Where. It must have no plans and no rides. Default: a new temporary
        /// directory.
        directory: Option<PathBuf>,
    },
    /// The background process that the interface talks to.
    #[command(subcommand)]
    Host(commands::host::HostCommand),
}

/// What needs neither devices nor the data here, because the host has them.
async fn run_through_host(cli: Cli) -> Result<()> {
    let mut interrupt = interrupt::Interrupt::install()?;
    match cli.command {
        Command::Host(command) => commands::host::run(command, cli.sim, &mut interrupt).await,
        Command::Files(command) => commands::host::files(command).await,
        Command::Demo { directory: None } => commands::host::demo().await,
        Command::Monitor {
            devices,
            log: None,
            seconds,
        } if devices.is_empty() => commands::host::monitor(seconds, &mut interrupt).await,
        _ => Err("this does not go through the host: leave --host or the options out".into()),
    }
}

async fn run(cli: Cli) -> Result<()> {
    let mut interrupt = interrupt::Interrupt::install()?;
    // It makes its own transport: it refuses before it reaches for Bluetooth, and the
    // simulated trainer it tries behaves as asked.
    if let Command::GearsProbe(args) = cli.command {
        return commands::gears_probe::run(*args, cli.sim, &mut interrupt).await;
    }
    let transport: Arc<dyn Transport> = if cli.sim {
        Arc::new(SimTransport::new(0))
    } else {
        Arc::new(BleTransport::new().await?)
    };
    match cli.command {
        Command::Scan { seconds } => commands::scan::run(transport, seconds, &mut interrupt).await,
        Command::Dump {
            device,
            listen,
            log,
        } => commands::dump::run(&*transport, &device, listen, log, &mut interrupt).await,
        Command::Monitor {
            devices,
            log,
            seconds,
        } => commands::monitor::run(transport, &devices, log, seconds, &mut interrupt).await,
        Command::Erg {
            trainer,
            watts,
            seconds,
            after,
            log,
            control,
        } => {
            let order = commands::erg::Order {
                watts,
                seconds,
                after,
            };
            let control = control.settings();
            commands::erg::run(transport, &trainer, order, control, log, &mut interrupt).await
        }
        Command::Ride(args) => commands::ride::run(transport, *args, cli.sim, &mut interrupt).await,
        Command::Files(command) => commands::rides::run(&command, cli.sim),
        Command::Demo { directory } => commands::demo::run(directory),
        Command::Host(command) => commands::host::run(command, cli.sim, &mut interrupt).await,
        Command::GearsProbe(_) => Ok(()),
    }
}

fn start(cli: Cli) -> Result<()> {
    if cli.host || matches!(cli.command, Command::Host(_)) {
        return tokio::runtime::Runtime::new()?.block_on(run_through_host(cli));
    }
    match &cli.command {
        // Needs neither devices nor a runtime.
        Command::Files(command) => commands::rides::run(command, cli.sim),
        Command::Demo { directory } => commands::demo::run(directory.clone()),
        Command::Ride(args) if cli.sim && args.speed().is_some() => {
            fast_forward::block_on(args.speed().unwrap_or(1.0), run(cli))?
        }
        _ => tokio::runtime::Runtime::new()?.block_on(run(cli)),
    }
}

/// Has a panic leave the terminal usable, and its message readable.
fn restore_terminal_on_panic() {
    let report = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        terminal::restore();
        report(panic);
    }));
}

fn main() -> ExitCode {
    restore_terminal_on_panic();
    match start(Cli::parse()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            // Nothing to do if even this cannot be written.
            let _ = writeln!(std::io::stderr(), "error: {error}");
            ExitCode::FAILURE
        }
    }
}
