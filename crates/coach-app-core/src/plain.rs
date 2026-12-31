//! What the rider reads of something that went wrong.
//!
//! The errors of the crates below say what a developer needs: the path of a value, a
//! library's own words, a status. None of that is for the rider, so every sentence of a
//! failure is made here, from the failure's kind.
//!
//! What a program reads (the coach's tools, the command line, `details` of a
//! [`Failure`](crate::command::Failure)) keeps the errors' own words.

use std::io::{self, ErrorKind};

use coach_core::model::settings::{self, SettingError, SettingKind};
use coach_core::model::{ProblemKind, ProposalStatus, SyncProblem};
use coach_core::problem::{Problem, Problems};
use coach_core::units::Instant;
use coach_devices::control::ControlError;
use coach_devices::transport::TransportError;
use coach_record::ReplayError;
use coach_record::journal::{ReadError, WriteError};
use coach_record::recover::FinaliseError;
use coach_record::store::ReopenError;
use coach_session::{ResumeError, SetupError, StartError};
use coach_sync::fit::FitReadError;
use coach_sync::platform::PlatformError;
use coach_sync::ride::{ActivityError, ImportError};
use coach_sync::route::RouteError;

/// A text of ours that begins in lower case and may lack its full stop, as a sentence.
pub(crate) fn sentence(text: &str) -> String {
    let mut sentence = capitalised(text);
    if !sentence.ends_with(['.', '?', '!', '…']) {
        sentence.push('.');
    }
    sentence
}

fn capitalised(text: &str) -> String {
    // A name that is written small stays so.
    if text.starts_with("intervals.icu") {
        return text.to_owned();
    }
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

/// Why the disk did not do as asked, as the end of a sentence.
pub(crate) fn io(error: &io::Error) -> &'static str {
    match error.kind() {
        ErrorKind::NotFound => "it is not there",
        ErrorKind::PermissionDenied => "it may not be opened",
        ErrorKind::StorageFull => "the disk is full",
        ErrorKind::ReadOnlyFilesystem => "the disk cannot be written to",
        _ => "the disk did not do as asked",
    }
}

/// Why a ride and a session can no longer be linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Unlinkable {
    RideGone,
    SessionGone,
    BeingRidden,
    NotWaiting,
    RideTaken,
}

/// The answer where not all of the rides could be linked: what was done, and each that was
/// not, by name, with why.
pub(crate) fn not_linked(done: Option<&str>, left: &[(String, Unlinkable)]) -> String {
    let left: Vec<String> = left
        .iter()
        .map(|(name, why)| {
            let why = match why {
                Unlinkable::RideGone => "the ride has been deleted",
                Unlinkable::SessionGone => "the session has been deleted",
                Unlinkable::BeingRidden => "the session is being ridden",
                Unlinkable::NotWaiting => "the session is not waiting for a ride any more",
                Unlinkable::RideTaken => "the ride is linked to a session already",
            };
            format!("{name}, {why}")
        })
        .collect();
    let left = format!("Not linked: {}.", left.join("; "));
    match done {
        Some(done) => format!("{done}. {left}"),
        None => left,
    }
}

/// A file as a rider knows it.
fn file_name(path: &std::path::Path) -> String {
    path.file_name().map_or_else(
        || "A file".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    )
}

/// What a stored thing is called on the pages.
fn noun(what: &str) -> &str {
    match what {
        "profile value" => "figure",
        "planned session" | "plan session" => "session",
        "log entry" => "note",
        "sync state" => "record",
        what => what,
    }
}

