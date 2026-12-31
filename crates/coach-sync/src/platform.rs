//! What a platform can do, whatever its name.
//!
//! A platform implements the traits for what it offers; the rest of the app only
//! knows these. All calls block until the platform has answered or a timeout has
//! passed: make them on a thread that may block (`tokio::task::spawn_blocking`),
//! as those of the store.

use std::time::Duration;

use coach_core::metrics::PowerZones;
use coach_core::model::{
    HeartRateZones, PlannedSession, ProblemKind, ProfileValue, RiderOn, Sex, SyncProblem,
};
use jiff::civil::{Date, DateTime, Time};

/// Why a platform did not do as asked.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PlatformError {
    /// There is no connection. Nothing was sent.
    #[error("no connection: {0}")]
    Offline(String),
    /// It was sent, and no answer came: it may have been done or not.
    #[error("no answer: {0}")]
    NoAnswer(String),
    /// The key or token is not accepted.
    #[error("the credentials were refused")]
    Unauthorised,
    /// Too much was asked.
    #[error("too many requests")]
    RateLimited {
        /// How long to wait, if it said.
        retry_after: Option<Duration>,
    },
    /// It has no such thing.
    #[error("it does not exist there")]
    NotFound,
    /// It understood and does not want it. Trying again is no use.
    #[error("{0}")]
    Refused(String),
    /// It takes nothing from this account for now, and will by itself once what it asks
    /// of the account's owner is in order. The credentials stand.
    #[error("nothing is taken from this account for now")]
    Suspended,
    /// It has a fault of its own.
    #[error("the server has a fault (status {0})")]
    ServerFault(u16),
    /// It answered something this app does not understand. The answer itself is not
    /// repeated here: it may hold secrets.
    #[error("the answer was not understood: {0}")]
    NotUnderstood(String),
    /// The platform cannot do it, or the app cannot do it there yet.
    #[error("{0}")]
    NotSupported(&'static str),
    /// The workout of a session cannot be written for it, and why.
    #[error("the workout cannot be written for it: {0}")]
    UnwritableWorkout(String),
}

/// What is kept of it, and worded for the rider.
impl From<&PlatformError> for SyncProblem {
    fn from(error: &PlatformError) -> Self {
        use PlatformError as E;
        use ProblemKind as K;
        match error {
            E::Offline(said) => Self::saying(K::Offline, said),
            E::NoAnswer(said) => Self::saying(K::NoAnswer, said),
            E::Unauthorised => Self::of(K::Unauthorised),
            E::RateLimited { .. } => Self::of(K::RateLimited),
            E::NotFound => Self::of(K::NotFound),
            E::Refused(said) => Self::saying(K::Refused, said),
            E::Suspended => Self::of(K::Suspended),
            E::ServerFault(status) => Self::saying(K::ServerFault, format!("status {status}")),
            E::NotUnderstood(said) => Self::saying(K::NotUnderstood, said),
            E::NotSupported(said) => Self::saying(K::NotSupported, *said),
            E::UnwritableWorkout(said) => Self::saying(K::UnwritableWorkout, said),
        }
    }
}

/// A ride to send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RideUpload<'a> {
    /// The app's identifier, by which it can be known again.
    pub external_id: &'a str,
    /// Its name.
    pub name: &'a str,
    /// What to say about it; may be empty.
    pub description: &'a str,
    /// The FIT file.
    pub file: &'a [u8],
    /// The platform's identifier of the session it fulfilled, if that is there.
    pub session: Option<&'a str>,
    /// It was ridden in a virtual world.
    pub is_virtual: bool,
}

/// How far a ride that was handed over has come.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Pushed {
    /// It is there.
    Arrived(SentRide),
    /// The platform has the file and is still working on it: it is asked about under this
    /// name ([`SyncTarget::ride_underway`]), and never sent again.
    Underway(String),
}

/// A ride that has arrived.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SentRide {
    /// What the platform calls it, if it said.
    pub id: Option<String>,
    /// It had the file already.
    pub was_known: bool,
}

