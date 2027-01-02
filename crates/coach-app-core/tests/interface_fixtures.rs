//! The interface is drawn and tested from copies of the golden examples, and from data that
//! a script makes of them (`godot/ui/dev/refresh_fixtures.sh`). They are held here to what
//! they are made from.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::{Path, PathBuf};
use std::process::Command;

const AGAIN: &str = "make it again with `godot/ui/dev/refresh_fixtures.sh`";

fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn read(path: &Path) -> String {
    std::fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

#[test]
fn the_interface_s_golden_examples_are_the_core_s() {
    let fixtures = repository().join("godot/ui/dev/fixtures/golden");
    let mut names: Vec<_> = std::fs::read_dir(&fixtures)
        .unwrap()
        .map(|file| file.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert!(!names.is_empty());
    for name in names {
        // The coach's cards are the chat's.
        let package = match name.as_str() {
            "providers.json" => "coach-chat",
            _ => "coach-app-core",
        };
        let source = repository().join(format!("crates/{package}/tests/golden/{name}"));
        assert!(
            read(&fixtures.join(&name)) == read(&source),
            "{name} is not the core's: {AGAIN}"
        );
    }
}

#[test]
fn the_mock_up_data_is_as_its_script_makes_it() {
    let folder = tempfile::tempdir().unwrap();
    let made = folder.path().join("mockup.json");
    let ran = Command::new("python3")
        .arg("-I")
        .arg(repository().join("godot/ui/dev/make_fixtures.py"))
        .arg(&made)
        .output()
        .unwrap();
    assert!(
        ran.status.success(),
        "{}",
        String::from_utf8_lossy(&ran.stderr)
    );
    let kept = repository().join("godot/ui/dev/fixtures/mockup.json");
    assert!(
        read(&made) == read(&kept),
        "mockup.json is not what its script makes: {AGAIN}"
    );
}
