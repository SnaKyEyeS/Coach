//! Whole sessions on simulated devices, in simulated time: what the task around
//! the state machine adds, and what ends up on disk.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use coach_core::codec::ftms::{ControlPointCommand, ResultCode};
use coach_core::units::Watts;
use coach_core::workout::library::SessionCode;
use coach_core::workout::{Limits, Step, Target, Workout};
use coach_devices::control::{ControlError, ControlSettings, ReleaseStep, Released};
use coach_devices::transport::Transport;
use coach_devices::transport::sim::{HEART_RATE, PEDALS, SimTransport, TRAINER};
use coach_record::journal::{
    AnswerResult, Body, ControlState, Entry, FinishCause, ReferenceReason, TrainerCommand,
};
use coach_record::store::{RideDir, RideStore};
use coach_record::{RideSummary, summarise};
use coach_session::{
    Alert, Connector, LinkState, Outcome, PauseCause, RideCommand, RideConfig, RideSnapshot,
    RideState, Roles, Session, SessionError, Setup, SleepMeter, StartError, WallClock,
    recover_unfinished,
};
use fitparser::profile::MesgNum;
use fitparser::{FitDataRecord, Value};

const FTP: Watts = Watts(190);

/// A computer put to sleep by hand.
#[derive(Default)]
struct Sleep(AtomicU64);

impl SleepMeter for Sleep {
    fn slept(&self) -> Duration {
        Duration::from_secs(self.0.load(Ordering::Relaxed))
    }
}

struct Bench {
    sim: SimTransport,
    store: RideStore,
    sleep: Arc<Sleep>,
    _root: tempfile::TempDir,
}

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

fn short() -> Workout {
    Workout::new("Short")
        .step(Step::new(minutes(3), Target::percent(60.0)))
        .step(Step::new(minutes(1), Target::FreeRide))
        .step(Step::new(minutes(3), Target::percent(90.0)))
}

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        Self {
            sim: SimTransport::new(3),
            store: RideStore::new(root.path().join("rides")),
            sleep: Arc::default(),
            _root: root,
        }
    }

    async fn setup(&self, workout: &Workout) -> Setup {
        let transport: Arc<dyn Transport> = Arc::new(self.sim.clone());
        let mut scan = transport.scan().await.unwrap();
        // These tests spell out the ladder from the standard's own way downwards,
        // whatever the default order is; the default is tested in coach-devices.
        let control = ControlSettings {
            release_order: vec![
                ReleaseStep::Reset,
                ReleaseStep::Stop,
                ReleaseStep::LowestPower,
                ReleaseStep::LevelRoad,
            ],
            ..ControlSettings::default()
        };
        let mut connector = Connector::new(Arc::clone(&transport)).with_control(control);
        for _ in 0..3 {
            let discovery = scan.recv().await.unwrap();
            connector.connect(&discovery).await.unwrap();
        }
        Setup {
            workout: workout.resolve(FTP, &Limits::default()).unwrap(),
            gathered: connector.finish(),
            roles: Roles::default(),
            config: RideConfig {
                weight_kg: Some(60.0),
                ..RideConfig::default()
            },
            wall_clock: WallClock {
                now: "2026-12-26T17:00:00Z".parse().unwrap(),
                utc_offset_s: Some(3600),
            },
            sleep: self.sleep.clone(),
            store: self.store.clone(),
        }
    }

    async fn ride(&self, workout: &Workout) -> Session {
        Session::start(self.setup(workout).await).await.unwrap()
    }

    fn commands(&self) -> Vec<ControlPointCommand> {
        self.sim
            .control_writes(TRAINER)
            .iter()
            .map(|data| ControlPointCommand::parse(data).unwrap())
            .collect()
    }

    /// The trainer holds nothing, because the last thing it was told is a way of
    /// letting go, and nothing is connected any more.
    fn assert_free(&self, case: &str) {
        let last = self.commands().pop();
        assert!(
            matches!(
                last,
                Some(ControlPointCommand::Reset | ControlPointCommand::StopOrPause(_))
            ),
            "{case}: {last:?}"
        );
        assert_eq!(self.sim.load(), None, "{case}");
        self.assert_disconnected(case);
    }

    fn assert_disconnected(&self, case: &str) {
        for name in [TRAINER, PEDALS, HEART_RATE] {
            assert!(!self.sim.is_connected(name), "{case}: {name}");
        }
    }
}

