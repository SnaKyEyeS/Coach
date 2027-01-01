//! Unpacks an archive into an empty folder, and lets nothing of it reach outside.
//!
//! Files, directories and hard links are made as they come; symbolic links only after all of
//! them. So nothing is ever written through a link, and a hard link is to a file of the
//! archive. A symbolic link is relative, goes up only at its start and no higher than the folder,
//! and so never names the folder itself, which is renamed afterwards; followed to its end it
//! must be something in the folder. A name that is taken cannot be made again.

use std::collections::{BTreeSet, HashMap};
use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::os::unix::fs::{OpenOptionsExt, symlink};
use std::path::{Component, Path, PathBuf};

use flate2::read::MultiGzDecoder;
use tokio_util::sync::CancellationToken;

use super::failure::{InstallErrorKind, Stop};

/// No agent comes in more pieces than this.
const MOST_ENTRIES: usize = 20_000;
/// What a tar may hold beside its files' bytes.
const BESIDE: u64 = 16 * 1024 * 1024;

/// The forms an archive comes in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Form {
    TarGz,
    Zip,
}

impl Form {
    pub(super) fn of(address: &str) -> Option<Self> {
        if address.ends_with(".tar.gz") || address.ends_with(".tgz") {
            Some(Self::TarGz)
        } else if address.ends_with(".zip") {
            Some(Self::Zip)
        } else {
            None
        }
    }
}

fn refused(seen: &str) -> Stop {
    Stop::new(InstallErrorKind::Unsafe, seen)
}

/// The archive cannot be read.
fn broken(error: impl std::fmt::Display) -> Stop {
    Stop::new(InstallErrorKind::Unsafe, error)
}

/// What could not be made: the archive's doing if it asks for two things in one place.
fn not_made(error: &io::Error) -> Stop {
    use io::ErrorKind::{AlreadyExists, InvalidFilename, InvalidInput, NotADirectory};
    match error.kind() {
        // `InvalidInput`: a name with a NUL in it.
        AlreadyExists | NotADirectory | InvalidFilename | InvalidInput => broken(error),
        _ => Stop::disk(error),
    }
}

/// A name of the archive as a path in its folder. None if it leads out of it.
pub(super) fn inside(name: &Path) -> Option<PathBuf> {
    let mut path = PathBuf::new();
    for component in name.components() {
        match component {
            Component::Normal(part) => path.push(part),
            Component::CurDir => {}
            _ => return None,
        }
    }
    Some(path)
}

/// Whether a symbolic link at `path` that says `to` is relative, and goes up only at its
/// start and no higher than the folder.
fn stays_inside(path: &Path, to: &Path) -> bool {
    let mut above = path.components().count().saturating_sub(1);
    let mut down = false;
    to.components().all(|component| match component {
        Component::Normal(_) => {
            down = true;
            true
        }
        Component::CurDir => true,
        Component::ParentDir if !down && above > 0 => {
            above -= 1;
            true
        }
        _ => false,
    })
}

/// The folder being filled.
struct Folder<'a> {
    root: &'a Path,
    /// What may still be written, in bytes.
    room: u64,
    cancel: &'a CancellationToken,
    /// Each path taken, and whether by a directory.
    taken: HashMap<PathBuf, bool>,
    /// The symbolic links, to be made at the end.
    links: Vec<(PathBuf, PathBuf)>,
}

impl<'a> Folder<'a> {
    /// Takes the path of an entry. None for the folder itself, which is there.
    fn take(&mut self, name: &Path, directory: bool) -> Result<Option<PathBuf>, Stop> {
        if self.cancel.is_cancelled() {
            return Err(Stop::Cancelled);
        }
        let path = inside(name).ok_or_else(|| refused("a path out of the folder"))?;
        if path.as_os_str().is_empty() {
            return match directory {
                true => Ok(None),
                false => Err(refused("a file without a name")),
            };
        }
        self.taken.insert(path.clone(), directory);
        if self.taken.len() > MOST_ENTRIES {
            return Err(refused("too many entries"));
        }
        Ok(Some(path))
    }

    /// The place of a path, with its directories made.
    fn place(&self, path: &Path) -> Result<PathBuf, Stop> {
        let place = self.root.join(path);
        if let Some(parent) = place.parent() {
            fs::create_dir_all(parent).map_err(|error| not_made(&error))?;
        }
        Ok(place)
    }

    fn directory(&mut self, name: &Path) -> Result<(), Stop> {
        if let Some(path) = self.take(name, true)? {
            fs::create_dir_all(self.root.join(path)).map_err(|error| not_made(&error))?;
        }
        Ok(())
    }

    fn file(&mut self, name: &Path, runs: bool, from: &mut impl Read) -> Result<(), Stop> {
        let Some(path) = self.take(name, false)? else {
            return Ok(());
        };
        let mut out: File = OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(if runs { 0o755 } else { 0o644 })
            .open(self.place(&path)?)
            .map_err(|error| not_made(&error))?;
        let mut buffer = vec![0; 64 * 1024];
        loop {
            if self.cancel.is_cancelled() {
                return Err(Stop::Cancelled);
            }
            let read = from.read(&mut buffer).map_err(broken)?;
            if read == 0 {
                return Ok(());
            }
            self.room = self
                .room
                .checked_sub(read as u64)
                .ok_or_else(|| refused("more than it may hold"))?;
            out.write_all(&buffer[..read])
                .map_err(|error| Stop::disk(&error))?;
        }
    }

