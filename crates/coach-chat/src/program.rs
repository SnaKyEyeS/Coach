//! What the chat gives any program that answers for the coach, whichever it is: where it is
//! looked for, what it learns of this computer, and what it is told of where it answers.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use rustix::fs::Access;
use tokio::process::Command;

/// What of the environment every one of them gets: what a program needs, and where the
/// rider's login may be. Everything else is taken away.
const PASSED_ON: [&str; 7] = [
    "HOME",
    "PATH",
    "USER",
    "LOGNAME",
    "LANG",
    "XDG_RUNTIME_DIR",
    "XDG_CONFIG_HOME",
];

/// What the chat coach is told beyond the brief.
const PANEL: &str = "\n\nYou answer in a narrow chat panel: keep it short, without headings or \
                     tables. A call that proposes something waits until the rider has answered, so \
                     say what you propose before you call it. A context block whose first line \
                     begins \"The app asks you\" is the app's own request, made when a ride \
                     has ended and nobody reads yet: do what it says; a proposal then returns \
                     at once as pending, for the rider to answer later. Your context may name the \
                     account's e-mail address: never repeat it, and never write it anywhere.";

/// Who the coach is and how he answers here: his system prompt.
pub(crate) fn instructions() -> String {
    format!("{}{PANEL}", coach_mcp::brief())
}

/// Where programs are looked for. The apps of macOS are given a path without the places
/// that programs are installed in.
pub(crate) fn search_path() -> Vec<PathBuf> {
    const OF_MACOS: [&str; 2] = ["/opt/homebrew/bin", "/usr/local/bin"];
    let path = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".local/bin"));
    let others = OF_MACOS.iter().filter(|_| cfg!(target_os = "macos"));
    std::env::split_paths(&path)
        .chain(home)
        .chain(others.map(PathBuf::from))
        .collect()
}

/// The first program of one of these names.
pub(crate) fn find(names: &[impl AsRef<str>]) -> Option<PathBuf> {
    find_in(&search_path(), names)
}

/// The first program of one of these names in these directories.
pub(crate) fn find_in(directories: &[PathBuf], names: &[impl AsRef<str>]) -> Option<PathBuf> {
    names
        .iter()
        .flat_map(|name| {
            directories
                .iter()
                .map(move |directory| directory.join(name.as_ref()))
        })
        .find(|candidate| runs(candidate))
}

/// Whether it is a file that may be run.
fn runs(path: &Path) -> bool {
    path.is_file() && rustix::fs::access(path, Access::EXEC_OK).is_ok()
}

/// Leaves the program of this computer's environment what every one gets, and `more`.
pub(crate) fn clear_environment(command: &mut Command, more: &[impl AsRef<str>]) {
    let passed: Vec<(&str, OsString)> = PASSED_ON
        .iter()
        .copied()
        .chain(more.iter().map(AsRef::as_ref))
        .filter_map(|key| Some((key, std::env::var_os(key)?)))
        .collect();
    command.env_clear().envs(passed);
    if cfg!(target_os = "macos")
        && let Ok(path) = std::env::join_paths(search_path())
    {
        // It may be a script that needs another program from there.
        command.env("PATH", path);
    }
}