async fn seconds(seconds: u64) {
    tokio::time::sleep(Duration::from_secs(seconds)).await;
}

/// Waits until the ride looks like this.
async fn until(session: &Session, what: impl Fn(&RideSnapshot) -> bool) {
    let mut snapshots = session.snapshots();
    let reached = tokio::time::timeout(
        Duration::from_secs(3 * 3600),
        snapshots.wait_for(|snapshot| what(snapshot)),
    )
    .await;
    assert!(matches!(reached, Ok(Ok(_))), "{:?}", session.snapshot());
}

fn journal(dir: &RideDir) -> Vec<Entry> {
    dir.read_journal()
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn decode(dir: &RideDir) -> BTreeMap<String, Vec<FitDataRecord>> {
    let mut messages: BTreeMap<String, Vec<FitDataRecord>> = BTreeMap::new();
    for record in fitparser::from_bytes(&fs::read(dir.fit_path()).unwrap()).unwrap() {
        messages
            .entry(record.kind().to_string())
            .or_default()
            .push(record);
    }
    messages
}

fn number(record: &FitDataRecord, field: &str) -> f64 {
    record
        .fields()
        .iter()
        .find(|f| f.name() == field)
        .and_then(|f| f.value().clone().try_into().ok())
        .unwrap_or_else(|| panic!("no {field} in {record:?}"))
}

/// Journal, summary and FIT file tell the same ride.
fn assert_consistent(dir: &RideDir, summary: &RideSummary) {
    assert_eq!(&summarise(dir.read_journal().unwrap()).unwrap(), summary);
    let fit = decode(dir);
    let session = &fit[&MesgNum::Session.to_string()][0];
    let totals = &summary.totals;
    for (field, expected, tolerance) in [
        ("total_timer_time", summary.timer.as_secs_f64(), 0.01),
        ("total_elapsed_time", summary.elapsed.as_secs_f64(), 0.01),
        ("avg_power", totals.average_power.unwrap(), 0.51),
        ("normalized_power", totals.normalized_power.unwrap(), 0.51),
        ("avg_heart_rate", totals.average_heart_rate.unwrap(), 0.51),
        ("avg_cadence", totals.average_cadence.unwrap(), 0.51),
        ("total_distance", summary.distance_m.unwrap(), 0.51),
    ] {
        let found = number(session, field);
        assert!(
            (found - expected).abs() <= tolerance,
            "{field}: {found} instead of {expected}"
        );
    }
    let records = fit[&MesgNum::Record.to_string()].len() as u64;
    assert_eq!(records, totals.duration.as_secs());
    assert_eq!(fit[&MesgNum::Lap.to_string()].len(), summary.laps.len());
    let state = dir.state();
    assert!(state.finished && state.exported);
}

#[tokio::test(start_paused = true)]
async fn a_whole_sweet_spot_session() {
    let bench = Bench::new();
    let workout = SessionCode::Ss1.workout();
    let session = bench.ride(&workout).await;
    let started = tokio::time::Instant::now();
    until(&session, |s| s.step.is_some_and(|step| step.index == 1)).await;
    seconds(300).await;
    let mid = session.snapshot();
    assert_eq!(mid.state, RideState::Riding);
    assert_eq!(mid.target, Some(Watts(170)));
    assert_eq!(mid.alerts[..], []);
    assert_eq!(&*mid.power.source, "Power meter");
    assert_eq!(mid.devices[1].battery, Some(87));
    assert!(mid.devices.iter().all(|d| d.link == LinkState::Connected));
    assert!(mid.heart_rate.is_some() && mid.cadence.is_some() && mid.temperature.is_some());
    assert_eq!(mid.history.len(), 601);

    let outcome = session.outcome().await;
    assert_eq!(outcome.trainer, Ok(Released::By(ReleaseStep::Reset)));
    let took = started.elapsed().as_secs();
    assert!((3600..3610).contains(&took), "{took} s");
    bench.assert_free("completed");

    let ride = outcome.ride.unwrap().unwrap();
    let summary = &ride.finalised.summary;
    assert_consistent(&ride.dir, summary);
    assert_eq!(summary.finished, Some(FinishCause::Completed));
    assert_eq!(summary.timer, minutes(60));
    assert_eq!(summary.laps.len(), 8);
    // The pedals read 3 % more than the trainer; matched, each interval is
    // ridden at its target according to the pedals.
    for index in [1, 3, 5] {
        let average = summary.laps[index].metrics.average_power.unwrap();
        assert!((average - 170.0).abs() < 2.0, "lap {index}: {average} W");
    }

    let entries = journal(&ride.dir);
    let steps: Vec<_> = entries
        .iter()
        .filter_map(|entry| match entry.body {
            Body::StepStarted { step } => Some((step, entry.at.0)),
            _ => None,
        })
        .collect();
    assert_eq!(steps.len(), 8);
    // Boundaries to the millisecond, whatever the ticks.
    let offsets: Vec<u64> = steps
        .iter()
        .map(|(_, at)| (at - steps[0].1) / 1000)
        .collect();
    assert_eq!(offsets, [0, 600, 1200, 1500, 2100, 2400, 3000, 3300]);
    // What was recorded as told is what the trainer heard.
    let recorded: Vec<i16> = entries
        .iter()
        .filter_map(|entry| match entry.body {
            Body::Command(TrainerCommand::TargetPower { watts }) => Some(watts),
            _ => None,
        })
        .collect();
    let heard: Vec<i16> = bench
        .commands()
        .iter()
        .filter_map(|command| match command {
            ControlPointCommand::SetTargetPower(watts) => Some(watts.0),
            _ => None,
        })
        .collect();
    assert_eq!(recorded, heard);
    assert!(
        entries
            .iter()
            .any(|e| matches!(&e.body, Body::Controller(c) if c.state == "tracking"))
    );
}

#[tokio::test(start_paused = true)]
async fn free_ride_and_pause_free_the_trainer() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    until(&session, |s| s.step.is_some_and(|step| step.index == 1)).await;
    seconds(5).await;
    assert_eq!(bench.commands().last(), Some(&ControlPointCommand::Reset));
    until(&session, |s| s.step.is_some_and(|step| step.index == 2)).await;
    seconds(5).await;
    assert!(matches!(
        bench.commands().last(),
        Some(ControlPointCommand::SetTargetPower(_))
    ));
    session.send(RideCommand::Pause);
    seconds(5).await;
    assert_eq!(bench.commands().last(), Some(&ControlPointCommand::Reset));
    session.send(RideCommand::Resume);
    let before = bench.commands().len();
    seconds(8).await;
    // A session is started again before the target, and the load grows.
    let commands = bench.commands()[before..].to_vec();
    assert_eq!(
        commands[..2],
        [
            ControlPointCommand::RequestControl,
            ControlPointCommand::StartOrResume,
        ]
    );
    let powers = targets(&commands[2..]);
    assert_eq!(powers.len(), commands.len() - 2);
    assert!(powers[0] <= 50 && powers.is_sorted(), "{powers:?}");
    assert!(powers[powers.len() - 1] > 150, "{powers:?}");
    let ride = session.outcome().await.ride.unwrap().unwrap();
    assert_consistent(&ride.dir, &ride.finalised.summary);
    assert_eq!(ride.finalised.summary.timer, minutes(7));
}

