//! The app itself: what it owns, how commands are carried out and states made.
//!
//! # How it works
//!
//! - **Commands** that read or write the store go through one queue and are carried
//!   out one after the other on a thread that may block. So two commands given one
//!   after the other happen in that order, and nobody who gives one waits for a
//!   disk.
//! - **States.** The store says which of its areas a write has touched. After each
//!   command the states that depend on those areas are made again, before the
//!   command is answered: who has the answer sees the effect.
//! - **The ride** has tasks of its own that publish what they see. The devices are watched
//!   by a task too, which has them shown by a job.
//! - **The ride itself**, its control loop with the devices and what they are told, runs on
//!   a thread that none of all this can hold up: [`Options::rides`].

use std::borrow::Cow;
use std::cell::Cell;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::ops::Deref;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use coach_core::ftp_test::FtpProtocol;
use coach_core::metrics::PowerZones;
use coach_core::model::settings::FTP_TEST;
use coach_core::model::{Id, PlannedSession, Profile, Reversal, Ride};
use coach_core::workout::Workout;
use coach_devices::control::ControlSettings;
use coach_devices::hub::{Debts, DeviceHub, HubOptions};
use coach_devices::transport::Transport;
use coach_devices::transport::sim::SimTransport;
use coach_session::{RideConfig, SleepMeter, SystemSleep, WallClock};
use coach_store::{Area, DataDir, IdSource, Reader, SetAside, Store};
use jiff::Zoned;
use jiff::civil::Date;
use tokio::runtime::{Handle, Runtime};
use tokio::sync::{mpsc, watch};
use tokio::task::spawn_blocking;

use crate::bluetooth::Bluetooth;
use crate::error::{AppError, Result};
use crate::graphics;
use crate::plain;
use crate::preview::Judge;
use crate::reply::Reply;
use crate::ride::RideAction;
use crate::ride::thread::RideThread;
use crate::view::format::moment;
use crate::wire::{State, States};
use crate::worlds::WorldsFrom;
use crate::{
    calendar, coach, devices, fitness, found, ftp_test, gearing, home, launch, library, maps,
    open_plan, plan, plan_grid, prepare, proposals, race_setup, review, ride, ride_link, rider,
    settings, starters, strava, strava_post, sync, workout_editor, worlds,
};

/// How often the app looks whether the day or, by another program, the data has
/// changed.
const HEARTBEAT: Duration = Duration::from_secs(5);
/// The file in the data directory with the trainers that may still hold a load.
const HELD_TRAINERS: &str = "held-trainers.json";
/// How long closing waits for the background work of its own runtime.
const LAST_WORK: Duration = Duration::from_secs(2);

/// Says what time it is, where the rider is.
pub type Clock = Arc<dyn Fn() -> Zoned + Send + Sync>;

/// Takes a line for whoever looks for the cause of a trouble. The rider is told in other words.
pub type Log = Arc<dyn Fn(&str) + Send + Sync>;

/// How devices are reached.
#[derive(Clone)]
pub enum DeviceSource {
    /// Bluetooth. An adapter that is off or missing does not keep the app from
    /// starting: it is looked for whenever it is needed.
    Bluetooth,
    /// A trainer, pedals and a strap that are not there, ridden by nobody.
    Simulated {
        /// Decides the noise of their readings.
        seed: u64,
    },
    /// Any other way: a recording, or simulated devices that a test disturbs.
    Other(Arc<dyn Transport>),
}

