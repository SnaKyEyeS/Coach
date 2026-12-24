//! What can go wrong with a command.

use coach_core::problem::Problems;
use coach_devices::hub::HubError;
use coach_session::StartError;
use coach_sync::ride::ImportError;
use coach_sync::route::RouteError;

/// Why a command was not carried out. Its text is meant for the rider.
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The app is closing, or a defect ended the command early.
    #[error("the app is closing")]
    Closed,
    /// It makes no sense now.
    #[error("{0}")]
    NotNow(&'static str),
    /// It cannot be, beside what is there. Why, in a sentence.
    #[error("{0}")]
    Conflict(String),
    /// The value is not one that is taken. Why, in a sentence.
    #[error("{0}")]
    Invalid(String),
    /// A ride cannot start yet: everything that is missing, a sentence each.
    #[error("{}", .0.join(" "))]
    NotReady(Vec<String>),
    /// The ride could not start.
    #[error(transparent)]
    Start(#[from] StartError),
    /// A device cannot be used so.
    #[error(transparent)]
    Device(#[from] HubError),
    /// The trainer did not take its release.
    #[error("the trainer could not be released: {0}. Unplug it for a moment.")]
    NotReleased(coach_devices::control::ControlError),
    /// Devices cannot be searched for.
    #[error(transparent)]
    Search(#[from] coach_devices::transport::TransportError),
    /// There is no such device.
    #[error("the device is not known")]
    UnknownDevice,
    /// A file is not what it should be.
    #[error("{name}: {problems}")]
    File {
        /// The file.
        name: String,
        /// Everything that is wrong with it.
        problems: Problems,
    },
    /// A course cannot be taken in or read.
    #[error(transparent)]
    Course(#[from] RouteError),
    /// A ride cannot be taken in.
    #[error(transparent)]
    Import(#[from] ImportError),
    /// The store refused, for instance because somebody else has changed the
    /// thing meanwhile ([`coach_store::Error::Stale`]).
    #[error(transparent)]
    Store(#[from] coach_store::Error),
    /// A ride's files cannot be used.
    #[error("the ride's files cannot be used: {0}")]
    Ride(String),
    /// The identifier or key of an account cannot be one.
    #[error("{0}")]
    Account(String),
    /// intervals.icu did not answer as hoped.
    #[error("intervals.icu: {0}")]
    Platform(coach_sync::platform::PlatformError),
    /// A file cannot be read or written.
    #[error("{name}: {source}")]
    Io {
        /// The file.
        name: String,
        /// Why.
        source: std::io::Error,
    },
}

/// What a command gives.
pub type Result<T> = std::result::Result<T, AppError>;