#[tokio::test(start_paused = true)]
async fn legs_that_stop_pause_the_ride() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    bench.sim.set_cadence(0.0);
    seconds(8).await;
    assert_eq!(
        session.snapshot().state,
        RideState::Paused(PauseCause::NotPedalling)
    );
    assert_eq!(bench.commands().last(), Some(&ControlPointCommand::Reset));
    seconds(30).await;
    bench.sim.set_cadence(90.0);
    seconds(6).await;
    assert_eq!(session.snapshot().state, RideState::Riding);
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let summary = &ride.finalised.summary;
    assert_consistent(&ride.dir, summary);
    let paused = summary.elapsed - summary.timer;
    assert!(paused > Duration::from_secs(25), "{paused:?}");
}

#[tokio::test(start_paused = true)]
async fn lost_pedals_are_replaced_and_taken_back() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    bench.sim.fail_connects(PEDALS, 3);
    bench.sim.drop_link(PEDALS);
    seconds(3).await;
    let snapshot = session.snapshot();
    assert_eq!(&*snapshot.power.source, "Trainer");
    assert!(matches!(
        snapshot.alerts[0],
        Alert::ReferenceFallback { .. }
    ));
    assert_eq!(snapshot.devices[1].link, LinkState::Lost);
    until(&session, |s| &*s.power.source == "Power meter").await;
    seconds(5).await;
    assert_eq!(session.snapshot().alerts[..], []);
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let reasons: Vec<_> = journal(&ride.dir)
        .into_iter()
        .filter_map(|entry| match entry.body {
            Body::Reference { reason, .. } => Some(reason),
            _ => None,
        })
        .collect();
    assert_eq!(
        reasons,
        [ReferenceReason::Fallback, ReferenceReason::Restored]
    );
    // No hole in the power, but for the first second: what started the ride
    // came before it.
    let powers = decode(&ride.dir)[&MesgNum::Record.to_string()]
        .iter()
        .filter(|record| record.fields().iter().any(|f| f.name() == "power"))
        .count() as u64;
    assert_eq!(powers + 1, ride.finalised.summary.totals.duration.as_secs());
}