pub(crate) fn store(error: &coach_store::Error) -> String {
    use coach_store::Error as E;
    match error {
        E::Invalid { what, problems } => invalid(what, problems),
        E::NotFound { what, .. } => format!("The {} is gone.", noun(what)),
        E::Duplicate { what, .. } if *what == "profile value" => {
            "There is already a value for that day.".to_owned()
        }
        E::Duplicate { what, .. } => format!("There is already such a {}.", noun(what)),
        // Sentences already.
        E::Ridden
        | E::GoalNotAfterStart { .. }
        | E::DoneStays
        | E::CannotLink
        | E::NewerDatabase { .. } => error.to_string(),
        E::Stale { what, .. } => {
            // A plan is also asked about with everything that hangs on it.
            let what = if what.starts_with("plan with") {
                "plan"
            } else {
                noun(what)
            };
            format!("The {what} has changed meanwhile: look again.")
        }
        E::NotPending(status) => {
            let fate = match status {
                ProposalStatus::Accepted => "accepted",
                ProposalStatus::Declined => "declined",
                ProposalStatus::Expired => "expired",
                ProposalStatus::Pending => "settled",
            };
            format!("The proposal is {fate} already.")
        }
        // The store's word for what it has no way to restore names a table.
        E::CannotUndo(why) if why.ends_with("cannot be restored") => {
            "It cannot be taken back.".to_owned()
        }
        E::CannotUndo(why) => sentence(&format!("it cannot be taken back: {why}")),
        E::Setting(error) => setting(error),
        E::Unreadable { what, .. } => format!("A stored {} cannot be read.", noun(what)),
        E::Ride { .. } => "A ride's files cannot be read.".to_owned(),
        E::Document { path, .. } => format!("{} cannot be read.", file_name(path)),
        E::Io { path, source } => {
            format!("{} cannot be used: {}.", file_name(path), io(source))
        }
        E::Damaged(_) => "Your data is damaged and cannot be read.".to_owned(),
        E::Database(_) => "Your data cannot be read or written.".to_owned(),
    }
}

fn setting(error: &SettingError) -> String {
    let SettingError::Invalid { key, expected, .. } = error else {
        return "There is no such setting.".to_owned();
    };
    match settings::find(key) {
        // What these take are names of the program.
        Some(spec)
            if matches!(
                spec.kind,
                SettingKind::Toggle { .. } | SettingKind::Choice { .. }
            ) =>
        {
            format!("“{}” cannot be set to that.", spec.label)
        }
        Some(spec) => format!("“{}” must be {expected}.", spec.label),
        None => "There is no such setting.".to_owned(),
    }
}

/// Values that were not taken: a sentence for each kind of fault, each said once.
pub(crate) fn invalid(what: &str, problems: &Problems) -> String {
    let mut said: Vec<String> = Vec::new();
    for problem in problems.all() {
        let next = value(noun(what), problem);
        if !said.contains(&next) {
            said.push(next);
        }
    }
    said.truncate(3);
    said.join(" ")
}

/// The part of a path that says what is meant: the last, without its number.
fn field(path: &str) -> &str {
    let last = path.rsplit('.').next().unwrap_or(path);
    last.split('[').next().unwrap_or(last)
}

fn value(what: &str, problem: &Problem) -> String {
    let field = field(&problem.path);
    let message = problem.message.as_str();
    if let Some(said) = text_value(field, message) {
        return said;
    }
    if let Some((low, high)) = message
        .strip_prefix("must be from ")
        .and_then(|rest| rest.split_once(", not "))
        .and_then(|(range, _)| range.split_once(" to "))
    {
        return match field {
            "weeks" => format!("A plan has from {low} to {high} weeks."),
            field => format!("{} must be from {low} to {high}.", figure(field)),
        };
    }
    if let Some(value) = message.strip_prefix("must not be ")
        && value.parse::<f64>().is_ok()
    {
        return format!("{} cannot be {value}.", figure(field));
    }
    if let Some(weeks) = message
        .strip_prefix("is after the plan's ")
        .and_then(|rest| rest.strip_suffix(" weeks"))
    {
        return format!("The plan has {weeks} weeks.");
    }
    if let Some(week) = message
        .strip_prefix("must reach week ")
        .and_then(|rest| rest.strip_suffix(", which has a session"))
    {
        return format!("The plan must reach week {week}: it has a session.");
    }
    match message {
        "is followed already" => "The plan is followed already.".to_owned(),
        "is not followed" => "The plan is not followed.".to_owned(),
        "must be a Monday" => "A following begins on a Monday.".to_owned(),
        message if is_of_following(message) => sentence(message),
        _ => format!("This {what} cannot be saved: something in it is not right."),
    }
}

/// What a figure is called where its field's name is known.
fn figure(field: &str) -> &'static str {
    match field {
        "ftp_w" => "The FTP",
        "indoor_ftp_w" => "The indoor FTP",
        "weight_kg" => "The weight",
        "height_cm" => "The height",
        "birth_year" => "The birth year",
        "max_heart_rate" => "The maximum heart rate",
        "threshold_heart_rate" => "The threshold heart rate",
        "resting_heart_rate" => "The resting heart rate",
        "mass_kg" => "The bike's weight",
        "week" => "The week",
        _ => "That figure",
    }
}

/// Whether these are words of the check of a following, which are a sentence's.
fn is_of_following(message: &str) -> bool {
    [
        "there is no week ",
        "the plan has no goal ",
        "the goal's day ",
        "the week of the goal ",
        "the plan is followed from week ",
    ]
    .iter()
    .any(|start| message.starts_with(start))
}

