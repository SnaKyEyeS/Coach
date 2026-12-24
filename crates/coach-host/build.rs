//! Gives the build a name: a digest of the sources of every crate the host is made of.
//! Git would only tell the commit, and most builds of a working tree lie between two.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use sha2::{Digest, Sha256};

/// What is not in the host.
const OTHERS: [&str; 2] = ["coach-app", "coach-cli"];

fn main() -> io::Result<()> {
    let crates = Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let lock = crates.join("../Cargo.lock");
    println!("cargo::rerun-if-changed={}", lock.display());
    let mut files = vec![lock];
    for entry in fs::read_dir(&crates)? {
        let entry = entry?;
        if !entry.file_type()?.is_dir() || OTHERS.iter().any(|name| entry.file_name() == *name) {
            continue;
        }
        for part in ["src", "Cargo.toml"] {
            let path = entry.path().join(part);
            if path.exists() {
                // Of a directory cargo looks at everything in it.
                println!("cargo::rerun-if-changed={}", path.display());
                collect(&path, &mut files)?;
            }
        }
    }
    files.sort();
    let mut digest = Sha256::new();
    for file in &files {
        let content = fs::read(file)?;
        // Where the tree is does not matter.
        let name = file.strip_prefix(&crates).unwrap_or(Path::new("lock"));
        for part in [name.as_os_str().as_encoded_bytes(), &content] {
            digest.update(part.len().to_le_bytes());
            digest.update(part);
        }
    }
    let name: String = digest.finalize()[..6]
        .iter()
        .map(|byte| format!("{byte:02x}"))
        .collect();
    println!("cargo::rustc-env=COACH_BUILD={name}");
    Ok(())
}

fn collect(path: &Path, files: &mut Vec<PathBuf>) -> io::Result<()> {
    if path.is_dir() {
        for entry in fs::read_dir(path)? {
            collect(&entry?.path(), files)?;
        }
    } else {
        files.push(path.to_owned());
    }
    Ok(())
}
