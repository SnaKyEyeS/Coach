#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use core::time::Duration;

use super::*;

fn step(minutes: u64, percent: f64, cue: &str) -> Step {
    Step::new(Duration::from_secs(minutes * 60), Target::percent(percent)).with_cue(cue)
}

/// Warm-up, 3 × (work, rest), cool-down.
fn sweet() -> Workout {
    Workout::new("Sweet")
        .step(step(12, 60.0, "Warm-up"))
        .repeat(3, &[step(10, 90.0, "Work"), step(5, 55.0, "Easy")])
        .step(step(8, 50.0, "Cool-down"))
}

/// A repeat within a repeat.
fn nested() -> Workout {
    let inner = Repeat {
        times: 3,
        steps: vec![step(1, 120.0, "Hard").into(), step(1, 50.0, "Off").into()],
    };
    Workout::new("Nested").nest(2, vec![inner.into(), step(4, 55.0, "Between").into()])
}

/// The number of the step with this cue, or of the repeat that holds it.
fn id(draft: &WorkoutDraft, cue: &str) -> NodeId {
    draft
        .places()
        .iter()
        .find(|place| matches!(&place.node.item, Item::Step(s) if s.cue.as_deref() == Some(cue)))
        .map(|place| place.node.id)
        .unwrap_or_else(|| panic!("no step {cue}"))
}

fn holder(draft: &WorkoutDraft, cue: &str) -> NodeId {
    draft
        .place(id(draft, cue))
        .and_then(|p| p.parent)
        .expect("in a repeat")
}

/// The list as words: cues, repeats in brackets.
fn told(draft: &WorkoutDraft) -> String {
    fn walk(nodes: &[DraftNode]) -> Vec<String> {
        nodes
            .iter()
            .map(|node| match &node.item {
                Item::Step(step) => step.cue.clone().unwrap_or_else(|| "-".into()),
                Item::Repeat { times, steps } => format!("{times}x({})", walk(steps).join(" ")),
            })
            .collect()
    }
    walk(draft.steps()).join(" ")
}

#[test]
fn a_draft_is_the_workout_it_was_made_of() {
    for workout in [sweet(), nested(), Workout::default()] {
        assert_eq!(WorkoutDraft::from(&workout).workout(), workout);
    }
}

#[test]
fn a_change_to_a_nested_step_keeps_the_rest() {
    let mut draft = WorkoutDraft::from(&nested());
    let off = id(&draft, "Off");
    draft.step_mut(off).unwrap().duration = Duration::from_secs(90);
    let mut wanted = nested();
    let Node::Repeat(outer) = &mut wanted.steps[0] else {
        panic!()
    };
    let Node::Repeat(inner) = &mut outer.steps[0] else {
        panic!()
    };
    let Node::Step(second) = &mut inner.steps[1] else {
        panic!()
    };
    second.duration = Duration::from_secs(90);
    assert_eq!(draft.workout(), wanted);
}

#[test]
fn the_presets_are_workouts_of_their_own() {
    let mut draft = WorkoutDraft {
        name: "All".into(),
        ..WorkoutDraft::default()
    };
    let mut last = None;
    for preset in Preset::ALL {
        last = Some(draft.add(preset, last));
    }
    assert_eq!(draft.problems(), []);
    assert_eq!(told(&draft), "Warm-up - - 4x(Work Easy) Cool-down -");
    assert_eq!(
        draft.workout().duration(),
        Duration::from_secs((10 + 10 + 5 + 28 + 10 + 10) * 60)
    );
}

#[test]
fn a_step_is_added_after_the_chosen_one_and_intervals_never_inside_a_repeat() {
    let mut draft = WorkoutDraft::from(&sweet());
    let work = id(&draft, "Work");
    draft.add(Preset::Steady, Some(work));
    assert_eq!(told(&draft), "Warm-up 3x(Work - Easy) Cool-down");
    draft.add(Preset::Intervals, Some(work));
    assert_eq!(
        told(&draft),
        "Warm-up 3x(Work - Easy) 4x(Work Easy) Cool-down"
    );
    let into = holder(&draft, "Easy");
    assert!(draft.add_into(Preset::FreeRide, into).is_some());
    assert!(draft.add_into(Preset::Intervals, into).is_none());
    assert!(told(&draft).starts_with("Warm-up 3x(Work - Easy -)"));
}

