//! One of everything that is stored, with every field filled: what the fixtures are
//! made of. The literals name every field on purpose, so that a new one does not
//! compile here until it is given a value.

use std::time::Duration;

use coach_core::metrics::PowerZones;
use coach_core::model::settings::{self, SettingValue};
use coach_core::model::{
    BestPower, Bike, Change, Conversation, CourseInfo, Decision, Device, DeviceRole, Draft,
    EntityLink, Fallen, FileSession, Follow, Former, Gearing, GoalEvent, HeartRateZones, Id,
    JournalStamp, KeptAttack, KeptBot, LastRace, LibraryWorkout, LogEntry, LookState, Message,
    PendingOperation, Phase, Plan, PlanDay, PlanFile, PlanSession, PlanWorkout, PlannedSession,
    PlannedTest, PlannedWorkout, ProblemKind, ProfileEntry, ProfileValue, Proposal, ProposalStatus,
    RaceFacts, Reversal, Ride, RideAnnotations, RideBar, RideFacts, RideLook, RideOrigin,
    SessionStatus, SettingChange, Sex, Source, Speaker, Standing, SyncOperation, SyncProblem,
    SyncState, Told, ToldAnnotations, WorkoutOrigin, WorkoutRef, ZoneBasis,
};
use coach_core::race::plan::{Attack, AttackStart, Style};
use coach_core::race::presets::{FieldLevel, Preset, Temper};
use coach_core::sample::Capability;
use coach_core::workout::{CadenceTarget, Node, PowerUnit, Repeat, Step, Target, Workout};
use jiff::Timestamp;
use jiff::civil::date;

use crate::{Entity, Error, Writer};

/// What a platform was told of a ride, with a value in every place.
fn told() -> ToldAnnotations {
    fn all<T: Clone>(value: T) -> Told<T> {
        Told {
            sent: Some(value.clone()),
            sending: Some(value.clone()),
            settled: Some(value.clone()),
            theirs: Some(value),
        }
    }
    ToldAnnotations {
        feel: all(2),
        exertion: all(7),
        note: all("Legs fine.".to_owned()),
        refused: Some(SyncProblem::saying(ProblemKind::Refused, "Not this one.")),
    }
}

/// When all of it was written: 2026-12-24T18:00:00Z.
pub(super) fn now() -> Timestamp {
    Timestamp::from_second(1_798_135_200).unwrap_or_default()
}

fn id<T>(name: &str) -> Id<T> {
    Id::derived(now(), name)
}

fn put<T: Entity>(
    writer: &mut Writer<'_>,
    name: &str,
    source: Source,
    data: T,
) -> Result<(), Error> {
    writer.create_as(id::<T>(name), source, data)?;
    Ok(())
}

/// A race with riders of every style and every start of an attack.
pub(super) fn last_race() -> LastRace {
    let starts = [
        AttackStart::DistanceM(9000.0),
        AttackStart::BeforeFinishM(2400.0),
        AttackStart::Climb(3),
    ];
    let attacks = starts.iter().zip(3..).map(|(start, number)| KeptAttack {
        id: format!("a{number}"),
        attack: Attack {
            start: *start,
            strength_percent_own_ftp: 160.0,
            duration_s: 45,
        },
    });
    let mut attacks: Vec<KeptAttack> = attacks.collect();
    let bots = Style::ALL.iter().zip(1..).map(|(style, number)| KeptBot {
        id: format!("r2-{number}"),
        name: style.label().to_owned(),
        level_percent: 90.0 + f64::from(number),
        mass_kg: Some(55.0),
        style: *style,
        attacks: core::mem::take(&mut attacks),
    });
    LastRace {
        preset: Preset {
            level: FieldLevel::Even,
            temper: Temper::Mixed,
        },
        is_customized: true,
        seed: 7,
        laps: 3,
        neutral_m: 1000,
        last_number: 5,
        bots: bots.collect(),
    }
}

