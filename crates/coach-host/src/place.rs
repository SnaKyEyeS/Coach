//! One host for each data directory, and where to find it.
//!
//! ```text
//! <data directory>/host.lock           locked by the host while it lives; says who it is
//! <data directory>/host.log            what a detached host says
//! $XDG_RUNTIME_DIR/coach/<key>.json    the address file: socket, secret, process
//! $XDG_RUNTIME_DIR/coach/<key>.sock    the socket
//! ```
//!
//! macOS has no `$XDG_RUNTIME_DIR`: there it is `run` in `~/Library/Application
//! Support/Coach`.
//!
//! `<key>` is made from the path of the data directory ([`key`]), so a client that
//! knows the one finds the other. The lock is the kernel's: it is gone with the
//! process, however that ended. What a killed host leaves in the run-time directory
//! is replaced by the next one, which is alone once it has the lock.

use std::ffi::OsString;
use std::fs::{self, DirBuilder, File, OpenOptions, Permissions, TryLockError};
use std::io::{self, Read, Seek, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Component, Path, PathBuf};

use coach_app_core::worlds::WorldsFrom;
use rustix::process::{Pid, test_kill_process};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use tokio::net::UnixListener;

use crate::protocol::PROTOCOL;

/// What a client needs to reach a host: the content of the address file. Only the
/// user can read it. `protocol`, `socket` and `secret` keep their place in every
/// version to come.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct HostAddress {
    /// The version the host speaks.
    pub protocol: u32,
    /// The Unix socket it listens at.
    pub socket: PathBuf,
    /// What a client has to know to be let in. Another one in each run.
    pub secret: String,
    /// The process.
    pub pid: u32,
    /// Which build of the host it is, see [`BUILD`](crate::BUILD). Empty in the file of
    /// one that did not say so yet.
    #[serde(default)]
    pub build: String,
    /// Names this run.
    pub run: String,
    /// Whose host it is.
    pub data_directory: PathBuf,
}

/// The directory of the address files.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RuntimeDir {
    path: PathBuf,
}

/// There is no run-time directory.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[error("XDG_RUNTIME_DIR is not set: there is no place for the socket")]
pub struct NoRuntimeDir;

/// Where it is in the user's home on a system that has no variable for it. Not in the
/// temporary directory: macOS clears that of what is three days old. A socket's name
/// has 103 bytes there, of which this leaves 36 for the name of the user.
const IN_HOME: Option<&str> = if cfg!(target_os = "macos") {
    Some("Library/Application Support/Coach/run")
} else {
    None
};

impl RuntimeDir {
    /// `$XDG_RUNTIME_DIR/coach`; on macOS, where that is not set, `run` in `~/Library/
    /// Application Support/Coach`.
    ///
    /// # Errors
    /// If the variable is not set, or relative, and the system has no other place.
    pub fn of_user() -> Result<Self, NoRuntimeDir> {
        Self::from_variables(|name| std::env::var_os(name), IN_HOME)
    }

    fn from_variables(
        variable: impl Fn(&str) -> Option<OsString>,
        in_home: Option<&str>,
    ) -> Result<Self, NoRuntimeDir> {
        let absolute = |name| {
            variable(name)
                .map(PathBuf::from)
                .filter(|path| path.is_absolute())
        };
        absolute("XDG_RUNTIME_DIR")
            .map(|path| path.join("coach"))
            .or_else(|| Some(absolute("HOME")?.join(in_home?)))
            .map(Self::at)
            .ok_or(NoRuntimeDir)
    }

    /// This directory. It need not exist yet.
    #[must_use]
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    /// The directory itself.
    #[must_use]
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The address file of the host of this data directory.
    #[must_use]
    pub fn address_file(&self, data: &Path) -> PathBuf {
        self.path.join(key(data)).with_extension("json")
    }

    /// The address of the host of this data directory, if there is one, or was one
    /// that did not end well.
    ///
    /// # Errors
    /// If the file cannot be read, or is none of ours.
    pub fn address(&self, data: &Path) -> io::Result<Option<HostAddress>> {
        match fs::read(self.address_file(data)) {
            Ok(text) => Ok(Some(serde_json::from_slice(&text)?)),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(error),
        }
    }