/// 3 min hard, then 3 min easy.
fn hard_then_easy() -> Workout {
    Workout::new("Hard, easy")
        .step(Step::new(minutes(3), Target::watts(220.0)))
        .step(Step::new(minutes(3), Target::watts(95.0)))
}

/// The powers asked for among these commands.
fn targets(commands: &[ControlPointCommand]) -> Vec<i16> {
    commands
        .iter()
        .filter_map(|command| match command {
            ControlPointCommand::SetTargetPower(watts) => Some(watts.0),
            _ => None,
        })
        .collect()
}

#[tokio::test(start_paused = true)]
async fn a_lost_trainer_is_waited_for_and_controlled_again() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    let before = bench.commands().len();
    bench.sim.fail_connects(TRAINER, 4);
    bench.sim.drop_link(TRAINER);
    until(&session, |s| {
        s.state == RideState::Paused(PauseCause::TrainerLost)
    })
    .await;
    until(&session, |s| s.state == RideState::Riding).await;
    seconds(10).await;
    // Paused when it came back, so released first of all; then a new start with
    // a load that grows.
    let commands = bench.commands()[before..].to_vec();
    assert_eq!(
        commands[..4],
        [
            ControlPointCommand::RequestControl,
            ControlPointCommand::Reset,
            ControlPointCommand::RequestControl,
            ControlPointCommand::StartOrResume,
        ],
        "{commands:?}"
    );
    assert_eq!(targets(&commands[4..]).len(), commands.len() - 4);
    let powers = targets(&commands);
    assert!(powers[0] <= 50, "{powers:?}");
    assert!(powers.is_sorted(), "{powers:?}");
    assert!(powers[powers.len() - 1].abs_diff(110) < 6, "{powers:?}");
    assert_eq!(session.snapshot().alerts[..], []);
    let _ = session.outcome().await;
    bench.assert_free("after a loss");
}

