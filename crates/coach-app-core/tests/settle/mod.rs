//! Examples that are made again change only where something has changed.
//!
//! A ride on simulated devices is not the same to the last digit each time: the store works
//! on threads of its own, and the simulated clock goes on meanwhile. Identifiers are random,
//! and the data is in another temporary directory. So what is written is held against what
//! is there: identifiers and the directory are those from before, and an example that
//! differs in nothing but its numbers stays as it was.
//!
//! What this hides: a number that is worked out in another way. The tests of the areas are
//! there for that, not the examples. To have all numbers anew, delete the files first.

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
pub fn settle(files: &mut [(Examples, Examples)], directories: &[&Path]) {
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
    for (before, now) in files {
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
            if let Some(before) = before.remove(name)
                && skeleton(&before) == skeleton(example)
            {
                *example = before;
            }
        }
    }
}

#[test]
fn an_example_changes_where_something_has_changed() {
    let examples = |value: Value| Examples::from([("a".to_owned(), value)]);
    let id = |last: u8| format!("01a29e96-9b40-7415-81bb-7c6b065e94{last:02}");
    let before = serde_json::json!({
        "id": id(1), "time": "0:17", "path": format!("{HOME}/data"), "watts": 152.5
    });
    let now = |word: &str| {
        serde_json::json!({
            "id": id(2), "time": "0:18", "path": "/tmp/x1/data", "watts": 149.0,
            "word": word, "other": format!("ride {}", id(3))
        })
    };
    let settled = |before: &Value, now: Value| {
        let mut files = [(examples(before.clone()), examples(now))];
        settle(&mut files, &[Path::new("/tmp/x1")]);
        files[0].1["a"].clone()
    };
    // Something is new: the rest is as it is now, under the names from before.
    let first = settled(&before, now("one"));
    assert_eq!(first["id"], id(1).as_str());
    assert_eq!(first["path"], format!("{HOME}/data").as_str());
    assert_eq!(first["watts"], 149.0);
    let other = "ride 01a29e96-9b40-7000-8000-000000000001";
    assert_eq!(first["other"], other);
    // Only numbers are others: nothing changes. A word is another.
    let mut again = now("one");
    again["watts"] = 1.0.into();
    assert_eq!(settled(&first, again), first);
    assert_eq!(settled(&first, now("two"))["word"], "two");
}
