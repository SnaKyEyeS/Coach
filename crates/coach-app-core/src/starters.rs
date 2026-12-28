//! The workouts that come with the app. They are files in our workout format, in a folder
//! that whoever starts the app names, and are put into the library once in the life of
//! the data, each unless a workout there has its name already. From then on they are
//! workouts like any other: nothing brings a deleted one back.

use std::fs;
use std::path::Path;

use coach_core::workout::Workout;

use crate::app::Core;
use crate::error::Result;

/// Gives the library its starter workouts, if it has not had its turn. Without the files
/// the library stays as it is, which is said in the log, and the turn is still to come.
pub(crate) fn offer(core: &Core) -> Result<()> {
    if core.store.read(|reader| reader.are_starters_settled())? {
        return Ok(());
    }
    let workouts = match &core.options.starters {
        Some(folder) => read(folder).unwrap_or_else(|why| {
            (core.options.log)(&format!("no starter workouts: {why}"));
            Vec::new()
        }),
        None => {
            (core.options.log)("no starter workouts: no folder of them came with the app");
            Vec::new()
        }
    };
    core.store
        .write(|writer| writer.settle_starters(&workouts))?;
    Ok(())
}

/// Every workout file of the folder, in the order of their names. All or none: with one
/// that cannot be read the library would have had its turn without it.
fn read(folder: &Path) -> std::result::Result<Vec<Workout>, String> {
    let failed = |path: &Path, why: &dyn std::fmt::Display| format!("{}: {why}", path.display());
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).map_err(|error| failed(folder, &error))? {
        let path = entry.map_err(|error| failed(folder, &error))?.path();
        if path
            .extension()
            .is_some_and(|extension| extension == "json")
        {
            files.push(path);
        }
    }
    if files.is_empty() {
        return Err(failed(folder, &"holds no workout"));
    }
    files.sort();
    files
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).map_err(|error| failed(path, &error))?;
            Workout::from_json(&text).map_err(|problems| failed(path, &problems))
        })
        .collect()
}
