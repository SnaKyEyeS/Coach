//! Why an agent was not installed, in words for the rider. What the system or a server said
//! goes to the log and nowhere else.

/// The kinds of failure of an installation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallErrorKind {
    /// The app has no release of it that it can check, for this computer.
    NotOffered,
    /// It is being installed already.
    Busy,
    /// The disk has not the room.
    NoSpace,
    /// The download did not come through.
    Download,
    /// The download all but stopped.
    Stalled,
    /// The server asked to go on without encryption, or with a name and password.
    Insecure,
    /// What came is not the release the app knows.
    Damaged,
    /// The archive holds what would be written outside its folder, or is no archive.
    Unsafe,
    /// It was unpacked and does not start here.
    DoesNotRun,
    /// The app could not write or remove it.
    Disk,
}

/// An installation that failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InstallError {
    /// What kind, for whoever has to react.
    pub kind: InstallErrorKind,
    /// It in a sentence or two for the rider.
    pub message: String,
    /// Where he can get the agent himself.
    pub link: String,
}

/// Why the work of an installation ends early.
#[derive(Debug)]
pub(super) enum Stop {
    Cancelled,
    /// The kind, and what was seen, for the log.
    Failed(InstallErrorKind, String),
}

impl Stop {
    pub(super) fn new(kind: InstallErrorKind, seen: impl std::fmt::Display) -> Self {
        Self::Failed(kind, seen.to_string())
    }

    /// Something could not be written or removed.
    pub(super) fn disk(error: &std::io::Error) -> Self {
        use std::io::ErrorKind::{QuotaExceeded, StorageFull};
        let kind = match error.kind() {
            StorageFull | QuotaExceeded => InstallErrorKind::NoSpace,
            _ => InstallErrorKind::Disk,
        };
        Self::new(kind, error)
    }
}

/// The sentence for a failure of this kind. `room` is what the installation needs, in bytes.
pub(super) fn sentence(kind: InstallErrorKind, name: &str, room: u64) -> String {
    match kind {
        InstallErrorKind::NotOffered => format!(
            "The app cannot install {name} on this computer. Install it yourself, then look \
             again."
        ),
        InstallErrorKind::Busy => format!("{name} is being installed already."),
        InstallErrorKind::NoSpace => {
            let megabytes = room.div_ceil(1_000_000);
            format!("There is not enough free disk space: {name} needs {megabytes} MB.")
        }
        InstallErrorKind::Download => {
            "The download did not finish. Check your connection, then try again.".to_owned()
        }
        InstallErrorKind::Stalled => {
            "The download stopped. Check your connection, then try again.".to_owned()
        }
        InstallErrorKind::Insecure => {
            "The download was not safe, so it was stopped. Try again later.".to_owned()
        }
        InstallErrorKind::Damaged => {
            "The download is not the file that was expected, so it was not installed. Try \
             again later."
                .to_owned()
        }
        InstallErrorKind::Unsafe => {
            "The download cannot be unpacked safely, so it was not installed.".to_owned()
        }
        InstallErrorKind::DoesNotRun => format!("{name} does not run on this computer."),
        InstallErrorKind::Disk => format!("{name} could not be saved on this computer."),
    }
}