/// A variant that is new does not compile here: put one into the samples, then name it.
#[expect(clippy::too_many_arguments, reason = "one for each type with variants")]
fn _every_variant_is_in_the_samples(
    change: &Change,
    link: EntityLink,
    reversal: &Reversal,
    value: &ProfileValue,
    setting: &SettingValue,
    target: Target,
    node: &Node,
    workout: &WorkoutRef,
    standing: Standing,
) {
    match change {
        Change::SetProfile(_)
        | Change::SetSetting(_)
        | Change::CreateSession(_)
        | Change::ReplaceSession { .. }
        | Change::MoveSession { .. }
        | Change::LinkRide { .. }
        | Change::RemoveSession { .. }
        | Change::CreateWorkout(_)
        | Change::ReplaceWorkout { .. }
        | Change::RemoveWorkout { .. }
        | Change::CreatePlan { .. }
        | Change::ReplacePlan { .. }
        | Change::RewritePlan { .. }
        | Change::RemovePlan { .. }
        | Change::FollowPlan { .. }
        | Change::StopPlan { .. }
        | Change::DuplicatePlan { .. }
        | Change::AddPlanSession(_)
        | Change::ChangePlanSession { .. }
        | Change::RemovePlanSession { .. } => {}
    }
    match standing {
        Standing::NotFollowed | Standing::Followed { .. } | Standing::Stopped { .. } => {}
    }
    match link {
        EntityLink::Workout(_)
        | EntityLink::Plan(_)
        | EntityLink::Session(_)
        | EntityLink::PlanSession(_)
        | EntityLink::Ride(_)
        | EntityLink::Course(_)
        | EntityLink::Proposal(_)
        | EntityLink::Conversation(_) => {}
    }
    match reversal {
        Reversal::Thing { .. } | Reversal::Setting { .. } => {}
    }
    match value {
        ProfileValue::Weight(_)
        | ProfileValue::Height(_)
        | ProfileValue::BirthYear(_)
        | ProfileValue::Sex(Sex::Female | Sex::Male)
        | ProfileValue::Ftp(_)
        | ProfileValue::IndoorFtp(_)
        | ProfileValue::MaxHeartRate(_)
        | ProfileValue::ThresholdHeartRate(_)
        | ProfileValue::RestingHeartRate(_)
        | ProfileValue::PowerZones(_)
        | ProfileValue::HeartRateZones(HeartRateZones {
            basis: ZoneBasis::Threshold | ZoneBasis::Max,
            upper_percent: _,
        }) => {}
    }
    match setting {
        SettingValue::Bool(_)
        | SettingValue::Integer(_)
        | SettingValue::Number(_)
        | SettingValue::Text(_) => {}
    }
    match target {
        Target::Steady { .. } | Target::Range { .. } | Target::Ramp { .. } | Target::FreeRide => {}
    }
    match node {
        Node::Step(_) | Node::Repeat(_) => {}
    }
    match workout {
        WorkoutRef::Code(_) | WorkoutRef::Inline(_) => {}
    }
}

fn workout(name: &str) -> Workout {
    let step = |target, cadence, cue: Option<&str>| {
        Node::Step(Step {
            duration: Duration::from_millis(300_500),
            target,
            cue: cue.map(str::to_owned),
            cadence,
            repeat: None,
            set: None,
        })
    };
    let (percent, watts) = (PowerUnit::PercentFtp, PowerUnit::Watts);
    Workout {
        name: name.to_owned(),
        description: "Everything a workout can have.".to_owned(),
        tags: vec!["tempo".to_owned(), "indoor".to_owned()],
        steps: vec![
            step(
                Target::Ramp {
                    from: 45.0,
                    to: 72.5,
                    unit: percent,
                },
                None,
                Some("Warm up"),
            ),
            Node::Repeat(Repeat {
                times: 3,
                steps: vec![
                    step(
                        Target::Steady {
                            value: 171.0,
                            unit: watts,
                        },
                        Some(CadenceTarget::between(85.0, 95.0)),
                        None,
                    ),
                    step(
                        Target::Range {
                            low: 50.0,
                            high: 60.0,
                            unit: percent,
                        },
                        Some(CadenceTarget::exactly(90.0)),
                        Some("Easy"),
                    ),
                ],
            }),
            step(Target::FreeRide, None, None),
        ],
    }
}

