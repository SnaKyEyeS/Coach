use std::io;

use coach_core::model::settings::SettingError;
use coach_core::model::{PlanFile, ProblemKind, ProposalStatus, SyncProblem};
use coach_core::problem::Problems;
use coach_core::workout::Workout;

use super::*;
use crate::error::AppError;

const RAW: &str = "org.bluez.Error::Failed serde_path: expected u16 at /home/x/y";

/// What no sentence for the rider may hold: a path of a check, a name of the program,
/// a library's own words.
fn assert_plain(text: &str) {
    let first = text.chars().next().unwrap_or('a');
    assert!(
        !first.is_lowercase() || text.starts_with("intervals.icu"),
        "not a sentence: {text}"
    );
    assert!(!text.contains("::"), "{text}");
    assert!(!text.contains('!'), "{text}");
    assert!(!text.starts_with("Error:"), "{text}");
    let words: Vec<&str> = text.split_whitespace().collect();
    for word in &words {
        let Some(word) = word.strip_suffix(':') else {
            continue;
        };
        assert!(!word.contains(['_', '[', ']']), "{text}");
    }
    // A check's words begin with the path of what is wrong.
    let start = words.first().copied().unwrap_or_default();
    assert!(
        !(start.ends_with(':') && start.chars().next().is_some_and(char::is_lowercase)),
        "{text}"
    );
    assert!(
        !text.contains("serde") && !text.contains("/home/"),
        "{text}"
    );
}

fn said(error: impl Into<AppError>) -> String {
    let text = error.into().to_string();
    assert_plain(&text);
    text
}

fn invalid_of(what: &'static str, path: &str, message: &str) -> String {
    said(coach_store::Error::Invalid {
        what,
        problems: Problems::one(path, message),
    })
}

#[test]
fn a_value_that_is_not_taken_is_told_by_its_kind_of_fault() {
    for (what, path, message, sentence) in [
        ("plan", "name", "must not be empty", "Give it a name."),
        (
            "plan",
            "name",
            "must have at most 200 characters, not 250",
            "The name is too long: 200 characters at most.",
        ),
        (
            "log entry",
            "text",
            "must have at most 10000 characters, not 10001",
            "The text is too long: 10000 characters at most.",
        ),
        (
            "profile value",
            "value.weight_kg",
            "must be from 30 to 250, not 12",
            "The weight must be from 30 to 250.",
        ),
        (
            "plan",
            "weeks",
            "must reach week 9, which has a session",
            "The plan must reach week 9: it has a session.",
        ),
        (
            "plan session",
            "week",
            "is after the plan's 3 weeks",
            "The plan has 3 weeks.",
        ),
        (
            "plan",
            "standing",
            "is followed already",
            "The plan is followed already.",
        ),
        (
            "plan",
            "standing",
            "is not followed",
            "The plan is not followed.",
        ),
        (
            "plan",
            "from_week",
            "there is no week 9: the plan has 8",
            "There is no week 9: the plan has 8.",
        ),
        (
            "planned session",
            "slot",
            "is given by following",
            "This session cannot be saved: something in it is not right.",
        ),
    ] {
        assert_eq!(invalid_of(what, path, message), sentence);
    }
}

#[test]
fn what_the_store_says_is_told_without_identifiers_or_tables() {
    use coach_store::Error as E;
    for (error, sentence) in [
        (
            E::NotFound {
                what: "planned session",
                id: "0192-abcd".to_owned(),
            },
            "The session is gone.",
        ),
        (
            E::Duplicate {
                what: "profile value",
                key: "ftp_w from 2027-01-01".to_owned(),
            },
            "There is already a value for that day.",
        ),
        (
            E::Stale {
                what: "plan",
                seen: 1,
                current: 2,
            },
            "The plan has changed meanwhile: look again.",
        ),
        (
            E::NotPending(ProposalStatus::Declined),
            "The proposal is declined already.",
        ),
        (
            E::CannotUndo("a planned_session cannot be restored".to_owned()),
            "It cannot be taken back.",
        ),
        (
            E::CannotUndo("it has been already".to_owned()),
            "It cannot be taken back: it has been already.",
        ),
        (
            E::Setting(SettingError::Unknown("a.b_c".to_owned())),
            "There is no such setting.",
        ),
        (
            E::Unreadable {
                what: "ride",
                id: "x".to_owned(),
                reason: RAW.to_owned(),
            },
            "A stored ride cannot be read.",
        ),
        (
            E::Ride {
                directory: "/home/x/rides/1".to_owned(),
                reason: RAW.to_owned(),
            },
            "A ride's files cannot be read.",
        ),
        (
            E::Io {
                path: "/home/x/coach.db".into(),
                source: io::ErrorKind::StorageFull.into(),
            },
            "coach.db cannot be used: the disk is full.",
        ),
        (
            E::Damaged(RAW.to_owned()),
            "Your data is damaged and cannot be read.",
        ),
    ] {
        let text = error_text(error);
        assert_eq!(text, sentence);
    }
}