/// A planned session to send.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SessionUpload<'a> {
    /// The app's identifier, by which it can be known again.
    pub external_id: &'a str,
    /// What the platform calls it, if it is there.
    pub id: Option<&'a str>,
    /// The time of day it stands at there, to be kept; none for a new one.
    pub starts_at: Option<Time>,
    /// The session.
    pub session: &'a PlannedSession,
    /// The kind of entry it is there is the rider's, who has taken it over: it is not set.
    /// Otherwise it is made a workout again, whatever it was.
    pub keeps_category: bool,
    /// The entry there has a length of its own and ours has none: it is to be taken away.
    pub clears_duration: bool,
}

/// A planned session to delete.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionRef<'a> {
    /// The app's identifier.
    pub external_id: &'a str,
    /// What the platform calls it. Without, it must be looked for.
    pub id: Option<&'a str>,
}

/// A planned session as the platform has it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RemoteSession {
    /// What the platform calls it.
    pub id: String,
    /// The app's identifier, if the app made it.
    pub external_id: Option<String>,
    /// The day.
    pub date: Date,
    /// The time of day it stands at there; midnight if none was given. The app has none, and
    /// keeps the one that is there.
    pub starts_at: Time,
    /// Its name.
    pub title: String,
    /// Its text, with the steps in the platform's own way of writing.
    pub description: String,
    /// The kind of entry it is, in the platform's word for it; none for a workout, which
    /// every entry the app makes is.
    pub category: Option<String>,
    /// Its text has steps, from which the platform works out its length itself.
    pub has_steps: bool,
    /// The length it has of its own, in seconds; none if it has steps, or none.
    pub duration_s: Option<u32>,
    /// Not the platform's: the rider has taken this kind of entry over, so that it is no
    /// difference. Set by the queue.
    pub is_kind_kept: bool,
    /// Not the platform's either: ours was to replace this, and it refused that for good.
    /// Set by the queue.
    pub is_replacement_refused: bool,
}

impl RemoteSession {
    /// Whether it has all of ours that can be taken over: the day, the name (which may be
    /// missing there), the length and the kind of entry.
    #[must_use]
    pub fn is_named_as(&self, ours: &PlannedSession) -> bool {
        let title = self.title.trim();
        self.date == ours.date
            && (title.is_empty() || title == ours.title.trim())
            && !self.is_other_length(ours)
            && !self.is_other_kind()
    }

    /// Whether it has a length of its own that is not ours. What has a workout or a test is
    /// as long as that, and what has steps there as long as those.
    #[must_use]
    pub fn is_other_length(&self, ours: &PlannedSession) -> bool {
        let has_own = !self.has_steps && !is_as_long_as_its_course(ours);
        has_own && self.duration_s != ours.duration_s
    }

    /// Whether it is another kind of entry there than it is meant to be.
    #[must_use]
    pub fn is_other_kind(&self) -> bool {
        self.category.is_some() && !self.is_kind_kept
    }
}

/// Whether a session is as long as its workout or its test: then no length of an entry
/// there counts for it, whatever the platform says of one.
pub(crate) fn is_as_long_as_its_course(ours: &PlannedSession) -> bool {
    ours.workout.is_some() || ours.test.is_some()
}

/// What the rider says of a ride, as it is exchanged. None: nothing is said of it.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Annotations {
    /// How it felt, 1 (the best) to 5 (the worst).
    pub feel: Option<u8>,
    /// Perceived exertion, 1 to 10.
    pub exertion: Option<u8>,
    /// The words that go with it.
    pub description: Option<String>,
}

/// What the rider says of a ride can be said of one that is there.
pub trait AnnotationTarget: Send + Sync {
    /// What the platform has of it for the ride it calls `id`.
    ///
    /// # Errors
    /// [`PlatformError`]; one whose content cannot be read there is refused, so that
    /// nothing is written over what is not seen. [`PlatformError::Unauthorised`] is for
    /// the account only: what is forbidden of this one ride is refused.
    fn annotations(&self, id: &str) -> Result<Annotations, PlatformError>;

    /// Sets what is given, and nothing else: what is none in `annotations` is left as it
    /// is there. Whether it may be set is for the caller to find out.
    ///
    /// # Errors
    /// As [`annotations`](Self::annotations).
    fn annotate(&self, id: &str, annotations: &Annotations) -> Result<(), PlatformError>;
}

