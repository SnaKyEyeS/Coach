//! What the settings page shows besides the settings: where the data is and how much
//! there is of it, and whether the coach can be reached.

use std::fs;
use std::path::Path;

use coach_core::model::settings::{THEME, ZOOM};
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::error::Result;
use crate::reply::{Reply, Watch};

/// The app on this computer.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SystemState {
    /// The directory with everything the app keeps.
    pub data_directory: String,
    /// The same.
    pub data_directory_path: String,
    /// The size of what is in it, in bytes; none until it was looked at.
    pub data_size_bytes: Option<u64>,
    /// That as text: "48 MB".
    pub data_size: Option<String>,
    /// The same.
    pub data_size_text: Option<String>,
    /// When the latest copy of the database was made; none if there is none.
    #[serde(default)]
    pub backed_up_at_unix_ms: Option<i64>,
    /// The same.
    #[serde(default)]
    pub backed_up_unix_ms: Option<i64>,
    /// How it stands with the copies, in a sentence.
    #[serde(default)]
    pub backup_text: String,
    /// Whether the coach can be reached.
    pub coach: CoachConnection,
    /// What is wrong with that, in the sentence the rider reads; none if nothing is,
    /// or nobody has looked.
    #[serde(default)]
    pub coach_text: Option<String>,
    /// How the coach stands, in a sentence, whether anything is wrong or not.
    pub coach_status: String,
    /// Whether the coach can be reached, in a word.
    pub coach_state: CoachState,
    /// That in a sentence, whether anything is wrong or not.
    pub coach_state_text: String,
    /// Something is wrong with it that the rider should know.
    pub coach_is_trouble: bool,
    /// The parts of the app that do not work, and why. Empty: all do.
    pub unavailable: Vec<ServiceFailure>,
    /// The same.
    pub services_down: Vec<ServiceFailure>,
    /// The size of the interface.
    pub zoom_percent: i64,
    /// The colours of the interface: "system", "dark" or "light".
    pub theme: String,
}

/// A part of the app beside the rides that does not work.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServiceFailure {
    /// Which, by the name its host gives it.
    pub service: String,
    /// What the rider calls it: "The coach".
    pub called: String,
    /// The same.
    pub name: String,
    /// Why it does not work.
    pub why: String,
    /// It in a sentence: "The coach is unavailable: Claude Code did not start."
    pub text: String,
}

/// Whether the coach can be reached. Set by whoever runs the chat
/// ([`App::set_coach_connection`]).
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoachConnection {
    /// Nobody has looked.
    #[default]
    Unknown,
    /// Claude Code is not on this computer.
    NotInstalled,
    /// Claude Code is there, and nobody is signed in.
    NotSignedIn,
    /// The coach can be asked.
    Ready {
        /// What kind of subscription it uses, in words, if that is known.
        subscription: Option<String>,
    },
    /// It is there and does not work. Why, in a sentence for the rider.
    Failed(String),
}

/// Whether the coach can be reached, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CoachState {
    /// Nobody has looked.
    #[default]
    Unknown,
    /// Claude Code is not on this computer.
    NotInstalled,
    /// Claude Code is there, and nobody is signed in.
    NotSignedIn,
    /// The coach can be asked.
    Ready,
    /// It is there and does not work.
    Failed,
}

impl From<&CoachConnection> for CoachState {
    fn from(connection: &CoachConnection) -> Self {
        match connection {
            CoachConnection::Unknown => Self::Unknown,
            CoachConnection::NotInstalled => Self::NotInstalled,
            CoachConnection::NotSignedIn => Self::NotSignedIn,
            CoachConnection::Ready { .. } => Self::Ready,
            CoachConnection::Failed(_) => Self::Failed,
        }
    }
}

impl CoachConnection {
    /// How it stands, for the rider.
    #[must_use]
    pub fn status(&self) -> String {
        match self {
            Self::Unknown => "Not checked yet: opening the coach checks it.".to_owned(),
            Self::Ready {
                subscription: Some(subscription),
            } => format!("Claude Code is signed in, with a {subscription} subscription."),
            Self::Ready { subscription: None } => "Claude Code is signed in.".to_owned(),
            Self::NotInstalled | Self::NotSignedIn | Self::Failed(_) => {
                self.sentence().unwrap_or_default().to_owned()
            }
        }
    }

    /// What is wrong, for the rider.
    #[must_use]
    pub fn sentence(&self) -> Option<&str> {
        match self {
            Self::NotInstalled => Some(crate::coach::NOT_INSTALLED),
            Self::NotSignedIn => Some(crate::coach::NOT_SIGNED_IN),
            Self::Failed(why) => Some(why),
            Self::Unknown | Self::Ready { .. } => None,
        }
    }
}

