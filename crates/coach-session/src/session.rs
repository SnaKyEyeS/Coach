//! The task around the [`RideMachine`]: waits for whatever comes next, hands it
//! to the machine and does what it says.

use std::io;
use std::sync::Arc;
use std::time::Duration;

use coach_core::flywheel::remembered;
use coach_core::units::Instant;
use coach_devices::control::{ControlError, Released};
use coach_devices::hub::{ControlLease, DeviceHub, HubError, Listener};
use coach_record::flywheel;
use coach_record::journal::{Athlete, Body, Entry, Header, WriteError};
use coach_record::recover::{self, FinaliseError, Finalised, close, export};
use coach_record::store::{ReopenError, Reopened, RideDir, RideStore};
use jiff::Timestamp;
use tokio::sync::{mpsc, oneshot, watch};
use tokio::task::{JoinHandle, spawn_blocking};
use tokio::time::MissedTickBehavior;

use crate::config::RideConfig;
use crate::device::DeviceInfo;
use crate::frame::Frame;
use crate::machine::{
    Effect, End, Input, ResumeError, Resumption, RideCommand, RideMachine, SetupError,
};
use crate::mode::RideMode;
use crate::recorder::{Backlog, Closed, Recorder};
use crate::refusal::Refusal;
use crate::rig::{Freed, Rig};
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

/// Whether a session begins a ride or goes on with one.
#[derive(Debug, Clone, Default)]
pub enum Beginning {
    /// A new ride.
    #[default]
    New,
    /// A ride that a crash or a power cut interrupted
    /// ([`RideStore::unfinished`]). It goes on in its own journal and becomes one
    /// ride with a pause in it. [`Setup::mode`] must be what it was; the figures
    /// of the rider are taken from the ride.
    CarryOn {
        /// The ride.
        ride: RideDir,
        /// Where and how it goes on.
        how: Resumption,
    },
}

/// Everything a session needs, besides the hub.
pub struct Setup {
    /// A new ride, or which one goes on.
    pub beginning: Beginning,
    /// The kind of ride.
    pub mode: RideMode,
    /// Who does what, in the hub's numbers; see [`Roles::of`]. The devices of the
    /// ride are all those of the hub that are wanted and have ever been
    /// connected.
    pub roles: Roles,
    /// How the ride behaves.
    pub config: RideConfig,
    /// The time of day now.
    pub wall_clock: WallClock,
    /// Tells when the computer slept.
    pub sleep: Arc<dyn SleepMeter>,
    /// Where new rides are kept.
    pub store: RideStore,
}

