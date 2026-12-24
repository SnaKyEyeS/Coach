//! A folder that is watched for route files.
//!
//! It is looked at from time to time. Only regular files called `*.gpx` count, right in it;
//! of everything else nothing but the name is seen. A file is read when it was the same in
//! two looks, so that one still being written is not read half, and then only once.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::SystemTime;
use std::{fs, io};

use super::{Smoothing, read_gpx};
use crate::hash::hex_hash;

/// Larger is no route file.
const LARGEST: u64 = 64 * 1024 * 1024;
/// Most files looked at, the newest first.
const MOST: usize = 500;

/// A route in the folder.
#[derive(Debug, Clone, PartialEq)]
pub struct RouteFile {
    /// Its file's name.
    pub file_name: String,
    /// The path of that.
    pub path: PathBuf,
    /// Its content, as the library knows it: two files with the same are one route.
    pub content: String,
    /// Its name; that of the file if it has none.
    pub name: String,
    /// Its length in metres.
    pub length_m: f64,
    /// Metres climbed.
    pub ascent_m: f64,
}

impl RouteFile {
    /// Its content; none if it has gone or is another by now.
    #[must_use]
    pub fn bytes(&self) -> Option<Vec<u8>> {
        let bytes = fs::read(&self.path).ok()?;
        (hex_hash(&bytes) == self.content).then_some(bytes)
    }
}

/// By what a file is seen to be another: its size and when it was changed, in milliseconds.
pub type Stamp = (u64, u64);

#[derive(Debug)]
enum State {
    /// Seen once like this.
    Settling,
    /// Read, as the so-manieth.
    Route(usize, Arc<RouteFile>),
    /// Read, and it is none.
    NoRoute,
}

/// The folder, with what is known of it.
#[derive(Debug)]
pub struct RouteFolder {
    path: PathBuf,
    files: BTreeMap<String, (Stamp, State)>,
    read: usize,
}

impl RouteFolder {
    /// Nothing is looked at yet.
    #[must_use]
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self {
            path: path.into(),
            files: BTreeMap::new(),
            read: 0,
        }
    }

    /// Where it is.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Looks what is there now.
    ///
    /// # Errors
    /// If the folder cannot be read. What was known of it is forgotten.
    pub fn look(&mut self, smoothing: Smoothing) -> io::Result<()> {
        let there = self.list().inspect_err(|_| self.files.clear())?;
        self.files.retain(|name, _| there.contains_key(name));
        for (name, stamp) in there {
            let known = self.files.get(&name);
            let state = match known {
                Some((before, State::Settling)) if *before == stamp => self.read(&name, smoothing),
                Some((before, _)) if *before == stamp => continue,
                _ => State::Settling,
            };
            self.files.insert(name, (stamp, state));
        }
        Ok(())
    }

    fn list(&self) -> io::Result<BTreeMap<String, Stamp>> {
        let mut files = Vec::new();
        for entry in fs::read_dir(&self.path)? {
            let Ok(entry) = entry else { continue };
            let name = entry.file_name().to_string_lossy().into_owned();
            let is_gpx = name.len() > 4 && name.to_lowercase().ends_with(".gpx");
            // Of the entry itself: a link may lead anywhere.
            let Some(data) = is_gpx.then(|| entry.metadata().ok()).flatten() else {
                continue;
            };
            if data.is_file() && (1..=LARGEST).contains(&data.len()) {
                let changed = data.modified().unwrap_or(SystemTime::UNIX_EPOCH);
                let since = changed.duration_since(SystemTime::UNIX_EPOCH);
                let at = since.map_or(0, |since| since.as_millis() as u64);
                files.push((at, data.len(), name));
            }
        }
        files.sort_by_key(|(at, ..)| std::cmp::Reverse(*at));
        files.truncate(MOST);
        let files = files.into_iter();
        Ok(files.map(|(at, size, name)| (name, (size, at))).collect())
    }

    fn read(&mut self, name: &str, smoothing: Smoothing) -> State {
        let path = self.path.join(name);
        let Ok(bytes) = fs::read(&path) else {
            return State::NoRoute;
        };
        let route = std::str::from_utf8(&bytes).ok();
        let Some(route) = route.and_then(|text| read_gpx(text, smoothing).ok()) else {
            return State::NoRoute;
        };
        self.read += 1;
        let stem = name.get(..name.len() - 4).unwrap_or(name);
        let file = RouteFile {
            file_name: name.to_owned(),
            content: hex_hash(&bytes),
            name: route.name.unwrap_or_else(|| stem.to_owned()),
            length_m: route.course.length().0,
            ascent_m: route.course.ascent().0,
            path,
        };
        State::Route(self.read, Arc::new(file))
    }

    /// The files that count, by name, whether they were read or not.
    #[must_use]
    pub fn files(&self) -> BTreeMap<String, Stamp> {
        let files = self.files.iter();
        files
            .map(|(name, (stamp, _))| (name.clone(), *stamp))
            .collect()
    }

    /// Whether a file is still the one of this stamp.
    #[must_use]
    pub fn is_same(&self, name: &str, stamp: Stamp) -> bool {
        self.files.get(name).is_some_and(|(now, _)| *now == stamp)
    }

    /// The routes, in the order in which they were found.
    #[must_use]
    pub fn routes(&self) -> Vec<Arc<RouteFile>> {
        let mut routes: Vec<_> = self
            .files
            .values()
            .filter_map(|(_, state)| match state {
                State::Route(order, file) => Some((*order, Arc::clone(file))),
                State::Settling | State::NoRoute => None,
            })
            .collect();
        routes.sort_by_key(|(order, _)| *order);
        routes.into_iter().map(|(_, file)| file).collect()
    }
}