/// As [`said`], for a sentence that may begin with a file's name.
fn error_text(error: coach_store::Error) -> String {
    let text = AppError::from(error).to_string();
    assert!(!text.contains("::") && !text.contains("/home/"), "{text}");
    text
}

fn refused_file(name: &str, problems: Problems) -> String {
    AppError::File {
        name: name.to_owned(),
        problems,
    }
    .to_string()
}

#[test]
fn a_file_that_is_refused_is_told_by_its_name_and_the_kind_of_fault() {
    for (path, message, sentence) in [
        (
            "",
            "is not a workout file this app knows (JSON, ZWO, ERG, MRC, FIT)",
            "a.json is not a file Coach can read.",
        ),
        (
            "format",
            "must be \"coach-plan\" or \"coach-workout\"",
            "a.json is not a file Coach can read.",
        ),
        (
            "version",
            "must be 1, not 2: a newer app is needed to read it",
            "a.json was made by a newer Coach.",
        ),
        ("byte 12", "is not UTF-8 text", "a.json is not a text file."),
        (
            "",
            "expected value at line 1 column 1",
            "a.json cannot be read.",
        ),
        (
            "",
            "missing field `name`",
            "a.json is not complete: something is missing.",
        ),
        (
            "",
            "is cut off: the end of the FIT file is missing",
            "a.json is cut off: the end of the FIT file is missing.",
        ),
        ("", "is damaged: crc_mismatch::Error", "a.json is damaged."),
        (
            "line 3",
            "is not a GPX file: it must be <gpx>",
            "a.json is not a GPX file.",
        ),
        (
            "workouts[0].workout.steps[1].target.low",
            "must be a number, not a text",
            "a.json cannot be imported: workout 1, step 2 is not right.",
        ),
        (
            "sessions[1].workout",
            "\"X\" is not the code of a workout of this plan",
            "a.json cannot be imported: session 2 names a workout the file does not have.",
        ),
        (
            "name",
            "must not be empty",
            "a.json cannot be imported: it has no name.",
        ),
        (
            "weeks",
            "must be from 1 to 104, not 0",
            "a.json cannot be imported: something in it is not right.",
        ),
    ] {
        assert_eq!(
            refused_file("a.json", Problems::one(path, message)),
            sentence
        );
    }
}

#[test]
fn the_faults_of_real_files_are_plain() {
    let plans = [
        "{",
        r#"{"format": "coach-plan", "version": 2}"#,
        r#"{"format": "coach-plan", "version": 2, "name": 5, "weeks": 1}"#,
        r#"{"format": "coach-plan", "version": 2, "name": "", "weeks": 0, "extra_field": 1}"#,
    ];
    for json in plans {
        if let Err(problems) = PlanFile::from_json(json) {
            assert_plain(&refused_file("A.json", problems));
        }
    }
    for json in [
        r#"{"format": "coach-workout", "version": 1}"#,
        r#"{"format": "coach-workout", "version": 1, "name": "w", "steps": [{"duration_s": -1}]}"#,
    ] {
        let problems = Workout::from_json(json).err();
        assert_plain(&refused_file(
            "A.json",
            problems.unwrap_or_else(|| Problems::one("", "x")),
        ));
    }
}

