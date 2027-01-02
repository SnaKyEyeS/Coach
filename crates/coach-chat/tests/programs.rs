//! That a test can start a program which it has just written, whatever the tests beside it do.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/programs.rs"]
mod programs;

use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;

/// Other threads begin children all the while, each of which takes long to become a program: it
/// looks for it in very many places first. The program is large, so that some are begun while it
/// is written. A test that wrote it itself would be told "Text file busy" within a few rounds.
#[test]
fn a_program_just_written_starts_while_others_begin_theirs() {
    let root = tempfile::tempdir().unwrap();
    let program = root.path().join("program");
    let text = format!("#!/bin/sh\nexit 0\n{}", "# nothing\n".repeat(400_000));
    let places = format!(
        "{}/bin:/usr/bin:/run/current-system/sw/bin",
        "/x:".repeat(30_000)
    );
    let is_over = AtomicBool::new(false);
    thread::scope(|scope| {
        for _ in 0..4 {
            scope.spawn(|| {
                while !is_over.load(Ordering::SeqCst) {
                    // Whether it is found does not matter.
                    if let Ok(mut child) = Command::new("true").env("PATH", &places).spawn() {
                        let _ = child.wait();
                    }
                }
            });
        }
        let started: Vec<_> = (0..20)
            .map(|_| {
                programs::write_program(&program, &text);
                Command::new(&program)
                    .status()
                    .map_err(|error| error.kind())
            })
            .collect();
        is_over.store(true, Ordering::SeqCst);
        for started in started {
            assert!(started.unwrap().success());
        }
    });
}