    /// Deletes the files with the secret of the coach's tools that a host left behind
    /// which was killed: `coach-mcp-<process>.json`, as `coach-chat` names them, here and
    /// a level higher, where they were before.
    pub(crate) fn sweep(&self) -> io::Result<()> {
        for directory in [Some(&*self.path), self.path.parent()]
            .into_iter()
            .flatten()
        {
            let entries = match fs::read_dir(directory) {
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                entries => entries?,
            };
            for entry in entries {
                let entry = entry?;
                let name = entry.file_name();
                let process = name
                    .to_str()
                    .and_then(|name| name.strip_prefix("coach-mcp-")?.strip_suffix(".json"))
                    .and_then(|process| process.parse().ok())
                    .and_then(Pid::from_raw);
                if process.is_some_and(|process| test_kill_process(process).is_err()) {
                    fs::remove_file(entry.path())?;
                }
            }
        }
        Ok(())
    }

    fn create(&self) -> io::Result<()> {
        DirBuilder::new()
            .recursive(true)
            .mode(0o700)
            .create(&self.path)?;
        // It may have been there with other rights.
        fs::set_permissions(&self.path, Permissions::from_mode(0o700))
    }
}

/// Where the virtual worlds are: `named` on the command line, else `$COACH_WORLDS_DIR`
/// (`variable`), else `share/coach/worlds` beside the directory of the program, as it
/// is packaged, or `Resources/worlds` in the bundle of macOS, if that is there. An empty value names nothing. The rider's setting,
/// if he has set it, wins over all of them; that is the application's part. With it goes
/// which of them it was, for the rider to read.
#[must_use]
pub fn worlds_directory(
    named: Option<PathBuf>,
    variable: Option<OsString>,
    program: Option<&Path>,
) -> Option<(PathBuf, WorldsFrom)> {
    let given = |path: &PathBuf| !path.as_os_str().is_empty();
    let given = named
        .filter(given)
        .or_else(|| variable.map(PathBuf::from).filter(given));
    given
        .map(|path| (path, WorldsFrom::Launch))
        .or_else(|| Some((packaged(program, "worlds")?, WorldsFrom::App)))
}

/// Names the folder of the workouts that come with the app, for a run from a clone.
pub const STARTERS_VARIABLE: &str = "COACH_STARTERS_DIR";

/// Where the workouts that come with the app are: `$COACH_STARTERS_DIR` (`variable`),
/// else `share/coach/workouts` or `Resources/workouts`, found as the worlds are.
#[must_use]
pub fn starters_directory(variable: Option<OsString>, program: Option<&Path>) -> Option<PathBuf> {
    variable
        .map(PathBuf::from)
        .filter(|path| !path.as_os_str().is_empty())
        .or_else(|| packaged(program, "workouts"))
}

/// The folder `name` that is installed with the program, if it is there.
fn packaged(program: Option<&Path>, name: &str) -> Option<PathBuf> {
    let prefix = program?.parent()?.parent()?;
    ["share/coach", "Resources"]
        .into_iter()
        .map(|data| prefix.join(data).join(name))
        .find(|folder| folder.is_dir())
}

/// The path without `.`, `..` and a slash at the end. Links are not followed: a
/// client in another language has to come to the same text.
#[must_use]
pub fn plain(path: &Path) -> PathBuf {
    let mut plain = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                plain.pop();
            }
            part => plain.push(part),
        }
    }
    plain
}

/// The name of a data directory's files: the first 16 hexadecimal digits of the
/// SHA-256 of its [plain] absolute path. The path itself may be longer than a
/// socket's name can be.
#[must_use]
pub fn key(data: &Path) -> String {
    let digest = Sha256::digest(plain(data).as_os_str().as_encoded_bytes());
    hex(&digest[..8])
}

fn hex(bytes: &[u8]) -> String {
    use std::fmt::Write as _;
    bytes.iter().fold(String::new(), |mut text, byte| {
        // Writing to a string does not fail.
        let _ = write!(text, "{byte:02x}");
        text
    })
}