#[test]
fn every_other_kind_of_failure_is_a_plain_sentence() {
    use coach_devices::transport::TransportError as T;
    for error in [
        T::AdapterUnavailable(RAW.to_owned()),
        T::Busy(RAW.to_owned()),
        T::ConnectionFailed(RAW.to_owned()),
        T::NotSupported(RAW.to_owned()),
        T::Timeout("read_value"),
        T::Backend(RAW.to_owned()),
        T::NotConnected,
    ] {
        said(error);
    }
    for error in [
        PlatformError::Offline(RAW.to_owned()),
        PlatformError::NoAnswer(RAW.to_owned()),
        PlatformError::Refused("start_date_local: Required".to_owned()),
        PlatformError::ServerFault(500),
        PlatformError::NotUnderstood(RAW.to_owned()),
    ] {
        assert_plain(&AppError::Platform(error).to_string());
    }
    said(RouteError::Io(io::Error::other(RAW)));
    said(ImportError::Activity(ActivityError::OtherSport(
        "cross_country_skiing".to_owned(),
    )));
    said(ImportError::Activity(ActivityError::File(
        FitReadError::Damaged(RAW.to_owned()),
    )));
    said(ImportError::Io(io::Error::other(RAW)));
    said(StartError::Setup(SetupError::Controller(
        coach_core::control::ConfigError {
            field: "max_power_w",
            requirement: "positive",
        },
    )));
    said(StartError::Journal(WriteError::Io(io::Error::other(RAW))));
    said(StartError::Reopen(ReopenError::Io(io::Error::other(RAW))));
    said(AppError::Ride {
        cause: None,
        reason: RAW.to_owned(),
        is_passing: false,
    });
    said(AppError::Io {
        name: "A.gpx".to_owned(),
        source: io::Error::other(RAW),
    });
}

#[test]
fn what_an_attempt_met_is_told_in_a_few_words() {
    use ProblemKind as K;
    let met = |error: PlatformError| SyncProblem::from(&error);
    for (problem, said) in [
        (
            met(PlatformError::Offline(
                "the server was not found".to_owned(),
            )),
            "no connection",
        ),
        (
            met(PlatformError::NoAnswer("timed out".to_owned())),
            "no answer",
        ),
        (
            met(PlatformError::Unauthorised),
            "the key is no longer accepted",
        ),
        (
            met(PlatformError::RateLimited { retry_after: None }),
            "too many requests",
        ),
        (
            met(PlatformError::ServerFault(502)),
            "the server has a fault",
        ),
        (
            met(PlatformError::NotUnderstood(RAW.to_owned())),
            "the answer was not understood",
        ),
        (
            met(PlatformError::UnwritableWorkout(RAW.to_owned())),
            "the workout cannot be written for it",
        ),
        (
            SyncProblem::saying(K::Refused, "status 422"),
            "no reason given",
        ),
        (
            SyncProblem::saying(K::Refused, "start_date_local: Required"),
            "no reason given",
        ),
        (
            SyncProblem::saying(K::Refused, "name: must not be blank"),
            "no reason given",
        ),
        (
            SyncProblem::saying(K::Refused, "{\"error\": 1}"),
            "no reason given",
        ),
        (
            SyncProblem::saying(K::Refused, "duplicate of activity 12."),
            "duplicate of activity 12",
        ),
        (
            SyncProblem::saying(K::Local, RAW),
            "could not read the app's data",
        ),
        (
            SyncProblem::saying(K::Unreadable, "planned_session"),
            "this computer cannot read it, so it is held back",
        ),
        (SyncProblem::of(K::Earlier), "no reason given"),
        (
            SyncProblem {
                attempts: Some(5),
                ..SyncProblem::saying(K::NoAnswer, "it took too long")
            },
            "given up after 5 attempts, no answer",
        ),
    ] {
        assert_eq!(attempt(&problem), said, "{problem:?}");
    }
}

#[test]
fn what_is_amiss_with_a_device_is_a_sentence() {
    use coach_devices::control::ControlError as C;
    use coach_devices::hub::HubError as H;
    for error in [
        H::Unknown,
        H::InUse,
        H::NotConnected,
        H::NotATrainer,
        H::Incapable,
    ] {
        let text = said(error);
        assert!(text.ends_with('.'), "{text}");
    }
    for error in [
        C::NotConnected,
        C::Taken,
        C::NotSupported,
        C::InvalidParameter,
        C::OperationFailed,
        C::ControlNotPermitted,
        C::UnknownResult(5),
        C::Timeout,
        C::Overtaken,
        C::Transport(TransportError::Backend(RAW.to_owned())),
    ] {
        let text = said(AppError::NotReleased(error));
        assert!(
            text.starts_with("The trainer could not be released: ")
                && text.ends_with(". Unplug it for a moment.")
                && !text.contains("0x"),
            "{text}"
        );
    }
    assert_eq!(said(AppError::UnknownDevice), "The device is not known.");
    assert_eq!(said(AppError::Closed), "The app is closing.");
}