fn session(title: &str) -> PlannedSession {
    PlannedSession {
        date: date(2026, 12, 26),
        title: title.to_owned(),
        plan: Some(id("plan")),
        slot: Some(id("slot")),
        workout: Some(PlannedWorkout {
            origin: Some(WorkoutOrigin {
                id: id("workout"),
                revision: 1,
            }),
            workout: workout("Sweet spot"),
        }),
        test: None,
        duration_s: None,
        notes: "Indoors.".to_owned(),
        status: SessionStatus::Planned,
        ride: None,
        moved_from: Some(date(2026, 12, 25)),
        day_before_ride: Some(date(2026, 12, 25)),
        held_by_plan: true,
    }
}

fn plan(name: &str) -> Plan {
    Plan {
        name: name.to_owned(),
        goal: Some(GoalEvent {
            name: "A long day out".to_owned(),
            date: Some(date(2027, 4, 3)),
            notes: "160 km".to_owned(),
        }),
        weeks: 17,
        phases: vec![Phase {
            name: "Base".to_owned(),
            first_week: 1,
            last_week: 8,
            notes: "Easy kilometres.".to_owned(),
        }],
        notes: "Eat enough.".to_owned(),
        standing: Standing::Followed {
            starts: date(2026, 12, 21),
            from_week: 3,
        },
    }
}

fn plan_session(title: &str) -> PlanSession {
    let planned = session(title);
    PlanSession {
        plan: id("plan"),
        week: 3,
        day: PlanDay::Saturday,
        title: planned.title,
        workout: planned.workout,
        test: None,
        duration_s: None,
        notes: planned.notes,
    }
}

fn plan_file() -> PlanFile {
    let plan = plan("Another plan");
    let session = |workout, title: Option<&str>, duration_s| FileSession {
        week: 4,
        day: PlanDay::Saturday,
        title: title.map(str::to_owned),
        workout,
        test: None,
        duration_s,
        notes: "Steady.".to_owned(),
    };
    PlanFile {
        format: Default::default(),
        version: Default::default(),
        name: plan.name,
        goal: plan.goal,
        weeks: plan.weeks,
        phases: plan.phases,
        notes: plan.notes,
        workouts: vec![PlanWorkout {
            code: "SS2".to_owned(),
            workout: workout("Sweet spot two"),
        }],
        sessions: vec![
            session(Some(WorkoutRef::Code("SS2".to_owned())), None, None),
            session(
                Some(WorkoutRef::Inline(workout("Once"))),
                Some("Once"),
                None,
            ),
            session(None, Some("Outdoors"), Some(5400)),
            FileSession {
                test: Some(PlannedTest::Ftp),
                ..session(None, None, None)
            },
        ],
    }
}

fn library(code: &str) -> LibraryWorkout {
    LibraryWorkout {
        code: Some(code.to_owned()),
        plan: Some(id("plan")),
        workout: workout("Sweet spot"),
    }
}