#[tokio::test(start_paused = true)]
async fn a_target_that_is_over_is_not_restored() {
    let bench = Bench::new();
    let session = bench.ride(&hard_then_easy()).await;
    seconds(177).await;
    let before = bench.commands().len();
    bench.sim.fail_connects(TRAINER, 1);
    bench.sim.drop_link(TRAINER);
    seconds(9).await;
    assert_eq!(session.snapshot().step.map(|step| step.index), Some(1));
    let powers = targets(&bench.commands()[before..]);
    assert!(!powers.is_empty());
    assert!(powers.iter().all(|&watts| watts < 100), "{powers:?}");
}

#[tokio::test(start_paused = true)]
async fn a_pause_during_an_outage_means_no_load_on_return() {
    let bench = Bench::new();
    let session = bench.ride(&hard_then_easy()).await;
    seconds(60).await;
    let before = bench.commands().len();
    bench.sim.drop_link(TRAINER);
    tokio::time::sleep(Duration::from_millis(300)).await;
    session.send(RideCommand::Pause);
    seconds(10).await;
    assert_eq!(
        bench.commands()[before..],
        [
            ControlPointCommand::RequestControl,
            ControlPointCommand::Reset
        ]
    );
    assert_eq!(bench.sim.load(), None);
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_returns_to_legs_at_rest_does_not_load_them() {
    for pedals_too in [false, true] {
        let bench = Bench::new();
        let session = bench.ride(&hard_then_easy()).await;
        seconds(60).await;
        let before = bench.commands().len();
        if pedals_too {
            // Nobody knows the cadence when the trainer is back.
            bench.sim.fail_connects(PEDALS, 9);
            bench.sim.drop_link(PEDALS);
        }
        bench.sim.fail_connects(TRAINER, 4);
        bench.sim.drop_link(TRAINER);
        bench.sim.set_cadence(0.0);
        seconds(90).await;
        assert!(matches!(session.snapshot().state, RideState::Paused(_)));
        assert_eq!(targets(&bench.commands()[before..]), [0; 0]);
        // Resumed by hand all the same: only a light load.
        if pedals_too {
            bench.sim.mute(TRAINER, true);
            seconds(6).await;
        }
        session.send(RideCommand::Resume);
        seconds(8).await;
        let powers = targets(&bench.commands()[before..]);
        assert!(!powers.is_empty());
        assert!(powers.iter().all(|&watts| watts <= 50), "{powers:?}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_refuses_to_reset_is_freed_another_way() {
    let bench = Bench::new();
    bench
        .sim
        .always_answer(TRAINER, 0x01, ResultCode::NotSupported);
    let session = bench.ride(&short()).await;
    seconds(60).await;
    assert!(bench.sim.load().is_some());
    session.send(RideCommand::Pause);
    seconds(2).await;
    assert_eq!(bench.sim.load(), None);
    session.send(RideCommand::Resume);
    seconds(10).await;
    assert!(bench.sim.load().is_some());
    session.send(RideCommand::Finish);
    let outcome = session.outcome().await;
    assert_eq!(outcome.trainer, Ok(Released::By(ReleaseStep::Stop)));
    assert_eq!(bench.sim.load(), None);
    let ways: Vec<_> = journal(&outcome.ride.unwrap().unwrap().dir)
        .into_iter()
        .filter_map(|entry| match entry.body {
            Body::Answer(answer) => answer.how,
            _ => None,
        })
        .collect();
    assert_eq!(ways, ["stop"]);
}

#[tokio::test(start_paused = true)]
async fn a_pause_does_not_wait_for_the_retry_of_a_failed_command() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    bench.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
    session.send(RideCommand::AdjustIntensity(20));
    tokio::time::sleep(Duration::from_millis(1100)).await;
    assert!(matches!(
        session.snapshot().alerts[..],
        [Alert::TrainerNotObeying { .. }]
    ));
    session.send(RideCommand::Pause);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(bench.commands().last(), Some(&ControlPointCommand::Reset));
}

#[tokio::test(start_paused = true)]
async fn commands_and_their_fate_are_in_the_journal() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    bench.sim.revoke_control(TRAINER);
    seconds(3).await;
    bench
        .sim
        .always_answer(TRAINER, 0x05, ResultCode::InvalidParameter);
    session.send(RideCommand::AdjustIntensity(20));
    seconds(12).await;
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let entries = journal(&ride.dir);
    let of = |wanted: AnswerResult| -> Vec<Option<u32>> {
        entries
            .iter()
            .filter_map(|entry| match &entry.body {
                Body::Answer(answer) if answer.result == wanted => Some(answer.count),
                _ => None,
            })
            .collect()
    };
    assert!(!of(AnswerResult::Done).is_empty());
    let failures = of(AnswerResult::Failed);
    assert!(failures.len() >= 3, "{failures:?}");
    let counted: Vec<_> = (1..).map(Some).take(failures.len()).collect();
    assert_eq!(failures, counted);
    let control: Vec<_> = entries
        .iter()
        .filter_map(|entry| match entry.body {
            Body::Control { state, .. } => Some(state),
            _ => None,
        })
        .collect();
    assert_eq!(control, [ControlState::Lost, ControlState::Restored]);
}

#[tokio::test(start_paused = true)]
async fn both_a_failed_save_and_a_failed_release_are_told() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    // The FIT file cannot take the place of a directory.
    fs::create_dir(session.dir().fit_path()).unwrap();
    session.send(RideCommand::Finish);
    let outcome = session.outcome().await;
    assert!(matches!(outcome.ride, Err(SessionError::Export { .. })));
    assert_eq!(outcome.trainer, Err(ControlError::NotConnected));
}