/// Rides and planned sessions can be sent there.
pub trait SyncTarget: Send + Sync {
    /// The platform's name. It is stored: never change it.
    fn name(&self) -> &'static str;

    /// Whose account it is there, if the platform has several. What is queued for one
    /// and what is known of it is kept under it, and never reaches another.
    fn account(&self) -> Option<&str> {
        None
    }

    /// Itself, if its planned sessions can be read, too. Then each is looked at right
    /// before it is replaced or deleted, and left alone if it is not what it was.
    fn session_source(&self) -> Option<&dyn SessionSource> {
        None
    }

    /// Itself, if it can be read which rides are there. Then it is looked for a ride before
    /// it is sent: it may have come there another way.
    fn activity_source(&self) -> Option<&dyn ActivitySource> {
        None
    }

    /// Itself, if it can be told what the rider says of a ride that is there.
    fn annotation_target(&self) -> Option<&dyn AnnotationTarget> {
        None
    }

    /// Sends a ride. Sending the same file again must not make a second ride.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn push_ride(&self, ride: &RideUpload<'_>) -> Result<Pushed, PlatformError>;

    /// Asks what became of a ride that [`push_ride`](Self::push_ride) said is underway.
    /// May wait a while for it.
    ///
    /// # Errors
    /// [`PlatformError`]; one that does not pass by itself means that the platform has given
    /// the file up.
    fn ride_underway(&self, _upload: &str) -> Result<Pushed, PlatformError> {
        Err(PlatformError::NotSupported(
            "nothing is ever underway there",
        ))
    }

    /// The text a planned session is sent with. Kept as a hash, it tells later whether
    /// what is there is still that.
    ///
    /// # Errors
    /// [`PlatformError`] if it cannot be put into words there.
    fn text_of(&self, session: &PlannedSession) -> Result<String, PlatformError> {
        Ok(session.notes.clone())
    }

    /// Creates a planned session, or replaces the one with this identifier. Whether that
    /// may be replaced is for the caller to find out. Returns it as it is there now.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn upsert_session(&self, session: &SessionUpload<'_>) -> Result<RemoteSession, PlatformError>;

    /// Deletes a planned session. One that is not there is no error.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn delete_session(&self, session: &SessionRef<'_>) -> Result<(), PlatformError>;
}

/// Planned sessions can be read from there.
pub trait SessionSource: Send + Sync {
    /// Those from one day to another, both included.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn sessions(&self, first: Date, last: Date) -> Result<Vec<RemoteSession>, PlatformError>;

    /// The one with this identifier; `None` if it does not exist (any more).
    ///
    /// # Errors
    /// [`PlatformError`].
    fn session(&self, id: &str) -> Result<Option<RemoteSession>, PlatformError>;
}

/// A ride as a platform lists it.
#[derive(Debug, Clone, PartialEq)]
pub struct RemoteActivity {
    /// What the platform calls it.
    pub id: String,
    /// When it began, where the rider was.
    pub started_at: DateTime,
    /// What it says of it.
    pub content: ActivityContent,
}

/// What a platform says of a ride.
#[derive(Debug, Clone, PartialEq)]
pub enum ActivityContent {
    /// Something.
    Open {
        /// Its name.
        name: String,
        /// Whether it was ridden, on a road or indoors: other sports are none of the
        /// app's business.
        is_ride: bool,
        /// The app's identifier, if the app sent it.
        external_id: Option<String>,
        /// Seconds from start to end.
        elapsed_s: Option<u32>,
        /// Metres.
        distance_m: Option<f64>,
        /// Training load.
        load: Option<f64>,
    },
    /// Only that it exists: another platform owns it and forbids to pass it on.
    /// The usual case for rides that came through Strava. Its file cannot be
    /// fetched either.
    Withheld {
        /// Who owns it.
        owner: String,
    },
}

/// Rides can be read from there.
pub trait ActivitySource: Send + Sync {
    /// Those from one day to another, both included.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn activities(&self, first: Date, last: Date) -> Result<Vec<RemoteActivity>, PlatformError>;

