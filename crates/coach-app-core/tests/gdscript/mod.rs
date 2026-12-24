//! Writes the layer through which the interface reads the states: a class for each
//! object, with a typed property for each field. GDScript then refuses a script that
//! names a field which is not there, instead of drawing a dash.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;
use std::path::Path;

use crate::shape::{Kind, Shape, Variant};

const HEAD: &str = "\
class_name CoreTypes
## What the core's states are made of, typed. Written by the core's own test, never by
## hand: `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test reading`.
##
## `CoreTypes.devices(core).remembered[0].name` instead of
## `core.object(\"devices\").get(\"remembered\")[0].name`: a field that does not exist is an
## error when the script is read, with or without a test that draws it (see below).
##
## - A state is made of objects over the dictionary that came; nothing is copied. A list
##   is made anew each time it is asked for: keep it in a variable.
## - What may be null is a `Variant`, or an object that may be null. Everything else has
##   its type. Whole numbers are ints, whatever JSON made of them.
## - An enumeration is a word. The words are in the class of its name:
##   `CoreTypes.Connection.LOST`.
## - The project setting `debug/gdscript/warnings/unsafe_property_access=2` makes a field
##   that does not exist an error. Without it that is only found when the line is run.
## - \"Old\" is what goes in the next version of the protocol, with what to read instead.


## What every object is made over.
class Read:
	extends RefCounted
	## As it came.
	var raw: Dictionary

	func _init(from: Dictionary) -> void:
		raw = from
";

/// The first paragraph of the documentation of each type and field, from the sources.
pub struct Docs(BTreeMap<String, String>);

impl Docs {
    /// Reads every Rust file below these directories.
    pub fn of(directories: &[&Path]) -> Self {
        let mut docs = Self(BTreeMap::new());
        for directory in directories {
            docs.read_all(directory);
        }
        docs
    }