/// Why a following cannot be as it is wished.
pub(crate) fn following(why: &str) -> String {
    if is_of_following(why) {
        sentence(why)
    } else {
        "The plan cannot be followed so.".to_owned()
    }
}

/// What is wrong with a text that was typed: none if it is not about its length.
pub(crate) fn text_value(field: &str, message: &str) -> Option<String> {
    let thing = match field {
        "name" | "title" | "label" => "name",
        "description" => "description",
        "note" | "notes" => "note",
        "tags" => "tag",
        "cue" => "message",
        _ => "text",
    };
    if message == "must not be empty" && thing == "name" {
        // As the field is called where it is typed.
        let called = if field == "title" { "title" } else { "name" };
        return Some(format!("Give it a {called}."));
    }
    let longest = message
        .strip_prefix("must have at most ")
        .and_then(|rest| rest.split_once(" characters"))?
        .0;
    Some(format!(
        "The {thing} is too long: {longest} characters at most."
    ))
}

/// Where in a file a fault is, in words of the file's content: "workout 1, step 2".
fn place(path: &str) -> Option<String> {
    // The readers of the line by line formats say it themselves.
    if path.starts_with("line ") || path.starts_with("step ") {
        return Some(path.to_owned());
    }
    let mut said: Vec<(&str, usize)> = Vec::new();
    for part in path.split('.') {
        let Some((list, index)) = part.split_once('[') else {
            continue;
        };
        let noun = match list {
            "steps" => "step",
            "sessions" => "session",
            "workouts" => "workout",
            "phases" => "phase",
            _ => continue,
        };
        let Ok(index) = index.trim_end_matches(']').parse::<usize>() else {
            continue;
        };
        if said.iter().all(|(known, _)| *known != noun) {
            said.push((noun, index + 1));
        }
    }
    let said: Vec<String> = said
        .iter()
        .map(|(noun, number)| format!("{noun} {number}"))
        .collect();
    (!said.is_empty()).then(|| said.join(", "))
}

/// Why a file was not taken in. Its first fault is enough for the rider.
pub(crate) fn file(name: &str, problems: &Problems) -> String {
    // Not a file's name but what stands for one: "the workout".
    let name = if name.starts_with("the ") {
        capitalised(name)
    } else {
        name.to_owned()
    };
    let Some(Problem { path, message }) = problems.all().first() else {
        return format!("{name} cannot be read.");
    };
    let message = message.as_str();
    if path == "version" {
        return if message.contains("newer") {
            format!("{name} was made by a newer Coach.")
        } else {
            format!("{name} is of an earlier version of Coach.")
        };
    }
    if path == "format" || message.starts_with("is not a workout file") {
        return format!("{name} is not a file Coach can read.");
    }
    if path.starts_with("byte ") || message == "is not UTF-8 text" {
        return format!("{name} is not a text file.");
    }
    if message.starts_with("is not a GPX file") {
        return format!("{name} is not a GPX file.");
    }
    if message.starts_with("has no track") {
        return format!("{name} has no track with two points.");
    }
    if message == "has no <workout>" {
        return format!("{name} holds no workout.");
    }
    if path.is_empty() {
        return match message {
            "is not a FIT file" | "is not a workout" => format!("{name} {message}."),
            _ if message.starts_with("is cut off") => format!("{name} {message}."),
            _ if message.starts_with("is damaged") => format!("{name} is damaged."),
            _ if message.starts_with("is a FIT file of type") => {
                format!("{name} is another kind of FIT file.")
            }
            _ if message.starts_with("missing field") => {
                format!("{name} is not complete: something is missing.")
            }
            _ => format!("{name} cannot be read."),
        };
    }
    let fault = if message.ends_with("is not the code of a workout of this plan") {
        "names a workout the file does not have"
    } else {
        "is not right"
    };
    match place(path) {
        Some(place) => format!("{name} cannot be imported: {place} {fault}."),
        None if path == "name" && matches!(message, "must not be empty" | "is missing") => {
            format!("{name} cannot be imported: it has no name.")
        }
        None => format!("{name} cannot be imported: something in it is not right."),
    }
}

/// Something a file says and what was taken in does not, without its place in the file.
pub(crate) fn left_out(problem: &Problem) -> String {
    match problem.message.as_str() {
        "is left out: only the first track is taken" => "all tracks but the first".to_owned(),
        message => message.to_owned(),
    }
}