/// So many random bytes, as text.
fn random(bytes: usize) -> io::Result<String> {
    let mut random = vec![0; bytes];
    File::open("/dev/urandom")?.read_exact(&mut random)?;
    Ok(hex(&random))
}

/// Who holds a data directory, as far as the lock file says.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Holder {
    /// The process.
    pub pid: u32,
    /// Its socket.
    pub socket: PathBuf,
}

/// Held by the one host of a data directory as long as it lives.
#[derive(Debug)]
pub(crate) struct InstanceLock {
    _file: File,
}

pub(crate) enum LockError {
    /// Another host has it. Who, unless it has only just taken it.
    Held(Option<Holder>),
    Io(io::Error),
}

impl From<io::Error> for LockError {
    fn from(error: io::Error) -> Self {
        Self::Io(error)
    }
}

impl InstanceLock {
    pub(crate) fn take(data: &Path, socket: &Path) -> Result<Self, LockError> {
        fs::create_dir_all(data)?;
        // Not emptied before the lock is had: it says who has it.
        let mut file = OpenOptions::new()
            .read(true)
            .write(true)
            .create(true)
            .truncate(false)
            .open(data.join("host.lock"))?;
        match file.try_lock() {
            Ok(()) => {}
            Err(TryLockError::WouldBlock) => {
                let mut text = String::new();
                file.read_to_string(&mut text)?;
                return Err(LockError::Held(serde_json::from_str(&text).ok()));
            }
            Err(TryLockError::Error(error)) => return Err(error.into()),
        }
        let holder = Holder {
            pid: std::process::id(),
            socket: socket.to_owned(),
        };
        file.set_len(0)?;
        file.rewind()?;
        file.write_all(&serde_json::to_vec(&holder).map_err(io::Error::from)?)?;
        Ok(Self { _file: file })
    }
}

/// The socket and the address file, as long as clients are taken in. Dropping it
/// takes both away.
pub(crate) struct Endpoint {
    pub(crate) listener: UnixListener,
    pub(crate) address: HostAddress,
    runtime: RuntimeDir,
    file: PathBuf,
}

impl Endpoint {
    /// Where the socket of this data directory's host goes.
    pub(crate) fn socket(runtime: &RuntimeDir, data: &Path) -> PathBuf {
        runtime.address_file(data).with_extension("sock")
    }

    /// Opens the socket and writes the file, in place of what a host that did not
    /// end well has left. For whoever has the lock.
    pub(crate) fn open(runtime: &RuntimeDir, data: &Path) -> io::Result<Self> {
        let address = HostAddress {
            protocol: PROTOCOL,
            socket: Self::socket(runtime, data),
            secret: random(32)?,
            pid: std::process::id(),
            build: crate::BUILD.to_owned(),
            run: random(8)?,
            data_directory: data.to_owned(),
        };
        let file = runtime.address_file(data);
        Ok(Self {
            listener: publish(runtime, &address, &file)?,
            address,
            runtime: runtime.clone(),
            file,
        })
    }

    /// Whether clients can still find the host. The run-time directory is emptied
    /// when the user logs out, and a host with a ride may live on.
    pub(crate) fn can_be_found(&self) -> bool {
        self.file.exists() && self.address.socket.exists()
    }

    /// Makes the files again. Clients that are connected notice nothing.
    pub(crate) fn publish_again(&mut self) -> io::Result<()> {
        self.listener = publish(&self.runtime, &self.address, &self.file)?;
        Ok(())
    }
}

impl Drop for Endpoint {
    fn drop(&mut self) {
        // The file first: who has read it finds the socket gone.
        let _ = fs::remove_file(&self.file);
        let _ = fs::remove_file(&self.address.socket);
    }
}

