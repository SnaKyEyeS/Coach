//! The life of a host.
//!
//! 1. It takes the lock of its data directory, or says who has it.
//! 2. It starts the app and the services beside it, opens its socket and writes the
//!    address file.
//! 3. It serves until it is told to stop, until nobody has been there and no ride
//!    been on for the time of grace, or until a defect.
//!    A ride that is left standing (paused, or finished and not saved) is ended and saved
//!    after [`LEFT_STANDING`], with a client or without; one that is ridden never is. A
//!    service at work keeps the host for [`UNATTENDED_WORK`] at most.
//! 4. Whatever the reason, it ends in one way: it takes no more clients and no more
//!    commands; the app ends the ride, saves it and releases the trainer
//!    ([`App::close`]), which the clients still see; they are told goodbye; the lock
//!    goes with the process.

use std::path::PathBuf;
use std::pin::pin;
use std::sync::Arc;
use std::time::Duration;

use coach_app_core::ride::{Progress, RideAction, RideStage};
use coach_app_core::wire::Area;
use coach_app_core::{App, AppError, DeviceSource, Options};
use futures::FutureExt;
use tokio::runtime::Handle;
use tokio::sync::watch;
use tokio::task::JoinSet;
use tokio::time::{MissedTickBehavior, interval, sleep, timeout};

use crate::BUILD;
use crate::connection::{Phase, Shared, serve};
use crate::log::log;
use crate::notes::Notes;
use crate::place::{Endpoint, Holder, HostAddress, InstanceLock, LockError, RuntimeDir, plain};
use crate::protocol::{CLIENT_SILENCE, Farewell, PROTOCOL, Welcome};
use crate::service::{Services, StartService};
use crate::shifters;
use crate::watch::{self as standing, Limits, Sight, Verdict, Watch};

/// How long a host with nobody to serve and no ride waits before it goes.
pub const GRACE: Duration = Duration::from_secs(30);
/// How long a ride may be left standing before it is ended and saved. The owner's choice
/// (2026-12-24); the time the computer sleeps counts.
pub const LEFT_STANDING: Duration = Duration::from_secs(3 * 60 * 60);
/// How long a service at work, such as the coach in the middle of an answer, keeps a host
/// that nobody listens to.
pub const UNATTENDED_WORK: Duration = Duration::from_secs(10 * 60);
/// How long the app may take to close. A trainer that does not answer is asked for
/// up to 25 s; more than that is a defect, and the recording is on the disk anyway.
const CLOSING: Duration = Duration::from_secs(45);
/// How long the clients have to take the last words.
const GOODBYE: Duration = Duration::from_secs(1);
/// How often it is looked whether the host is still needed and can be found.
const LOOK: Duration = Duration::from_secs(1);

/// What a host is started with.
pub struct HostOptions {
    /// What the app is started with. Its data directory is the host's.
    pub app: Options,
    /// Where the socket and the address file go.
    pub runtime: RuntimeDir,
    /// How long the host stays with nobody to serve and no ride.
    pub grace: Duration,
    /// How long a ride may stand before it is ended and saved; [`LEFT_STANDING`].
    pub left_standing: Duration,
    /// How long a service at work keeps it without a client; [`UNATTENDED_WORK`].
    pub unattended_work: Duration,
    /// How long a client may be silent, or take nothing of what is sent, before it is
    /// taken for gone.
    pub client_silence: Duration,
    /// What runs beside the app.
    pub services: Vec<StartService>,
    /// The runtime of the app's work and of the services. The host itself, which hears the
    /// clients and is told to stop, runs where [`Host::start`] and [`Host::run`] are called:
    /// with another runtime here, nothing that blocks a thread of the app's keeps a rider's
    /// pause from his ride. None: there too.
    pub work: Option<Handle>,
}

impl HostOptions {
    /// The usual host.
    #[must_use]
    pub fn new(app: Options, runtime: RuntimeDir) -> Self {
        let app = Options {
            log: Arc::new(|line| log(line)),
            ..app
        };
        Self {
            app,
            runtime,
            grace: GRACE,
            left_standing: LEFT_STANDING,
            unattended_work: UNATTENDED_WORK,
            client_silence: CLIENT_SILENCE,
            services: Vec::new(),
            work: None,
        }
    }
}

