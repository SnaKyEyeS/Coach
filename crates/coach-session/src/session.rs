//! The task around the [`RideMachine`]: waits for whatever comes next, hands it
//! to the machine and does what it says.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use coach_core::workout::ResolvedWorkout;
use coach_devices::clock::SessionClock;
use coach_devices::control::{ControlError, Released};
use coach_devices::device::DeviceEvent;
use coach_record::journal::{Athlete, Header, WriteError};
use coach_record::recover::{FinaliseError, Finalised, finalise};
use coach_record::store::{RideDir, RideStore};
use jiff::Timestamp;
use tokio::sync::{mpsc, watch};
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::MissedTickBehavior;

use crate::config::RideConfig;
use crate::connect::{ConnectedDevice, Gathered};
use crate::machine::{Effect, End, Input, RideCommand, RideMachine, SetupError};
use crate::recorder::{Closed, Recorder};
use crate::rig::{Freed, Rig, close_all};
use crate::roles::Roles;
use crate::sleep::SleepMeter;
use crate::snapshot::RideSnapshot;

/// How often the machine is told that time has passed: how late the end of a
/// step may be noticed. The laps are exact all the same.
const TICK: Duration = Duration::from_millis(250);
/// A shorter sleep of the computer is not worth stopping for.
const SHORTEST_SLEEP: Duration = Duration::from_secs(1);

/// The time of day at the start of a session.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WallClock {
    /// Now.
    pub now: Timestamp,
    /// Local time minus UTC, in seconds.
    pub utc_offset_s: Option<i32>,
}

impl WallClock {
    /// The computer's clock and time zone.
    #[must_use]
    pub fn read() -> Self {
        let now = jiff::Zoned::now();
        Self {
            now: now.timestamp(),
            utc_offset_s: Some(now.offset().seconds()),
        }
    }
}

/// Everything a session needs.
pub struct Setup {
    /// The workout, in watts.
    pub workout: ResolvedWorkout,
    /// The devices, connected.
    pub gathered: Gathered,
    /// The user's wishes for the roles.
    pub roles: Roles,
    /// How the ride behaves.
    pub config: RideConfig,
    /// The time of day now.
    pub wall_clock: WallClock,
    /// Tells when the computer slept.
    pub sleep: Arc<dyn SleepMeter>,
    /// Where rides are kept.
    pub store: RideStore,
}

/// A session cannot start. The devices have been disconnected.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The ride makes no sense with these devices or settings.
    #[error(transparent)]
    Setup(#[from] SetupError),
    /// The journal cannot be created.
    #[error("cannot create the ride's files: {0}")]
    Journal(#[from] WriteError),
}

/// A ride on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedRide {
    /// Its directory.
    pub dir: RideDir,
    /// Its numbers.
    pub finalised: Finalised,
}

/// What came of a session. The two parts have nothing to do with each other:
/// look at both.
#[derive(Debug)]
#[must_use]
pub struct Outcome {
    /// The ride; `None` if there was none, or it was discarded.
    pub ride: Result<Option<SavedRide>, SessionError>,
    /// How the trainer was told to let go. If it was not, it may still hold a
    /// power: unplug it.
    pub trainer: Result<Released, ControlError>,
}

/// The ride could not be brought to its end. Whether the trainer was released is
/// told apart, in [`Outcome::trainer`].
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The FIT file could not be made. The journal is there; it can be tried
    /// again.
    #[error("cannot export {}: {source}", dir.path().display())]
    Export {
        /// The ride.
        dir: RideDir,
        /// Why.
        source: FinaliseError,
    },
    /// The files of a ride that is not to be kept could not be deleted.
    #[error("cannot delete the ride's files: {0}")]
    Delete(io::Error),
    /// The session was aborted or is defective. What was recorded can be
    /// recovered.
    #[error("the session stopped unexpectedly: {0}")]
    Stopped(#[from] tokio::task::JoinError),
}

/// A ride being ridden.
///
/// Dropping it ends the ride as [`RideCommand::Finish`] does, in the
/// background. Call [`outcome`](Self::outcome) to wait for the end.
pub struct Session {
    commands: mpsc::UnboundedSender<RideCommand>,
    snapshots: watch::Receiver<Arc<RideSnapshot>>,
    task: JoinHandle<Result<Option<SavedRide>, SessionError>>,
    freed: Freed,
    journal_closed: Closed,
    dir: RideDir,
}

