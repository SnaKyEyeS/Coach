//! Finds an agent's program, and installs the release the app knows into its own folder.
//!
//! ```text
//!   <folder>/agents/<id>/lock               held by whoever installs it
//!                        <version>.part     the download
//!                        <version>.unpacking/
//!                        <version>/         installed: only ever by one rename
//!                        settings/          the agent's settings and sign-in
//!                        work/              where it runs: empty
//! ```
//!
//! The last two are [`AgentFolders`]: no installation, and nothing that is tidied, touches them.
//!
//! # What holds
//!
//! - A release is installed only if the app knows its SHA-256, and only if what came has it.
//! - What is in `<version>/` was unpacked whole and has run: before the rename the program is
//!   asked its version, and so is the second program it leads to, where it has one (Claude
//!   Code beside Claude's adapter), and what was unpacked is on the disk.
//! - A copy that no longer runs so is said to be broken, and is installed anew.
//! - One writer: the lock is the operating system's, so it holds between two programs as well,
//!   and is let go when its holder dies.
//! - What a host that stopped in the middle left is removed, never taken up again: by
//!   [`Installer::tidy`] and by the next installation.
//!
//! Everything here blocks. [`Installer::install`] does its work on a thread of its own;
//! [`Installer::find`] and [`Installer::tidy`] are for a thread that may wait.

mod check;
mod download;
mod failure;
mod unpack;

use std::fs::{self, File, TryLockError};
use std::io;
use std::os::unix::fs::{DirBuilderExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use tokio::sync::mpsc;
use tokio_util::sync::CancellationToken;

pub use failure::{InstallError, InstallErrorKind};

use crate::program;
use crate::providers::{AgentEntry, Release, Sizes};
use download::{Rules, Wanted};
use failure::Stop;
use unpack::Form;

/// How long [`Installer::stop`] waits for a program that has been told to end.
const STOP_LIMIT: Duration = Duration::from_secs(5);
const AGENTS: &str = "agents";
const LOCK: &str = "lock";
const PART: &str = ".part";
const UNPACKING: &str = ".unpacking";

/// The coach's folder in the app's data folder `data`, which the agents are under.
#[must_use]
pub fn coach_folder(data: &Path) -> PathBuf {
    data.join("coach")
}

/// The folders of the app's that an agent the app drives works with, and everything it starts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AgentFolders {
    /// Where it keeps its settings and sign-in, whatever version of it is installed.
    pub settings: PathBuf,
    /// The folder it runs in, which holds nothing of the app's or of the rider's.
    pub work: PathBuf,
}

impl AgentFolders {
    /// Those of the agent `id`, under `folder`, the coach's folder in the app's data. The paths
    /// are whole ones: Claude Code takes no other for its settings.
    #[must_use]
    pub fn of(folder: &Path, id: &str) -> Self {
        let own = folder.join(AGENTS).join(id);
        // Only a path that cannot be made whole stays as it is.
        let own = std::path::absolute(&own).unwrap_or(own);
        Self {
            settings: own.join("settings"),
            work: own.join("work"),
        }
    }

    /// Makes them, for the rider alone.
    ///
    /// # Errors
    ///
    /// If one cannot be made.
    pub fn prepare(&self) -> io::Result<()> {
        for folder in [&self.settings, &self.work] {
            fs::DirBuilder::new()
                .recursive(true)
                .mode(0o700)
                .create(folder)?;
            fs::set_permissions(folder, fs::Permissions::from_mode(0o700))?;
        }
        Ok(())
    }
}

/// An agent's program on this computer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Found {
    /// The rider's own, where programs are. The version is what it says, if it says one.
    OnPath {
        /// The program.
        program: PathBuf,
        /// Its version.
        version: Option<String>,
    },
    /// The app's copy: the version the app installs if that is there, else the newest other.
    Installed {
        /// The program.
        program: PathBuf,
        /// Its version.
        version: String,
    },
    /// The app's copy is there and does not run: to be installed anew.
    Broken {
        /// The program.
        program: PathBuf,
        /// The version of the folder it is in.
        version: String,
    },
    /// There is none.
    Missing,
}

/// What an installation yields. [`Done`](Self::Done), [`Failed`](Self::Failed) or
/// [`Cancelled`](Self::Cancelled) comes last.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InstallEvent {
    /// So much of the download is here.
    Downloading {
        /// Bytes that are here.
        done: u64,
        /// All there are, as far as is known.
        total: u64,
    },
    /// The download is checked, unpacked and tried.
    Checking,
    /// It is installed.
    Done {
        /// The program.
        program: PathBuf,
        /// Its version.
        version: String,
    },
    /// It is not.
    Failed(InstallError),
    /// The rider gave it up.
    Cancelled,
}