/// What the app is started with.
#[derive(Clone)]
pub struct Options {
    /// Where everything is kept.
    pub data: DataDir,
    /// How devices are reached.
    pub devices: DeviceSource,
    /// How trainers are commanded and released.
    pub control: ControlSettings,
    /// How rides behave, as far as neither the settings nor the profile say it.
    pub ride: RideConfig,
    /// Where the devices and the rides run: a [`RideThread`](crate::RideThread)'s runtime, on
    /// which nothing else can hold them up. That of the host and of [`App::launch`]. None: with
    /// everything else, in the runtime that the app is attached in, for a test that moves its
    /// clock by hand.
    pub rides: Option<Handle>,
    /// Keep the computer awake during a ride. Default yes, unless the devices are
    /// simulated.
    pub keep_awake: bool,
    /// Take the rides on disk into the index at the start. Default yes; a tool that
    /// throws its data away afterwards need not read them all.
    pub index_rides: bool,
    /// Where the virtual worlds are, unless the setting names another place.
    pub worlds: Option<PathBuf>,
    /// What says that they are there, for the rider. Default: whoever started the app.
    pub worlds_from: WorldsFrom,
    /// Where the workouts that come with the app are, to put into the library the first
    /// time. None: no such folder came with it.
    pub starters: Option<PathBuf>,
    /// Where files for the rider go: his folder for downloads. Default: a folder of its own
    /// in the data directory, so that nothing but the app itself writes to his.
    pub downloads: Option<PathBuf>,
    /// Another address for intervals.icu, for tests.
    pub intervals_server: Option<String>,
    /// How Strava is reached: its own addresses, or a stand-in's for tests.
    pub strava: coach_sync::strava::Setup,
    /// Tells when the computer slept.
    pub sleep: Arc<dyn SleepMeter>,
    /// What time it is.
    pub clock: Clock,
    /// What makes the identifiers of what is stored differ. Random, unless what the app
    /// makes has to be the same in every run.
    pub ids: IdSource,
    /// Where technical causes go. Default: nowhere.
    pub log: Log,
}

impl Options {
    /// The usual way to run on this data with these devices.
    #[must_use]
    pub fn new(data: DataDir, devices: DeviceSource) -> Self {
        Self {
            data,
            keep_awake: matches!(devices, DeviceSource::Bluetooth),
            devices,
            control: ControlSettings::default(),
            ride: RideConfig::default(),
            rides: None,
            index_rides: true,
            worlds: None,
            worlds_from: WorldsFrom::Launch,
            starters: None,
            downloads: None,
            intervals_server: None,
            strava: coach_sync::strava::Setup::default(),
            sleep: Arc::new(SystemSleep),
            clock: Arc::new(Zoned::now),
            ids: coach_store::random_ids(),
            log: Arc::new(|_| {}),
        }
    }
}

/// What the screens look at: decides what of the data the states show.
#[derive(Default)]
pub(crate) struct Looks {
    pub(crate) calendar: Option<calendar::Range>,
    pub(crate) review: Option<review::Open>,
    /// Whether the worlds and routes are being chosen from.
    pub(crate) routes: bool,
}

type Done = Box<dyn FnOnce() + Send>;
type Job = Box<dyn FnOnce(&Arc<Core>) -> Done + Send>;

