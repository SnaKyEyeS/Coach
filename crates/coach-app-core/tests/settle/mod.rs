//! Examples that are made again change only where something has changed.
//!
//! Identifiers are random, the data is in another temporary directory each time, and the store
//! works on threads of its own while the simulated clock goes on. So what is written, and held
//! against what is there, has the identifiers and the directory of before, and the count of
//! [`OF_THE_RUN`].
//!
//! Beyond that, a file is one of two kinds. Where nothing was ridden, everything is as the
//! core tells it now. Where a ride was ridden on the simulated clock, it is not the same to
//! the last digit each time (seen on 2027-01-02: a ride of 11 min 40 s or 41 s, and with it
//! its figures, and the size of the data on disk), so an example that differs in nothing but
//! numbers stays as it was. What that hides: a number of a ride that is worked out in another
//! way. The tests of the areas are there for that, not the examples.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

/// The examples of a file, by name.
pub type Examples = BTreeMap<String, Value>;

/// Where a rider's data would be.
const HOME: &str = "/home/rider/coach";
/// Characters of a UUID.
const LENGTH: usize = 36;

fn is_id(text: &[u8]) -> bool {
    text.len() == LENGTH
        && text.iter().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => *byte == b'-',
            _ => byte.is_ascii_hexdigit(),
        })
}

/// The identifiers in a text, with where they begin.
fn ids(text: &str) -> Vec<(usize, &str)> {
    let mut found = Vec::new();
    let mut at = 0;
    while at + LENGTH <= text.len() {
        if is_id(&text.as_bytes()[at..at + LENGTH]) {
            found.push((at, &text[at..at + LENGTH]));
            at += LENGTH;
        } else {
            at += 1;
        }
    }
    found
}

fn each_text(value: &mut Value, change: &mut impl FnMut(&mut String)) {
    match value {
        Value::String(text) => change(text),
        Value::Array(items) => items.iter_mut().for_each(|item| each_text(item, change)),
        Value::Object(fields) => {
            let fields = fields.values_mut();
            fields.for_each(|field| each_text(field, change));
        }
        _ => {}
    }
}

/// The identifiers of now with those that were in the same place before.
#[derive(Default)]
struct Known {
    before: BTreeMap<String, String>,
    taken: BTreeSet<String>,
}

impl Known {
    fn align(&mut self, before: &Value, now: &Value) {
        match (before, now) {
            (Value::String(before), Value::String(now)) => {
                for ((_, before), (_, now)) in ids(before).into_iter().zip(ids(now)) {
                    if !self.before.contains_key(now) && self.taken.insert(before.to_owned()) {
                        self.before.insert(now.to_owned(), before.to_owned());
                    }
                }
            }
            (Value::Array(before), Value::Array(now)) => {
                let pairs = before.iter().zip(now);
                pairs.for_each(|(before, now)| self.align(before, now));
            }
            (Value::Object(before), Value::Object(now)) => {
                for (name, now) in now {
                    if let Some(before) = before.get(name) {
                        self.align(before, now);
                    }
                }
            }
            _ => {}
        }
    }

    /// The identifier to write; one that is new gets the next free number.
    fn settled(&mut self, now: &str) -> String {
        if let Some(before) = self.before.get(now) {
            return before.clone();
        }
        let numbered = |number| format!("01a29e96-9b40-7000-8000-{number:012}");
        let is_free = |id: &String| !self.taken.contains(id);
        let id = (1..).map(numbered).find(is_free).expect("numbers run out");
        self.taken.insert(id.clone());
        self.before.insert(now.to_owned(), id.clone());
        id
    }
}

/// How often an area had been told by a given moment. The store works on threads of its own
/// while the simulated clock goes on, so the same code tells another count from one run to the
/// next.
const OF_THE_RUN: &str = "revision";

/// A fraction may differ by so much of itself and be the same: the maths libraries of two
/// systems differ in the last places.
const LAST_PLACES: f64 = 1e-6;

/// Gives what is of the run the value it had before.
fn keep_of_the_run(before: &Value, now: &mut Value) {
    match (before, now) {
        (Value::Number(before), Value::Number(now)) if before.is_f64() && now.is_f64() => {
            if let (Some(was), Some(is)) = (before.as_f64(), now.as_f64())
                && (was - is).abs() <= LAST_PLACES * was.abs()
            {
                *now = before.clone();
            }
        }
        (Value::Array(before), Value::Array(now)) => {
            let pairs = before.iter().zip(now);
            pairs.for_each(|(before, now)| keep_of_the_run(before, now));
        }
        (Value::Object(before), Value::Object(now)) => {
            for (name, now) in now {
                let Some(before) = before.get(name) else {
                    continue;
                };
                if name == OF_THE_RUN && before.is_number() && now.is_number() {
                    *now = before.clone();
                } else {
                    keep_of_the_run(before, now);
                }
            }
        }
        _ => {}
    }
}