fn ride(origin: RideOrigin, directory: &str) -> Ride {
    Ride {
        directory: directory.to_owned(),
        origin,
        journal: JournalStamp {
            bytes: 123_456,
            modified: now(),
        },
        facts: RideFacts {
            started_at: now(),
            date: date(2026, 12, 24),
            workout: Some("Sweet spot".to_owned()),
            elapsed_s: 3700,
            timer_s: 3600,
            distance_m: Some(30_123.4),
            ascent_m: Some(210.5),
            work_kj: 612.3,
            average_power_w: Some(170.1),
            normalized_power_w: Some(178.9),
            max_power_w: Some(512.0),
            average_heart_rate: Some(148.2),
            max_heart_rate: Some(171.0),
            average_cadence: Some(88.8),
            intensity: Some(0.94),
            load: Some(88.4),
            zone_seconds: [600, 1200, 900, 600, 200, 60, 40],
            shape: vec![
                RideBar {
                    seconds: 60,
                    watts: Some(150.5),
                },
                RideBar {
                    seconds: 60,
                    watts: None,
                },
            ],
            best_powers: vec![BestPower {
                seconds: 1200,
                watts: 185.5,
            }],
            ftp_w: 190,
            weight_kg: Some(60.0),
            race: Some(RaceFacts {
                rank: 7,
                riders: 12,
                is_finished: true,
            }),
        },
        annotations: RideAnnotations {
            title: Some("Before dinner".to_owned()),
            rpe: Some(7),
            feel: Some(4),
            note: "Good legs.".to_owned(),
            course: Some(id("course")),
            world: Some("holloway".to_owned()),
        },
        look: (origin == RideOrigin::App).then(|| RideLook {
            retried: true,
            state: LookState::Ready,
            text: "A steady ride.".to_owned(),
            at: now(),
            conversation: Some(id("conversation")),
        }),
        link_refused: true,
    }
}

fn changes() -> Vec<Change> {
    let revision = Some(1);
    let setting = |key: &str, value| {
        Change::SetSetting(SettingChange {
            key: key.to_owned(),
            value,
        })
    };
    vec![
        Change::SetProfile(ProfileEntry {
            from: date(2027, 1, 1),
            value: ProfileValue::Ftp(205),
            note: "Ramp test.".to_owned(),
        }),
        setting("ride.auto_pause", SettingValue::Bool(false)),
        setting("interface.zoom", SettingValue::Integer(110)),
        Change::CreateSession(PlannedSession {
            slot: None,
            ..session("New")
        }),
        Change::ReplaceSession {
            id: id("session"),
            revision,
            session: session("Other"),
        },
        Change::MoveSession {
            id: id("session"),
            revision,
            to: date(2026, 12, 28),
        },
        Change::RemoveSession {
            id: id("session"),
            revision,
        },
        Change::LinkRide {
            id: id("session"),
            revision,
            ride: id("ride"),
        },
        Change::CreateWorkout(library("SS3")),
        Change::ReplaceWorkout {
            id: id("workout"),
            revision,
            workout: library("SS1"),
        },
        Change::RemoveWorkout {
            id: id("workout"),
            revision,
        },
        Change::CreatePlan {
            plan: plan_file(),
            follow: Some(Follow {
                starts: Some(date(2027, 1, 4)),
                ends_on_goal: false,
                from_week: Some(2),
            }),
        },
        Change::ReplacePlan {
            id: id("plan"),
            revision,
            plan: Plan {
                standing: Standing::Stopped { after_week: 2 },
                ..plan("Renamed")
            },
        },
        Change::RemovePlan {
            id: id("plan"),
            revision,
        },
        Change::RewritePlan {
            id: id("plan"),
            revision,
            plan: plan_file(),
            follow: Some(Follow {
                starts: None,
                ends_on_goal: true,
                from_week: Some(2),
            }),
        },
        Change::FollowPlan {
            id: id("plan"),
            revision,
            follow: Follow {
                starts: None,
                ends_on_goal: true,
                from_week: None,
            },
        },
        Change::StopPlan {
            id: id("plan"),
            revision,
        },
        Change::DuplicatePlan {
            id: id("plan"),
            revision,
            name: Some("Again".to_owned()),
        },
        Change::AddPlanSession(plan_session("Added")),
        Change::ChangePlanSession {
            id: id("slot"),
            revision,
            session: plan_session("Changed"),
        },
        Change::RemovePlanSession {
            id: id("slot"),
            revision,
        },
    ]
}