#[test]
fn removing_the_last_step_of_a_repeat_removes_it() {
    let mut draft = WorkoutDraft::from(&sweet());
    let (work, easy, cool) = (
        id(&draft, "Work"),
        id(&draft, "Easy"),
        id(&draft, "Cool-down"),
    );
    assert_eq!(draft.remove(work), Some(Some(easy)));
    assert_eq!(draft.remove(easy), Some(Some(cool)));
    assert_eq!(told(&draft), "Warm-up Cool-down");
    assert_eq!(draft.remove(easy), None);
}

#[test]
fn a_duplicate_has_numbers_of_its_own() {
    let mut draft = WorkoutDraft::from(&sweet());
    let repeat = holder(&draft, "Work");
    let copy = draft.duplicate(repeat).unwrap();
    assert_ne!(copy, repeat);
    assert_eq!(
        told(&draft),
        "Warm-up 3x(Work Easy) 3x(Work Easy) Cool-down"
    );
    let ids: std::collections::BTreeSet<_> = draft.places().iter().map(|p| p.node.id).collect();
    assert_eq!(ids.len(), draft.places().len());
}

#[test]
fn a_repeat_is_made_of_one_step_but_never_inside_a_repeat() {
    let mut draft = WorkoutDraft::from(&sweet());
    let (warm, work) = (id(&draft, "Warm-up"), id(&draft, "Work"));
    assert!(!draft.group(work));
    assert!(!draft.group(holder(&draft, "Work")));
    assert!(draft.group(warm));
    assert_eq!(told(&draft), "2x(Warm-up) 3x(Work Easy) Cool-down");
    let repeat = holder(&draft, "Work");
    assert_eq!(draft.ungroup(repeat), Some(work));
    assert_eq!(told(&draft), "2x(Warm-up) Work Easy Cool-down");
    assert_eq!(draft.ungroup(work), None);
}

#[test]
fn a_node_is_carried_where_it_may_go() {
    let mut draft = WorkoutDraft::from(&sweet());
    let (warm, easy, cool) = (
        id(&draft, "Warm-up"),
        id(&draft, "Easy"),
        id(&draft, "Cool-down"),
    );
    let work = id(&draft, "Work");
    let repeat = holder(&draft, "Work");
    assert!(draft.carry(easy, Some(work), None));
    assert_eq!(told(&draft), "Warm-up 3x(Easy Work) Cool-down");
    assert!(draft.carry(warm, None, Some(repeat)));
    assert_eq!(told(&draft), "3x(Easy Work Warm-up) Cool-down");
    assert!(draft.carry(warm, Some(repeat), None));
    assert_eq!(told(&draft), "Warm-up 3x(Easy Work) Cool-down");
    // A repeat does not go into another, nor into itself.
    let other = draft.add(Preset::Intervals, Some(cool));
    assert!(!draft.carry(other, None, Some(repeat)));
    assert!(!draft.carry(repeat, Some(work), None));
    assert!(!draft.carry(repeat, None, Some(repeat)));
    assert!(draft.carry(other, Some(warm), None));
    assert_eq!(
        told(&draft),
        "4x(Work Easy) Warm-up 3x(Easy Work) Cool-down"
    );
}

#[test]
fn a_repeat_emptied_by_carrying_is_gone() {
    let mut draft = WorkoutDraft::from(&sweet());
    let (work, easy) = (id(&draft, "Work"), id(&draft, "Easy"));
    assert!(draft.carry(work, None, None));
    assert!(draft.carry(easy, None, None));
    assert_eq!(told(&draft), "Warm-up Cool-down Work Easy");
}

#[test]
fn a_nudge_goes_one_place_and_leaves_a_repeat_at_its_end() {
    let mut draft = WorkoutDraft::from(&sweet());
    let (warm, easy) = (id(&draft, "Warm-up"), id(&draft, "Easy"));
    assert!(!draft.nudge(warm, false));
    assert!(draft.nudge(warm, true));
    assert_eq!(told(&draft), "3x(Work Easy) Warm-up Cool-down");
    assert!(draft.nudge(easy, false));
    assert_eq!(told(&draft), "3x(Easy Work) Warm-up Cool-down");
    assert!(draft.nudge(easy, false));
    assert_eq!(told(&draft), "Easy 3x(Work) Warm-up Cool-down");
    let work = id(&draft, "Work");
    assert!(draft.nudge(work, true));
    assert_eq!(told(&draft), "Easy Work Warm-up Cool-down");
}

