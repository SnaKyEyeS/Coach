//! The example files of `tests/golden/`: made again if that is asked for, and held to the types
//! always.

// Each test binary uses its own part of this.
#![allow(dead_code)]

#[path = "../settle/mod.rs"]
mod settle;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Debug;
use std::path::{Path, PathBuf};

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

/// The files with examples of rides that their test rides: their numbers are not held
/// ([`settle`]).
const RIDDEN: [&str; 3] = ["answers.json", "pages.json", "states.json"];

fn golden(name: &str) -> PathBuf {
    let path = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/golden");
    PathBuf::from(path).join(name)
}

/// Writes and reads a value; returns what was written.
pub fn round_trip<T: Serialize + DeserializeOwned + PartialEq + Debug>(value: &T) -> Value {
    let text = serde_json::to_string(value).unwrap();
    let read: T = serde_json::from_str(&text).unwrap_or_else(|error| {
        panic!("{error}: {}", &text[..text.len().min(2000)]);
    });
    assert_eq!(read, *value);
    serde_json::from_str(&text).unwrap()
}

/// The name of the variant in JSON.
pub fn name(value: &Value) -> String {
    match value {
        Value::String(name) => name.clone(),
        Value::Object(fields) => fields.keys().next().unwrap().clone(),
        other => panic!("{other}"),
    }
}

/// Long lists say nothing more than their beginning.
pub fn shorten(value: &mut Value) {
    const MOST: usize = 3;
    match value {
        Value::Array(items) => {
            items.truncate(MOST);
            items.iter_mut().for_each(shorten);
        }
        Value::Object(fields) => fields.values_mut().for_each(shorten),
        _ => {}
    }
}

/// Holds the example files to what the core tells now, or with `COACH_WRITE_GOLDEN=1` makes
/// them again. `test` is the test file of the caller, which the failure names.
///
/// What is held against a file is what would be written, which takes from the file what
/// differs from run to run ([`settle`]): of the [`RIDDEN`] ones, the numbers too.
pub fn golden_files(test: &str, files: &[(&str, &BTreeMap<String, Value>)], directories: &[&Path]) {
    let read = |file: &str| {
        let text = std::fs::read_to_string(golden(file)).unwrap_or_else(|_| "{}".to_owned());
        serde_json::from_str::<BTreeMap<String, Value>>(&text).unwrap()
    };
    let (names, mut examples): (Vec<&str>, Vec<_>) = files
        .iter()
        .map(|&(file, examples)| (file, (read(file), examples.clone())))
        .unzip();
    let is_ridden: Vec<bool> = names.iter().map(|name| RIDDEN.contains(name)).collect();
    settle::settle(&mut examples, &is_ridden, directories);
    for (file, (_, mut examples)) in names.into_iter().zip(examples) {
        // Which crates are built decides whether a value keeps the order it was made in.
        examples.values_mut().for_each(Value::sort_all_objects);
        let text = serde_json::to_string_pretty(&examples).unwrap() + "\n";
        if std::env::var_os("COACH_WRITE_GOLDEN").is_some() {
            std::fs::write(golden(file), &text).unwrap();
        }
        let kept = std::fs::read_to_string(golden(file)).unwrap_or_default();
        if kept != text {
            let mut lines = kept.lines().zip(text.lines()).enumerate();
            let first = lines.find(|(_, (kept, now))| kept != now);
            let first = first.map_or_else(
                || "one is longer".to_owned(),
                |(at, (kept, now))| format!("line {}: kept `{kept}`, now `{now}`", at + 1),
            );
            panic!(
                "{file}: what the core tells has changed ({first}). Make it again with \
                 `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test {test}` and look \
                 at the difference"
            );
        }
    }
}

/// Holds an example file to the types: it reads as `T`, which writes the same.
pub fn check_golden<T: Serialize + DeserializeOwned>(
    file: &str,
    examples: &BTreeMap<String, Value>,
) {
    let text = std::fs::read_to_string(golden(file)).unwrap();
    let kept: BTreeMap<String, Value> = serde_json::from_str(&text).unwrap();
    let names = |examples: &BTreeMap<String, Value>| -> BTreeSet<String> {
        examples.keys().cloned().collect()
    };
    assert_eq!(names(&kept), names(examples), "{file}: make it again");
    for (name, example) in &kept {
        let read: T = serde_json::from_value(example.clone())
            .unwrap_or_else(|error| panic!("{file}, {name}: {error}"));
        // Through text: that is how short numbers stay short.
        let written = serde_json::to_string(&read).unwrap();
        assert_eq!(
            serde_json::from_str::<Value>(&written).unwrap(),
            *example,
            "{file}, {name}: the type has changed, make it again"
        );
    }
}