#[tokio::test(start_paused = true)]
async fn a_sleep_of_the_computer_stops_the_timer_and_keeps_the_time_true() {
    const ASLEEP: u64 = 1800;
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    let before = session.snapshot().elapsed;
    // The legs rest as well, or the ride would go on at once.
    bench.sim.set_cadence(0.0);
    bench.sleep.0.store(ASLEEP, Ordering::Relaxed);
    seconds(5).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.state, RideState::Paused(PauseCause::NotPedalling));
    assert!(snapshot.elapsed - before < Duration::from_secs(1));
    assert_eq!(bench.sim.load(), None);
    bench.sim.set_cadence(88.0);
    until(&session, |s| s.state == RideState::Riding).await;
    seconds(30).await;
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let summary = &ride.finalised.summary;
    assert_consistent(&ride.dir, summary);
    let asleep = (summary.elapsed - summary.timer).as_secs();
    assert!((ASLEEP..ASLEEP + 15).contains(&asleep), "{asleep} s");
    let slept = Body::Suspended { ms: ASLEEP * 1000 };
    assert!(journal(&ride.dir).iter().any(|entry| entry.body == slept));
}

// ---- The trainer is released on every way out ----------------------------------

/// What goes wrong, and the last command the ride gets.
type Case = (&'static str, fn(&SimTransport), Option<RideCommand>);

#[tokio::test(start_paused = true)]
async fn the_trainer_is_released_however_the_ride_ends() {
    let cases: [Case; 9] = [
        ("finished", |_| {}, Some(RideCommand::Finish)),
        ("discarded", |_| {}, Some(RideCommand::Discard)),
        ("abandoned", |_| {}, None),
        (
            "control refused",
            |sim| {
                sim.revoke_control(TRAINER);
                sim.refuse_control(TRAINER, 2);
            },
            Some(RideCommand::Finish),
        ),
        (
            "writes failing",
            |sim| sim.fail_writes(TRAINER, 5),
            Some(RideCommand::Finish),
        ),
        (
            "writes dropped",
            |sim| sim.ignore_writes(TRAINER, 1),
            Some(RideCommand::Finish),
        ),
        (
            "late answers",
            |sim| sim.delay_responses(TRAINER, Duration::from_secs(4)),
            Some(RideCommand::Finish),
        ),
        (
            "command failed",
            |sim| sim.answer_next(TRAINER, ResultCode::OperationFailed),
            Some(RideCommand::Finish),
        ),
        (
            "link lost",
            |sim| sim.drop_link(TRAINER),
            Some(RideCommand::Finish),
        ),
    ];
    for (case, trouble, command) in cases {
        let bench = Bench::new();
        let session = bench.ride(&short()).await;
        seconds(30).await;
        trouble(&bench.sim);
        // With a command on its way when the end comes.
        session.send(RideCommand::AdjustIntensity(10));
        match command {
            Some(command) => {
                session.send(command);
                let outcome = session.outcome().await;
                assert!(
                    matches!(outcome.trainer, Ok(Released::By(_))),
                    "{case}: {:?}",
                    outcome.trainer
                );
                let ride = outcome.ride.unwrap();
                assert_eq!(ride.is_some(), case != "discarded", "{case}");
            }
            None => {
                let dir = session.dir().clone();
                drop(session);
                // The journal is written in real time.
                while !dir.state().exported {
                    seconds(1).await;
                    std::thread::sleep(Duration::from_millis(1));
                }
                seconds(5).await;
            }
        }
        bench.assert_free(case);
        let kept = usize::from(case != "discarded");
        assert_eq!(bench.store.rides().unwrap().len(), kept, "{case}");
        assert!(bench.store.unfinished().unwrap().is_empty(), "{case}");
    }
}

#[tokio::test(start_paused = true)]
async fn a_pause_overtakes_the_command_before_it() {
    let bench = Bench::new();
    bench.sim.delay_responses(TRAINER, Duration::from_secs(1));
    let session = bench.ride(&short()).await;
    until(&session, |s| s.state == RideState::Riding).await;
    // The first target is still on its way: control is being asked for.
    tokio::time::sleep(Duration::from_millis(500)).await;
    session.send(RideCommand::Pause);
    seconds(30).await;
    let commands = bench.commands();
    assert_eq!(commands.last(), Some(&ControlPointCommand::Reset));
    assert!(
        !commands
            .iter()
            .any(|c| matches!(c, ControlPointCommand::SetTargetPower(_))),
        "{commands:?}"
    );
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
}

#[tokio::test(start_paused = true)]
async fn an_aborted_session_releases_the_trainer_and_can_be_recovered() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(90).await;
    session.abort();
    let outcome = session.outcome().await;
    assert!(matches!(outcome.ride, Err(SessionError::Stopped(_))));
    assert_eq!(outcome.trainer, Ok(Released::By(ReleaseStep::Reset)));
    bench.assert_free("aborted");
    assert_eq!(bench.sim.load(), None);

    let recovered = recover_unfinished(&bench.store).unwrap();
    assert_eq!(recovered.len(), 1);
    let summary = &recovered[0].result.as_ref().unwrap().summary;
    assert_eq!(summary.finished, Some(FinishCause::Recovered));
    assert_consistent(&recovered[0].dir, summary);
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_is_gone_for_good_does_not_hold_the_end_up() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(30).await;
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    session.send(RideCommand::Finish);
    let started = tokio::time::Instant::now();
    let Outcome { ride, trainer } = session.outcome().await;
    assert!(started.elapsed() < Duration::from_secs(30));
    // The caller learns that the trainer was not told.
    assert_eq!(trainer, Err(ControlError::NotConnected));
    assert!(ride.unwrap().is_some());
    bench.assert_disconnected("gone");
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_never_answers_does_not_hold_the_ride_up() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(30).await;
    bench.sim.silence_control(TRAINER, true);
    session.send(RideCommand::AdjustIntensity(20));
    seconds(40).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.state, RideState::Riding);
    assert!(snapshot.elapsed >= Duration::from_secs(68));
    assert!(
        matches!(snapshot.alerts[..], [Alert::TrainerNotObeying { .. }]),
        "{:?}",
        snapshot.alerts
    );
    // It answers again: the target is caught up.
    bench.sim.silence_control(TRAINER, false);
    seconds(40).await;
    assert_eq!(session.snapshot().alerts[..], []);
    session.send(RideCommand::Finish);
    assert_eq!(
        session.outcome().await.trainer,
        Ok(Released::By(ReleaseStep::Reset))
    );
    bench.assert_free("answers again");
}