fn publish(runtime: &RuntimeDir, address: &HostAddress, file: &Path) -> io::Result<UnixListener> {
    runtime.create()?;
    // What a killed host has left, its file first: with the socket open again that would
    // pass for the address of this one.
    for left in [file, &address.socket] {
        match fs::remove_file(left) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    let listener = UnixListener::bind(&address.socket)?;
    fs::set_permissions(&address.socket, Permissions::from_mode(0o600))?;
    // Whole or not at all, and never readable by others.
    let temporary = file.with_extension("tmp");
    let _ = fs::remove_file(&temporary);
    let mut written = OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&temporary)?;
    written.write_all(&serde_json::to_vec_pretty(address)?)?;
    fs::rename(temporary, file)?;
    Ok(listener)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    #[test]
    fn the_run_time_directory_is_the_systems_or_else_in_the_home() {
        let of = |variables: &[(&str, &str)], in_home| {
            let variable = |name: &str| {
                let (_, value) = variables.iter().find(|(known, _)| *known == name)?;
                Some(OsString::from(value))
            };
            RuntimeDir::from_variables(variable, in_home).map(|runtime| runtime.path)
        };
        let xdg = ("XDG_RUNTIME_DIR", "/run/user/1");
        let home = ("HOME", "/Users/x");
        let there = Some("Library/Coach/run");
        assert_eq!(of(&[xdg, home], None), Ok("/run/user/1/coach".into()));
        assert_eq!(of(&[xdg, home], there), Ok("/run/user/1/coach".into()));
        assert_eq!(of(&[home], there), Ok("/Users/x/Library/Coach/run".into()));
        assert_eq!(of(&[home], None), Err(NoRuntimeDir));
        assert_eq!(of(&[], there), Err(NoRuntimeDir));
    }

    #[test]
    fn a_bundle_of_macos_has_its_worlds_among_the_resources() {
        let contents = tempfile::tempdir().unwrap();
        let worlds = contents.path().join("Resources/worlds");
        fs::create_dir_all(&worlds).unwrap();
        let program = contents.path().join("MacOS/coach-host");
        assert_eq!(
            worlds_directory(None, None, Some(&program)),
            Some((worlds, WorldsFrom::App))
        );
    }

    #[test]
    fn the_worlds_are_where_they_are_named_first_and_the_packaged_ones_last() {
        let prefix = tempfile::tempdir().unwrap();
        let program = prefix.path().join("bin/coach-host");
        let program = Some(program.as_path());
        let named = || Some(PathBuf::from("/named"));
        let variable = || Some(OsString::from("/variable"));
        assert_eq!(worlds_directory(None, None, program), None);
        let packaged = prefix.path().join("share/coach/worlds");
        fs::create_dir_all(&packaged).unwrap();
        for (given, expected) in [
            (
                (named(), variable()),
                (PathBuf::from("/named"), WorldsFrom::Launch),
            ),
            (
                (None, variable()),
                (PathBuf::from("/variable"), WorldsFrom::Launch),
            ),
            ((None, None), (packaged.clone(), WorldsFrom::App)),
            (
                (Some(PathBuf::new()), Some(OsString::new())),
                (packaged.clone(), WorldsFrom::App),
            ),
        ] {
            let (named, variable) = given;
            assert_eq!(worlds_directory(named, variable, program), Some(expected));
        }
        assert_eq!(worlds_directory(None, None, None), None);
    }

    #[test]
    fn the_starter_workouts_are_where_they_are_named_and_else_where_they_are_installed() {
        let prefix = tempfile::tempdir().unwrap();
        let program = prefix.path().join("bin/coach-host");
        let program = Some(program.as_path());
        let found = |variable: &str| starters_directory(Some(variable.into()), program);
        assert_eq!(starters_directory(None, program), None);
        assert_eq!(found("/variable"), Some("/variable".into()));
        for installed in ["share/coach/workouts", "Resources/workouts"] {
            let folder = prefix.path().join(installed);
            fs::create_dir_all(&folder).unwrap();
            assert_eq!(starters_directory(None, program), Some(folder.clone()));
            assert_eq!(found(""), Some(folder.clone()));
            assert_eq!(found("/variable"), Some("/variable".into()));
            fs::remove_dir(folder).unwrap();
        }
    }

    #[test]
    fn one_directory_has_one_key_however_it_is_written() {
        let expected = key(Path::new("/home/x/.local/share/coach"));
        assert_eq!(expected.len(), 16);
        for path in [
            "/home/x/.local/share/coach/",
            "/home/x/./.local//share/coach",
            "/home/x/y/../.local/share/coach",
        ] {
            assert_eq!(key(Path::new(path)), expected, "{path}");
        }
        assert_ne!(key(Path::new("/home/y/.local/share/coach")), expected);
    }

    /// `core_client.gd` works the key out by itself and is tested with the same path.
    #[test]
    fn the_key_is_the_one_in_the_documentation() {
        assert_eq!(
            key(Path::new("/home/rider/.local/share/coach")),
            "cdd9ec0848c4be00"
        );
    }

    #[tokio::test]
    async fn only_the_user_can_read_the_address_and_it_goes_with_the_host() {
        let root = tempfile::tempdir().unwrap();
        let runtime = RuntimeDir::at(root.path().join("coach"));
        let data = root.path().join("data");
        let endpoint = Endpoint::open(&runtime, &data).unwrap();
        let mode = |path: &Path| fs::metadata(path).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode(&runtime.address_file(&data)), 0o600);
        assert_eq!(mode(&endpoint.address.socket), 0o600);
        assert_eq!(mode(runtime.path()), 0o700);
        let read = runtime.address(&data).unwrap().unwrap();
        assert_eq!(read, endpoint.address);
        assert_eq!(read.secret.len(), 64);
        drop(endpoint);
        assert_eq!(runtime.address(&data).unwrap(), None);
        assert_eq!(fs::read_dir(runtime.path()).unwrap().count(), 0);
    }

    /// Whoever looks while a host begins would take the old address for the new socket's, and
    /// be refused with its secret.
    #[tokio::test]
    async fn an_address_that_a_killed_host_left_is_gone_before_anybody_listens() {
        let root = tempfile::tempdir().unwrap();
        let runtime = RuntimeDir::at(root.path().join("coach"));
        let data = root.path().join("data");
        runtime.create().unwrap();
        fs::write(runtime.address_file(&data), "left").unwrap();
        // Nothing can listen where a directory is.
        fs::create_dir(Endpoint::socket(&runtime, &data)).unwrap();
        assert!(Endpoint::open(&runtime, &data).is_err());
        assert!(!runtime.address_file(&data).exists());
    }

    #[test]
    fn a_secret_that_a_killed_host_left_is_deleted() {
        let root = tempfile::tempdir().unwrap();
        let runtime = RuntimeDir::at(root.path().join("coach"));
        // Nothing is there yet.
        runtime.sweep().unwrap();
        runtime.create().unwrap();
        // More than there can be. (Not one that has ended: starting a process here would
        // hold the locks of the tests beside this one for a moment.)
        let (gone, ours) = (i32::MAX.unsigned_abs(), std::process::id());
        let file = |directory: &Path, process: u32| {
            let path = directory.join(format!("coach-mcp-{process}.json"));
            fs::write(&path, "secret").unwrap();
            path
        };
        let stale = [file(root.path(), gone), file(runtime.path(), gone)];
        let live = [file(root.path(), ours), file(runtime.path(), ours)];
        let other = root.path().join("coach-mcp-notes.json");
        fs::write(&other, "").unwrap();
        runtime.sweep().unwrap();
        assert!(stale.iter().all(|path| !path.exists()));
        assert!(live.iter().chain([&other]).all(|path| path.exists()));
    }

    #[test]
    fn the_second_is_told_who_was_first() {
        let root = tempfile::tempdir().unwrap();
        let first = InstanceLock::take(root.path(), Path::new("/run/one.sock"));
        assert!(first.is_ok());
        let second = InstanceLock::take(root.path(), Path::new("/run/two.sock"));
        let Err(LockError::Held(Some(holder))) = second else {
            panic!("there are two");
        };
        assert_eq!(holder.pid, std::process::id());
        assert_eq!(holder.socket, Path::new("/run/one.sock"));
        drop(first);
        assert!(InstanceLock::take(root.path(), Path::new("/run/two.sock")).is_ok());
    }
}