pub(crate) struct Core {
    pub(crate) store: Store,
    pub(crate) hub: DeviceHub,
    pub(crate) options: Options,
    pub(crate) states: States,
    pub(crate) looks: Mutex<Looks>,
    pub(crate) prepared: Mutex<prepare::Prepared>,
    /// Whether a job that shows the devices waits in the queue: see
    /// [`devices::have_shown`](crate::devices::have_shown).
    pub(crate) devices_due: AtomicBool,
    /// Lets a test stop the next one that shows them right after its look.
    #[cfg(test)]
    pub(crate) after_look: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
    pub(crate) ride: Mutex<Option<ride::Current>>,
    /// Set, with the lock of `ride` held, when the app is closed: no ride begins any more. One
    /// that did would never be told to end, and the end waits for it.
    pub(crate) is_closing: AtomicBool,
    /// The last move of a session: the number its undo names, and how to take it back.
    pub(crate) moved: Mutex<Option<(u32, Vec<Reversal>)>>,
    /// The looks that the rider has asked for again in this run, and when: so that what is
    /// said of one that fails once more shows that it was tried.
    pub(crate) tried_again: Mutex<BTreeMap<Id<Ride>, Zoned>>,
    /// What the rider did with the question about rides and sessions.
    pub(crate) links: Mutex<ride_link::Memory>,
    /// Held by whoever commands the trainer: a ride, or the release at launch.
    pub(crate) trainer: Arc<tokio::sync::Mutex<()>>,
    pub(crate) search: Mutex<Option<tokio::task::AbortHandle>>,
    pub(crate) previews: Mutex<library::PreviewCache>,
    pub(crate) editor: Mutex<Option<workout_editor::Session>>,
    /// What was done to plans by hand, to take it back.
    pub(crate) hand_edits: Mutex<Vec<plan_grid::Kept>>,
    pub(crate) replays: Mutex<review::ReplayCache>,
    pub(crate) worlds: Mutex<worlds::Catalogue>,
    /// The interface that is running, as far as its graphics card goes.
    pub(crate) graphics: Mutex<graphics::Running>,
    pub(crate) maps: Mutex<maps::Maps>,
    pub(crate) found: Mutex<found::Found>,
    pub(crate) race_times: Arc<Mutex<race_setup::Times>>,
    pub(crate) tests: Mutex<ftp_test::KnownTests>,
    /// What the home page last said of the trainer.
    pub(crate) home_seen: Mutex<Option<home::TrainerSeen>>,
    pub(crate) sync: sync::Sync,
    pub(crate) strava: strava::Link,
    /// The last ride that was saved and is to be looked at by the coach.
    pub(crate) saved: watch::Sender<Option<Id<Ride>>>,
    /// Changes each time a ride is deleted.
    pub(crate) deleted: watch::Sender<u64>,
    /// Whether the coach works with nobody there to answer him.
    pub(crate) unattended: AtomicBool,
    /// Who pays for the chosen coach, as the chat says; none where the settings' own words
    /// hold.
    pub(crate) billing: Mutex<Option<String>>,
    touched: Mutex<BTreeSet<Area>>,
    jobs: mpsc::UnboundedSender<Job>,
    handle: Handle,
}

/// Locks even after a panic of another holder: each of these is written in one
/// step.
pub(crate) fn lock<T: ?Sized>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The profile with what is always asked of it.
pub(crate) struct Rider {
    pub(crate) profile: Profile,
    pub(crate) today: Date,
    /// How he rides an FTP test that a session asks for.
    pub(crate) protocol: FtpProtocol,
}

impl Rider {
    pub(crate) fn judge_on(&self, date: Date) -> Judge {
        let rider = self.profile.on(date);
        Judge {
            ftp: rider.ftp_indoors(),
            zones: rider.power_zones,
        }
    }

    /// The rider as of now. A day to come is ridden with today's figures.
    pub(crate) fn judge(&self) -> Judge {
        self.judge_on(self.today)
    }

    pub(crate) fn zones_on(&self, date: Date) -> PowerZones {
        self.profile.on(date).power_zones
    }
}

impl Core {
    pub(crate) fn now(&self) -> Zoned {
        (self.options.clock)()
    }

    /// A moment in words, where the rider is.
    pub(crate) fn moment_text(&self, unix_ms: i64) -> String {
        let at = jiff::Timestamp::from_millisecond(unix_ms).unwrap_or_default();
        moment(&at.to_zoned(self.now().time_zone().clone()))
    }

    pub(crate) fn today(&self) -> Date {
        self.now().date()
    }

    pub(crate) fn wall_clock(&self) -> WallClock {
        let now = self.now();
        WallClock {
            now: now.timestamp(),
            utc_offset_s: Some(now.offset().seconds()),
        }
    }

    pub(crate) fn rider(&self, reader: &Reader<'_>) -> Result<Rider> {
        Ok(Rider {
            profile: reader.profile()?,
            today: self.today(),
            protocol: FtpProtocol::from_setting(&reader.setting(&FTP_TEST)?),
        })
    }