// ---- Beginnings ----------------------------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_session_that_cannot_start_disconnects() {
    let bench = Bench::new();
    let mut setup = bench.setup(&short()).await;
    setup.config.power_match.window = Duration::ZERO;
    assert!(matches!(
        Session::start(setup).await,
        Err(StartError::Setup(_))
    ));
    bench.assert_disconnected("bad setup");

    let bench = Bench::new();
    let mut setup = bench.setup(&short()).await;
    let file = tempfile::NamedTempFile::new().unwrap();
    setup.store = RideStore::new(file.path());
    assert!(matches!(
        Session::start(setup).await,
        Err(StartError::Journal(_))
    ));
    bench.assert_disconnected("no place for the journal");
}

#[tokio::test(start_paused = true)]
async fn a_ride_that_never_starts_leaves_nothing() {
    let bench = Bench::new();
    bench.sim.set_cadence(0.0);
    let session = bench.ride(&short()).await;
    seconds(60).await;
    assert_eq!(session.snapshot().state, RideState::Ready);
    session.send(RideCommand::Finish);
    let outcome = session.outcome().await;
    assert_eq!(outcome.ride.unwrap(), None);
    assert_eq!(outcome.trainer, Ok(Released::NotHeld));
    assert_eq!(bench.store.rides().unwrap(), []);
    // The trainer was never touched.
    assert_eq!(bench.commands(), []);
    bench.assert_disconnected("never started");
}

