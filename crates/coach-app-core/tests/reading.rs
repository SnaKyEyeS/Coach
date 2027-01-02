//! What an interface in another language reads: that the states keep the rules of
//! [`coach_app_core::wire`], and the layer that is generated from them for GDScript.
//!
//! - `wire_breaches.txt` lists the fields that break a rule because they are older than
//!   it. A new one fails here, and so does one in the list that is gone. The list only
//!   gets shorter.
//! - `godot/ui/data/core/core_types.gd` is made again with
//!   `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test reading`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod gdscript;
mod shape;

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use coach_app_core::wire::AreaState;
use serde_json::Value;
use shape::{Kind, Shape, trace};

fn beside(name: &str) -> PathBuf {
    PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/tests")).join(name)
}

/// The areas with what their states are made of.
fn areas() -> Vec<(&'static str, Shape)> {
    let Kind::Choice { variants, .. } = trace::<AreaState>().kind else {
        panic!("a state names its area");
    };
    let area = |variant: shape::Variant| (variant.word, variant.content.unwrap());
    variants.into_iter().map(area).collect()
}

/// Every field there is, by the type it belongs to: "LiveRide.elapsed".
fn fields(areas: &[(&'static str, Shape)]) -> BTreeMap<String, Shape> {
    fn look(shape: &Shape, found: &mut BTreeMap<String, Shape>) {
        match &shape.kind {
            Kind::Object { name, fields } => {
                for (field, shape) in fields {
                    found.insert(format!("{name}.{field}"), shape.clone());
                    look(shape, found);
                }
            }
            Kind::List(item) | Kind::Map(item) => look(item, found),
            Kind::Tuple(items) => items.iter().for_each(|item| look(item, found)),
            Kind::Choice { variants, .. } => {
                let contents = variants.iter().filter_map(|v| v.content.as_ref());
                contents.for_each(|content| look(content, found));
            }
            _ => {}
        }
    }
    let mut found = BTreeMap::new();
    for (area, shape) in areas {
        // An area may itself be a choice.
        found.insert((*area).to_owned(), shape.clone());
        look(shape, &mut found);
    }
    found
}

/// Names that say too little, or say something else elsewhere: everywhere, or in one type.
const NAMES: &[(&str, u8)] = &[
    // A day or a moment in words is `<fact>_text`.
    ("day", 4),
    ("from_day", 4),
    ("planned_day", 4),
    ("when", 4),
    ("month", 4),
    ("month_before", 4),
    ("month_after", 4),
    ("monday", 4),
    ("start", 4),
    ("end", 4),
    ("last_sync", 1),
    ("data_size", 1),
    ("coach_status", 1),
    ("Day.label", 4),
    ("PlanWeek.label", 4),
    // Two halves and the whole of one fact, or a text without its value.
    ("next_name", 1),
    ("next_target", 1),
    ("next_length", 1),
    ("next_aim", 1),
    ("step_name", 1),
    ("step_target", 2),
    ("matching", 2),
    ("resistance", 2),
    ("second_power_source", 2),
    ("speed_kmh", 1),
    ("is_paused", 1),
    ("RideSetup.strip", 1),
    ("RideSetup.steps", 1),
    ("RideSetup.planned", 1),
    ("ProposalCard.changes", 1),
    ("DevicesState.status", 8),
    ("SyncOverview.status", 8),
    ("DeviceCard.capabilities", 1),
    // What can be done is an offer.
    ("actions", 7),
    ("choices", 7),
    ("uses", 7),
    ("possible_uses", 7),
    ("places", 7),
    ("power_sources", 7),
    ("release", 7),
    ("CarryOnPlace.label", 7),
    ("ReleaseOffer.label", 7),
    ("UseItem.label", 7),
    ("undo", 7),
    ("yes", 7),
    ("no", 7),
    ("discard_question", 7),
    ("asks_to_upload", 7),
    // One word, one meaning.
    ("least", 8),
    ("most", 8),
    ("why", 8),
    ("problem", 8),
    ("failure", 8),
    ("compare_problem", 8),
    ("unavailable", 8),
    ("confirm", 8),
    ("in_use", 8),
    ("called", 8),
    ("directory", 8),
    ("data_directory", 8),
];

/// The lines of the tables for facts of any kind, which have `value` and `text`.
const TABLES: [&str; 2] = ["DeviceReading", "FigureLine"];

/// Texts without a fact beside them: they only inform. One that somebody may want to decide
/// by, such as how many there are of something, is not put here but gets its number.
const ONLY_INFORM: &[&str] = &[
    "about_text",
    "add_text",
    "applies_text",
    "attribution_text",
    "backup_text",
    "battery_low_text",
    "because_text",
    "calendar_text",
    "clock_text",
    "climbs_text",
    "confirm_text",
    "dates_text",
    "deed_text",
    "effort_scale_text",
    "empty_text",
    "end_text",
    "facts_text",
    "fallback_text",
    "finish_text",
    "goal_text",
    "goals_title_text",
    "head_text",
    "loading_text",
    "move_text",
    "heading_text",
    "headline_text",
    "hours_text",
    "left_text",
    "limit_text",
    "missing_text",
    "limits_text",
    "line_text",
    "no_ftp_text",
    "no_plan_text",
    "note_text",
    "notes_start_text",
    "place_text",
    "placing_text",
    "problem_text",
    "readiness_text",
    "refused_text",
    "result_text",
    "right_text",
    "set_off_text",
    "starting_text",
    "setup_text",
    "share_text",
    "source_text",
    "span_text",
    "stand_in_text",
    "speed_number_text",
    "start_text",
    "state_text",
    "step_done_text",
    "target_text",
    "unfinished_text",
    "title_text",
    "totals_text",
    "week_text",
    "written_text",
    // Said to a session that is dragged over a place; `takes_drop` and `drop_days` decide.
    "bar_text",
    "drop_text",
    "hold_text",
    "holds_text",
];

/// The endings of texts that go with another one: a word or a number whose unit stands apart, and
/// what a line of a chart is called.
const PARTS: [&str; 3] = ["_legend_text", "_number_text", "_word_text"];

/// Texts that only inform where they are, though their fact is a number elsewhere: a sentence
/// about the FTP, the FTP a test gave (`result` has it), how long a test takes (`workout` has it).
const INFORM_THERE: [&str; 26] = [
    // The planned length as it is said after the time ridden; the fact is `planned`.
    "RideSetup.planned_of_text",
    // Which ride the question is about and which session, whose facts are their ids;
    // what a linked ride's file called it.
    "LinkQuestion.caption_text",
    "LinkRow.session_text",
    "RideReview.file_title_text",
    // The home page: the heading of a low window, and what the strip says of a day's
    // sessions, which each have their own `status`.
    "HomeState.goals_line_text",
    "StripDay.status_text",
    // The editor's: what is wrong, said at its field; a row of its list, whose facts are
    // the numbers of the chosen step's fields.
    "EditorView.head_problem_text",
    "EditorView.list_problem_text",
    "EditorView.overtaken_text",
    "EditorView.sentence_text",
    "Row.cadence_text",
    "Row.length_text",
    "Row.name_text",
    "StepFields.cadence_problem_text",
    "StepFields.cue_problem_text",
    "StepFields.length_problem_text",
    "StepFields.other_text",
    "StepFields.target_problem_text",
    "PastTest.ftp_text",
    "RiderState.ftp_text",
    "TestCard.duration_text",
    // A row of the list of differences: a day or days, what happened, what it says of
    // itself once it changed; what cannot be read; what is said of a row that went.
    "SyncDifference.day_text",
    "SyncDifference.what_text",
    "SyncDifference.note_text",
    "SyncOverview.held_back_text",
    "SyncOverview.gone_text",
];

/// The rule a text breaks whose fact is not beside it: 2, or 1 if what is there of the same name
/// has a text of its own, so that this is a second one.
fn alone(field: &str, siblings: &BTreeSet<&str>) -> Option<u8> {
    let fact = field.strip_suffix("_text")?;
    let is_part = PARTS.iter().any(|ending| field.ends_with(ending));
    if is_part || ONLY_INFORM.contains(&field) || siblings.contains(fact) {
        return None;
    }
    let of_it: Vec<_> = siblings
        .iter()
        .filter(|other| !other.ends_with("_text"))
        .filter(|other| {
            other
                .strip_prefix(fact)
                .is_some_and(|rest| rest.starts_with('_'))
        })
        .collect();
    let has_own = |other: &&&str| siblings.contains(format!("{other}_text").as_str());
    match of_it.len() {
        0 => Some(2),
        _ if of_it.iter().all(has_own) => Some(1),
        _ => None,
    }
}

/// The rule a field breaks, if one that can be told from its name and its kind.
fn breach(name: &str, shape: &Shape, siblings: &BTreeSet<&str>) -> Option<u8> {
    let (owner, field) = name.split_once('.').unwrap_or(("", name));
    if owner == "Offer" {
        return None;
    }
    if let Kind::Choice { variants, .. } = &shape.kind
        && variants.iter().any(|variant| variant.content.is_some())
    {
        return Some(5);
    }
    let named = NAMES
        .iter()
        .find(|(known, _)| *known == field || *known == name);
    let has_text = siblings.contains(format!("{field}_text").as_str());
    match &shape.kind {
        // The names above are of texts and lists, and `end` is also where a zone ends.
        Kind::Float | Kind::Int if named.is_some_and(|(_, rule)| *rule == 4) => None,
        Kind::Day if !["date", "today"].contains(&field) && !field.ends_with("_date") => Some(4),
        Kind::Int if field.ends_with("_at_unix_ms") => Some(4),
        // A fact with its text inside, which only a length of time has.
        Kind::Text if field == "text" && siblings.contains("value") && !TABLES.contains(&owner) => {
            Some(3)
        }
        Kind::Text if field == "text" && siblings.contains("s") && owner != "Span" => Some(3),
        // Two texts for one fact.
        Kind::Text if has_text => Some(1),
        Kind::Text if INFORM_THERE.contains(&name) => None,
        Kind::Text if alone(field, siblings).is_some() => alone(field, siblings),
        _ if field.starts_with("can_") || field.starts_with("cannot_") => Some(7),
        _ => named.map(|(_, rule)| *rule),
    }
}

fn breaches(fields: &BTreeMap<String, Shape>) -> BTreeMap<String, u8> {
    let mut siblings: BTreeMap<&str, BTreeSet<&str>> = BTreeMap::new();
    for (owner, field) in fields.keys().filter_map(|name| name.split_once('.')) {
        siblings.entry(owner).or_default().insert(field);
    }
    let found = fields.iter().filter_map(|(name, shape)| {
        let owner = name.split_once('.').map_or("", |(owner, _)| owner);
        let siblings = siblings.get(owner).cloned().unwrap_or_default();
        Some((name.clone(), breach(name, shape, &siblings)?))
    });
    found.collect()
}

/// What the list says of an old field: the rule, and what has taken its place; none if
/// nothing has yet.
fn listed() -> BTreeMap<String, (u8, Option<String>)> {
    let text = std::fs::read_to_string(beside("wire_breaches.txt")).unwrap();
    let lines = text.lines().filter(|line| !line.starts_with('#'));
    let entries = lines.filter(|line| !line.trim().is_empty()).map(|line| {
        let (what, instead) = match line.split_once("->") {
            Some((what, instead)) => (what, Some(instead.trim().to_owned())),
            None => (line, None),
        };
        let mut words = what.split_whitespace();
        let (name, rule) = (words.next().unwrap(), words.next().unwrap());
        (name.to_owned(), (rule.parse().unwrap(), instead))
    });
    let entries: Vec<_> = entries.collect();
    let all: BTreeMap<_, _> = entries.iter().cloned().collect();
    assert_eq!(all.len(), entries.len(), "one is listed twice");
    all
}

#[test]
fn a_fact_with_its_text_inside_and_a_text_alone_are_noticed() {
    let siblings = |names: &[&'static str]| -> BTreeSet<&str> { names.iter().copied().collect() };
    let text = Shape {
        kind: Kind::Text,
        ..Shape::default()
    };
    let amount = siblings(&["value", "text", "min", "max"]);
    assert_eq!(breach("Amount.text", &text, &amount), Some(3));
    let line = siblings(&["key", "name", "value", "text"]);
    assert_eq!(breach("FigureLine.text", &text, &line), None);
    let race = siblings(&["attacks_text", "level_text", "level_min_percent"]);
    assert_eq!(breach("RaceSetup.attacks_text", &text, &race), Some(2));
    assert_eq!(breach("RaceSetup.level_text", &text, &race), None);
    // The number has its text: another one is a second.
    let twice = siblings(&["attack_count", "attack_count_text", "attack_text"]);
    assert_eq!(breach("RaceSetup.attack_text", &text, &twice), Some(1));
    assert_eq!(breach("RaceSetup.attack_count_text", &text, &twice), None);
}

/// How many there were when the list was begun, and four of the virtual gears that were
/// allowed to break rule 7 until their first ride: it only gets shorter. By now each has
/// something in its place, and stays only until the next version of the protocol.
const LISTED: usize = 110;

#[test]
fn no_new_field_breaks_a_rule() {
    let fields = fields(&areas());
    let (found, listed) = (breaches(&fields), listed());
    let new: Vec<_> = found
        .iter()
        .filter(|(name, _)| !listed.contains_key(*name))
        .map(|(name, rule)| format!("{name} breaks rule {rule}"))
        .collect();
    assert_eq!(new, [""; 0], "see the rules in coach-app-core/src/wire.rs");
    let gone: Vec<_> = listed
        .keys()
        .filter(|name| !found.contains_key(*name))
        .collect();
    assert_eq!(gone, [""; 0], "no breach any more: take it out of the list");
    for (name, (rule, instead)) in &listed {
        // Beside its replacement an old field may break another rule, too: two texts for one
        // fact.
        assert!(instead.is_some() || found[name] == *rule, "{name}");
        for instead in instead.iter().flat_map(|all| all.split(',')) {
            let instead = instead.trim();
            assert!(
                instead == "goes" || fields.contains_key(instead),
                "{name} -> {instead}"
            );
        }
    }
    let open = listed
        .values()
        .filter(|(_, instead)| instead.is_none())
        .count();
    assert!(
        listed.len() <= LISTED && open == 0,
        "{} listed, {open} open",
        listed.len()
    );
}

/// Fields that are left out when there is nothing in them: all of documents of the store,
/// which some states still hold as they are.
const LEFT_OUT: [&str; 11] = [
    "Bike.gearing",
    "CourseInfo.note",
    "ProfileEntry.note",
    "RideAnnotations.course",
    "RideAnnotations.feel",
    "RideAnnotations.note",
    "RideAnnotations.rpe",
    "RideAnnotations.title",
    "RideAnnotations.world",
    "SyncProblem.attempts",
    "SyncProblem.said",
];

/// What `skip_serializing_if` leaves out no shape shows; an example does.
#[test]
fn every_field_is_always_there() {
    fn look(value: &Value, shape: &Shape, left_out: &mut BTreeSet<String>) {
        match (&shape.kind, value) {
            (Kind::Object { name, fields }, Value::Object(object)) => {
                for (field, shape) in fields {
                    match object.get(*field) {
                        Some(value) => look(value, shape, left_out),
                        None => {
                            left_out.insert(format!("{name}.{field}"));
                        }
                    }
                }
            }
            (Kind::List(item), Value::Array(items)) => {
                items.iter().for_each(|value| look(value, item, left_out));
            }
            (Kind::Choice { variants, .. }, Value::Object(object)) => {
                for (word, value) in object {
                    let variant = variants.iter().find(|variant| variant.word == word);
                    look(value, variant.unwrap().content.as_ref().unwrap(), left_out);
                }
            }
            _ => {}
        }
    }
    let areas: BTreeMap<_, _> = areas().into_iter().collect();
    let text = std::fs::read_to_string(beside("golden/states.json")).unwrap();
    let examples: BTreeMap<String, Value> = serde_json::from_str(&text).unwrap();
    let mut left_out = BTreeSet::new();
    for example in examples.values() {
        for (area, value) in example["state"].as_object().unwrap() {
            look(value, &areas[area.as_str()], &mut left_out);
        }
    }
    assert_eq!(left_out.into_iter().collect::<Vec<_>>(), LEFT_OUT);
}

/// Within the layer a class would hide one of the interface with the same name, and Godot
/// refuses that. The core's names stay: the interface gives its own another one.
#[test]
fn no_class_of_the_layer_has_the_name_of_one_of_the_interface() {
    fn named(directory: &Path, names: &mut BTreeSet<String>) {
        for entry in std::fs::read_dir(directory).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                named(&path, names);
            } else if path.extension().is_some_and(|extension| extension == "gd") {
                let script = std::fs::read_to_string(&path).unwrap();
                let lines = script
                    .lines()
                    .filter_map(|line| line.strip_prefix("class_name "));
                let name = |line: &str| line.split_whitespace().next().map(str::to_owned);
                names.extend(lines.filter_map(name));
            }
        }
    }
    let mut theirs = BTreeSet::new();
    named(&beside("../../../godot"), &mut theirs);
    assert!(theirs.contains("CoreTypes"), "{theirs:?}");
    let layer = std::fs::read_to_string(beside("../../../godot/ui/data/core/core_types.gd"));
    let layer = layer.unwrap();
    let classes = layer.lines().filter_map(|line| line.strip_prefix("class "));
    let twice: Vec<_> = classes
        .map(|line| line.trim_end_matches(':'))
        .filter(|name| theirs.contains(*name))
        .collect();
    assert_eq!(twice, [""; 0], "give the interface's class another name");
}

/// The layer the interface reads the states through is that of the types of now.
#[test]
fn the_reading_layer_is_up_to_date() {
    let sources = [
        "src",
        "../coach-core/src/model",
        "../coach-session/src",
        "../coach-core/src/race",
    ];
    let sources = sources.map(|path| PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(path));
    let docs = gdscript::Docs::of(&sources.each_ref().map(PathBuf::as_path));
    let old = listed()
        .into_iter()
        .map(|(name, (_, instead))| (name, instead));
    let script = gdscript::write(&areas(), &docs, &old.collect(), &LEFT_OUT);
    let path = beside("../../../godot/ui/data/core/core_types.gd");
    if std::env::var_os("COACH_WRITE_GOLDEN").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, &script).unwrap();
    }
    let kept = std::fs::read_to_string(&path).unwrap_or_default();
    assert!(
        kept == script,
        "make {} again with `COACH_WRITE_GOLDEN=1 cargo test -p coach-app-core --test reading`",
        path.display()
    );
}
