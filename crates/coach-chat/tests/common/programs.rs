//! Programs that a test writes and then starts.
//!
//! The system does not start a file that somebody has open for writing ("Text file busy"). The
//! tests of a file share one process, and a child that one of them has just begun holds
//! everything the process has open until it is a program of its own: on a busy computer that
//! can be long after the writer has closed its file. So no test writes a program itself. It has
//! another process write it, whose open files no child of this one can have.

// Each test file uses a part of it.
#![allow(dead_code)]

use std::io::Write as _;
use std::path::Path;
use std::process::{Command, Stdio};

/// Writes a program of this text, in place of one that may be there.
pub fn write_program(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    let mut writer = Command::new("/bin/sh")
        .args([
            "-c",
            "cat > \"$1.new\" && chmod 755 \"$1.new\" && mv -f \"$1.new\" \"$1\"",
            "sh",
        ])
        .arg(path)
        .stdin(Stdio::piped())
        .spawn()
        .unwrap();
    let mut input = writer.stdin.take().unwrap();
    input.write_all(text.as_bytes()).unwrap();
    drop(input);
    assert!(writer.wait().unwrap().success(), "{}", path.display());
}

/// Copies what is in a folder, programs among it, into another that is made for it.
pub fn copy_folder(from: &Path, to: &Path) {
    std::fs::create_dir_all(to).unwrap();
    let copied = Command::new("cp")
        .arg("-R")
        .arg(from.join("."))
        .arg(to)
        .status()
        .unwrap();
    assert!(copied.success(), "{}", to.display());
}