impl Session {
    /// Starts recording and waits for the rider.
    ///
    /// # Errors
    /// [`StartError`].
    pub async fn start(setup: Setup) -> Result<Self, StartError> {
        let Gathered {
            devices,
            events,
            clock,
        } = setup.gathered;
        let now = clock.now();
        let infos = devices.iter().map(|connected| connected.info()).collect();
        let weight_kg = setup.config.weight_kg;
        let prepared = RideMachine::new(setup.workout, infos, setup.roles, setup.config, now)
            .map_err(StartError::from)
            .and_then(|machine| {
                let workout = machine.workout();
                let athlete = Athlete {
                    ftp_w: workout.ftp().0,
                    weight_kg,
                };
                let version = env!("CARGO_PKG_VERSION");
                let header = Header {
                    origin_ms: now.0,
                    utc_offset_s: setup.wall_clock.utc_offset_s,
                    workout: Some(workout.into()),
                    devices: machine.device_records(),
                    ..Header::new(version, setup.wall_clock.now, athlete)
                };
                let (dir, journal) = setup.store.create(&header)?;
                let (recorder, closed) = Recorder::start(journal).map_err(WriteError::Io)?;
                Ok((machine, dir, recorder, closed))
            });
        let (machine, dir, recorder, closed) = match prepared {
            Ok(prepared) => prepared,
            Err(error) => {
                close_all(devices).await;
                return Err(error);
            }
        };
        Ok(Self::launch(
            machine,
            devices,
            events,
            clock,
            setup.sleep,
            (recorder, closed),
            dir,
        ))
    }

    /// Starts the tasks of a session that has everything it needs.
    fn launch(
        machine: RideMachine,
        devices: Vec<ConnectedDevice>,
        events: mpsc::UnboundedReceiver<DeviceEvent>,
        clock: SessionClock,
        sleep: Arc<dyn SleepMeter>,
        (recorder, journal_closed): (Recorder, Closed),
        dir: RideDir,
    ) -> Self {
        let control = machine.trainer().and_then(|trainer| {
            devices
                .iter()
                .find(|connected| connected.device.source() == trainer)
                .and_then(|connected| connected.device.trainer())
        });
        let (rig, freed) = Rig::new(devices, control);
        let (commands, incoming) = mpsc::unbounded_channel();
        let (publish, snapshots) = watch::channel(Arc::new(machine.snapshot()));
        let actor = Actor {
            slept: sleep.slept(),
            sleep,
            machine,
            rig,
            recorder,
            recorder_health: Ok(()),
            clock,
            snapshots: publish,
        };
        Self {
            commands,
            snapshots,
            task: tokio::spawn(conclude(
                actor.run(incoming, events),
                journal_closed.clone(),
                dir.clone(),
            )),
            freed,
            journal_closed,
            dir,
        }
    }

    /// Asks for something. Ignored once the ride is over.
    pub fn send(&self, command: RideCommand) {
        let _ = self.commands.send(command);
    }

    /// The ride as it is now.
    #[must_use]
    pub fn snapshot(&self) -> Arc<RideSnapshot> {
        Arc::clone(&self.snapshots.borrow())
    }

    /// The ride as it changes. Closed once the ride is over.
    #[must_use]
    pub fn snapshots(&self) -> watch::Receiver<Arc<RideSnapshot>> {
        self.snapshots.clone()
    }

    /// Where the ride is recorded.
    #[must_use]
    pub fn dir(&self) -> &RideDir {
        &self.dir
    }

    /// Stops the session at once, without finishing the ride. The trainer is
    /// released and the devices are disconnected; the journal is left as after a
    /// crash.
    pub fn abort(&self) {
        self.task.abort();
    }

    /// Waits for the end of the ride: by the workout, or by a command. Returns
    /// when the ride is saved, the trainer released and every device
    /// disconnected.
    pub async fn outcome(self) -> Outcome {
        // Keeps the ride going: a closed channel would end it.
        let _commands = self.commands;
        let ride = self.task.await.map_err(SessionError::Stopped).flatten();
        // Also after an abort, when the task did not wait for it.
        self.journal_closed.wait().await;
        // The task that frees the hardware does not depend on the other. If it
        // died, the trainer was not told.
        let trainer = self.freed.await.unwrap_or(Err(ControlError::NotConnected));
        Outcome { ride, trainer }
    }
}

/// The session task's own state.
struct Actor {
    machine: RideMachine,
    rig: Rig,
    recorder: Recorder,
    /// What the machine knows of the journal.
    recorder_health: Result<(), String>,
    clock: SessionClock,
    sleep: Arc<dyn SleepMeter>,
    /// Sleep already accounted for.
    slept: Duration,
    snapshots: watch::Sender<Arc<RideSnapshot>>,
}