pub(crate) fn route(error: &RouteError) -> String {
    match error {
        RouteError::File(problems) => file("the route", problems),
        RouteError::NotText => "The file is not a text file.".to_owned(),
        RouteError::Io(error) => format!("The route cannot be kept or read: {}.", io(error)),
        RouteError::Store(error) => store(error),
    }
}

pub(crate) fn import(error: &ImportError) -> String {
    match error {
        ImportError::Activity(error) => match error {
            ActivityError::File(FitReadError::Damaged(_)) => "The file is damaged.".to_owned(),
            ActivityError::File(FitReadError::OtherType { .. }) => {
                "The file is not a ride.".to_owned()
            }
            ActivityError::File(error) => format!("The file {error}."),
            // The sport is a name of the format.
            ActivityError::OtherSport(_) => "The file is not a bicycle ride.".to_owned(),
            ActivityError::NoRecords | ActivityError::TooLong { .. } => {
                sentence(&error.to_string())
            }
        },
        ImportError::NoFtp => sentence(&error.to_string()),
        ImportError::Io(error) => format!("The ride cannot be written: {}.", io(error)),
        ImportError::Store(error) => store(error),
    }
}

/// Why a recording cannot be closed or written out, as the end of a sentence.
pub(crate) fn recording(error: &FinaliseError) -> &'static str {
    match error {
        FinaliseError::NothingToRecover => "nothing was recorded",
        FinaliseError::Damaged(_) => "its recording is damaged",
        FinaliseError::StillRecording => "it is being recorded",
        FinaliseError::UnsupportedVersion(_) => "a newer Coach recorded it",
        FinaliseError::Io(error) => io(error),
        FinaliseError::Fit(_) => "the FIT file could not be encoded",
    }
}

/// Why a journal cannot be read, as the end of a sentence.
pub(crate) fn journal(error: &ReadError) -> &'static str {
    match error {
        ReadError::Io(error) => io(error),
        ReadError::NotAJournal => "its recording is damaged",
        ReadError::UnsupportedVersion(_) => "a newer Coach recorded it",
    }
}

/// Why nothing can be made of what a journal holds, as the end of a sentence.
pub(crate) fn replay(error: &ReplayError) -> &'static str {
    match error {
        ReplayError::Io(error) => io(error),
        ReplayError::NothingRecorded => "nothing was recorded",
    }
}

/// What the trainer did not do, as the end of a sentence.
pub(crate) fn control(error: &ControlError) -> &'static str {
    match error {
        ControlError::NotConnected => "it is not connected",
        ControlError::Taken => "another app has it",
        ControlError::NotSupported => "it does not support that",
        ControlError::InvalidParameter => "it rejected the value",
        ControlError::OperationFailed => "it could not do it",
        ControlError::ControlNotPermitted => {
            "it refused control, so another app or a phone may have it"
        }
        ControlError::UnknownResult(_) => "its answer was not understood",
        ControlError::Timeout => "it did not answer in time",
        ControlError::Overtaken => "it was told something newer",
        ControlError::Transport(_) => "Bluetooth did not work",
    }
}

pub(crate) fn transport(error: &TransportError) -> String {
    match error {
        TransportError::AdapterUnavailable(_) => "Bluetooth is not available: is it switched on?",
        TransportError::ControlUnavailable(_) => {
            "The trainer is there, but its resistance cannot be controlled yet."
        }
        TransportError::DeviceNotFound(_) => "The device is not found: is it awake and in range?",
        TransportError::Busy(_) => "The device is busy: close other apps that use it.",
        TransportError::ConnectionFailed(_) => {
            "The device cannot be connected: another app may hold it."
        }
        TransportError::NotConnected => "The device is not connected.",
        TransportError::NotSupported(_) => "The device cannot do that.",
        TransportError::Timeout(_) => "The device did not answer in time.",
        TransportError::Backend(_) => "Bluetooth did not work: switch it off and on.",
    }
    .to_owned()
}

fn setup(error: &SetupError) -> String {
    match error {
        SetupError::Roles(error) => sentence(&error.to_string()),
        // It names the figure of the controller.
        SetupError::Controller(_) => "Power matching is not set up right.".to_owned(),
        SetupError::NoCourse | SetupError::RaceWithoutItsRoad => {
            "The road of this ride is missing.".to_owned()
        }
        SetupError::Ftp(error) => sentence(&format!("it cannot be ridden: {error}")),
        SetupError::Race => "The race does not fit the road.".to_owned(),
    }
}