/// A session cannot start. The devices are as they were; an interrupted ride
/// too.
#[derive(Debug, thiserror::Error)]
pub enum StartError {
    /// The ride makes no sense with these devices or settings.
    #[error(transparent)]
    Setup(#[from] SetupError),
    /// The trainer cannot be had.
    #[error(transparent)]
    Trainer(#[from] HubError),
    /// The journal cannot be created.
    #[error("cannot create the ride's files: {0}")]
    Journal(#[from] WriteError),
    /// The files of the interrupted ride cannot be used.
    #[error("the ride cannot be carried on: {0}")]
    Reopen(#[from] ReopenError),
    /// The interrupted ride cannot be carried on like this.
    #[error("the ride cannot be carried on: {0}")]
    Resume(ResumeError),
    /// The session is defective. The interrupted ride can still be saved.
    #[error("the ride cannot be carried on: {0}")]
    Stopped(#[from] tokio::task::JoinError),
}

impl From<ResumeError> for StartError {
    fn from(error: ResumeError) -> Self {
        match error {
            ResumeError::Setup(error) => Self::Setup(error),
            error => Self::Resume(error),
        }
    }
}

/// A ride on disk.
#[derive(Debug, Clone, PartialEq)]
pub struct SavedRide {
    /// Its directory.
    pub dir: RideDir,
    /// Its numbers.
    pub finalised: Finalised,
    /// Whether its FIT file was made; if not, why. The ride is none the worse: the
    /// file can be made at any time ([`export`]).
    pub fit: Result<(), String>,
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
    /// The ride could not be brought to its end. Its recording is there as after a
    /// crash; it can be tried again.
    #[error("{source}")]
    Unfinished {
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

/// Tells whoever gave a command what became of it. Dropped without a word if the ride was
/// over before.
pub type Verdict = oneshot::Sender<Result<(), Refusal>>;

/// A command, and who wants to know about it.
struct Request {
    command: RideCommand,
    verdict: Option<Verdict>,
}

/// Gives commands to a ride from any thread, without waiting for anything: they are in the
/// ride's hands when [`give`](Self::give) returns. It does not keep the ride going, which ends
/// with its [`Session`].
#[derive(Clone)]
pub struct Commands(mpsc::WeakUnboundedSender<Request>);

impl Commands {
    /// Asks for something. `verdict` is told once it is done and the snapshot shows it.
    pub fn give(&self, command: RideCommand, verdict: Verdict) {
        if let Some(ride) = self.0.upgrade() {
            let verdict = Some(verdict);
            let _ = ride.send(Request { command, verdict });
        }
    }
}

/// What a caller of [`Session::start_beside`] writes into the directory of a new ride.
type Beside = Box<dyn FnOnce(&RideDir) + Send>;

/// A ride being ridden.
///
/// Dropping it ends the ride as [`RideCommand::Finish`] does, in the
/// background. Call [`outcome`](Self::outcome) to wait for the end.
pub struct Session {
    commands: mpsc::UnboundedSender<Request>,
    snapshots: watch::Receiver<Arc<RideSnapshot>>,
    task: JoinHandle<Result<Option<SavedRide>, SessionError>>,
    freed: Freed,
    backlog: Backlog,
    journal_closed: Closed,
    dir: RideDir,
}

impl Session {
    /// Starts recording and waits for the rider. Borrows from the hub what the
    /// devices say and, if the ride commands a trainer, its control.
    ///
    /// The ride runs in the hub's runtime ([`DeviceHub::runtime`]), whoever starts it: its
    /// loop, the orders to the trainer and the release at the end. What may wait for a disk
    /// has threads of its own there.
    ///
    /// # Errors
    /// [`StartError`].
    pub async fn start(hub: &DeviceHub, setup: Setup) -> Result<Self, StartError> {
        Self::start_beside(hub, setup, |_| {}).await
    }

    /// The same, with something of the caller's put beside the journal of a new ride: there
    /// is no moment at which the ride is on and that is not there. `beside` is called with the
    /// ride's directory on a thread that may wait, before the ride hears of anything; not for a
    /// ride that is carried on.
    ///
    /// # Errors
    /// [`StartError`].
    pub async fn start_beside(
        hub: &DeviceHub,
        setup: Setup,
        beside: impl FnOnce(&RideDir) + Send + 'static,
    ) -> Result<Self, StartError> {
        Self::start_remembering(hub, setup, shown_by_the_last_rides, Box::new(beside)).await
    }

    /// The same with another reader of the last rides.
    async fn start_remembering(
        hub: &DeviceHub,
        setup: Setup,
        read: LastRides,
        beside: Beside,
    ) -> Result<Self, StartError> {
        // Before the devices are looked at, so that nothing falls in between.
        let events = hub.listen();
        let devices: Vec<DeviceInfo> = hub
            .states()
            .borrow()
            .iter()
            .filter(|device| device.is_wanted && !device.known.capabilities.is_empty())
            .map(DeviceInfo::of)
            .collect();
        let (config, forgotten) =
            remembering(setup.config, &devices, &setup.roles, &setup.store, read).await;
        let clock = hub.clock().clone();
        let (frame, machine, first, files) = match setup.beginning {
            Beginning::New => {
                let frame = Frame::new(clock, &devices);
                let now = frame.now();
                let machine = RideMachine::new(setup.mode, devices, setup.roles, config, now)?;
                (frame, machine, Vec::new(), None)
            }
            Beginning::CarryOn { ride, how } => {
                let interrupted = ride.clone();
                let Reopened {
                    header,
                    entries,
                    writer,
                } = spawn_blocking(move || interrupted.reopen()).await??;
                let wall = setup.wall_clock.now;
                let frame = Frame::resuming(clock, &devices, &header, &entries, wall);
                let mode = setup.mode;
                let (devices, roles) = (frame.devices(devices), frame.roles(setup.roles));
                let now = frame.now();
                // A long race takes some seconds to be ridden again. Whatever the devices say
                // meanwhile is heard after it.
                let carried_on = spawn_blocking(move || {
                    let journal = (&header, &entries[..]);
                    RideMachine::carry_on(mode, devices, roles, config, journal, now, how)
                });
                let (machine, first) = carried_on.await??;
                (frame, machine, first, Some((ride, writer)))
            }
        };
        // Before any file is made; given back by itself if one cannot be.
        let lease = match machine.trainer().and_then(|t| frame.at_the_hub(t)) {
            Some(trainer) => Some(hub.lease(trainer).await?),
            None => None,
        };
        let (dir, writer) = match files {
            Some(files) => files,
            None => {
                let header = header(&machine, frame.now(), &setup.wall_clock);
                let store = setup.store;
                let created = spawn_blocking(move || {
                    let (dir, writer) = store.create(&header)?;
                    beside(&dir);
                    Ok::<_, WriteError>((dir, writer))
                });
                created.await??
            }
        };
        // Where the devices are: nothing between the ride and its trainer runs elsewhere.
        let _there = hub.runtime().enter();
        let mut recorder = Recorder::start(writer).map_err(WriteError::Io)?;
        if let Some(message) = forgotten {
            let entry = Entry::new(frame.now(), Body::Diagnostic { message });
            recorder.0.record(entry);
        }
        Ok(Self::launch(
            (machine, first),
            lease,
            (frame, events),
            setup.sleep,
            recorder,
            dir,
        ))
    }

    /// Starts the tasks of a session that has everything it needs, in the runtime this is
    /// called in. `first` is what the machine wants done before anything happens.
    fn launch(
        (machine, first): (RideMachine, Vec<Effect>),
        lease: Option<ControlLease>,
        (frame, events): (Frame, Listener),
        sleep: Arc<dyn SleepMeter>,
        (recorder, journal_closed): (Recorder, Closed),
        dir: RideDir,
    ) -> Self {
        // Something to do before anything has happened: a ride carried on.
        let (rig, freed) = Rig::new(lease, !first.is_empty());
        let (commands, incoming) = mpsc::unbounded_channel();
        let (publish, snapshots) = watch::channel(Arc::new(machine.snapshot()));
        let backlog = recorder.backlog();
        let mut actor = Actor {
            slept: sleep.slept(),
            sleep,
            machine,
            rig,
            recorder,
            recorder_health: Ok(()),
            frame,
            verdict: None,
            snapshots: publish,
        };
        actor.carry_out(first);
        Self {
            commands,
            snapshots,
            task: tokio::spawn(conclude(
                actor.run(incoming, events),
                journal_closed.clone(),
                dir.clone(),
            )),
            freed,
            backlog,
            journal_closed,
            dir,
        }
    }

    /// Asks for something. Ignored once the ride is over.
    pub fn send(&self, command: RideCommand) {
        let _ = self.commands.send(Request {
            command,
            verdict: None,
        });
    }

    /// Asks for something and waits until it is done; the snapshot shows it then.
    ///
    /// # Errors
    /// [`Refusal`] if nothing came of it.
    pub async fn ask(&self, command: RideCommand) -> Result<(), Refusal> {
        let (verdict, answer) = oneshot::channel();
        let _ = self.commands.send(Request {
            command,
            verdict: Some(verdict),
        });
        // Not answered: the ride has ended before it.
        answer.await.unwrap_or(Err(Refusal::RideIsOver))
    }

    /// What gives this ride its commands from elsewhere.
    #[must_use]
    pub fn commands(&self) -> Commands {
        Commands(self.commands.downgrade())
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

    /// What of the ride is not in its journal yet.
    #[must_use]
    pub fn backlog(&self) -> Backlog {
        self.backlog.clone()
    }

    /// Where the ride is recorded.
    #[must_use]
    pub fn dir(&self) -> &RideDir {
        &self.dir
    }

    /// Stops the session at once, without finishing the ride. The trainer is
    /// released; the journal is left as after a crash.
    pub fn abort(&self) {
        self.task.abort();
    }

    /// Waits for the end of the ride: by the workout, or by a command. Returns
    /// when the ride is saved and the trainer released. The devices are back with
    /// the hub, connected.
    pub async fn outcome(self) -> Outcome {
        // Keeps the ride going: a closed channel would end it.
        let _commands = self.commands;
        let ride = self.task.await.map_err(SessionError::Stopped).flatten();
        // Also after an abort, when the task did not wait for it.
        self.journal_closed.wait().await;
        // The task that frees the trainer does not depend on the other. If it
        // died, the trainer was not told.
        let trainer = self.freed.await.unwrap_or(Err(ControlError::NotConnected));
        Outcome { ride, trainer }
    }
}

/// Reads what the last rides have shown of the flywheel of a trainer, with a power meter: both by their identifiers.
type LastRides = fn(&RideStore, &str, &str) -> Option<f64>;

fn shown_by_the_last_rides(store: &RideStore, trainer: &str, meter: &str) -> Option<f64> {
    remembered(flywheel::shown(store, trainer, meter))
}

/// The configuration with what the last rides on this trainer have shown of its flywheel, if it is ridden with virtual
/// gears. Of a ride that is carried on that is its own first part, too. A ride does without if they cannot be read: then with
/// a word on it for the journal.
async fn remembering(
    mut config: RideConfig,
    devices: &[DeviceInfo],
    roles: &Roles,
    store: &RideStore,
    read: LastRides,
) -> (RideConfig, Option<String>) {
    let trainer = &mut config.resistance.trainer;
    if config.gears.is_none() || trainer.shown_flywheel.is_some() {
        return (config, None);
    }
    // If they cannot be assigned the machine says so.
    let Ok(assigned) = roles.assign(devices) else {
        return (config, None);
    };
    let id = |source| {
        let device = devices.iter().find(|device| device.source == source);
        device.map(|device| device.id.clone())
    };
    let known = assigned
        .trainer
        .and_then(id)
        .zip(id(assigned.power_reference));
    if let Some((by, meter)) = known {
        let store = store.clone();
        let shown = spawn_blocking(move || read(&store, &by, &meter));
        match shown.await {
            Ok(shown) => trainer.shown_flywheel = shown,
            Err(error) => {
                let message = format!(
                    "nothing is remembered of the trainer's flywheel: the last rides could not be read: {error}"
                );
                return (config, Some(message));
            }
        }
    }
    (config, None)
}

/// The session task's own state.
struct Actor {
    machine: RideMachine,
    rig: Rig,
    recorder: Recorder,
    /// What the machine knows of the journal.
    recorder_health: Result<(), String>,
    frame: Frame,
    sleep: Arc<dyn SleepMeter>,
    /// Sleep already accounted for.
    slept: Duration,
    /// Who waits to hear about the command being carried out.
    verdict: Option<Verdict>,
    snapshots: watch::Sender<Arc<RideSnapshot>>,
}

impl Actor {
    async fn run(
        mut self,
        mut commands: mpsc::UnboundedReceiver<Request>,
        mut events: Listener,
    ) -> End {
        let mut tick = tokio::time::interval(TICK);
        tick.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            let input = tokio::select! {
                // A command is never kept waiting by a flood of data, nor data
                // that has arrived by the clock.
                biased;
                // Whoever gave the commands is gone: end the ride, keeping it.
                request = commands.recv() => {
                    let request = request.unwrap_or(Request {
                        command: RideCommand::Finish,
                        verdict: None,
                    });
                    self.verdict = request.verdict;
                    Input::Command(request.command)
                }
                answer = self.rig.answer() => Input::TrainerAnswer(answer),
                // Ends only with the hub; the ride goes on without.
                Some(event) = events.recv() => {
                    let Some(event) = self.frame.event(event) else { continue };
                    Input::Device(event)
                }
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
            self.frame.clock().put_forward(gap);
        }
    }

    /// Handles one input and shows the result.
    fn process(&mut self, input: Input) -> Option<End> {
        let now = self.frame.now();
        if input == Input::Tick {
            self.recorder.tick(now);
            let health = self.recorder.health();
            if health != self.recorder_health {
                self.recorder_health = health.clone();
                self.machine.handle(Input::Journal(health), now);
            }
        }
        let is_command = matches!(input, Input::Command(_));
        let effects = self.machine.handle(input, now);
        let refusal = effects.iter().find_map(|effect| match effect {
            Effect::Refuse(refusal) => Some(*refusal),
            _ => None,
        });
        let end = self.carry_out(effects);
        self.snapshots
            .send_replace(Arc::new(self.machine.snapshot()));
        if is_command {
            self.answer(refusal.map_or(Ok(()), Err));
        }
        end
    }

    /// Answers whoever gave the last command, if he wants to know.
    fn answer(&mut self, result: Result<(), Refusal>) {
        if let Some(verdict) = self.verdict.take() {
            let _ = verdict.send(result);
        }
    }

    fn carry_out(&mut self, effects: Vec<Effect>) -> Option<End> {
        let mut end = None;
        let mut entries = Vec::new();
        for effect in effects {
            match effect {
                // The trainer first: the rider feels it.
                Effect::Trainer { number, order } => self.rig.order(number, order),
                Effect::Record(entry) => entries.push(entry),
                Effect::End(how) => end = Some(how),
                // Told by whoever handed the command in.
                Effect::Refuse(_) => {}
            }
        }
        for entry in entries {
            self.recorder.record(entry);
        }
        end
    }
}

/// The head of a new ride's journal.
fn header(machine: &RideMachine, now: Instant, wall_clock: &WallClock) -> Header {
    let athlete = Athlete {
        ftp_w: machine.ftp().map_or(0, |ftp| ftp.0),
        weight_kg: machine.weight_kg(),
    };
    Header {
        origin_ms: now.0,
        utc_offset_s: wall_clock.utc_offset_s,
        workout: machine.workout_record(),
        mode: Some(machine.mode()),
        race: machine.race(),
        devices: machine.device_records(),
        ..Header::new(env!("CARGO_PKG_VERSION"), wall_clock.now, athlete)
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
        // Also a ride that never started, as far as this one knows: what was recorded
        // decides.
        End::Finished | End::NothingRidden => save(dir).await,
        End::Discarded => delete(dir).await,
    }
}

/// Leaves nothing of it. On a thread that may wait: the trainer is being released meanwhile.
async fn delete(dir: RideDir) -> Result<Option<SavedRide>, SessionError> {
    let deleted = spawn_blocking(move || dir.delete()).await?;
    deleted.map_err(SessionError::Delete)?;
    Ok(None)
}

/// Keeps a ride that is over, or deletes a recording that holds none.
async fn save(dir: RideDir) -> Result<Option<SavedRide>, SessionError> {
    let ride = dir.clone();
    let finalised = match spawn_blocking(move || close(&ride)).await? {
        Ok(recover::Closed::Ride(finalised)) => *finalised,
        Ok(recover::Closed::Nothing) => return delete(dir).await,
        Err(source) => return Err(SessionError::Unfinished { dir, source }),
    };
    let ride = dir.clone();
    let fit = match spawn_blocking(move || export(&ride)).await {
        Ok(made) => made.map_err(|error| error.to_string()),
        // The ride is safe, whatever became of that.
        Err(_) => Err("a defect in Coach".to_owned()),
    };
    Ok(Some(SavedRide {
        dir,
        finalised,
        fit,
    }))
}

#[cfg(test)]
mod tests {

    use coach_core::units::Watts;
    use coach_core::workout::{Limits, Step, Target, Workout};
    use coach_devices::hub::{HubOptions, found};
    use coach_devices::transport::sim::{SimTransport, TRAINER};

    use super::*;
    use crate::recorder::tests::Disk;
    use crate::sleep::SystemSleep;

    /// Whatever goes wrong while the last rides are read, a ride in virtual gears starts, a new one and one that is carried on.
    /// It is one with nothing remembered, and its journal says why.
    #[tokio::test(start_paused = true)]
    #[expect(clippy::panic, reason = "a reader that fails is what is tested")]
    async fn a_reader_that_fails_keeps_no_ride_from_starting()
    -> Result<(), Box<dyn std::error::Error>> {
        const SAYS: &str = "nothing is remembered of the trainer's flywheel";
        let root = tempfile::tempdir()?;
        let store = RideStore::new(root.path());
        let mut told = Vec::new();
        for (carries_on, read) in [
            (false, (|_, _, _| None) as LastRides),
            (false, |_, _, _| panic!("asked for by a test")),
            (true, |_, _, _| panic!("asked for by a test")),
        ] {
            let sim = SimTransport::new(1).with_one_gear();
            let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
            let mut scan = hub.scan().await?;
            for _ in 0..3 {
                hub.remember(found(&scan.recv().await.ok_or("nothing found")?));
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
            let beginning = if carries_on {
                let ride = store.unfinished()?.pop().ok_or("no ride to carry on")?;
                let how = Resumption::default();
                Beginning::CarryOn { ride, how }
            } else {
                Beginning::New
            };
            let setup = Setup {
                beginning,
                mode: RideMode::slope(coach_core::units::GradePercent(2.0)),
                roles: Roles::of(&hub.states().borrow()),
                config: RideConfig {
                    gears: Some(coach_core::gears::GearsConfig::default()),
                    ..RideConfig::default()
                },
                wall_clock: WallClock::read(),
                sleep: Arc::new(SystemSleep),
                store: store.clone(),
            };
            let begun = tokio::time::Instant::now();
            let session = Session::start_remembering(&hub, setup, read, Box::new(|_| {})).await?;
            tokio::time::sleep(Duration::from_secs(30)).await;
            let loads = sim.loads().into_iter();
            let loads = loads.map(|held| (held.at.duration_since(begun), held.load));
            told.push(loads.collect::<Vec<_>>());
            let dir = session.dir().clone();
            session.abort();
            let _ = session.outcome().await;
            let entries = dir.read_journal()?.collect::<io::Result<Vec<_>>>()?;
            let says = |entry: &Entry| matches!(&entry.body, Body::Diagnostic { message } if message.contains(SAYS));
            let said = entries.iter().filter(|entry| says(entry)).count();
            assert_eq!(said, told.len() - 1, "{entries:?}");
        }
        assert!(told.iter().all(|loads| loads.len() > 5), "{told:?}");
        assert_eq!(told[0], told[1]);
        Ok(())
    }

    #[tokio::test(start_paused = true)]
    async fn a_disk_that_hangs_does_not_delay_the_release() -> Result<(), Box<dyn std::error::Error>>
    {
        let sim = SimTransport::new(1);
        let hub = DeviceHub::new(Arc::new(sim.clone()), HubOptions::default());
        let mut scan = hub.scan().await?;
        for _ in 0..3 {
            let discovery = scan.recv().await.ok_or("nothing found")?;
            hub.remember(found(&discovery));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        let workout = Workout::new("Threshold")
            .step(Step::new(
                Duration::from_secs(15 * 60),
                Target::percent_ramp(45.0, 70.0),
            ))
            .resolve(Watts(190), &Limits::default())?;
        let devices: Vec<DeviceInfo> = hub.states().borrow().iter().map(DeviceInfo::of).collect();
        let frame = Frame::new(hub.clock().clone(), &devices);
        let machine = RideMachine::new(
            RideMode::workout(workout),
            devices,
            Roles::default(),
            RideConfig::default(),
            frame.now(),
        )?;
        let trainer = machine.trainer().ok_or("no trainer")?;
        let disk = Disk::default();
        let root = tempfile::tempdir()?;
        let session = Session::launch(
            (machine, Vec::new()),
            Some(hub.lease(trainer).await?),
            (frame, hub.listen()),
            Arc::new(SystemSleep),
            Recorder::start(disk.writer()?)?,
            RideDir::open(root.path().join("ride")),
        );
        tokio::time::sleep(Duration::from_secs(30)).await;
        assert!(sim.load().is_some());

        // A pause is synced to the disk at once, and the disk does not answer.
        let _hanging = disk.hang();
        session.send(RideCommand::Pause);
        tokio::time::sleep(Duration::from_millis(100)).await;
        assert_eq!(sim.load(), None);
        session.send(RideCommand::Resume);
        tokio::time::sleep(Duration::from_secs(8)).await;
        assert!(sim.load().is_some());
        // Nor does it keep the end of a ride from freeing everything.
        session.send(RideCommand::Finish);
        // The clock stands while the disk is waited for. Here time goes on all the same.
        for _ in 0..50 {
            tokio::time::advance(Duration::from_millis(100)).await;
        }
        assert_eq!(sim.load(), None);
        // The trainer is back with the hub, not cut off.
        assert!(sim.is_connected(TRAINER));
        assert!(hub.lease(trainer).await.is_ok());
        Ok(())
    }
}