impl Actor {
    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<RideCommand>,
        mut events: mpsc::UnboundedReceiver<DeviceEvent>,
    ) -> End {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let input = tokio::select! {
                // A command is never kept waiting by a flood of data, nor data
                // that has arrived by the clock.
                biased;
                // Whoever gave the commands is gone: end the ride, keeping it.
                command = commands.recv() => {
                    Input::Command(command.unwrap_or(RideCommand::Finish))
                }
                answer = self.rig.answer() => Input::TrainerAnswer(answer),
                Some(event) = events.recv() => Input::Device(event),
                _ = tick.tick() => Input::Tick,
            };
            self.account_for_sleep();
            if let Some(end) = self.process(input) {
                // Dropping the rig frees the trainer, dropping the recorder
                // closes the journal.
                return end;
            }
        }
    }

    /// Before anything else is looked at after a sleep: the ride stops at the
    /// moment of falling asleep, then its clock is put right.
    fn account_for_sleep(&mut self) {
        let gap = self.sleep.slept().saturating_sub(self.slept);
        if gap >= SHORTEST_SLEEP {
            self.slept += gap;
            self.process(Input::Slept(gap));
            self.clock.put_forward(gap);
        }
    }

    /// Handles one input and shows the result.
    fn process(&mut self, input: Input) -> Option<End> {
        let now = self.clock.now();
        if input == Input::Tick {
            self.recorder.tick(now);
            let health = self.recorder.health();
            if health != self.recorder_health {
                self.recorder_health = health.clone();
                self.machine.handle(Input::Journal(health), now);
            }
        }
        let mut end = None;
        let mut entries = Vec::new();
        for effect in self.machine.handle(input, now) {
            match effect {
                // The trainer first: the rider feels it.
                Effect::Trainer(order) => self.rig.order(order),
                Effect::Record(entry) => entries.push(entry),
                Effect::End(how) => end = Some(how),
            }
        }
        for entry in entries {
            self.recorder.record(entry);
        }
        self.snapshots
            .send_replace(Arc::new(self.machine.snapshot()));
        end
    }
}

/// Rides, then does with the files what the end calls for.
async fn conclude(
    ride: impl Future<Output = End>,
    journal_closed: Closed,
    dir: RideDir,
) -> Result<Option<SavedRide>, SessionError> {
    let end = ride.await;
    // The file is complete once its writer has gone.
    journal_closed.wait().await;
    match end {
        End::Finished => save(dir).await,
        End::NothingRidden | End::Discarded => {
            dir.delete().map_err(SessionError::Delete)?;
            Ok(None)
        }
    }
}

/// Makes the files of a finished ride.
async fn save(dir: RideDir) -> Result<Option<SavedRide>, SessionError> {
    let ride = dir.clone();
    match spawn_blocking(move || finalise(&ride)).await? {
        Ok(finalised) => Ok(Some(SavedRide { dir, finalised })),
        // Ended within its first second.
        Err(FinaliseError::NothingToRecover) => {
            dir.delete().map_err(SessionError::Delete)?;
            Ok(None)
        }
        Err(source) => Err(SessionError::Export { dir, source }),
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::Ordering;

    use coach_core::units::Watts;
    use coach_core::workout::Limits;
    use coach_core::workout::library::SessionCode;
    use coach_devices::transport::Transport;
    use coach_devices::transport::sim::{SimTransport, TRAINER};

    use super::*;
    use crate::connect::Connector;
    use crate::recorder::tests::Disk;
    use crate::sleep::SystemSleep;

    #[tokio::test(start_paused = true)]
    async fn a_disk_that_hangs_does_not_delay_the_release() -> Result<(), Box<dyn std::error::Error>>
    {
        let sim = SimTransport::new(1);
        let transport: Arc<dyn Transport> = Arc::new(sim.clone());
        let mut scan = transport.scan().await?;
        let mut connector = Connector::new(transport);
        for _ in 0..3 {
            let found = scan.recv().await.ok_or("nothing found")?;
            connector.connect(&found).await?;
        }
        let Gathered {
            devices,
            events,
            clock,
        } = connector.finish();
        let workout = SessionCode::T1
            .workout()
            .resolve(Watts(190), &Limits::default())?;
        let infos = devices.iter().map(ConnectedDevice::info).collect();
        let machine = RideMachine::new(
            workout,
            infos,
            Roles::default(),
            RideConfig::default(),
            clock.now(),
        )?;
        let disk = Disk::default();
        let root = tempfile::tempdir()?;
        let session = Session::launch(
            machine,
            devices,
            events,
            clock,
            Arc::new(SystemSleep),
            Recorder::start(disk.writer()?)?,
            RideDir::open(root.path().join("ride")),
        );
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert!(sim.load().is_some());

        // A pause is synced to the disk at once, and the disk does not answer.
        disk.hangs.store(true, Ordering::Relaxed);
        session.send(RideCommand::Pause);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(sim.load(), None);
        session.send(RideCommand::Resume);
        tokio::time::sleep(Duration::from_secs(8)).await;
        assert!(sim.load().is_some());
        // Nor does it keep the end of a ride from freeing everything.
        session.send(RideCommand::Finish);
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(sim.load(), None);
        assert!(!sim.is_connected(TRAINER));
        disk.hangs.store(false, Ordering::Relaxed);
        Ok(())
    }
}