/// What is left of a value without its numbers, also those in its texts.
fn skeleton(value: &Value) -> Value {
    match value {
        Value::Number(_) => Value::from(0),
        Value::String(text) => {
            let mut bare = String::new();
            for letter in text.chars() {
                if !letter.is_ascii_digit() {
                    bare.push(letter);
                } else if !bare.ends_with('0') {
                    bare.push('0');
                }
            }
            Value::from(bare)
        }
        Value::Array(items) => items.iter().map(skeleton).collect(),
        Value::Object(fields) => {
            let fields = fields.iter();
            fields
                .map(|(name, field)| (name.clone(), skeleton(field)))
                .collect()
        }
        other => other.clone(),
    }
}

/// Settles the examples of now, `(before, now)` for each file, whose data was in one of
/// these directories.
/// `is_ridden` says of each file whether it holds what was ridden.
pub fn settle(files: &mut [(Examples, Examples)], is_ridden: &[bool], directories: &[&Path]) {
    let mut known = Known::default();
    for (_, now) in &mut *files {
        for example in now.values_mut() {
            each_text(example, &mut |text| {
                for directory in directories {
                    *text = text.replace(&directory.display().to_string(), HOME);
                }
            });
        }
    }
    for (before, now) in &*files {
        for (name, now) in now {
            if let Some(before) = before.get(name) {
                known.align(before, now);
            }
        }
    }
    // What is taken anywhere is not given to something new.
    for (before, _) in &mut *files {
        for example in before.values_mut() {
            each_text(example, &mut |text| {
                let ids = ids(text).into_iter().map(|(_, id)| id.to_owned());
                known.taken.extend(ids);
            });
        }
    }
    for ((before, now), &is_ridden) in files.iter_mut().zip(is_ridden) {
        for (name, example) in now {
            each_text(example, &mut |text| {
                let found: Vec<_> = ids(text)
                    .iter()
                    .map(|(at, id)| (*at, (*id).to_owned()))
                    .collect();
                for (at, id) in found {
                    text.replace_range(at..at + LENGTH, &known.settled(&id));
                }
            });
            let Some(before) = before.get(name) else {
                continue;
            };
            if is_ridden && skeleton(before) == skeleton(example) {
                *example = before.clone();
            } else {
                keep_of_the_run(before, example);
            }
        }
    }
}

#[test]
fn only_what_is_of_the_run_is_taken_from_before() {
    let examples = |value: Value| Examples::from([("a".to_owned(), value)]);
    let id = |last: u8| format!("01a29e96-9b40-7415-81bb-7c6b065e94{last:02}");
    let before = serde_json::json!({
        "id": id(1), "path": format!("{HOME}/data"), "watts": 152, "speed": 8.25,
        "time": "0:17", "list": [{"revision": 4}]
    });
    let now = |watts: u32, speed: f64, time: &str| {
        serde_json::json!({
            "id": id(2), "path": "/tmp/x1/data", "watts": watts, "speed": speed,
            "time": time, "list": [{"revision": 7}]
        })
    };
    let settled = |is_ridden: bool, now: Value| {
        let mut files = [(examples(before.clone()), examples(now))];
        settle(&mut files, &[is_ridden], &[Path::new("/tmp/x1")]);
        files[0].1["a"].clone()
    };
    for is_ridden in [false, true] {
        assert_eq!(
            settled(is_ridden, now(152, 8.250_000_000_1, "0:17")),
            before
        );
    }
    // Where nothing was ridden, a number that has changed is seen, whole, fraction or in words.
    assert_eq!(settled(false, now(149, 8.25, "0:17"))["watts"], 149);
    assert_eq!(settled(false, now(152, 8.26, "0:17"))["speed"], 8.26);
    assert_eq!(settled(false, now(152, 8.25, "0:18"))["time"], "0:18");
    // Of a ride, only what is more than numbers: and then all is as it is now.
    assert_eq!(settled(true, now(149, 8.26, "0:18")), before);
    assert_eq!(settled(true, now(149, 8.25, "done"))["watts"], 149);
}