    fn hard_link(&mut self, name: &Path, to: &Path) -> Result<(), Stop> {
        let to = inside(to).ok_or_else(|| refused("a hard link out of the folder"))?;
        let is_a_link = self.links.iter().any(|(link, _)| *link == to);
        if self.taken.get(&to) != Some(&false) || is_a_link {
            return Err(refused("a hard link to no file of the archive"));
        }
        if let Some(path) = self.take(name, false)? {
            fs::hard_link(self.root.join(to), self.place(&path)?)
                .map_err(|error| not_made(&error))?;
        }
        Ok(())
    }

    fn symbolic_link(&mut self, name: &Path, to: PathBuf) -> Result<(), Stop> {
        if let Some(path) = self.take(name, false)? {
            if to.as_os_str().is_empty() || !stays_inside(&path, &to) {
                return Err(refused("a link that may lead out of the folder"));
            }
            self.links.push((path, to));
        }
        Ok(())
    }

    /// Makes the symbolic links and looks where each leads.
    fn finish(self) -> Result<(), Stop> {
        let links: BTreeSet<&Path> = self.links.iter().map(|(path, _)| path.as_path()).collect();
        let under_a_link = |path: &PathBuf| path.ancestors().skip(1).any(|up| links.contains(up));
        if self.taken.keys().any(under_a_link) {
            return Err(refused("something inside a link"));
        }
        for (path, to) in &self.links {
            symlink(to, self.place(path)?).map_err(|error| not_made(&error))?;
        }
        let root = self
            .root
            .canonicalize()
            .map_err(|error| Stop::disk(&error))?;
        for (path, _) in &self.links {
            let end = self.root.join(path).canonicalize();
            if !end.is_ok_and(|end| end.starts_with(&root)) {
                return Err(refused("a link that does not end in the folder"));
            }
        }
        Ok(())
    }
}

/// Unpacks `archive` into `root`, which is empty; at most `most` bytes of files.
pub(super) fn unpack(
    archive: &Path,
    form: Form,
    root: &Path,
    most: u64,
    cancel: &CancellationToken,
) -> Result<(), Stop> {
    let file = File::open(archive).map_err(|error| Stop::disk(&error))?;
    let mut folder = Folder {
        root,
        room: most,
        cancel,
        taken: HashMap::new(),
        links: Vec::new(),
    };
    match form {
        Form::TarGz => tar(file, &mut folder)?,
        Form::Zip => zip(file, &mut folder)?,
    }
    folder.finish()
}

fn tar(file: File, folder: &mut Folder<'_>) -> Result<(), Stop> {
    let most = folder.room.saturating_add(BESIDE);
    let mut archive = tar::Archive::new(MultiGzDecoder::new(file).take(most));
    for entry in archive.entries().map_err(broken)? {
        let mut entry = entry.map_err(broken)?;
        let kind = entry.header().entry_type();
        let name = entry.path().map_err(broken)?.into_owned();
        let link = || -> Result<PathBuf, Stop> {
            let to = entry.link_name().map_err(broken)?;
            to.map(std::borrow::Cow::into_owned)
                .ok_or_else(|| refused("a link to nothing"))
        };
        if kind.is_dir() {
            folder.directory(&name)?;
        } else if kind.is_file() {
            let runs = entry.header().mode().map_err(broken)? & 0o111 != 0;
            folder.file(&name, runs, &mut entry)?;
        } else if kind.is_symlink() {
            let to = link()?;
            folder.symbolic_link(&name, to)?;
        } else if kind.is_hard_link() {
            let to = link()?;
            folder.hard_link(&name, &to)?;
        } else if !kind.is_pax_global_extensions() {
            return Err(refused("an entry that is no file, directory or link"));
        }
    }
    Ok(())
}

/// How many entries the directory at the end of a zip says it has. The reader keeps one entry
/// of a name, so this is how a name that stands twice is seen.
fn entries_of_zip(mut file: &File) -> Result<usize, Stop> {
    // The record that ends a zip: 22 bytes and a comment of at most 65,535.
    let length = file.metadata().map_err(|error| Stop::disk(&error))?.len();
    let start = length.saturating_sub(22 + 0xFFFF);
    file.seek(SeekFrom::Start(start))
        .map_err(|error| Stop::disk(&error))?;
    let mut end = Vec::new();
    file.read_to_end(&mut end)
        .map_err(|error| Stop::disk(&error))?;
    let at = (0..end.len().saturating_sub(21))
        .rev()
        .find(|&at| end[at..].starts_with(b"PK\x05\x06"))
        .ok_or_else(|| refused("no end of a zip"))?;
    Ok(usize::from(u16::from_le_bytes([
        end[at + 10],
        end[at + 11],
    ])))
}

fn zip(file: File, folder: &mut Folder<'_>) -> Result<(), Stop> {
    let count = entries_of_zip(&file)?;
    let mut archive = zip::ZipArchive::new(file).map_err(broken)?;
    if archive.len() != count {
        return Err(refused("one name twice"));
    }
    for index in 0..archive.len() {
        let mut entry = archive.by_index(index).map_err(broken)?;
        // A tar cut short of what it says fails by itself; a zip is read to its end whatever
        // its directory claims.
        if entry.size() > folder.room {
            return Err(refused("it declares more than it may hold"));
        }
        let name = PathBuf::from(entry.name().map_err(broken)?.into_owned());
        let mode = entry.unix_mode().unwrap_or(0);
        match mode & 0o170_000 {
            0o120_000 => {
                let mut to = String::new();
                (&mut entry)
                    .take(4096)
                    .read_to_string(&mut to)
                    .map_err(broken)?;
                folder.symbolic_link(&name, PathBuf::from(to))?;
            }
            0o040_000 => folder.directory(&name)?,
            0 | 0o100_000 if entry.is_dir() => folder.directory(&name)?,
            0 | 0o100_000 => folder.file(&name, mode & 0o111 != 0, &mut entry)?,
            _ => return Err(refused("an entry that is no file, directory or link")),
        }
    }
    Ok(())
}
