//! Where everything is kept.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Names the directory outright, for tests and second installations.
const OVERRIDE: &str = "COACH_DATA_DIR";
/// Where it is in the user's home if no variable says otherwise.
const IN_HOME: &str = if cfg!(target_os = "macos") {
    "Library/Application Support/Coach"
} else {
    ".local/share/coach"
};

/// Coach's data directory.
///
/// ```text
/// <root>/coach.db      the database, with coach.db-wal and coach.db-shm in use
/// <root>/backups/      copies of the database: of each day, and before each migration
/// <root>/rides/        recorded rides, one directory each (coach-record)
/// <root>/sim-rides/    the same for simulated ones, which are never mixed in
/// <root>/courses/      course files
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DataDir {
    root: PathBuf,
    /// Where the rides are, if not within.
    rides: Option<PathBuf>,
}

/// Why there is no telling where the data is.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum DataDirError {
    /// The override is there and unusable. It is not ignored: whoever set it
    /// does not want the real data touched.
    #[error("COACH_DATA_DIR must be an absolute path, not \"{}\"", .0.display())]
    NotAbsolute(PathBuf),
    /// No variable says where the user's home is.
    #[error("there is no home directory: set COACH_DATA_DIR")]
    NoHome,
}

impl DataDir {
    /// This directory. It need not exist yet.
    #[must_use]
    pub fn at(root: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            rides: None,
        }
    }

    /// The same, with the recorded rides in this directory.
    #[must_use]
    pub fn with_rides(self, rides: impl Into<PathBuf>) -> Self {
        Self {
            rides: Some(rides.into()),
            ..self
        }
    }

    /// The user's: `$COACH_DATA_DIR`, else `$XDG_DATA_HOME/coach`, else
    /// `~/.local/share/coach`, or `~/Library/Application Support/Coach` on macOS.
    ///
    /// # Errors
    /// [`DataDirError`].
    pub fn of_user() -> Result<Self, DataDirError> {
        Self::from_variables(|name| std::env::var_os(name))
    }

    fn from_variables(variable: impl Fn(&str) -> Option<OsString>) -> Result<Self, DataDirError> {
        let path = |name| variable(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        if let Some(root) = path(OVERRIDE) {
            return if root.is_absolute() {
                Ok(Self::at(root))
            } else {
                Err(DataDirError::NotAbsolute(root))
            };
        }
        // The XDG specification says to ignore a relative path.
        let absolute = |name| path(name).filter(|path| path.is_absolute());
        absolute("XDG_DATA_HOME")
            .map(|data| data.join("coach"))
            .or_else(|| Some(absolute("HOME")?.join(IN_HOME)))
            .map(Self::at)
            .ok_or(DataDirError::NoHome)
    }

    /// The directory itself.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The database.
    #[must_use]
    pub fn database(&self) -> PathBuf {
        self.root.join("coach.db")
    }

    /// Copies of the database.
    #[must_use]
    pub fn backups(&self) -> PathBuf {
        self.root.join("backups")
    }

    /// Recorded rides.
    #[must_use]
    pub fn rides(&self) -> PathBuf {
        self.rides
            .clone()
            .unwrap_or_else(|| self.root.join("rides"))
    }

    /// Simulated rides.
    #[must_use]
    pub fn simulated_rides(&self) -> PathBuf {
        self.root.join("sim-rides")
    }

    /// Map tiles that were looked at. They can all be fetched again.
    #[must_use]
    pub fn map_tiles(&self) -> PathBuf {
        self.root.join("map-tiles")
    }

    /// Course files.
    #[must_use]
    pub fn courses(&self) -> PathBuf {
        self.root.join("courses")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn resolve(variables: &[(&str, &str)]) -> Result<PathBuf, DataDirError> {
        let variable = |name: &str| {
            let (_, value) = variables.iter().find(|(known, _)| *known == name)?;
            Some(OsString::from(value))
        };
        DataDir::from_variables(variable).map(|dir| dir.root)
    }

    #[test]
    fn the_first_variable_that_says_something_wins() {
        let home = ("HOME", "/home/x");
        let xdg = ("XDG_DATA_HOME", "/data");
        let in_home = Path::new("/home/x").join(IN_HOME);
        let in_home = in_home.to_str().unwrap_or_default();
        for (variables, root) in [
            (&[home][..], in_home),
            (&[home, xdg], "/data/coach"),
            (&[home, ("XDG_DATA_HOME", "data")], in_home),
            (&[home, xdg, (OVERRIDE, "/tmp/c")], "/tmp/c"),
            (&[home, xdg, (OVERRIDE, "")], "/data/coach"),
        ] {
            assert_eq!(resolve(variables), Ok(root.into()), "{variables:?}");
        }
        assert_eq!(resolve(&[]), Err(DataDirError::NoHome));
        assert_eq!(
            resolve(&[home, (OVERRIDE, "tmp")]),
            Err(DataDirError::NotAbsolute("tmp".into()))
        );
    }
}
