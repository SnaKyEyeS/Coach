//! Routes that turn up in the folder the rider has chosen: offered, never taken in by
//! themselves.
//!
//! The folder is looked at every few seconds. That costs a listing of it; a file is read once
//! ([`RouteFolder`]). What the rider has decided on is remembered by its content, in a file
//! beside the database, so that the same route is not offered again under another name.

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Weak};
use std::time::Duration;

use coach_core::model::CourseInfo;
use coach_core::model::settings::ROUTES_FOLDER;
use coach_sync::route::{RouteFile, RouteFolder, Stamp, smoothing};
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::AppError;
use crate::library::{FileImport, take_in};
use crate::offer::{Action, Offer};
use crate::plain;
use crate::reply::{Reply, Watch};
use crate::view::format::{distance, height};

/// How often the folder is looked at.
const EVERY: Duration = Duration::from_secs(5);
/// The file with what was decided, in the data directory.
const MEMORY: &str = "watched-routes.json";

/// The routes found in the folder that is watched.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct FoundRoutesState {
    /// The folder; none if none is watched.
    pub folder_path: Option<String>,
    /// Why it cannot be looked at now.
    pub problem_text: Option<String>,
    /// How many of them the line below counts: those that are new, or else those that were
    /// there; none if nothing waits.
    pub waiting: Option<u32>,
    /// That in a line: "2 new routes in your folder", "3 routes in your folder".
    pub waiting_text: Option<String>,
    /// What has come since he chose the folder, in the order it came.
    pub arrived: Vec<FoundRoute>,
    /// What was there when he chose it, by name: to pick from, once.
    pub there_already: Vec<FoundRoute>,
    /// Puts away what is left of those; none if there are none.
    pub put_away: Option<Offer>,
}

/// A route in the folder that is watched.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FoundRoute {
    /// What commands name it by.
    pub id: String,
    /// Its name.
    pub name: String,
    /// Its file.
    pub file_name: String,
    /// Its length.
    pub length_m: f64,
    /// That in words: "29 km".
    pub length_text: String,
    /// What it climbs.
    pub ascent_m: f64,
    /// That in words: "272 m".
    pub ascent_text: String,
    /// It in a line: "New route found: Koppenberg · 29 km · 272 m".
    pub text: String,
    /// Take it in, or do not offer it again.
    pub offers: Vec<Offer>,
}

/// What is remembered from one run of the app to the next.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(default)]
struct Memory {
    folder: String,
    /// The files that were there at the first look; none before that.
    before: Option<BTreeMap<String, Stamp>>,
    /// The content of what was taken in or ignored.
    settled: BTreeSet<String>,
}

/// The folder and what was decided about it.
#[derive(Default)]
pub(crate) struct Found {
    folder: Option<RouteFolder>,
    memory: Option<Memory>,
    problem: Option<String>,
}

impl Found {
    fn memory(&mut self, core: &Core) -> &mut Memory {
        self.memory.get_or_insert_with(|| {
            let kept = fs::read(memory_path(core)).ok();
            let kept = kept.and_then(|bytes| serde_json::from_slice(&bytes).ok());
            kept.unwrap_or_default()
        })
    }

    /// Changes what is remembered, on disk as well.
    fn remember(&mut self, core: &Core, change: impl FnOnce(&mut Memory)) {
        let memory = self.memory(core);
        let before = memory.clone();
        change(memory);
        if *memory == before {
            return;
        }
        let bytes = serde_json::to_vec_pretty(memory).unwrap_or_default();
        let (path, unfinished) = (memory_path(core), memory_path(core).with_extension("tmp"));
        let written = fs::write(&unfinished, bytes).and_then(|()| fs::rename(unfinished, path));
        if let Err(error) = written {
            core.notice(format!(
                "Seen routes could not be saved: {}. They will be offered again.",
                plain::io(&error)
            ));
        }
    }

    /// Those that wait for his word: what has come, and what was there before.
    fn waiting(&mut self, core: &Core) -> (Vec<Arc<RouteFile>>, Vec<Arc<RouteFile>>) {
        let routes = self.folder.as_ref().map(RouteFolder::routes);
        let memory = self.memory(core).clone();
        let mut seen = BTreeSet::new();
        let open = routes.unwrap_or_default().into_iter().filter(|file| {
            !memory.settled.contains(&file.content) && seen.insert(file.content.clone())
        });
        // The same file, and not another that came later under its name.
        let was_there = |file: &Arc<RouteFile>| {
            let then = memory
                .before
                .as_ref()
                .and_then(|before| before.get(&file.file_name));
            let folder = self.folder.as_ref();
            then.is_some_and(|then| folder.is_some_and(|f| f.is_same(&file.file_name, *then)))
        };
        let (mut before, arrived): (Vec<_>, Vec<_>) = open.partition(was_there);
        before.sort_by_cached_key(|file| file.name.to_lowercase());
        (arrived, before)
    }
}

fn memory_path(core: &Core) -> PathBuf {
    core.store.data_dir().root().join(MEMORY)
}

fn found(file: &RouteFile, is_new: bool) -> FoundRoute {
    let (length_text, ascent_text) = (distance(file.length_m), height(file.ascent_m));
    let id = file.content.clone();
    let line = format!("{} · {length_text} · {ascent_text}", file.name);
    FoundRoute {
        text: if is_new {
            format!("New route found: {line}")
        } else {
            line
        },
        name: file.name.clone(),
        file_name: file.file_name.clone(),
        length_m: file.length_m,
        length_text,
        ascent_m: file.ascent_m,
        ascent_text,
        offers: vec![
            Offer::new(
                Action::Import,
                "Import",
                Command::ImportFound { id: id.clone() },
            ),
            Offer::new(
                Action::Ignore,
                "Ignore",
                Command::IgnoreFound {
                    ids: vec![id.clone()],
                },
            ),
        ],
        id,
    }
}

