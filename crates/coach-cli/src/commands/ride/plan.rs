//! Which workout to ride, and at which FTP.

use std::path::Path;

use coach_core::units::Watts;
use coach_core::workout::intervals_icu::WorkoutDoc;
use coach_core::workout::library::SessionCode;
use coach_core::workout::{Limits, ResolvedTarget, ResolvedWorkout, Workout};

use crate::Result;

/// Reads the workout named on the command line: a session of the plan, or a file
/// with an intervals.icu `workout_doc` or the event around it.
pub(super) fn load(name: &str, ftp: Option<Watts>) -> Result<ResolvedWorkout> {
    let (workout, file_ftp) = match SessionCode::from_code(&name.to_uppercase()) {
        Some(session) => (session.workout(), None),
        None => read(Path::new(name))?,
    };
    let ftp = ftp
        .or(file_ftp)
        .ok_or("the workout is in percent of FTP: give yours with --ftp")?;
    Ok(workout.resolve(ftp, &Limits::default())?)
}

/// Whether it asks for power, which takes a trainer that can be controlled.
pub(super) fn needs_trainer(workout: &ResolvedWorkout) -> bool {
    workout
        .steps()
        .iter()
        .any(|step| step.target != ResolvedTarget::FreeRide)
}

fn read(path: &Path) -> Result<(Workout, Option<Watts>)> {
    let text = std::fs::read_to_string(path).map_err(|error| {
        let codes: Vec<&str> = SessionCode::ALL.iter().map(|s| s.code()).collect();
        format!(
            "\"{}\" is neither a session of the plan ({}) nor a file that can be read: {error}",
            path.display(),
            codes.join(", ")
        )
    })?;
    let bad = |error: &dyn std::fmt::Display| {
        format!(
            "{} is not an intervals.icu workout: {error}",
            path.display()
        )
    };
    let json: serde_json::Value = serde_json::from_str(&text).map_err(|e| bad(&e))?;
    let name = json
        .get("name")
        .and_then(|name| name.as_str())
        .map(str::to_owned)
        .or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let doc = json.get("workout_doc").unwrap_or(&json);
    let doc = WorkoutDoc::from_json(&doc.to_string()).map_err(|e| bad(&e))?;
    let workout = doc.to_workout(name).map_err(|e| bad(&e))?;
    Ok((workout, doc.ftp()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const DOC: &str =
        r#"{"steps":[{"duration":600,"power":{"value":80,"units":"%ftp"}}],"ftp":200}"#;

    fn file(content: &str) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), content).unwrap();
        file
    }

    #[test]
    fn a_session_of_the_plan_needs_an_ftp() {
        let workout = load("ss1", Some(Watts(190))).unwrap();
        assert_eq!(workout.name(), "Sweet spot 3 × 10");
        assert!(needs_trainer(&workout));
        assert!(load("SS1", None).unwrap_err().to_string().contains("--ftp"));
        // Too low to be true.
        assert!(load("SS1", Some(Watts(19))).is_err());
    }

    #[test]
    fn a_file_is_a_document_or_the_event_around_it() {
        let doc = file(DOC);
        let path = doc.path().to_str().unwrap();
        let workout = load(path, None).unwrap();
        assert_eq!(workout.ftp(), Watts(200));
        assert_eq!(
            workout.steps()[0].target,
            ResolvedTarget::Steady(Watts(160))
        );
        // What is said on the command line wins.
        assert_eq!(load(path, Some(Watts(190))).unwrap().ftp(), Watts(190));

        let event = file(&format!(r#"{{"name":"Tempo","workout_doc":{DOC}}}"#));
        let workout = load(event.path().to_str().unwrap(), None).unwrap();
        assert_eq!(workout.name(), "Tempo");
    }

    #[test]
    fn what_cannot_be_ridden_is_explained() {
        let error = load("SS9", Some(Watts(190))).unwrap_err().to_string();
        assert!(error.contains("SS1") && error.contains("SS9"), "{error}");
        let broken = file("not json");
        let error = load(broken.path().to_str().unwrap(), Some(Watts(190)));
        assert!(error.unwrap_err().to_string().contains("intervals.icu"));
    }
}