/// A host cannot start.
#[derive(Debug, thiserror::Error)]
pub enum HostError {
    /// There is one for this data directory.
    #[error("Coach already runs on {}{}", .data.display(), describe(.holder.as_ref()))]
    AlreadyRunning {
        /// The directory.
        data: PathBuf,
        /// Who it is, unless it is only just starting.
        holder: Option<Holder>,
    },
    /// The data cannot be opened.
    // For the log and a terminal: no page shows it, so the cause stands as it is.
    #[error("{}", .0.detail())]
    App(#[from] AppError),
    /// The lock, the socket or the address file cannot be made.
    #[error("the host cannot be reached at {}: {source}", .path.display())]
    Place {
        /// Where.
        path: PathBuf,
        /// Why.
        source: std::io::Error,
    },
}

impl HostError {
    /// The sentence for the rider, where there is one to say: that another host runs is
    /// no fault of the start.
    #[must_use]
    pub fn for_the_rider(&self) -> Option<String> {
        match self {
            Self::AlreadyRunning { .. } => None,
            Self::App(error) => Some(error.to_string()),
            Self::Place { .. } => {
                Some("Coach cannot set up the way its own parts talk to each other.".to_owned())
            }
        }
    }
}

fn describe(holder: Option<&Holder>) -> String {
    holder.map_or_else(String::new, |holder| {
        let Holder { pid, socket } = holder;
        format!(": process {pid} listens at {}", socket.display())
    })
}

/// A host that has started: clients can connect, and are served by [`run`](Self::run).
pub struct Host {
    app: App,
    services: Arc<Services>,
    endpoint: Endpoint,
    limits: Limits,
    notes: Notes,
    phase: watch::Sender<Phase>,
    shared: Arc<Shared>,
    lock: InstanceLock,
}

impl Host {
    /// Starts a host in the runtime this is called in, and the app where
    /// [`HostOptions::work`] says.
    ///
    /// # Errors
    /// [`HostError`]. Nothing is left behind.
    pub async fn start(options: HostOptions) -> Result<Self, HostError> {
        let data = plain(options.app.data.root());
        let socket = Endpoint::socket(&options.runtime, &data);
        let lock = InstanceLock::take(&data, &socket).map_err(|error| match error {
            LockError::Held(holder) => HostError::AlreadyRunning {
                data: data.clone(),
                holder,
            },
            LockError::Io(source) => HostError::Place {
                path: data.join("host.lock"),
                source,
            },
        })?;
        let is_simulated = !matches!(options.app.devices, DeviceSource::Bluetooth);
        // We are alone: what is there of another host is of one that was killed.
        if let Err(error) = options.runtime.sweep() {
            log(format_args!("an old secret may be left: {error}"));
        }
        let work = options.work.unwrap_or_else(Handle::current);
        let ids = Arc::clone(&options.app.ids);
        let app = {
            let _there = work.enter();
            App::attach(options.app)?
        };
        let endpoint = match Endpoint::open(&options.runtime, &data, &ids) {
            Ok(endpoint) => endpoint,
            Err(source) => {
                app.close().await;
                return Err(HostError::Place {
                    path: socket,
                    source,
                });
            }
        };
        let (served, starters) = (app.clone(), options.services);
        let services = work.spawn(async move { Services::start(&served, starters).await });
        let Ok(services) = services.await.map(Arc::new) else {
            // Its runtime is gone: a service that fails is no reason for a host to.
            app.close().await;
            return Err(AppError::Closed.into());
        };
        let address = &endpoint.address;
        log(format_args!(
            "{} is served at {} by process {}",
            data.display(),
            address.socket.display(),
            address.pid
        ));
        let notes = Notes::open(&data, &app);
        let phase = watch::Sender::new(Phase::Open);
        let shared = Arc::new(Shared {
            app: app.clone(),
            secret: address.secret.clone(),
            welcome: Welcome {
                protocol: PROTOCOL,
                run: address.run.clone(),
                host_version: env!("CARGO_PKG_VERSION").to_owned(),
                build: BUILD.to_owned(),
                data_directory: data,
                is_simulated,
                areas: Area::ALL.to_vec(),
                services: services.names(),
            },
            services: Arc::clone(&services),
            phase: phase.subscribe(),
            clients: watch::Sender::new(0),
            silence: options.client_silence,
        });
        Ok(Self {
            app,
            services,
            endpoint,
            limits: Limits {
                grace: options.grace,
                ride: options.left_standing,
                work: options.unattended_work,
            },
            notes,
            phase,
            shared,
            lock,
        })
    }

    /// Where clients find it.
    #[must_use]
    pub fn address(&self) -> &HostAddress {
        &self.endpoint.address
    }

    /// The app, for tests.
    #[must_use]
    pub fn app(&self) -> &App {
        &self.app
    }