    /// The workout of a session, if it has one. For one that asks for a test it is that of
    /// the protocol ridden, or before that of the one the rider has chosen.
    pub(crate) fn workout_of<'a>(
        &self,
        session: &'a PlannedSession,
        rider: &Rider,
    ) -> Option<Cow<'a, Workout>> {
        let ridden = session.ride.and_then(|ride| {
            let test = lock(&self.tests).get(&ride).cloned().flatten();
            test.map(|(protocol, _)| protocol)
        });
        session.workout_by(ridden.unwrap_or(rider.protocol))
    }

    /// The runtime of the app's tasks.
    pub(crate) fn handle(&self) -> &Handle {
        &self.handle
    }

    pub(crate) fn looks(&self) -> MutexGuard<'_, Looks> {
        lock(&self.looks)
    }

    /// Has these states made again with the next command.
    pub(crate) fn touch(&self, areas: &[Area]) {
        lock(&self.touched).extend(areas);
    }

    /// Queues work on the store. Dropped if the app is gone.
    fn enqueue(&self, job: Job) {
        let _ = self.jobs.send(job);
    }

    /// The ride that is on, or waits to be carried on, is another: what may be done to a
    /// plan is told again, though nothing was stored.
    pub(crate) fn ride_in_hand_changed(&self) {
        lock(&self.touched).extend([coach_store::Area::Proposals, coach_store::Area::Calendar]);
        self.enqueue(Box::new(|_| Box::new(|| {})));
    }

    /// The coach can be reached, or not, in another way than before: what the pages say
    /// of him is made again.
    pub(crate) fn coach_changed(&self) {
        lock(&self.touched).extend([coach_store::Area::Rides]);
        self.enqueue(Box::new(|_| Box::new(|| {})));
    }

    /// Makes the states again that depend on what was touched.
    fn refresh(self: &Arc<Self>) {
        use Area::{
            Bikes, Calendar, CoachingLog, Courses, Library, Profile, Proposals, Races, Rides,
            Settings, Sync,
        };
        let touched = std::mem::take(&mut *lock(&self.touched));
        if touched.is_empty() {
            return;
        }
        let is_any = |areas: &[Area]| areas.iter().any(|area| touched.contains(area));
        let states = &self.states;
        if is_any(&[Settings, Sync, Calendar]) {
            self.show(&states.settings, |reader| settings::load(self, reader));
        }
        if is_any(&[Settings]) {
            self.show(&states.worlds, |reader| worlds::load(self, reader, false));
            if let Err(error) = self.store.read(|reader| Ok(self.show_system(reader))) {
                self.notice(plain::store(&error));
            }
        }
        // Virtual gears decide which tests can be ridden.
        if is_any(&[Profile, Bikes, Calendar, Rides, Proposals, Settings]) {
            self.show(&states.rider, |reader| rider::load(self, reader));
        }
        if is_any(&[Bikes]) {
            self.show(&states.gearing, gearing::load);
        }
        if is_any(&[Proposals, Profile, Calendar, Library]) {
            match proposals::held_back(self) {
                Ok(held) => self.show(&states.proposals, |reader| {
                    proposals::load(self, reader, &held)
                }),
                Err(error) => self.notice(error.to_string()),
            }
        }
        // The watts of the draft are at the rider's FTP.
        if is_any(&[Profile]) {
            self.show_editor();
        }
        if is_any(&[Library, Courses, Profile, Calendar]) {
            self.show(&states.library, |reader| library::load(self, reader));
        }
        if is_any(&[CoachingLog]) {
            self.show(&states.coach_notes, |reader| coach::notes(self, reader));
        }
        // What deleting a session asks depends on whether the calendar is mirrored.
        if is_any(&[
            Calendar,
            Rides,
            Profile,
            CoachingLog,
            Proposals,
            Settings,
            Sync,
        ]) {
            self.show(&states.calendar, |reader| calendar::load(self, reader));
        }
        if is_any(&[Calendar, Rides]) {
            self.show_link_question();
        }
        // Loads depend on the rider and the protocol of a test; what stopping asks, on
        // whether the calendar is mirrored.
        if is_any(&[Calendar, Rides, Profile, Settings, Sync]) {
            self.show(&states.plan, |reader| plan::load(self, reader));
            open_plan::refresh(self);
            plan_grid::refresh(self);
        }
        // The days to come are the calendar's sessions, at the rider's FTP and protocol.
        if is_any(&[Calendar, Rides, Profile, Settings]) {
            self.show(&states.fitness, |reader| fitness::load(self, reader));
        }
        if is_any(&[Sync, Settings, Calendar, Rides, Profile, Proposals]) {
            self.show(&states.sync, |reader| sync::load(self, reader));
        }
        // "Always" may be the rule no longer.
        if is_any(&[Settings])
            && let Err(error) = strava::apply_rule(self)
        {
            self.notice(error.to_string());
        }
        if is_any(&[Settings, Sync]) {
            self.show(&states.strava, |reader| strava::load(self, reader));
        }
        if is_any(&[Rides, Calendar, Profile, Proposals, Settings, Sync]) {
            review::refresh(self);
            strava_post::refresh(self);
        }
        // The page of a test has those that were ridden, with what became of each.
        if is_any(&[
            Calendar, Courses, Library, Profile, Bikes, Settings, Rides, Proposals, Races,
        ]) {
            prepare::refresh(self);
        }
        // Last: it quotes the library and the proposals as they are now.
        if is_any(&[
            Calendar,
            Rides,
            Profile,
            Proposals,
            CoachingLog,
            Library,
            Courses,
            Races,
            Settings,
        ]) {
            home::refresh(self);
        }
    }

    pub(crate) fn show_link_question(&self) {
        let states = &self.states;
        self.show(&states.link_question, |reader| {
            ride_link::load(self, reader)
        });
    }

    /// Makes the settings' screen again, for what it shows that the store does not hold.
    pub(crate) fn show_settings(&self) {
        let states = &self.states;
        self.show(&states.settings, |reader| settings::load(self, reader));
    }

    /// Makes again what depends on the card the interface is on.
    pub(crate) fn show_graphics(&self) {
        let states = &self.states;
        self.show(&states.settings, |reader| settings::load(self, reader));
        self.show(&states.worlds, |reader| worlds::load(self, reader, false));
    }

    fn show<T: PartialEq + Default>(
        &self,
        state: &State<T>,
        load: impl FnOnce(&Reader<'_>) -> Result<T>,
    ) {
        match self.store.read(|reader| Ok(load(reader))) {
            Ok(Ok(new)) => state.publish(new),
            // What was shown stays.
            Ok(Err(error)) => self.notice(error.to_string()),
            Err(error) => self.notice(plain::store(&error)),
        }
    }
}

