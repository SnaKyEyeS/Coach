//! Files with secrets in them, beside the database: readable by this user alone from the
//! first byte on, and replaced whole or not at all.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::os::unix::fs::{OpenOptionsExt as _, PermissionsExt as _};
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;

/// Where the next content of a file is written before it takes its place.
pub(crate) fn next_path(path: &Path) -> PathBuf {
    path.with_extension("tmp")
}

/// Replaces the file. When this returns, the new content is on the disk; when it fails or
/// the program stops in it, the old content is still there.
pub(crate) fn write(path: &Path, value: &impl Serialize) -> io::Result<()> {
    let next = next_path(path);
    // One left by a crash may have other permissions.
    remove(&next)?;
    let mut file = fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .mode(0o600)
        .open(&next)?;
    file.write_all(&serde_json::to_vec(value)?)?;
    file.sync_all()?;
    promote(path)
}

/// Puts the next content, which is whole, in the file's place.
pub(crate) fn promote(path: &Path) -> io::Result<()> {
    fs::rename(next_path(path), path)?;
    // The new name is on the disk only with its folder.
    match path.parent() {
        Some(folder) => File::open(folder)?.sync_all(),
        None => Ok(()),
    }
}

/// What is in the file; none if there is no file. Permissions that let others read it are
/// taken away.
pub(crate) fn read<T: DeserializeOwned>(path: &Path) -> io::Result<Option<T>> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(error),
    };
    if fs::metadata(path)?.permissions().mode() & 0o077 != 0 {
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    // What is wrong with it is not repeated: it may be a secret.
    let unreadable = |_| io::Error::new(io::ErrorKind::InvalidData, "it is damaged");
    serde_json::from_slice(&bytes).map(Some).map_err(unreadable)
}

/// Removes a file; one that is not there is removed.
pub(crate) fn remove(path: &Path) -> io::Result<()> {
    match fs::remove_file(path) {
        Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}