fn proposal(status: ProposalStatus) -> Proposal {
    let thing = |before, after| Reversal::Thing {
        kind: "plan".to_owned(),
        id: id::<Plan>("plan").to_string(),
        before,
        after,
    };
    let setting = |before, after| Reversal::Setting {
        key: "interface.zoom".to_owned(),
        before,
        after,
    };
    let former = Former {
        source: Source::User,
        created_at: now(),
        revision: 1,
        data: serde_json::to_value(plan("Before")).unwrap_or_default(),
    };
    Proposal {
        draft: Draft {
            changes: changes(),
            reason: "The legs say so.".to_owned(),
            evidence: vec!["Three good weeks.".to_owned()],
            about: Some(EntityLink::Ride(id("ride"))),
            expires_at: Some(now()),
        },
        fallen: vec![Fallen {
            place: 40,
            change: Change::SetProfile(ProfileEntry {
                from: date(2026, 12, 24),
                value: ProfileValue::Ftp(200),
                note: String::new(),
            }),
            because: "A newer one says otherwise.".to_owned(),
        }],
        status,
        decision: (status != ProposalStatus::Pending).then(|| Decision {
            told: status == ProposalStatus::Declined,
            at: now(),
            note: "Fine.".to_owned(),
            closed_because: "A newer one took its place.".to_owned(),
            without_asking: true,
            created: vec![EntityLink::Session(id("session"))],
            reversal: vec![
                thing(Some(former), Some(2)),
                thing(None, None),
                setting(None, SettingValue::Text("a".to_owned())),
                setting(Some(SettingValue::Number(1.5)), SettingValue::Bool(true)),
            ],
            undone_at: Some(now()),
        }),
    }
}

fn profile() -> Vec<ProfileValue> {
    let heart_rate = |basis| {
        ProfileValue::HeartRateZones(HeartRateZones {
            basis,
            upper_percent: vec![68.0, 83.0, 94.0, 105.0],
        })
    };
    vec![
        ProfileValue::Weight(60.5),
        ProfileValue::Height(170.0),
        ProfileValue::BirthYear(1990),
        ProfileValue::Sex(Sex::Female),
        ProfileValue::Sex(Sex::Male),
        ProfileValue::Ftp(190),
        ProfileValue::IndoorFtp(Some(185)),
        ProfileValue::IndoorFtp(None),
        ProfileValue::MaxHeartRate(188),
        ProfileValue::ThresholdHeartRate(170),
        ProfileValue::RestingHeartRate(50),
        ProfileValue::PowerZones(PowerZones::default()),
        heart_rate(ZoneBasis::Threshold),
        heart_rate(ZoneBasis::Max),
    ]
}