thread_local! {
    static IS_THE_WORKER: Cell<bool> = const { Cell::new(false) };
}

/// Whether this thread carries out a job, or attaches the app, before there are any.
pub(crate) fn is_the_worker() -> bool {
    IS_THE_WORKER.get()
}

/// Makes this thread the one that publishes, until this is dropped.
struct AtWork(bool);

impl AtWork {
    fn begin() -> Self {
        Self(IS_THE_WORKER.replace(true))
    }
}

impl Drop for AtWork {
    fn drop(&mut self) {
        IS_THE_WORKER.set(self.0);
    }
}

/// Carries out what is queued, one after the other, until the app is gone.
///
/// **What the pages show of the devices is published from here and from nowhere else**: the
/// devices themselves with what a search finds, the preparation, the home page and the
/// interrupted rides. So a later look is always published later, and no lock is needed to
/// have it so. While the app is being attached there is no queue yet, and that thread does
/// the same. (What the devices measure, once a second, has its one publisher in the watcher
/// of the hub.)
///
/// **A ride takes part in none of this.** Its control loop, the devices and what they are told
/// have a thread of their own ([`Options::rides`]). All other tasks share a few: what shows the
/// ride, too, and the coach. So a task never does what may take a while on its own thread: no
/// read or write of the store (which looks, in a debug build), no file, and no lock that
/// somebody holds over one. It queues a job here, or uses `spawn_blocking`, and awaits the
/// answer if it needs one. The locks of the [`Core`] that a task does take are held for a
/// moment in memory and never over an `.await`.
async fn work(core: Weak<Core>, mut jobs: mpsc::UnboundedReceiver<Job>) {
    while let Some(job) = jobs.recv().await {
        let Some(core) = core.upgrade() else { break };
        // A job that panics gives no answer; the next one is none the worse.
        let _ = spawn_blocking(move || {
            let _at_work = AtWork::begin();
            let done = job(&core);
            core.refresh();
            // The answer comes last, and does not keep the app alive.
            drop(core);
            done();
        })
        .await;
    }
}