// ---- Crash ---------------------------------------------------------------------

#[test]
fn a_crash_loses_nothing_that_was_ridden() {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let (bench, before) = runtime.block_on(async {
        let bench = Bench::new();
        let session = bench.ride(&short()).await;
        seconds(200).await;
        let before = session.snapshot();
        // The process dies: no task runs any further.
        std::mem::forget(session);
        (bench, before)
    });
    drop(runtime);

    let store = &bench.store;
    // Unlike a dead process, this one still has the thread that writes; it is
    // about to finish.
    let dirs = loop {
        let dirs = store.unfinished().unwrap();
        if !dirs.is_empty() {
            break dirs;
        }
        std::thread::sleep(Duration::from_millis(5));
    };
    assert_eq!(dirs.len(), 1);
    assert!(!dirs[0].fit_path().exists());
    let recovered = recover_unfinished(store).unwrap();
    let finalised = recovered[0].result.as_ref().unwrap();
    let summary = &finalised.summary;
    assert_eq!(summary.finished, Some(FinishCause::Recovered));
    assert!(!finalised.skipped.torn_tail);
    let lost = before.elapsed.saturating_sub(summary.timer);
    assert!(lost < Duration::from_secs(1), "{lost:?}");
    assert_eq!(summary.laps.len(), 2);
    assert_consistent(&recovered[0].dir, summary);
    assert!(store.unfinished().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn values_reach_the_files_as_they_were_shown() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    until(&session, |s| s.elapsed >= Duration::from_secs(100)).await;
    session.send(RideCommand::Mark("half way".into()));
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let records = &decode(&ride.dir)[&MesgNum::Record.to_string()];
    let has = |field: &str| {
        records
            .iter()
            .filter(|r| r.fields().iter().any(|f| f.name() == field))
            .count()
    };
    for field in ["power", "Power2", "cadence", "heart_rate", "temperature"] {
        assert!(has(field) > 95, "{field}: {}", has(field));
    }
    assert!(records.iter().all(|r| {
        r.fields()
            .iter()
            .all(|f| f.name() != "power" || matches!(f.value(), Value::UInt16(w) if *w < 200))
    }));
    assert!(
        journal(&ride.dir)
            .iter()
            .any(|entry| matches!(&entry.body, Body::Marker { text } if text == "half way"))
    );
}