/// Writes all of it.
pub(super) fn write(writer: &mut Writer<'_>) -> Result<(), Error> {
    use Source::{App, Coach, Import, Sync, User};

    for (index, value) in profile().into_iter().enumerate() {
        let entry = ProfileEntry {
            // A day each: no two of one figure on the same.
            from: date(2026, 12, 1).saturating_add(jiff::Span::new().days(index as i64)),
            value,
            note: "As measured.".to_owned(),
        };
        put(writer, &format!("profile {index}"), User, entry)?;
    }
    put(
        writer,
        "bike",
        User,
        Bike {
            name: "Road bike".to_owned(),
            mass_kg: 8.4,
            drag_area_m2: 0.32,
            rolling_resistance: 0.004,
            drivetrain_efficiency: 0.976,
            wheel_circumference_mm: 2136,
            gearing: Some(Gearing {
                chainrings: vec![34, 50],
                sprockets: vec![11, 13, 15, 17, 19, 21, 24, 28],
            }),
            is_default: true,
        },
    )?;
    put(
        writer,
        "device",
        App,
        Device {
            address: "00:11:22:33:44:55".to_owned(),
            name: "Everything".to_owned(),
            label: Some("Mine".to_owned()),
            capabilities: vec![
                Capability::Power,
                Capability::Cadence,
                Capability::HeartRate,
                Capability::Speed,
                Capability::Temperature,
                Capability::TrainerControl,
            ],
            roles: vec![
                DeviceRole::PowerReference,
                DeviceRole::Trainer,
                DeviceRole::HeartRate,
                DeviceRole::Cadence,
            ],
            last_seen: Some(now()),
            battery_percent: Some(80),
        },
    )?;
    put(writer, "plan", Coach, plan("To the goal"))?;
    put(writer, "workout", Import, library("SS1"))?;
    let course = CourseInfo {
        name: "Round the lake".to_owned(),
        file: "lake.gpx".to_owned(),
        length_m: 21_000.5,
        ascent_m: 140.0,
        note: "Windy.".to_owned(),
    };
    put(writer, "course", Import, course)?;
    put(
        writer,
        "ride",
        App,
        ride(RideOrigin::App, "2026-12-24T18-00-00Z"),
    )?;
    let imported = ride(RideOrigin::Import, "2026-12-20T09-00-00Z");
    put(writer, "imported", Import, imported)?;

    put(writer, "slot", Coach, plan_session("Sweet spot"))?;
    put(writer, "session", Coach, session("Sweet spot"))?;
    let done = PlannedSession {
        status: SessionStatus::Done,
        ride: Some(id("ride")),
        ..session("Done")
    };
    put(writer, "session done", Sync, done)?;
    let skipped = PlannedSession {
        status: SessionStatus::Skipped,
        // Only one without a workout says how long it takes.
        workout: None,
        duration_s: Some(3600),
        ..session("Skipped")
    };
    put(writer, "session skipped", User, skipped)?;
    let test = PlannedSession {
        workout: None,
        test: Some(PlannedTest::Ftp),
        ..session("FTP test")
    };
    put(writer, "session test", User, test)?;

    for (name, status) in [
        ("proposal", ProposalStatus::Pending),
        ("accepted", ProposalStatus::Accepted),
        ("declined", ProposalStatus::Declined),
        ("expired", ProposalStatus::Expired),
    ] {
        put(writer, name, Coach, proposal(status))?;
    }
    let conversation = Conversation {
        taken_up: true,
        title: "How was my week?".to_owned(),
        backend_session: Some("a session of the chat".to_owned()),
        backend_provider: None,
        ride: Some(id("ride")),
        told: Some("Today is Thursday 2026-12-24.\n".to_owned()),
    };
    put(writer, "conversation", User, conversation)?;
    for (name, speaker) in [
        ("asked", Speaker::Rider),
        ("answered", Speaker::Coach),
        ("noted", Speaker::App),
    ] {
        let message = Message {
            conversation: id("conversation"),
            speaker,
            text: "Words.\nMore words.".to_owned(),
            proposals: vec![id("proposal")],
            looked: Some("Looked at your calendar".to_owned()),
        };
        put(writer, name, User, message)?;
    }
    let links = [
        EntityLink::PlanSession(id("slot")),
        EntityLink::Workout(id("workout")),
        EntityLink::Plan(id("plan")),
        EntityLink::Session(id("session")),
        EntityLink::Ride(id("ride")),
        EntityLink::Course(id("course")),
        EntityLink::Proposal(id("proposal")),
        EntityLink::Conversation(id("conversation")),
    ];
    let note = LogEntry {
        date: date(2026, 12, 24),
        text: "Why it is so.".to_owned(),
        links: links.to_vec(),
    };
    put(writer, "note", Coach, note)?;
    for (index, (entity, operation)) in links
        .into_iter()
        .zip(
            [
                SyncOperation::Push,
                SyncOperation::Remove,
                SyncOperation::Annotate,
            ]
            .into_iter()
            .cycle(),
        )
        .enumerate()
    {
        let state = SyncState {
            target: "somewhere".to_owned(),
            entity,
            remote_id: Some("42".to_owned()),
            content_hash: Some("abc".to_owned()),
            last_sync: Some(now()),
            told: Some(told()),
            pending: Some(PendingOperation {
                operation,
                since: now(),
                attempts: 2,
                not_before: Some(now()),
            }),
            upload: Some("123".to_owned()),
            last_error: Some(SyncProblem {
                attempts: Some(2),
                ..SyncProblem::saying(ProblemKind::Refused, "Not now.")
            }),
        };
        put(writer, &format!("sync {index}"), App, state)?;
    }
    put(writer, "last race", User, last_race())?;
    for spec in settings::ALL {
        writer.set_setting(User, spec.key, &spec.default_value())?;
    }
    Ok(())
}