/// Notices a new day, what other programs have written, and what is out of date.
async fn heartbeat(core: Weak<Core>, mut today: Date) {
    let mut beat = tokio::time::interval(HEARTBEAT);
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        beat.tick().await;
        let Some(core) = core.upgrade() else { break };
        let now = core.today();
        let is_new_day = std::mem::replace(&mut today, now) != now;
        core.enqueue(Box::new(move |core| {
            if is_new_day {
                core.touch(&[
                    Area::Calendar,
                    Area::CoachingLog,
                    Area::Profile,
                    Area::Rides,
                ]);
            }
            let noted = core.store.poll().and_then(|_| {
                let is_due = core
                    .states
                    .proposals
                    .latest()
                    .pending
                    .iter()
                    .any(|proposal| {
                        proposal
                            .expires_at_unix_ms
                            .is_some_and(|at| at <= core.now().timestamp().as_millisecond())
                    });
                if is_due {
                    core.store.write(|writer| writer.expire_proposals())?;
                }
                Ok(())
            });
            if let Err(error) = noted {
                core.notice(plain::store(&error));
            }
            Box::new(|| {})
        }));
    }
}

/// The app. Cheap to clone: every clone is the same app, usable from any thread.
///
/// It gives [`Reply`]s to commands and shows its state as [`Watch`](crate::Watch)es, one for each
/// area; see the [crate's documentation](crate) for how to use both.
#[derive(Clone)]
pub struct App {
    core: Arc<Core>,
}

impl fmt::Debug for App {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("App")
            .field("data", self.core.store.data_dir())
            .finish_non_exhaustive()
    }
}

impl App {
    /// Starts the app on a runtime of its own, for callers that have none: a window
    /// that draws frames, a plain program. Its rides have a thread of their own, unless the
    /// options name a place for them.
    ///
    /// # Errors
    /// If the runtime cannot be made or the data cannot be opened.
    pub fn launch(mut options: Options) -> Result<RunningApp> {
        let no_threads = |source| AppError::Io {
            name: "the app's background work".to_owned(),
            source,
        };
        let rides = match options.rides {
            Some(_) => None,
            None => {
                let rides = RideThread::start().map_err(no_threads)?;
                Some(rides.with_log(Arc::clone(&options.log)))
            }
        };
        if let Some(rides) = &rides {
            options.rides = Some(rides.handle().clone());
        }
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("coach")
            .enable_all()
            .build()
            .map_err(no_threads)?;
        let app = {
            let _inside = runtime.enter();
            Self::attach(options)?
        };
        Ok(RunningApp {
            app,
            runtime: Some(runtime),
            _rides: rides,
        })
    }