/// An installation that runs. It goes on if this is dropped.
#[derive(Debug)]
pub struct Install {
    /// What happens in it.
    pub events: mpsc::UnboundedReceiver<InstallEvent>,
    /// Gives it up.
    pub cancel: CancellationToken,
}

/// Where agents are looked for and installed.
#[derive(Debug, Clone)]
pub struct Installer {
    folder: PathBuf,
    search: Vec<PathBuf>,
    platform: String,
    rules: Rules,
    version_limit: Duration,
    room: Option<u64>,
    /// Cancelled when the host ends: every installation and check is under it.
    stopped: CancellationToken,
    /// The programs that are being asked their version.
    asking: Arc<AtomicUsize>,
}

/// This computer, as the agent registry names platforms.
fn this_platform() -> String {
    let system = match std::env::consts::OS {
        "macos" => "darwin",
        other => other,
    };
    format!("{system}-{}", std::env::consts::ARCH)
}

/// Whether a text of an entry can be one name in a folder.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && !name.starts_with('.')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || "-_.+".contains(c))
}

/// A version's folder: a name that begins with a digit, and none of the passing ones.
fn is_version(name: &str) -> bool {
    plain_name(name)
        && name.starts_with(|c: char| c.is_ascii_digit())
        && !name.ends_with(PART)
        && !name.ends_with(UNPACKING)
}

/// For versions in their order: the numbers in them.
fn numbers(version: &str) -> Vec<u64> {
    version
        .split(|c: char| !c.is_ascii_digit())
        .filter_map(|number| number.parse().ok())
        .collect()
}

/// What an installation needs of an entry.
struct Offer<'a> {
    release: &'a Release,
    hash: &'a str,
    sizes: Sizes,
    form: Form,
    cmd: PathBuf,
}

/// Room left above what is known of a release.
fn with_margin(bytes: u64) -> u64 {
    bytes.saturating_add(bytes / 4)
}

impl Installer {
    /// For agents under `folder`, the coach's folder in the app's data; one that is not
    /// installed there is looked for where this computer's programs are.
    #[must_use]
    pub fn new(folder: impl Into<PathBuf>) -> Self {
        Self {
            folder: folder.into(),
            search: program::search_path(),
            platform: this_platform(),
            rules: Rules {
                plain_loopback: false,
                stall: Duration::from_secs(60),
            },
            version_limit: Duration::from_secs(30),
            room: None,
            stopped: CancellationToken::new(),
            asking: Arc::default(),
        }
    }

    /// Looks for programs in these directories and no others.
    #[must_use]
    pub fn searching(mut self, directories: Vec<PathBuf>) -> Self {
        self.search = directories;
        self
    }

    /// Takes this computer for another platform.
    #[must_use]
    pub fn on_platform(mut self, platform: impl Into<String>) -> Self {
        self.platform = platform.into();
        self
    }

    /// Takes so many bytes for what the disk has free.
    #[must_use]
    pub fn with_room(mut self, bytes: u64) -> Self {
        self.room = Some(bytes);
        self
    }

    /// Over how long a download is measured, which is given up if it brings next to nothing
    /// in that time, and how long a program may take to say its version.
    #[must_use]
    pub fn with_limits(mut self, stall: Duration, version: Duration) -> Self {
        self.rules.stall = stall;
        self.version_limit = version;
        self
    }

    /// Downloads over plain http from this computer's own address.
    #[cfg(feature = "test-stand-ins")]
    #[must_use]
    pub fn trusting_this_computer(mut self) -> Self {
        self.rules.plain_loopback = true;
        self
    }

    fn home(&self, id: &str) -> PathBuf {
        self.folder.join(AGENTS).join(id)
    }