    fn read_all(&mut self, directory: &Path) {
        let mut paths: Vec<_> = std::fs::read_dir(directory)
            .unwrap()
            .map(|entry| entry.unwrap().path())
            .collect();
        paths.sort();
        for path in paths {
            if path.is_dir() {
                self.read_all(&path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                self.read(&std::fs::read_to_string(path).unwrap());
            }
        }
    }

    fn read(&mut self, source: &str) {
        let (mut owner, mut doc, mut is_first) = (String::new(), String::new(), true);
        for line in source.lines() {
            let text = line.trim();
            if let Some(said) = text.strip_prefix("///") {
                let said = said.trim();
                is_first &= !said.is_empty();
                if is_first {
                    doc.push_str(if doc.is_empty() { "" } else { " " });
                    doc.push_str(said);
                }
                continue;
            }
            if text.starts_with("#[") {
                continue;
            }
            let word = |text: &str| -> String {
                let is_part = |c: &char| c.is_alphanumeric() || *c == '_';
                text.chars().take_while(is_part).collect()
            };
            let of_type = text
                .strip_prefix("pub struct ")
                .or_else(|| text.strip_prefix("pub enum "));
            let name = if let Some(rest) = of_type {
                owner = word(rest);
                owner.clone()
            } else if let Some(rest) = text.strip_prefix("pub ") {
                format!("{owner}.{}", word(rest))
            } else {
                format!("{owner}.{}", snake(&word(text)))
            };
            if !doc.is_empty() {
                // The first of a name: later ones are of private or test types.
                self.0.entry(name).or_insert_with(|| plain(&doc));
            }
            (doc, is_first) = (String::new(), true);
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.get(name).map(String::as_str)
    }
}

/// `StopSearch` as serde writes it: `stop_search`.
fn snake(name: &str) -> String {
    let mut out = String::new();
    for (index, letter) in name.char_indices() {
        if letter.is_uppercase() && index > 0 {
            out.push('_');
        }
        out.extend(letter.to_lowercase());
    }
    out
}

/// Without the links of rustdoc: "[`App::undo`]" is "`App::undo`".
fn plain(doc: &str) -> String {
    let mut out = String::new();
    let mut rest = doc;
    while let Some(at) = rest.find("[`") {
        out.push_str(&rest[..at]);
        let Some(end) = rest[at..].find("`]") else {
            break;
        };
        out.push_str(&rest[at + 1..=at + end]);
        rest = &rest[at + end + 2..];
        if rest.starts_with('(') {
            rest = rest.split_once(')').map_or("", |(_, after)| after);
        }
    }
    out.push_str(rest);
    out
}

/// Comment lines of at most a hundred characters.
fn comment(out: &mut String, indent: &str, text: &str) {
    const WIDTH: usize = 92;
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.chars().count() + word.chars().count() > WIDTH {
            writeln!(out, "{indent}## {line}").unwrap();
            line.clear();
        }
        line.push_str(if line.is_empty() { "" } else { " " });
        line.push_str(word);
    }
    if !line.is_empty() {
        writeln!(out, "{indent}## {line}").unwrap();
    }
}

/// Everything that has a name, once.
#[derive(Default)]
struct Named<'a> {
    objects: BTreeMap<&'a str, &'a [(&'static str, Shape)]>,
    choices: BTreeMap<&'a str, &'a [Variant]>,
}

impl<'a> Named<'a> {
    fn gather(&mut self, shape: &'a Shape) {
        match &shape.kind {
            Kind::Object { name, fields } => {
                let known = self.objects.insert(name, fields);
                assert!(
                    known.is_none_or(|known| known == &fields[..]),
                    "two types are called {name}: rename one with serde"
                );
                fields.iter().for_each(|(_, field)| self.gather(field));
            }
            Kind::Choice { name, variants } if is_word(variants) => {
                let known = self.choices.insert(name, variants);
                assert!(
                    known.is_none_or(|known| known == &variants[..]),
                    "two enumerations are called {name}: rename one with serde"
                );
            }
            // Its content is what the interface finds in the dictionary, as before.
            Kind::Choice { name, variants } => {
                let contents = variants.iter().filter_map(|v| v.content.as_ref());
                contents.for_each(|content| match &content.kind {
                    // One without a name of its own.
                    Kind::Object { name: own, .. } if own == name => {}
                    Kind::Object { .. } => self.gather(content),
                    _ => {}
                });
            }
            Kind::List(item) | Kind::Map(item) => self.gather(item),
            Kind::Tuple(items) => items.iter().for_each(|item| self.gather(item)),
            _ => {}
        }
    }
}

fn is_word(variants: &[Variant]) -> bool {
    variants.iter().all(|variant| variant.content.is_none())
}

/// The type of a property, and the lines that read it from `raw["name"]`.
fn property(field: &str, shape: &Shape, is_left_out: bool) -> (String, Vec<String>) {
    if is_left_out {
        return (
            "Variant".to_owned(),
            vec![format!("return raw.get(\"{field}\")")],
        );
    }
    let raw = format!("raw[\"{field}\"]");
    let simple = |kind: &str, line: String| (kind.to_owned(), vec![line]);
    let nullable = |line: String| {
        let read = format!("var value: Variant = {raw}");
        ("Variant".to_owned(), vec![read, line])
    };
    match (&shape.kind, shape.is_optional) {
        (Kind::Object { name, .. }, false) => simple(name, format!("return {name}.new({raw})")),
        (Kind::Object { name, .. }, true) => {
            let read = format!("var value: Variant = {raw}");
            let made = format!("return {name}.new(value) if value is Dictionary else null");
            ((*name).to_owned(), vec![read, made])
        }
        (Kind::Int, false) => simple("int", format!("return int({raw})")),
        (Kind::Int, true) => nullable("return null if value == null else int(value)".to_owned()),
        (Kind::Float, false) => simple("float", format!("return {raw}")),
        (Kind::Bool, false) => simple("bool", format!("return {raw}")),
        (Kind::Text | Kind::Id | Kind::Day | Kind::LocalTime | Kind::Moment, false) => {
            simple("String", format!("return {raw}"))
        }
        (Kind::Choice { variants, .. }, false) if is_word(variants) => {
            simple("String", format!("return {raw}"))
        }
        (Kind::List(item), false) => match &item.kind {
            Kind::Object { name, .. } => (
                format!("Array[{name}]"),
                vec![
                    format!("var all: Array[{name}] = []"),
                    format!("for one: Dictionary in {raw}:"),
                    format!("\tall.append({name}.new(one))"),
                    "return all".to_owned(),
                ],
            ),
            _ => simple("Array", format!("return {raw}")),
        },
        _ => simple("Variant", format!("return {raw}")),
    }
}

/// What a value is, for those whose type does not say it.
fn hint(shape: &Shape) -> Option<String> {
    let or_null = if shape.is_optional { ", or null" } else { "" };
    let what = match &shape.kind {
        Kind::Int => "an int",
        Kind::Float => "a float",
        Kind::Text => "a text",
        Kind::Bool => "true or false",
        Kind::Day => "a day, \"2026-12-25\"",
        Kind::LocalTime => "a time where the rider was, \"2026-12-25T17:31:00\"",
        Kind::Moment => "a moment, \"2026-12-25T17:31:00Z\"",
        Kind::Id => "an identifier",
        Kind::Choice { name, variants } if is_word(variants) => {
            return Some(format!("A word of `{name}`{or_null}."));
        }
        Kind::Choice { variants, .. } => {
            let words: Vec<_> = variants
                .iter()
                .map(|variant| match variant.content {
                    None => format!("\"{}\"", variant.word),
                    Some(_) => format!("{{\"{}\": ...}}", variant.word),
                })
                .collect();
            return Some(format!("One of {}{or_null}.", words.join(", ")));
        }
        Kind::Object { .. } if shape.is_optional => return Some("May be null.".to_owned()),
        Kind::Map(_) => "a dictionary",
        Kind::Any => "anything",
        _ => return None,
    };
    let is_said = !shape.is_optional
        && matches!(
            shape.kind,
            Kind::Int | Kind::Float | Kind::Text | Kind::Bool | Kind::Id
        );
    (!is_said).then(|| {
        let mut said = format!("{what}{or_null}.");
        said[..1].make_ascii_uppercase();
        said
    })
}

/// The script. `old` has the fields that go, with what to read instead, if anything;
/// `left_out` those that may be missing in the dictionary.
pub fn write(
    areas: &[(&'static str, Shape)],
    docs: &Docs,
    old: &BTreeMap<String, Option<String>>,
    left_out: &[&str],
) -> String {
    let mut out = HEAD.to_owned();
    let mut named = Named::default();
    areas.iter().for_each(|(_, shape)| named.gather(shape));

    out.push_str("\n\n# ---- The areas\n");
    for (area, shape) in areas {
        out.push('\n');
        match &shape.kind {
            Kind::Object { name, .. } => {
                if let Some(doc) = docs.get(name) {
                    comment(&mut out, "", doc);
                }
                comment(&mut out, "", "Null before the core has said it.");
                writeln!(out, "static func {area}(core: Node) -> {name}:").unwrap();
                writeln!(out, "\tvar from: Dictionary = core.object(\"{area}\")").unwrap();
                writeln!(
                    out,
                    "\treturn null if from.is_empty() else {name}.new(from)"
                )
                .unwrap();
            }
            _ => {
                let said = hint(shape).unwrap_or_default();
                comment(
                    &mut out,
                    "",
                    &format!("{said} Old: becomes an object like the others."),
                );
                writeln!(out, "static func {area}(core: Node) -> Variant:").unwrap();
                writeln!(out, "\treturn core.content(\"{area}\")").unwrap();
            }
        }
        out.push('\n');
    }

    out.push_str("\n# ---- The words of the enumerations\n");
    for (name, variants) in &named.choices {
        out.push_str("\n\n");
        if let Some(doc) = docs.get(name) {
            comment(&mut out, "", doc);
        }
        writeln!(out, "class {name}:").unwrap();
        for variant in *variants {
            if let Some(doc) = docs.get(&format!("{name}.{}", variant.word)) {
                comment(&mut out, "\t", doc);
            }
            let constant = variant.word.to_uppercase();
            writeln!(out, "\tconst {constant} := \"{}\"", variant.word).unwrap();
        }
    }

    out.push_str("\n\n# ---- The objects\n");
    for (name, fields) in &named.objects {
        out.push_str("\n\n");
        if let Some(doc) = docs.get(name) {
            comment(&mut out, "", doc);
        }
        writeln!(out, "class {name}:\n\textends Read").unwrap();
        for (field, shape) in *fields {
            let key = format!("{name}.{field}");
            out.push('\n');
            let mut said = docs.get(&key).unwrap_or_default().to_owned();
            if let Some(hint) = hint(shape) {
                said = format!("{said} {hint}");
            }
            if let Some(instead) = old.get(&key) {
                said = match instead {
                    Some(instead) if instead != "goes" => format!("{said} Old: read `{instead}`."),
                    _ => format!("{said} Old."),
                };
            }
            comment(&mut out, "\t", &said);
            let (kind, lines) = property(field, shape, left_out.contains(&&*key));
            writeln!(out, "\tvar {field}: {kind}:\n\t\tget:").unwrap();
            for line in lines {
                writeln!(out, "\t\t\t{line}").unwrap();
            }
        }
    }
    let names: BTreeSet<_> = named.objects.keys().chain(named.choices.keys()).collect();
    assert_eq!(
        names.len(),
        named.objects.len() + named.choices.len(),
        "an object and an enumeration have the same name"
    );
    out
}