    /// Starts the app on the runtime this is called in. [`close`](Self::close) it
    /// at the end.
    ///
    /// The states of the data are there when this returns; the devices are being
    /// connected and the rides on disk looked at.
    ///
    /// # Errors
    /// If the data cannot be opened.
    pub fn attach(options: Options) -> Result<Self> {
        let clock = Arc::clone(&options.clock);
        // The store's day is the app's: what is past when a plan is followed.
        let zone = (options.clock)().time_zone().clone();
        let store = Store::open_with_ids(
            options.data.clone(),
            Arc::new(move || clock().timestamp()),
            zone,
            Arc::clone(&options.ids),
        )?;
        let transport: Arc<dyn Transport> = match &options.devices {
            DeviceSource::Bluetooth => Arc::new(Bluetooth::default()),
            DeviceSource::Simulated { seed } => Arc::new(SimTransport::new(*seed).with_one_gear()),
            DeviceSource::Other(transport) => Arc::clone(transport),
        };
        let hub_options = HubOptions {
            control: options.control.clone(),
            debts: Arc::new(Debts::told_in(options.data.root().join(HELD_TRAINERS), {
                let log = Arc::clone(&options.log);
                move |line: &str| log(line)
            })),
        };
        let hub = {
            // The devices stay in the runtime they are made in, and a ride goes where they are.
            let _there = options.rides.as_ref().map(Handle::enter);
            DeviceHub::new(transport, hub_options)
        };
        let (jobs, queue) = mpsc::unbounded_channel();
        let today = (options.clock)().date();
        let core = Arc::new(Core {
            states: States::new(),
            looks: Mutex::default(),
            prepared: Mutex::default(),
            devices_due: AtomicBool::new(false),
            #[cfg(test)]
            after_look: Mutex::default(),
            ride: Mutex::default(),
            is_closing: AtomicBool::new(false),
            moved: Mutex::default(),
            tried_again: Mutex::default(),
            trainer: Arc::default(),
            search: Mutex::default(),
            previews: Mutex::default(),
            hand_edits: Mutex::default(),
            editor: Mutex::default(),
            replays: Mutex::default(),
            worlds: Mutex::default(),
            graphics: Mutex::default(),
            links: Mutex::default(),
            maps: Mutex::default(),
            found: Mutex::default(),
            race_times: Arc::default(),
            tests: Mutex::default(),
            home_seen: Mutex::default(),
            sync: sync::Sync::default(),
            strava: strava::Link::new(options.data.root()),
            saved: watch::Sender::new(None),
            deleted: watch::Sender::new(0),
            unattended: AtomicBool::new(false),
            billing: Mutex::default(),
            touched: Mutex::new(Area::ALL.iter().copied().collect()),
            jobs,
            handle: Handle::current(),
            store,
            hub,
            options,
        });
        let noticed = Arc::downgrade(&core);
        core.store.on_set_aside(move |rows| {
            if let Some(core) = noticed.upgrade() {
                for sentence in SetAside::tell(rows) {
                    core.notice(sentence);
                }
            }
        });
        if let Some(problem) = core.store.backup_problem() {
            // Why is the system's or the database's own words.
            (core.options.log)(&format!("no copy of today: {problem}"));
            core.notice("Your data could not be copied today.");
        }
        // Without them the app works as well.
        if let Err(error) = starters::offer(&core) {
            core.notice(error.to_string());
        }
        sync::open(&core);
        strava::open(&core);
        // The queue is carried out once everything is there, below.
        let at_work = AtWork::begin();
        core.refresh();
        let noticed = Arc::downgrade(&core);
        core.store.on_change(move |areas| {
            if let Some(core) = noticed.upgrade() {
                lock(&core.touched).extend(areas);
                if areas.contains(&Area::Calendar) {
                    core.sync.calendar_has_changed();
                }
                // Whoever else writes to the store is noticed as well; after a
                // command of ours there is nothing left to do.
                core.enqueue(Box::new(|_| Box::new(|| {})));
            }
        });
        let app = Self { core };
        devices::start(&app)?;
        launch::start(&app);
        drop(at_work);
        let core = &app.core;
        tokio::spawn(work(Arc::downgrade(core), queue));
        tokio::spawn(heartbeat(Arc::downgrade(core), today));
        tokio::spawn(found::watch(Arc::downgrade(core)));
        sync::start(&app);
        strava::start(&app);
        Ok(app)
    }