    /// The file a ride was made from, as it was uploaded.
    ///
    /// # Errors
    /// [`PlatformError`]; [`PlatformError::NotFound`] for one that is withheld.
    fn original_file(&self, id: &str) -> Result<Vec<u8>, PlatformError>;
}

/// Fitness and fatigue on a day.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FitnessDay {
    /// The day.
    pub date: Date,
    /// Long-term load, a day ("CTL").
    pub fitness: f64,
    /// Short-term load, a day ("ATL").
    pub fatigue: f64,
    /// The load of that day.
    pub load: f64,
}

/// The rider's figures as a platform has them.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RemoteRider {
    /// What the platform calls him.
    pub id: Option<String>,
    /// Body mass in kg.
    pub weight_kg: Option<f64>,
    /// Year of birth.
    pub birth_year: Option<u16>,
    /// Sex.
    pub sex: Option<Sex>,
    /// Functional threshold power in watts.
    pub ftp_w: Option<u16>,
    /// The same indoors.
    pub indoor_ftp_w: Option<u16>,
    /// Heart rate at threshold.
    pub threshold_heart_rate: Option<u16>,
    /// Highest heart rate.
    pub max_heart_rate: Option<u16>,
    /// Heart rate at rest.
    pub resting_heart_rate: Option<u16>,
    /// Power zones, if they are seven.
    pub power_zones: Option<PowerZones>,
    /// Heart-rate zones.
    pub heart_rate_zones: Option<HeartRateZones>,
}

impl RemoteRider {
    /// What is different from what the app has, as values to put to the rider. None
    /// is to be taken over without asking (decision 66).
    #[must_use]
    pub fn differences(&self, own: &RiderOn) -> Vec<ProfileValue> {
        let watts = |watts: Option<coach_core::units::Watts>| {
            watts.and_then(|watts| u16::try_from(watts.0).ok())
        };
        let bpm = |bpm: Option<coach_core::units::Bpm>| bpm.map(|bpm| bpm.0);
        let mut values = Vec::new();
        let mut offer = |is_other: bool, value: Option<ProfileValue>| {
            values.extend(value.filter(|_| is_other));
        };
        offer(
            self.weight_kg != own.weight_kg,
            self.weight_kg.map(ProfileValue::Weight),
        );
        offer(
            self.birth_year != own.birth_year,
            self.birth_year.map(ProfileValue::BirthYear),
        );
        offer(self.sex != own.sex, self.sex.map(ProfileValue::Sex));
        offer(
            self.ftp_w != watts(own.ftp),
            self.ftp_w.map(ProfileValue::Ftp),
        );
        // The same as outdoors is none of its own.
        let indoor = self.indoor_ftp_w.filter(|ftp| Some(*ftp) != self.ftp_w);
        offer(
            indoor != watts(own.indoor_ftp),
            indoor.map(|ftp| ProfileValue::IndoorFtp(Some(ftp))),
        );
        offer(
            self.max_heart_rate != bpm(own.max_heart_rate),
            self.max_heart_rate.map(ProfileValue::MaxHeartRate),
        );
        offer(
            self.threshold_heart_rate != bpm(own.threshold_heart_rate),
            self.threshold_heart_rate
                .map(ProfileValue::ThresholdHeartRate),
        );
        offer(
            self.resting_heart_rate != bpm(own.resting_heart_rate),
            self.resting_heart_rate.map(ProfileValue::RestingHeartRate),
        );
        offer(
            self.power_zones != Some(own.power_zones),
            self.power_zones.map(ProfileValue::PowerZones),
        );
        offer(
            self.heart_rate_zones.as_ref() != Some(&own.heart_rate_zones),
            self.heart_rate_zones
                .clone()
                .map(ProfileValue::HeartRateZones),
        );
        values
    }
}

/// The rider's figures and fitness can be read from there.
pub trait RiderSource: Send + Sync {
    /// The rider's figures.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn rider(&self) -> Result<RemoteRider, PlatformError>;

    /// Fitness from one day to another, both included; days it knows nothing of are
    /// missing.
    ///
    /// # Errors
    /// [`PlatformError`].
    fn fitness(&self, first: Date, last: Date) -> Result<Vec<FitnessDay>, PlatformError>;
}
