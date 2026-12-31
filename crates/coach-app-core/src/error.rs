//! What can go wrong with a command.

use coach_core::problem::Problems;
use coach_devices::hub::HubError;
use coach_session::StartError;
use coach_sync::ride::ImportError;
use coach_sync::route::RouteError;

use crate::app::Core;
use crate::plain;

/// Why a command was not carried out. Its text is meant for the rider: a plain sentence,
/// made in `plain` from the kind of failure. What a developer needs is in the value (its
/// `Debug` text and its source).
#[derive(Debug, thiserror::Error)]
pub enum AppError {
    /// The app is closing, or a defect ended the command early.
    #[error("The app is closing.")]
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
    #[error("{}", plain::start(.0))]
    Start(#[from] StartError),
    /// A device cannot be used so.
    #[error("{}", plain::sentence(&.0.to_string()))]
    Device(#[from] HubError),
    /// The trainer did not take its release.
    #[error("The trainer could not be released: {}. Unplug it for a moment.", .0.in_plain_words())]
    NotReleased(#[source] coach_devices::control::ControlError),
    /// Devices cannot be searched for.
    #[error("{}", plain::transport(.0))]
    Search(#[from] coach_devices::transport::TransportError),
    /// There is no such device.
    #[error("The device is not known.")]
    UnknownDevice,
    /// A file is not what it should be.
    #[error("{}", plain::file(name, problems))]
    File {
        /// The file.
        name: String,
        /// Everything that is wrong with it.
        problems: Problems,
    },
    /// A course cannot be taken in or read.
    #[error("{}", plain::route(.0))]
    Course(#[from] RouteError),
    /// A ride cannot be taken in.
    #[error("{}", plain::import(.0))]
    Import(#[from] ImportError),
    /// The store refused, for instance because somebody else has changed the
    /// thing meanwhile ([`coach_store::Error::Stale`]).
    #[error("{}", plain::store(.0))]
    Store(#[from] coach_store::Error),
    /// A ride's files cannot be used.
    #[error("The ride's files cannot be used{}.", cause.map(|cause| format!(": {cause}")).unwrap_or_default())]
    Ride {
        /// Why, as the end of a sentence, where that is known.
        cause: Option<&'static str>,
        /// Why, whole: for the log.
        reason: String,
        /// The disk did not do as asked with a file that is there: it may do so later.
        is_passing: bool,
    },
    /// Something could not be written. Why, in a sentence.
    #[error("{0}")]
    Unwritten(String),
    /// The identifier or key of an account cannot be one.
    #[error("{0}")]
    Account(String),
    /// intervals.icu did not answer as hoped.
    #[error("{}", plain::platform(.0))]
    Platform(coach_sync::platform::PlatformError),
    /// A file cannot be read or written.
    #[error("{name} cannot be used: {}.", plain::io(source))]
    Io {
        /// The file.
        name: String,
        /// Why.
        source: std::io::Error,
    },
}

impl AppError {
    /// What a developer needs of it, for a log: the words of what lies under it.
    #[must_use]
    pub fn detail(&self) -> String {
        match self {
            Self::Ride { reason, .. } => reason.clone(),
            _ => std::error::Error::source(self)
                .map_or_else(|| self.to_string(), ToString::to_string),
        }
    }
}

impl Core {
    /// A ride's files cannot be used: why goes to the log whole, and to the rider in the
    /// words there are for it.
    pub(crate) fn ride_fault(
        &self,
        cause: Option<&'static str>,
        reason: &(dyn std::error::Error + 'static),
    ) -> AppError {
        let is_passing = std::iter::successors(Some(reason), |error| error.source())
            .find_map(|error| error.downcast_ref::<std::io::Error>())
            .is_some_and(|error| error.kind() != std::io::ErrorKind::NotFound);
        let reason = reason.to_string();
        (self.options.log)(&format!("the ride's files cannot be used: {reason}"));
        AppError::Ride {
            cause,
            reason,
            is_passing,
        }
    }
}

/// What a command gives.
pub type Result<T> = std::result::Result<T, AppError>;