#[test]
fn what_is_wrong_is_at_its_node_in_the_words_of_the_check() {
    let mut draft = WorkoutDraft::from(&sweet());
    assert_eq!(draft.problems(), []);
    let easy = id(&draft, "Easy");
    let step = draft.step_mut(easy).unwrap();
    step.duration = Duration::ZERO;
    step.target = Target::percent(250.0);
    draft.name.clear();
    let problems = draft.problems();
    let told: Vec<_> = problems
        .iter()
        .map(|p| (p.node, p.field.as_str(), p.message.as_str()))
        .collect();
    assert_eq!(
        told,
        [
            (None, "name", "must not be empty"),
            (Some(easy), "duration_s", "lasts 0 s, outside 1 s to 6 h"),
            (
                Some(easy),
                "target",
                "asks for 250 % of FTP, above the cap of 200 %"
            ),
        ]
    );
    let repeat = holder(&draft, "Work");
    draft.set_times(repeat, 0);
    assert!(
        draft
            .problems()
            .iter()
            .any(|p| p.node == Some(repeat) && p.field == "repeat")
    );
    let empty = WorkoutDraft::default().problems();
    assert!(empty.iter().any(|p| p.node.is_none() && p.field == "steps"));
}

#[test]
fn kinds_and_units_keep_the_effort() {
    let steady = Target::percent(90.0);
    let range = TargetKind::Range.convert(steady);
    assert_eq!(range, Target::percent_range(87.0, 93.0));
    assert_eq!(TargetKind::Steady.convert(range), steady);
    assert_eq!(
        TargetKind::Ramp.convert(steady),
        Target::percent_ramp(80.0, 100.0)
    );
    // Near an end of what may be asked for.
    assert_eq!(
        TargetKind::Range.convert(Target::percent(199.0)),
        Target::percent_range(196.0, 200.0)
    );
    assert_eq!(
        TargetKind::Ramp.convert(Target::percent(5.0)),
        Target::percent_ramp(1.0, 15.0)
    );
    let ramp = Target::percent_ramp(70.0, 45.0);
    assert_eq!(
        TargetKind::Range.convert(ramp),
        Target::percent_range(45.0, 70.0)
    );
    assert_eq!(TargetKind::Steady.convert(ramp), Target::percent(58.0));
    assert_eq!(
        TargetKind::Steady.convert(Target::FreeRide),
        Target::percent(65.0)
    );
    let watts = converted(
        Target::percent_range(87.0, 92.0),
        PowerUnit::Watts,
        Watts(210),
    );
    assert_eq!(
        watts,
        Target::Range {
            low: 183.0,
            high: 193.0,
            unit: PowerUnit::Watts
        }
    );
    assert_eq!(
        converted(watts, PowerUnit::PercentFtp, Watts(210)),
        Target::percent_range(87.0, 92.0)
    );
}

#[test]
fn dragged_values_snap() {
    let most = Duration::from_secs(6 * 3600);
    let seconds = |s| snapped_length(s, most).as_secs();
    assert_eq!(seconds(44.0), 30);
    assert_eq!(seconds(46.0), 60);
    assert_eq!(seconds(-5.0), 30);
    assert_eq!(seconds(584.0), 570);
    assert_eq!(seconds(595.0), 600);
    assert_eq!(seconds(689.0), 660);
    assert_eq!(seconds(1e9), 6 * 3600);
    assert_eq!(snapped_value(90.4, PowerUnit::PercentFtp), 90.0);
    assert_eq!(snapped_value(192.6, PowerUnit::Watts), 195.0);
}

#[test]
fn what_is_absurdly_often_is_not_laid_out_for_ever() {
    let mut draft = WorkoutDraft::from(&nested());
    let outer = draft.steps()[0].id;
    draft.set_times(outer, u32::MAX);
    assert!(draft.laid_out().len() <= MOST_LAID_OUT + 8);
    let empty = WorkoutDraft::from(&Workout::new("e").nest(u32::MAX, Vec::new()));
    assert_eq!(empty.laid_out(), []);
}