    /// Serves until `stop` or until nobody needs the host any more, then ends the
    /// ride and everything else.
    pub async fn run(mut self, stop: impl Future<Output = ()>) -> Farewell {
        // Ends with the devices of the app.
        tokio::spawn(shifters::watch(self.app.hub().listen()));
        let mut connections = JoinSet::new();
        let serving = self.serve(stop, &mut connections);
        // A defect in here must not leave somebody on a trainer that holds its load.
        let farewell = std::panic::AssertUnwindSafe(serving)
            .catch_unwind()
            .await
            .unwrap_or(Farewell::Defect);
        self.end(farewell, connections).await;
        farewell
    }

    async fn serve(
        &mut self,
        stop: impl Future<Output = ()>,
        connections: &mut JoinSet<()>,
    ) -> Farewell {
        let mut stop = pin!(stop);
        let mut needs = Watch::default();
        // The ride that was ended because it was left standing, until it is saved.
        let mut left: Option<String> = None;
        let mut look = interval(
            LOOK.min(self.limits.grace / 4)
                .max(Duration::from_millis(10)),
        );
        look.set_missed_tick_behavior(MissedTickBehavior::Delay);
        loop {
            tokio::select! {
                () = &mut stop => return Farewell::Stopped,
                accepted = self.endpoint.listener.accept() => match accepted {
                    Ok((stream, _)) => {
                        connections.spawn(serve(stream, Arc::clone(&self.shared)));
                    }
                    Err(error) => {
                        // Out of files, for instance: that may pass.
                        log(format_args!("a client could not be let in: {error}"));
                        sleep(Duration::from_millis(100)).await;
                    }
                },
                Some(_) = connections.join_next() => {}
                _ = look.tick() => {
                    let sight = self.sight();
                    self.notes.forget_dismissed(&self.app);
                    if !sight.has_ride && let Some(title) = left.take() {
                        self.note_end_of(&title);
                    }
                    match needs.look(sight, &self.limits, standing::now()) {
                        Verdict::Stay => {}
                        Verdict::EndRide => {
                            if left.is_none() {
                                log("the ride was left standing: saving it");
                                left = Some(self.title_of_ride());
                                self.app.act(RideAction::Save);
                            }
                        }
                        Verdict::Go => return Farewell::Idle,
                    }
                    if !self.endpoint.can_be_found()
                        && let Err(error) = self.endpoint.publish_again()
                    {
                        log(format_args!("the host cannot be found by new clients: {error}"));
                    }
                }
            }
        }
    }

    fn sight(&self) -> Sight {
        let live = self.app.live_ride().latest();
        let progress = live.ride.as_ref().map(|ride| ride.progress);
        Sight {
            has_client: *self.shared.clients.borrow() > 0,
            has_ride: self.app.ride().latest().is_active(),
            is_standing: progress.is_some_and(|progress| progress != Progress::Riding),
            has_work: self.services.are_busy(),
        }
    }

    fn title_of_ride(&self) -> String {
        let setup = self.app.ride_setup().latest();
        let ride = setup.ride.as_ref();
        ride.map_or_else(|| "Ride".to_owned(), |ride| ride.title.clone())
    }

    /// Notes for the rider what became of the ride he left standing.
    fn note_end_of(&self, title: &str) {
        let when = jiff::Zoned::now().strftime("%A at %H:%M");
        let hours = self.limits.ride.as_secs() / 3600;
        let mut note = format!(
            "Your ride \"{title}\" was left standing for {hours} hours, and ended by Coach on \
             {when}."
        );
        // Unless somebody has put the end of the ride away already.
        if let RideStage::Over(end) = &*self.app.ride().latest() {
            note = format!("{note} {}.", end.title);
            if let Some(warning) = &end.trainer_warning {
                note = format!("{note} {warning}");
            }
        }
        self.notes.add(&self.app, &note);
    }

    async fn end(self, farewell: Farewell, mut connections: JoinSet<()>) {
        log(match farewell {
            Farewell::Idle => "nobody is here and no ride is on: ending",
            Farewell::Stopped => "asked to stop: ending",
            Farewell::Defect => "a defect: ending",
        });
        self.phase.send_replace(Phase::Closing);
        drop(self.endpoint);
        let closing = async {
            if timeout(CLOSING, self.app.close()).await.is_err() {
                log("the app did not close in time: the trainer may still hold its last power");
            }
        };
        tokio::join!(closing, self.services.stop());
        self.phase.send_replace(Phase::Over(farewell));
        let last_words = async { while connections.join_next().await.is_some() {} };
        let _ = timeout(GOODBYE, last_words).await;
        log("ended");
        // Last: whoever gets it finds everything done.
        drop(self.lock);
    }
}