    fn offer<'a>(&self, entry: &'a AgentEntry) -> Option<Offer<'a>> {
        let release = entry.distribution.binary.get(&self.platform)?;
        let hash = release.sha256.as_deref()?;
        let whole = hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit());
        let cmd = unpack::inside(Path::new(&release.cmd))?;
        let named = plain_name(&entry.id) && is_version(&entry.version);
        if !whole || !named || cmd.as_os_str().is_empty() {
            return None;
        }
        Some(Offer {
            release,
            hash,
            sizes: *entry.coach.sizes.get(&self.platform)?,
            form: Form::of(&release.archive)?,
            cmd,
        })
    }

    /// Whether [`install`](Self::install) can be offered for it here. If not, there is its
    /// [link](AgentEntry::install_link).
    #[must_use]
    pub fn offers(&self, entry: &AgentEntry) -> bool {
        self.offer(entry).is_some()
    }

    /// Gives up every installation and ends every program that is being asked its version,
    /// before it returns: such a program leads a group of its own and would outlive the host.
    /// Nothing is begun afterwards.
    pub fn stop(&self) {
        self.stopped.cancel();
        let until = Instant::now() + STOP_LIMIT;
        while self.asking.load(Ordering::SeqCst) > 0 && Instant::now() < until {
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// The version `program` says, if both programs of it run: itself, and the one it leads to
    /// where the entry names one.
    fn version(
        &self,
        entry: &AgentEntry,
        program: &Path,
        cancel: &CancellationToken,
    ) -> Result<Option<String>, Stop> {
        let version = self.ask_version(entry, program, &[], cancel)?;
        if let Some(leading) = entry.second_program() {
            self.ask_version(entry, program, leading, cancel)?;
        }
        Ok(version)
    }

    /// As [`version`](Self::version), for a copy of the app's: a release says its version, and
    /// a file that says none (one that was left empty) is not it.
    fn own_version(
        &self,
        entry: &AgentEntry,
        program: &Path,
        cancel: &CancellationToken,
    ) -> Result<(), Stop> {
        match self.version(entry, program, cancel)? {
            Some(_) => Ok(()),
            None => Err(Stop::new(InstallErrorKind::DoesNotRun, "no version said")),
        }
    }

    /// [`check::version`], counted for [`stop`](Self::stop). It is asked in the agent's own
    /// folders, as it is run.
    fn ask_version(
        &self,
        entry: &AgentEntry,
        program: &Path,
        leading: &[String],
        cancel: &CancellationToken,
    ) -> Result<Option<String>, Stop> {
        let folders = AgentFolders::of(&self.folder, &entry.id);
        if plain_name(&entry.id) {
            folders.prepare().map_err(|error| Stop::disk(&error))?;
        }
        let settings = entry
            .settings_variable()
            .map(|name| (name, &folders.settings));
        self.asking.fetch_add(1, Ordering::SeqCst);
        // Looked at after it is counted: `stop` sees the one or the other.
        let said = if cancel.is_cancelled() {
            Err(Stop::Cancelled)
        } else {
            let (work, limit) = (&folders.work, self.version_limit);
            check::version(program, leading, work, settings, limit, cancel)
        };
        self.asking.fetch_sub(1, Ordering::SeqCst);
        said
    }

    /// The size of the download, if [`install`](Self::install) can be offered for it here.
    #[must_use]
    pub fn download_size(&self, entry: &AgentEntry) -> Option<u64> {
        self.offer(entry).map(|offer| offer.sizes.download)
    }

    /// Which program is the coach's: the one place that decides it. The app's own copy
    /// where there is one, whatever else this computer has, and said to be broken where it
    /// does not run; only where there is none, a program found where programs are, asked its
    /// version and passed over if it does not run, which is for a system that cannot run the
    /// downloaded one.
    #[must_use]
    pub fn find(&self, entry: &AgentEntry) -> Found {
        let own = self.own(entry);
        if !matches!(own, Found::Missing) {
            return own;
        }
        if let Some(found) = program::find_in(&self.search, &entry.coach.programs)
            && let Ok(version) = self.version(entry, &found, &self.stopped)
        {
            return Found::OnPath {
                program: found,
                version,
            };
        }
        own
    }

    /// The app's copy: never [`Found::OnPath`].
    fn own(&self, entry: &AgentEntry) -> Found {
        let Some(release) = entry.distribution.binary.get(&self.platform) else {
            return Found::Missing;
        };
        let (Some(cmd), true) = (
            unpack::inside(Path::new(&release.cmd)),
            plain_name(&entry.id),
        ) else {
            return Found::Missing;
        };
        let home = self.home(&entry.id);
        let mut versions: Vec<String> = names(&home)
            .into_iter()
            .filter(|name| is_version(name) && home.join(name).join(&cmd).is_file())
            .collect();
        versions.sort_by_key(|version| (*version == entry.version, numbers(version)));
        let mut broken = None;
        for version in versions.into_iter().rev() {
            let program = home.join(&version).join(&cmd);
            match self.own_version(entry, &program, &self.stopped) {
                // The host ends: nothing is said of what was not asked.
                Ok(()) | Err(Stop::Cancelled) => return Found::Installed { program, version },
                Err(Stop::Failed(..)) => {
                    broken.get_or_insert(Found::Broken { program, version });
                }
            }
        }
        broken.unwrap_or(Found::Missing)
    }

    /// Removes what installations that were stopped in the middle have left. Those that run
    /// are left alone.
    pub fn tidy(&self) {
        let agents = self.folder.join(AGENTS);
        for id in names(&agents) {
            let home = agents.join(id);
            if let Ok(_lock) = lock(&home) {
                remove_leftovers(&home);
            }
        }
    }

    /// Installs the version the entry names.
    pub fn install(&self, entry: &AgentEntry) -> Install {
        let (sender, events) = mpsc::unbounded_channel();
        let cancel = self.stopped.child_token();
        let (installer, entry, stop) = (self.clone(), entry.clone(), cancel.clone());
        let failed = {
            let (name, link) = (entry.name.clone(), entry.install_link().to_owned());
            move |kind, room| {
                InstallEvent::Failed(InstallError {
                    kind,
                    message: failure::sentence(kind, &name, room),
                    link: link.clone(),
                })
            }
        };
        let without_a_thread = failed(InstallErrorKind::Disk, 0);
        let thread_sender = sender.clone();
        let started = thread::Builder::new()
            .name("agent-install".to_owned())
            .spawn(move || {
                let sender = thread_sender;
                let room = installer
                    .offer(&entry)
                    .map_or(0, |offer| needed(offer.sizes));
                // Nobody may be listening any more, and it goes on all the same.
                let tell = |event| drop(sender.send(event));
                let last = match installer.run(&entry, &stop, &tell) {
                    Ok(program) => InstallEvent::Done {
                        program,
                        version: entry.version.clone(),
                    },
                    Err(Stop::Cancelled) => InstallEvent::Cancelled,
                    Err(Stop::Failed(kind, seen)) => {
                        tracing::warn!(agent = %entry.id, ?kind, %seen, "not installed");
                        failed(kind, room)
                    }
                };
                tell(last);
            });
        if let Err(error) = started {
            tracing::warn!(%error, "no thread to install on");
            drop(sender.send(without_a_thread));
        }
        Install { events, cancel }
    }

    /// The work of an installation. The lock is let go when it returns.
    fn run(
        &self,
        entry: &AgentEntry,
        cancel: &CancellationToken,
        tell: &dyn Fn(InstallEvent),
    ) -> Result<PathBuf, Stop> {
        let offer = self
            .offer(entry)
            .ok_or_else(|| Stop::new(InstallErrorKind::NotOffered, &self.platform))?;
        let home = self.home(&entry.id);
        fs::create_dir_all(&home).map_err(|error| Stop::disk(&error))?;
        let _lock = lock(&home)?;
        remove_leftovers(&home);
        let installed = home.join(&entry.version);
        let program = installed.join(&offer.cmd);
        if program.is_file() {
            match self.own_version(entry, &program, cancel) {
                Ok(()) => return Ok(program),
                Err(Stop::Cancelled) => return Err(Stop::Cancelled),
                // It is installed anew.
                Err(Stop::Failed(..)) => {}
            }
        }
        // Whatever else stands where the version goes: gone before anything is fetched, so
        // that what cannot be removed is said now and not after the download.
        clear(&installed)?;
        // So is a copy of another version that does not run: on a system that no longer runs
        // any, none then stands before a program found on it.
        for other in names(&home) {
            let old = home.join(&other).join(&offer.cmd);
            if is_version(&other)
                && old.is_file()
                && let Err(Stop::Failed(..)) = self.own_version(entry, &old, cancel)
            {
                clear(&home.join(other))?;
            }
        }
        let free = match self.room {
            Some(room) => room,
            None => free_space(&home).map_err(|error| Stop::disk(&error))?,
        };
        if free < needed(offer.sizes) {
            return Err(Stop::new(InstallErrorKind::NoSpace, free));
        }

        let part = Passing(home.join(format!("{}{PART}", entry.version)));
        let wanted = Wanted {
            url: &offer.release.archive,
            most: with_margin(offer.sizes.download),
            expected: offer.sizes.download,
        };
        let hash = download::fetch(&wanted, &part.0, self.rules, cancel, |done, total| {
            tell(InstallEvent::Downloading { done, total });
        })?;
        tell(InstallEvent::Checking);
        if !hash.eq_ignore_ascii_case(offer.hash) {
            return Err(Stop::new(InstallErrorKind::Damaged, "another SHA-256"));
        }

        let folder = Passing(home.join(format!("{}{UNPACKING}", entry.version)));
        fs::create_dir(&folder.0).map_err(|error| Stop::disk(&error))?;
        let most = with_margin(offer.sizes.unpacked());
        unpack::unpack(&part.0, offer.form, &folder.0, most, cancel)?;
        drop(part);
        self.own_version(entry, &folder.0.join(&offer.cmd), cancel)?;
        // Before the name says that it is there: a power cut after the rename must not leave
        // files that the disk never got.
        sync(&folder.0).map_err(|error| Stop::disk(&error))?;
        if cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        fs::rename(&folder.0, &installed).map_err(|error| Stop::disk(&error))?;
        sync_folder(&home).map_err(|error| Stop::disk(&error))?;

        // Only now that the new one stands.
        for other in names(&home) {
            if is_version(&other) && other != entry.version {
                remove(&home.join(other));
            }
        }
        Ok(program)
    }
}

/// What must be free: the download and what it unpacks to are there at once.
fn needed(sizes: Sizes) -> u64 {
    with_margin(sizes.download.saturating_add(sizes.unpacked()))
}

/// A file or folder that is removed when the installation is done with it, however it ends.
struct Passing(PathBuf);

impl Drop for Passing {
    fn drop(&mut self) {
        remove(&self.0);
    }
}

/// Has the disk take every file and folder under `folder`, and the folder. Links are not
/// followed: what they lead to is in the folder and is reached by its own name.
fn sync(folder: &Path) -> io::Result<()> {
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        if kind.is_dir() {
            sync(&entry.path())?;
        } else if kind.is_file() {
            File::open(entry.path())?.sync_all()?;
        }
    }
    sync_folder(folder)
}

