//! What the recorded scenes of the interface (`godot/ui/dev/fixtures/recorded`) have to keep
//! of what the host said, however they are thinned out: see `record.rs`, which makes them.

#![allow(clippy::unwrap_used, clippy::panic)]

use std::path::Path;

use serde_json::Value;

/// The core tells what a ride shows for its step or its pause (`ride_setup`, `ride_curve`)
/// together with the live figures of the same moment, and the live figures last: who sees them
/// finds the others. A recording that has the one without the other shows a state that no
/// interface was ever told: "Carry on" on a ride that is not paused.
#[test]
#[ignore = "fails: the recorder takes the live state out of a moment that has more than it"]
fn a_change_of_step_or_pause_has_the_live_state_of_its_moment() {
    let recorded =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../godot/ui/dev/fixtures/recorded");
    let mut torn = Vec::new();
    let mut looked_at = 0;
    for file in std::fs::read_dir(recorded).unwrap() {
        let path = file.unwrap().path();
        let scene = path.file_stem().unwrap().to_string_lossy().into_owned();
        for line in std::fs::read_to_string(&path).unwrap().lines() {
            let line: Value = serde_json::from_str(line).unwrap();
            let states = line["line"]["states"].as_array();
            let of = |area: &str| {
                let mut states = states.into_iter().flatten();
                states.find_map(|state| state["state"].get(area))
            };
            let is_told = |area| of(area).is_some_and(|state| state["ride"].is_object());
            if is_told("ride_setup") || is_told("ride_curve") {
                looked_at += 1;
                if of("live_ride").is_none() {
                    torn.push(format!("{scene} at {} ms", line["at_ms"]));
                }
            }
        }
    }
    assert!(looked_at > 0, "no recording has a ride");
    torn.sort();
    assert!(torn.is_empty(), "without the live state: {torn:?}");
}