    pub(crate) fn core(&self) -> &Arc<Core> {
        &self.core
    }

    pub(crate) fn of(core: &Arc<Core>) -> Self {
        Self {
            core: Arc::clone(core),
        }
    }

    /// Queues work that may block, in the order of the calls.
    pub(crate) fn submit<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Arc<Core>) -> Result<T> + Send + 'static,
    ) -> Reply<T> {
        let (sender, reply) = Reply::new();
        self.core.enqueue(Box::new(move |core| {
            let answer = work(core);
            Box::new(move || {
                // Nobody has to look.
                let _ = sender.send(answer);
            })
        }));
        reply
    }

    /// Starts work that waits for devices.
    pub(crate) fn spawn<T: Send + 'static>(
        &self,
        work: impl Future<Output = Result<T>> + Send + 'static,
    ) -> Reply<T> {
        let (sender, reply) = Reply::new();
        self.core.handle.spawn(async move {
            let _ = sender.send(work.await);
        });
        reply
    }

    /// Where everything is kept, for the settings screen.
    #[must_use]
    pub fn data_directory(&self) -> PathBuf {
        self.core.store.data_dir().root().to_owned()
    }

    /// The devices themselves, for development tools that record what they say.
    /// Everything a rider needs is in [`devices`](Self::devices).
    #[must_use]
    pub fn hub(&self) -> &DeviceHub {
        &self.core.hub
    }

    /// The store itself, for what synchronises it with other places. What is
    /// written there shows in the states like everything else.
    #[must_use]
    pub fn store(&self) -> &Store {
        &self.core.store
    }

    /// Ends the app: a ride in progress is ended and saved, the trainer released,
    /// every device disconnected and what was asked for before is done. Nothing more is
    /// sent anywhere: what waits is sent when the app runs again.
    pub async fn close(&self) {
        self.core.sync.stop();
        let strava = self.core.strava.stop();
        // Before anything is waited for: the ride ends and frees the trainer by itself, and
        // there will be no other.
        {
            let _ride = lock(&self.core.ride);
            self.core.is_closing.store(true, Ordering::Relaxed);
        }
        self.act(RideAction::Save);
        self.stop_search().forget();
        if let Some(strava) = strava {
            // A renewal under way: what it gives is the only refresh token that will do.
            let _ = tokio::task::spawn_blocking(move || strava.settle()).await;
        }
        maps::close(&self.core);
        race_setup::close(&self.core);
        self.without_a_ride().await;
        self.core.hub.close().await;
        // Behind everything that was queued.
        let _ = self.submit(|_| Ok(())).await;
    }
}

/// An app with a runtime of its own. Dropping it closes the app and waits for that,
/// a moment as a rule and up to half a minute if a trainer does not answer.
#[derive(Debug)]
pub struct RunningApp {
    app: App,
    runtime: Option<Runtime>,
    /// Goes after everything else: the last thing it does is to let the trainer go.
    _rides: Option<RideThread>,
}

impl Deref for RunningApp {
    type Target = App;

    fn deref(&self) -> &App {
        &self.app
    }
}

impl Drop for RunningApp {
    fn drop(&mut self) {
        let Some(runtime) = self.runtime.take() else {
            return;
        };
        if Handle::try_current().is_ok() {
            // Inside another runtime nothing may wait. The devices are let go in
            // the background as far as there is time.
            runtime.shutdown_background();
            return;
        }
        runtime.block_on(self.app.close());
        runtime.shutdown_timeout(LAST_WORK);
    }
}