/// Has the disk take the names in a folder.
fn sync_folder(folder: &Path) -> io::Result<()> {
    File::open(folder)?.sync_all()
}

/// Removes whatever stands at `path`: a file, a link (not what it leads to) or a folder.
fn clear(path: &Path) -> Result<(), Stop> {
    let removed = match fs::symlink_metadata(path) {
        Ok(found) if found.is_dir() => fs::remove_dir_all(path),
        Ok(_) => fs::remove_file(path),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(error) => Err(error),
    };
    removed.map_err(|error| Stop::disk(&error))
}

/// As [`clear`]; what cannot be removed is logged, and found again by the next one.
fn remove(path: &Path) {
    if let Err(stop) = clear(path) {
        tracing::warn!(?stop, "something of an installation stays");
    }
}

/// The names in a directory; none if it cannot be read.
fn names(directory: &Path) -> Vec<String> {
    fs::read_dir(directory)
        .map(|entries| {
            entries
                .filter_map(|entry| entry.ok()?.file_name().into_string().ok())
                .collect()
        })
        .unwrap_or_default()
}

fn remove_leftovers(home: &Path) {
    for name in names(home) {
        if name.ends_with(PART) || name.ends_with(UNPACKING) {
            remove(&home.join(name));
        }
    }
}

/// Takes the lock of an agent's folder, held as long as the file is.
fn lock(home: &Path) -> Result<File, Stop> {
    let file = File::options()
        .create(true)
        .append(true)
        .open(home.join(LOCK))
        .map_err(|error| Stop::disk(&error))?;
    // A child that another thread is just beginning holds what is open for a moment, so a
    // lock that has just been let go can seem held.
    for _ in 0..10 {
        match file.try_lock() {
            Ok(()) => return Ok(file),
            Err(TryLockError::WouldBlock) => thread::sleep(Duration::from_millis(10)),
            Err(TryLockError::Error(error)) => return Err(Stop::disk(&error)),
        }
    }
    Err(Stop::new(InstallErrorKind::Busy, "the lock is held"))
}

/// The bytes that the disk of `path` has free for this user.
fn free_space(path: &Path) -> io::Result<u64> {
    let disk = rustix::fs::statvfs(path)?;
    Ok(disk.f_bavail.saturating_mul(disk.f_frsize))
}
