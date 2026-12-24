//! Which workout to ride, and at which FTP.

use std::path::Path;

use coach_core::model::{Document, PlanFile};
use coach_core::units::Watts;
use coach_core::workout::intervals_icu::WorkoutDoc;
use coach_core::workout::{Limits, ResolvedTarget, ResolvedWorkout, Workout};

use crate::Result;

/// Stands between a plan file and the code of a workout in it.
const CODE_MARK: char = '#';

/// Reads the workout named on the command line: `plan.json#CODE`, a workout file,
/// or a file with an intervals.icu `workout_doc` or the event around it. It comes
/// as it is planned and in watts.
pub(super) fn load(name: &str, ftp: Option<Watts>) -> Result<(Workout, ResolvedWorkout)> {
    let (path, code) = match name.rsplit_once(CODE_MARK) {
        // A file may have the mark in its own name.
        Some((path, code)) if !Path::new(name).exists() => (path, Some(code)),
        _ => (name, None),
    };
    let (workout, file_ftp) = read(Path::new(path), code)?;
    let ftp = ftp
        .or(file_ftp)
        .ok_or("the workout is in percent of FTP: give yours with --ftp")?;
    let resolved = workout.resolve(ftp, &Limits::default())?;
    Ok((workout, resolved))
}

/// Whether it asks for power, which takes a trainer that can be controlled.
pub(super) fn needs_trainer(workout: &ResolvedWorkout) -> bool {
    workout
        .steps()
        .iter()
        .any(|step| step.target != ResolvedTarget::FreeRide)
}

fn read(path: &Path, code: Option<&str>) -> Result<(Workout, Option<Watts>)> {
    let file = path.display();
    let text = std::fs::read_to_string(path).map_err(|error| {
        format!("\"{file}\" cannot be read ({error}): give a workout file, or plan.json#CODE")
    })?;
    let json: serde_json::Value =
        serde_json::from_str(&text).map_err(|error| format!("{file} is not JSON: {error}"))?;
    // Our own files say what they are.
    if json.get("format").is_some() {
        let document = Document::from_json(&text).map_err(|error| format!("{file}: {error}"))?;
        return match (document, code) {
            (Document::Plan(plan), code) => pick(&plan, code)
                .map(|workout| (workout, None))
                .map_err(|error| format!("{file} {error}").into()),
            (Document::Workout(workout), None) => Ok((workout, None)),
            (Document::Workout(_), Some(_)) => {
                Err(format!("{file} is a single workout: it has no codes").into())
            }
        };
    }
    if code.is_some() {
        return Err(format!("{file} is not a plan: it has no codes").into());
    }
    read_intervals_icu(path, &json).map_err(|error| {
        format!("{file} is neither ours nor an intervals.icu workout: {error}").into()
    })
}

/// The workout of a plan with this code, in upper or lower case.
fn pick(plan: &PlanFile, code: Option<&str>) -> std::result::Result<Workout, String> {
    if let Some(workout) = code.and_then(|code| plan.workout(code)) {
        return Ok(workout.clone());
    }
    let codes: Vec<&str> = plan.workouts.iter().map(|w| w.code.as_str()).collect();
    let codes = codes.join(", ");
    Err(match code {
        Some(code) => format!("has no workout \"{code}\": it has {codes}"),
        None => format!("is a plan: add {CODE_MARK} and the code of a workout ({codes})"),
    })
}

fn read_intervals_icu(path: &Path, json: &serde_json::Value) -> Result<(Workout, Option<Watts>)> {
    let name = json
        .get("name")
        .and_then(|name| name.as_str())
        .map(str::to_owned)
        .or_else(|| Some(path.file_stem()?.to_string_lossy().into_owned()))
        .unwrap_or_default();
    let doc = json.get("workout_doc").unwrap_or(json);
    let doc = WorkoutDoc::from_json(&doc.to_string())?;
    Ok((doc.to_workout(name)?, doc.ftp()))
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    const PLAN: &str = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../examples/plans/ronde-van-vlaanderen.json"
    );
    const DOC: &str =
        r#"{"steps":[{"duration":600,"power":{"value":80,"units":"%ftp"}}],"ftp":200}"#;

    fn file(content: &str) -> tempfile::NamedTempFile {
        let file = tempfile::NamedTempFile::new().unwrap();
        std::fs::write(file.path(), content).unwrap();
        file
    }

    fn error(name: &str) -> String {
        load(name, Some(Watts(190))).unwrap_err().to_string()
    }

    #[test]
    fn a_workout_of_a_plan_is_named_by_its_code_and_needs_an_ftp() {
        let ss1 = format!("{PLAN}#ss1");
        let (_, workout) = load(&ss1, Some(Watts(190))).unwrap();
        assert_eq!(workout.name(), "Sweet spot 3 × 10");
        assert!(needs_trainer(&workout));
        assert!(load(&ss1, None).unwrap_err().to_string().contains("--ftp"));
        // Too low to be true.
        assert!(load(&ss1, Some(Watts(19))).is_err());
    }

    #[test]
    fn a_workout_file_is_ridden_as_it_is() {
        let workout = r#"{"format":"coach-workout","version":1,"name":"Easy","steps":[
            {"duration_s":600,"target":{"type":"free_ride"}}]}"#;
        let easy = file(workout);
        let path = easy.path().to_str().unwrap();
        let (_, workout) = load(path, Some(Watts(190))).unwrap();
        assert_eq!(workout.name(), "Easy");
        assert!(!needs_trainer(&workout));
        assert!(error(&format!("{path}#E")).contains("a single workout"));
    }

    #[test]
    fn a_file_is_a_document_or_the_event_around_it() {
        let doc = file(DOC);
        let path = doc.path().to_str().unwrap();
        let (_, workout) = load(path, None).unwrap();
        assert_eq!(workout.ftp(), Watts(200));
        assert_eq!(
            workout.steps()[0].target,
            ResolvedTarget::Steady(Watts(160))
        );
        // What is said on the command line wins.
        assert_eq!(load(path, Some(Watts(190))).unwrap().1.ftp(), Watts(190));

        let event = file(&format!(r#"{{"name":"Tempo","workout_doc":{DOC}}}"#));
        let (_, workout) = load(event.path().to_str().unwrap(), None).unwrap();
        assert_eq!(workout.name(), "Tempo");
    }

    #[test]
    fn what_cannot_be_ridden_is_explained() {
        let unknown = error(&format!("{PLAN}#SS9"));
        assert!(
            unknown.contains("no workout \"SS9\": it has E,"),
            "{unknown}"
        );
        assert!(error(PLAN).contains("is a plan: add #"));
        assert!(error("SS1").contains("plan.json#CODE"));

        let explained = |content: &str| error(file(content).path().to_str().unwrap());
        assert!(explained("not json").contains("not JSON"));
        assert!(explained(r#"{"steps":[{}]}"#).contains("intervals.icu"));
        let misspelt = explained(r#"{"format":"coach-workout","name":"x","stpes":[]}"#);
        assert!(
            misspelt.contains("stpes: is not a known field"),
            "{misspelt}"
        );
    }
}