pub(crate) fn start(error: &StartError) -> String {
    const ON: &str = "The ride cannot be carried on";
    match error {
        StartError::Setup(error) => setup(error),
        StartError::Trainer(error) => sentence(&error.to_string()),
        StartError::Journal(WriteError::Io(error)) => {
            format!("The ride's files cannot be made: {}.", io(error))
        }
        StartError::Journal(WriteError::Unreadable) => {
            "The ride's files cannot be made.".to_owned()
        }
        StartError::Reopen(ReopenError::Finished) => format!("{ON}: it is finished."),
        StartError::Reopen(ReopenError::StillRecording) => {
            format!("{ON}: it is being recorded.")
        }
        StartError::Reopen(_) | StartError::Stopped(_) => format!("{ON}."),
        StartError::Resume(error) => match error {
            ResumeError::Setup(error) => format!("{ON}. {}", setup(error)),
            ResumeError::Damaged { at: Instant(_) } => format!("{ON}: its recording is damaged."),
            ResumeError::RaceDiffers { .. } => {
                format!("{ON}: the race cannot be made again as it was ridden.")
            }
            ResumeError::Finished
            | ResumeError::NothingRidden
            | ResumeError::DifferentWorkout
            | ResumeError::DifferentRide
            | ResumeError::TooLongAgo => format!("{ON}: {error}."),
        },
    }
}

/// intervals.icu did not do as asked, when the rider asked for it.
pub(crate) fn platform(error: &PlatformError) -> String {
    match error {
        PlatformError::Offline(_) => "intervals.icu cannot be reached: are you online?",
        PlatformError::NoAnswer(_) => "intervals.icu did not answer. Try again.",
        PlatformError::Unauthorised => "intervals.icu did not accept the key.",
        PlatformError::RateLimited { .. } => {
            "intervals.icu takes no more requests for now. Try again later."
        }
        PlatformError::NotFound => "intervals.icu does not have it.",
        PlatformError::Refused(_) => "intervals.icu refused it.",
        PlatformError::Suspended => "intervals.icu takes nothing from this account for now.",
        PlatformError::ServerFault(_) => "intervals.icu has a fault. Try again later.",
        PlatformError::NotUnderstood(_) => "The answer of intervals.icu was not understood.",
        PlatformError::NotSupported(_) => "intervals.icu cannot do that.",
        PlatformError::UnwritableWorkout(_) => "The workout cannot be written for intervals.icu.",
    }
    .to_owned()
}

/// What an attempt to send met, by the kind of failure the queue keeps, as the end of a
/// sentence.
pub(crate) fn attempt(problem: &SyncProblem) -> String {
    let said = match problem.kind {
        ProblemKind::Offline => "no connection",
        ProblemKind::NoAnswer => "no answer",
        ProblemKind::Unauthorised => "the key is no longer accepted",
        ProblemKind::RateLimited => "too many requests",
        ProblemKind::NotFound => "it does not exist there",
        // Words the service gave, or ours.
        ProblemKind::Refused | ProblemKind::NotSupported => {
            if is_a_check(&problem.said) || problem.said.is_empty() {
                "no reason given"
            } else {
                problem.said.trim_end_matches('.')
            }
        }
        ProblemKind::Suspended => "nothing is taken from this account for now",
        ProblemKind::ServerFault => "the server has a fault",
        ProblemKind::NotUnderstood => "the answer was not understood",
        ProblemKind::UnwritableWorkout => "the workout cannot be written for it",
        ProblemKind::Unfinished => "the platform has not finished it",
        ProblemKind::Local => "could not read the app's data",
        ProblemKind::Unreadable => "this computer cannot read it, so it is held back",
        ProblemKind::SessionsUnread => "the sessions here could not be read",
        ProblemKind::Earlier => "no reason given",
    };
    match problem.attempts {
        Some(attempts) => format!("given up after {attempts} attempts, {said}"),
        None => said.to_owned(),
    }
}

/// Whether what a service gave as its reason is the output of a check and not words for
/// a person: a status, a field and its fault, a structure.
fn is_a_check(reason: &str) -> bool {
    let first = reason.split_whitespace().next().unwrap_or_default();
    let names_a_field = first.ends_with(':')
        && first
            .chars()
            .all(|c| c.is_ascii_lowercase() || "_.[]0123456789:".contains(c));
    names_a_field
        || reason.starts_with("status ")
        || reason.contains("::")
        || reason.contains(['_', '{', '}'])
}

#[cfg(test)]
#[path = "plain_tests.rs"]
mod tests;
