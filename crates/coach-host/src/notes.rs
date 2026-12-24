//! What a host did while nobody was there, for the rider to read when he comes back.
//!
//! It is a file beside the data, since the host that did it may be gone by then. Each
//! host shows what is in it as notices of the app, until the rider puts them away: that
//! a window is open does not say that anybody sits in front of it.

use std::fs;
use std::path::{Path, PathBuf};

use coach_app_core::App;

use crate::log::log;

pub(crate) struct Notes {
    path: PathBuf,
}

impl Notes {
    /// Takes up what is there, and shows it.
    pub(crate) fn open(data: &Path, app: &App) -> Self {
        let notes = Self {
            path: data.join("while-you-were-away.txt"),
        };
        for note in notes.read() {
            app.tell_rider(note);
        }
        notes
    }

    fn read(&self) -> Vec<String> {
        let text = fs::read_to_string(&self.path).unwrap_or_default();
        text.lines().map(str::to_owned).collect()
    }

    /// Shows a note of one line, and keeps it for the next host.
    pub(crate) fn add(&self, app: &App, note: &str) {
        let note = note.replace('\n', " ");
        let mut notes = self.read();
        notes.push(note.clone());
        if let Err(error) = fs::write(&self.path, notes.join("\n")) {
            log(format_args!("a note is lost: {error}"));
        }
        app.tell_rider(note);
    }

    /// Forgets those that the rider has put away.
    pub(crate) fn forget_dismissed(&self, app: &App) {
        let notes = self.read();
        if notes.is_empty() {
            return;
        }
        let shown = &app.notices().latest().notices;
        let is_shown = |note: &&String| shown.iter().any(|notice| notice.text == **note);
        let left: Vec<&str> = notes.iter().filter(is_shown).map(|note| &**note).collect();
        if left.len() == notes.len() {
            return;
        }
        let kept = if left.is_empty() {
            fs::remove_file(&self.path)
        } else {
            fs::write(&self.path, left.join("\n"))
        };
        if let Err(error) = kept {
            log(format_args!("a note is told again: {error}"));
        }
    }
}