/// The size of everything in a directory. What cannot be read counts nothing.
fn size_of(directory: &Path) -> u64 {
    let Ok(entries) = fs::read_dir(directory) else {
        return 0;
    };
    entries
        .filter_map(std::result::Result::ok)
        .map(|entry| match entry.metadata() {
            // Links are not followed: they may lead out, or round in circles.
            Ok(data) if data.is_dir() => size_of(&entry.path()),
            Ok(data) => data.len(),
            Err(_) => 0,
        })
        .sum()
}

/// In the units a file manager shows.
fn size_text(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["B", "kB", "MB", "GB"];
    let mut size = bytes as f64;
    let mut unit = 0;
    while size >= 999.5 && unit + 1 < UNITS.len() {
        size /= 1000.0;
        unit += 1;
    }
    let digits = usize::from(unit == UNITS.len() - 1);
    format!("{size:.digits$} {}", UNITS[unit])
}

impl Core {
    /// Takes what the settings say of it.
    pub(crate) fn show_system(&self, reader: &Reader<'_>) -> Result<()> {
        let (zoom_percent, theme) = (reader.setting(&ZOOM)?, reader.setting(&THEME)?);
        let data_directory = self.store.data_dir().root().display().to_string();
        let backed_up = self.store.last_backup();
        let backup_text = self.backup_text(backed_up);
        self.states.system.change(|state| {
            state.coach_status = state.coach.status();
            state.coach_state_text = state.coach.status();
            state.data_directory_path.clone_from(&data_directory);
            state.data_directory = data_directory;
            state.backed_up_unix_ms = backed_up.map(jiff::Timestamp::as_millisecond);
            state.backed_up_at_unix_ms = state.backed_up_unix_ms;
            state.backup_text = backup_text;
            state.zoom_percent = zoom_percent;
            state.theme = theme;
        });
        Ok(())
    }

    fn backup_text(&self, last: Option<jiff::Timestamp>) -> String {
        let when = last.map(|last| {
            let last = last.to_zoned(self.now().time_zone().clone());
            last.strftime("%a %-d %b %Y, %H:%M").to_string()
        });
        // Why is in the log.
        let has_failed = self.store.backup_problem().is_some();
        match (has_failed, when) {
            (false, Some(when)) => format!("Last copy: {when}."),
            (false, None) => "First copy at the next start.".to_owned(),
            (true, Some(when)) => format!("Today's copy failed. Last: {when}."),
            (true, None) => "Copy failed.".to_owned(),
        }
    }

    /// Looks how much there is. Slow with many rides: not where others wait.
    pub(crate) fn measure_data(&self) {
        let bytes = size_of(self.store.data_dir().root());
        self.states.system.change(|state| {
            state.data_size_bytes = Some(bytes);
            state.data_size = Some(size_text(bytes));
            state.data_size_text.clone_from(&state.data_size);
        });
    }
}

impl App {
    /// The app on this computer.
    #[must_use]
    pub fn system(&self) -> Watch<SystemState> {
        self.core().states.system.watch()
    }

    /// Looks again how much data there is. Done by itself at the start and after each
    /// ride.
    pub fn measure_data(&self) -> Reply<()> {
        let core = std::sync::Arc::clone(self.core());
        self.spawn(async move {
            let measured = tokio::task::spawn_blocking(move || core.measure_data());
            measured.await.map_err(|_| crate::AppError::Closed)
        })
    }

    /// Notes whether the coach can be reached. For the service that runs the chat.
    pub fn set_coach_connection(&self, coach: CoachConnection) {
        let is_news = self.core().states.system.latest().coach != coach;
        self.core().states.system.change(|state| {
            state.coach_text = coach.sentence().map(str::to_owned);
            state.coach_status = coach.status();
            state.coach_state = CoachState::from(&coach);
            state.coach_state_text = coach.status();
            state.coach_is_trouble = coach.sentence().is_some();
            state.coach = coach;
        });
        // The pages say what can be done with the coach there is.
        if is_news {
            self.core().coach_changed();
        }
    }
}

impl App {
    /// Notes that a part of the app beside the rides does not work, or with `None` that
    /// it does again. For whoever starts those parts: `service` is its own name for it,
    /// `called` what the rider calls it, with a capital: "The coach". `why` is read by
    /// the rider, too.
    pub fn set_service_failure(&self, service: &str, called: &str, why: Option<&str>) {
        self.core().states.system.change(|state| {
            state.unavailable.retain(|known| known.service != service);
            if let Some(why) = why.map(|why| why.trim().trim_end_matches('.')) {
                state.unavailable.push(ServiceFailure {
                    service: service.to_owned(),
                    called: called.to_owned(),
                    name: called.to_owned(),
                    why: why.to_owned(),
                    text: format!("{called} is unavailable: {why}."),
                });
            }
            state.services_down.clone_from(&state.unavailable);
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizes_are_told_in_round_numbers() {
        for (bytes, text) in [
            (0, "0 B"),
            (999, "999 B"),
            (1500, "2 kB"),
            (48_200_000, "48 MB"),
            (999_900_000, "1.0 GB"),
            (2_340_000_000, "2.3 GB"),
        ] {
            assert_eq!(size_text(bytes), text);
        }
    }
}
