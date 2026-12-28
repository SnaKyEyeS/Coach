//! The file formats the coach writes, as it is told of them. The examples are
//! read by a test, so that they cannot drift from the code.

/// A workout.
pub(crate) const WORKOUT: &str = r#"A workout is a JSON object:

```json
{
  "name": "Sweet spot 3 x 10",
  "description": "Hard but steady.",
  "tags": ["sweet spot"],
  "steps": [
    {"duration_s": 600, "target": {"type": "ramp", "from": 45, "to": 70, "unit": "percent_ftp"}, "cue": "Warm-up"},
    {"repeat": 3, "steps": [
      {"duration_s": 600, "target": {"type": "range", "low": 87, "high": 92, "unit": "percent_ftp"}, "cue": "Sweet spot"},
      {"duration_s": 300, "target": {"type": "steady", "value": 50, "unit": "percent_ftp"}, "cue": "Easy"}
    ]},
    {"duration_s": 60, "target": {"type": "steady", "value": 250, "unit": "watts"}, "cadence_rpm": {"low": 60, "high": 70}},
    {"duration_s": 300, "target": {"type": "free_ride"}}
  ]
}
```

- `name` and `steps` are required; `description` and `tags` are optional.
- An element of `steps` is a step or a repeat (`repeat` times its own `steps`; repeats may nest).
- A step: `duration_s` in seconds, `target`, optionally `cue` (what the rider reads) and `cadence_rpm` (`low` and `high`).
- `target.type` is `steady` (`value`), `range` (`low`, `high`), `ramp` (`from`, `to`) or `free_ride` (no power asked). `unit` is `percent_ftp` (100 is FTP) or `watts`; prefer percent_ftp, so that the workout follows the rider's FTP.
- Any other field is an error.
"#;

/// A plan.
pub(crate) const PLAN: &str = r#"A plan is a JSON object, for `propose_plan`:

```json
{
  "format": "coach-plan",
  "version": 2,
  "name": "Spring",
  "goal": {"name": "Gran Fondo", "date": "2027-04-03", "notes": "160 km"},
  "weeks": 13,
  "phases": [{"name": "Base", "first_week": 1, "last_week": 4}],
  "notes": "Rest when ill.",
  "workouts": [
    {"code": "SS1", "workout": {"name": "Sweet spot 3 x 10", "steps": [
      {"duration_s": 600, "target": {"type": "steady", "value": 90, "unit": "percent_ftp"}}
    ]}}
  ],
  "sessions": [
    {"week": 1, "day": "tuesday", "workout": "SS1"},
    {"week": 1, "day": "saturday", "title": "Long ride", "duration_s": 9900, "notes": "Outdoors."},
    {"week": 4, "day": "thursday", "test": "ftp"}
  ]
}
```

- `name` and `weeks` are required. A plan has weeks, not dates: the goal's day is the one date it may have. Phases name their first and last week, are in order and do not overlap. Following a plan puts it on the calendar (`follow` of propose_plan, or follow_plan of propose): until then it is only written.
- A workout of the plan has a `code` of 1 to 16 letters, digits and +-_. and is written as `get_format` with kind `workout` says.
- A session names its workout by code, or carries a whole workout instead. An FTP test is `"test": "ftp"` in place of a workout: the rider chooses the protocol, and it decides the length. A session with neither needs a `title`, and may have a `duration_s`.
- Any other field is an error.
"#;

#[cfg(test)]
mod tests {
    use coach_core::model::PlanFile;
    use coach_core::workout::Workout;

    use super::*;

    fn example(text: &str) -> &str {
        let (_, rest) = text.split_once("```json\n").unwrap_or_default();
        rest.split_once("\n```").unwrap_or_default().0
    }

    #[test]
    fn the_examples_are_read() {
        assert_eq!(
            Workout::from_json(example(WORKOUT)).map(|w| w.steps.len()),
            Ok(4)
        );
        let plan = PlanFile::from_json(example(PLAN));
        assert_eq!(plan.map(|plan| plan.sessions.len()), Ok(3));
    }
}
