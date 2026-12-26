//! Tells the build what git calls it, where there is git: a trial's log says which program
//! made it.

use std::path::Path;
use std::process::Command;

/// What git answers, if it does.
fn git(args: &[&str]) -> Option<String> {
    let output = Command::new("git").args(args).output().ok()?;
    let said = String::from_utf8(output.stdout).ok()?;
    output.status.success().then(|| said.trim().to_owned())
}

fn main() {
    // Anew at each commit or checkout, and when this crate changes. A change that is not
    // committed, in another crate, may leave "-dirty" out.
    println!("cargo::rerun-if-changed=src");
    if let Some(head) = git(&["rev-parse", "--git-path", "logs/HEAD"])
        && Path::new(&head).exists()
    {
        println!("cargo::rerun-if-changed={head}");
    }
    if let Some(name) = git(&["describe", "--always", "--dirty"]) {
        println!("cargo::rustc-env=COACH_GIT_DESCRIBE={name}");
    }
}
