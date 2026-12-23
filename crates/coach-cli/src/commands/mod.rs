//! One module per subcommand.

pub(crate) mod dump;
pub(crate) mod erg;
pub(crate) mod monitor;
pub(crate) mod ride;
pub(crate) mod rides;
pub(crate) mod scan;

use std::fs::File;
use std::io::Write;
use std::path::Path;
use std::time::Duration;

use clap::Args;
use coach_devices::capture::{CaptureWriter, CapturedDevice, open_for_append};
use coach_devices::control::{ControlSettings, ReleaseStep, Released};
use coach_devices::device::{Device, DeviceEvent};
use coach_devices::select::find;
use coach_devices::transport::{Discovery, Transport};
use futures::FutureExt;
use tokio::task::JoinSet;

use crate::Result;
use crate::interrupt::Interrupt;

/// How trainers are commanded.
#[derive(Args)]
pub(crate) struct ControlArgs {
    /// Ways to take the load off the trainer, tried in this order until it
    /// accepts one. If it accepts one and keeps the load, put another first.
    #[arg(
        long = "release",
        value_delimiter = ',',
        value_parser = parse_release,
        default_value = "level-road,stop,lowest-power,reset"
    )]
    release: Vec<ReleaseStep>,
}

fn parse_release(name: &str) -> std::result::Result<ReleaseStep, String> {
    ReleaseStep::from_name(name).ok_or_else(|| {
        let names = ReleaseStep::DEFAULT_ORDER.map(ReleaseStep::name);
        format!("not one of {}", names.join(", "))
    })
}

impl ControlArgs {
    pub(crate) fn settings(&self) -> ControlSettings {
        ControlSettings {
            release_order: self.release.clone(),
            ..ControlSettings::default()
        }
    }
}

/// The release in words.
pub(crate) fn describe_release(released: Released) -> String {
    match released {
        Released::By(step) => format!("trainer released ({})", step.name()),
        Released::NotHeld => "trainer released (it was not held)".to_owned(),
    }
}

/// Runs what stands between a trainer that is held and its release. A panic in
/// it becomes an error, so that the release still happens.
pub(crate) async fn guarded<T>(work: impl Future<Output = T>) -> Result<T> {
    std::panic::AssertUnwindSafe(work)
        .catch_unwind()
        .await
        .map_err(|_| "a defect in the program ended this early, see above".into())
}

/// Prints a closing message: with nobody left to read it (closed pipe or
/// terminal), there is nothing to report.
pub(crate) fn last_word(line: impl std::fmt::Display) {
    let _ = say(line);
}

/// Closes devices all at once, so that a slow one does not delay the others.
pub(crate) async fn close_all(devices: Vec<Device>) {
    let mut closing: JoinSet<()> = JoinSet::new();
    for device in devices {
        closing.spawn(device.close());
    }
    while closing.join_next().await.is_some() {}
}

/// A capture being written.
pub(crate) type Capture = CaptureWriter<File>;

/// Opens the capture file, before connecting so that a bad path fails at once.
pub(crate) fn open_log(path: Option<&Path>) -> Result<Option<File>> {
    path.map(|path| {
        open_for_append(path).map_err(|e| format!("cannot open {}: {e}", path.display()).into())
    })
    .transpose()
}

/// Starts a capture session for these devices (`(id, name)`).
pub(crate) fn capture(
    file: Option<File>,
    devices: impl IntoIterator<Item = (String, String)>,
) -> Result<Option<Capture>> {
    let header = devices
        .into_iter()
        .map(|(id, name)| CapturedDevice { id, name })
        .collect();
    Ok(file
        .map(|file| CaptureWriter::new(file, header))
        .transpose()?)
}

/// Writes an event to the capture, if there is one. Returns whether it did.
pub(crate) fn record(
    capture: Option<&mut Capture>,
    device: &str,
    event: &DeviceEvent,
) -> Result<bool> {
    match capture {
        Some(capture) => capture
            .event(device, event)
            .map_err(|e| format!("cannot write the capture: {e}").into()),
        None => Ok(false),
    }
}

/// How long to look for a device named on the command line.
pub(crate) const FIND_TIMEOUT: Duration = Duration::from_secs(12);

/// Runs a search, giving it up if a stop is asked for (which ends the scan).
/// `None` means stopped.
pub(crate) async fn unless_interrupted<T>(
    search: impl Future<Output = T>,
    interrupt: &mut Interrupt,
) -> Option<T> {
    tokio::select! {
        biased;
        () = interrupt.wait() => None,
        found = search => Some(found),
    }
}

/// The single device a selector names, or `None` if stopped first.
pub(crate) async fn find_one(
    transport: &dyn Transport,
    selector: &str,
    interrupt: &mut Interrupt,
) -> Result<Option<Discovery>> {
    let selectors = [selector.to_owned()];
    let search = find(transport, &selectors, FIND_TIMEOUT);
    match unless_interrupted(search, interrupt).await {
        Some(found) => Ok(found?.into_iter().next()),
        None => Ok(None),
    }
}

/// Prints a line. A closed pipe is an error like another, not a panic, so the
/// command still disconnects.
pub(crate) fn say(line: impl std::fmt::Display) -> std::io::Result<()> {
    writeln!(std::io::stdout(), "{line}")
}

/// The end of a run limited by `--seconds`; never, without a limit.
pub(crate) async fn time_limit(seconds: Option<u64>) {
    match seconds {
        Some(seconds) => tokio::time::sleep(Duration::from_secs(seconds)).await,
        None => std::future::pending().await,
    }
}