/// How many the line counts.
fn waiting(arrived: usize, before: usize) -> Option<u32> {
    let count = if arrived > 0 { arrived } else { before };
    (count > 0).then(|| u32::try_from(count).unwrap_or(u32::MAX))
}

/// What waits, in a line.
fn summary(arrived: usize, before: usize) -> Option<String> {
    let routes = |count| if count == 1 { "route" } else { "routes" };
    match (arrived, before) {
        (0, 0) => None,
        (0, count) => Some(format!("{count} {} in your folder", routes(count))),
        (count, _) => Some(format!("{count} new {} in your folder", routes(count))),
    }
}

/// The folder that is chosen; none if it is empty.
fn chosen(core: &Core) -> Option<String> {
    let folder = core.states.settings.latest().get(&ROUTES_FOLDER)?;
    (!folder.is_empty()).then_some(folder)
}

/// Shows what waits for the rider's word.
fn show(core: &Core, found: &mut Found) {
    let Some(folder) = found
        .folder
        .as_ref()
        .map(|folder| folder.path().display().to_string())
    else {
        core.states
            .found_routes
            .publish(FoundRoutesState::default());
        return;
    };
    let (arrived, before) = found.waiting(core);
    let ids: Vec<String> = before.iter().map(|file| file.content.clone()).collect();
    core.states.found_routes.publish(FoundRoutesState {
        folder_path: Some(folder),
        problem_text: found.problem.clone(),
        waiting: waiting(arrived.len(), before.len()),
        waiting_text: summary(arrived.len(), before.len()),
        arrived: arrived.iter().map(|file| self::found(file, true)).collect(),
        there_already: before.iter().map(|file| self::found(file, false)).collect(),
        put_away: (!ids.is_empty()).then(|| Offer {
            about_text: Some("They are not offered again.".to_owned()),
            ..Offer::new(
                Action::Ignore,
                "Leave the rest",
                Command::IgnoreFound { ids },
            )
        }),
    });
}

/// Looks at the folder once.
fn look(core: &Core) {
    let mut found = lock(&core.found);
    let Some(path) = chosen(core) else {
        found.folder = None;
        found.problem = None;
        show(core, &mut found);
        return;
    };
    let is_same = |folder: &RouteFolder| folder.path() == std::path::Path::new(&path);
    if !found.folder.as_ref().is_some_and(is_same) {
        found.folder = Some(RouteFolder::new(&path));
    }
    if found.memory(core).folder != path {
        found.remember(core, |memory| {
            memory.folder.clone_from(&path);
            memory.before = None;
        });
    }
    let known = core.store.read(|reader| reader.all::<CourseInfo>());
    let (Ok(smoothing), Ok(known)) = (smoothing(&core.store), known) else {
        return;
    };
    let Some(folder) = found.folder.as_mut() else {
        return;
    };
    match folder.look(smoothing) {
        Ok(()) => {
            let files = folder.files();
            found.problem = None;
            found.remember(core, |memory| {
                memory.before.get_or_insert(files);
                // What is in the library is settled, also once it is taken out of it.
                let files = known
                    .iter()
                    .filter_map(|course| course.data.file.strip_suffix(".gpx"));
                memory.settled.extend(files.map(str::to_owned));
            });
        }
        Err(error) => {
            let why = match error.kind() {
                std::io::ErrorKind::NotFound => "is not there".to_owned(),
                std::io::ErrorKind::PermissionDenied => "may not be read".to_owned(),
                _ => "cannot be read".to_owned(),
            };
            found.problem = Some(format!("The folder {path} {why}. Trying again."));
        }
    }
    show(core, &mut found);
}

/// Looks at the folder again and again, until the app is gone.
pub(crate) async fn watch(core: Weak<Core>) {
    let mut beat = tokio::time::interval(EVERY);
    beat.set_missed_tick_behavior(tokio::time::MissedTickBehavior::Delay);
    loop {
        beat.tick().await;
        let Some(core) = core.upgrade() else { break };
        let is_watched = core.states.found_routes.latest().folder_path.is_some();
        if chosen(&core).is_some() || is_watched {
            let _ = tokio::task::spawn_blocking(move || look(&core)).await;
        }
    }
}

impl App {
    /// The routes found in the folder that is watched.
    #[must_use]
    pub fn found_routes(&self) -> Watch<FoundRoutesState> {
        self.core().states.found_routes.watch()
    }

    /// Takes one of them into the library, with a copy of its file.
    pub fn import_found(&self, id: String) -> Reply<FileImport> {
        self.submit(move |core| {
            let gone = || AppError::Conflict("This file is not there any more.".to_owned());
            let mut found = lock(&core.found);
            let routes = found.folder.as_ref().map(RouteFolder::routes);
            let mut routes = routes.unwrap_or_default().into_iter();
            let file = routes.find(|file| file.content == id).ok_or_else(gone)?;
            // As it was offered, and not what may have come in its place.
            let bytes = file.bytes().ok_or_else(gone)?;
            let imported = take_in(core, &bytes, &file.file_name)?;
            found.remember(core, |memory| {
                memory.settled.insert(id);
            });
            show(core, &mut found);
            Ok(imported)
        })
    }

    /// Does not offer these again.
    pub fn ignore_found(&self, ids: Vec<String>) -> Reply<()> {
        self.submit(move |core| {
            let mut found = lock(&core.found);
            found.remember(core, |memory| memory.settled.extend(ids));
            show(core, &mut found);
            Ok(())
        })
    }
}
