//! Whole sessions on simulated devices, in simulated time: what the task around
//! the state machine adds, and what ends up on disk.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::BTreeMap;
use std::fs;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use coach_core::codec::ftms::{ControlPointCommand, ResultCode};
use coach_core::course::Course;
use coach_core::gears::GearsConfig;
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::race::laps::Laps;
use coach_core::race::presets::{FieldLevel, Preset, Temper};
use coach_core::units::{GradePercent, Metres, Watts};
use coach_core::workout::{Limits, Step, Target, Workout};
use coach_devices::control::{
    ControlError, ControlSettings, Load, ReleaseStep, Released, ResistanceLevel,
};
use coach_devices::device::{DeviceEvent, Notice};
use coach_devices::hub::{
    DeviceHub, DeviceRole, DeviceState, HubError, HubOptions, LeaseState, Link, found,
};
use coach_devices::transport::sim::{HEART_RATE, PEDALS, SimTransport, TRAINER};
use coach_record::journal::{
    AnswerResult, Body, ControlState, Entry, FinishCause, ReferenceReason, Setpoint, TrainerCommand,
};
use coach_record::recover::finalise;
use coach_record::store::{ReopenError, RideDir, RideStore};
use coach_record::{RideSummary, summarise};
use coach_session::{
    Alert, Beginning, LinkState, Missing, Outcome, PauseCause, RaceStage, ResumeError, ResumeFrom,
    Resumption, RideCommand, RideConfig, RideMode, RideSnapshot, RideState, Roles, Session,
    SessionError, Setup, SleepMeter, StartError, WallClock,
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
    hub: DeviceHub,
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

/// An hour: three intervals of 10 min between a warm-up and a cool-down.
fn sweet_spot() -> Workout {
    let step = |cue: &str, length: u64, target| {
        Step::new(Duration::from_secs(length * 60), target).with_cue(cue)
    };
    Workout::new("Sweet spot 3 × 10")
        .step(step("Warm-up", 10, Target::percent_ramp(45.0, 70.0)))
        .repeat(
            3,
            &[
                step("Sweet spot", 10, Target::percent_range(87.0, 92.0)),
                step("Easy", 5, Target::percent(50.0)),
            ],
        )
        .step(step("Cool-down", 5, Target::percent_ramp(65.0, 45.0)))
}

impl Bench {
    fn new() -> Self {
        let root = tempfile::tempdir().unwrap();
        let sim = SimTransport::new(3);
        Self {
            hub: hub(&sim),
            sim,
            store: RideStore::new(root.path().join("rides")),
            sleep: Arc::default(),
            _root: root,
        }
    }

    /// The three devices known to the hub and connected.
    async fn connect(&self) {
        let mut scan = self.hub.scan().await.unwrap();
        for _ in 0..3 {
            self.hub.remember(found(&scan.recv().await.unwrap()));
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
        self.assert_connected("at first");
    }

    fn setup(&self, mode: RideMode) -> Setup {
        Setup {
            beginning: Beginning::New,
            mode,
            roles: Roles::of(&self.hub.states().borrow()),
            config: RideConfig {
                weight_kg: Some(60.0),
                ftp: Some(FTP),
                ..RideConfig::default()
            },
            wall_clock: WallClock {
                now: STARTED_AT.parse().unwrap(),
                utc_offset_s: Some(3600),
            },
            sleep: self.sleep.clone(),
            store: self.store.clone(),
        }
    }

    async fn ride(&self, workout: &Workout) -> Session {
        self.ride_mode(erg(workout)).await
    }

    async fn ride_mode(&self, mode: RideMode) -> Session {
        self.connect().await;
        Session::start(&self.hub, self.setup(mode)).await.unwrap()
    }

    fn commands(&self) -> Vec<ControlPointCommand> {
        self.sim
            .control_writes(TRAINER)
            .iter()
            .map(|data| ControlPointCommand::parse(data).unwrap())
            .collect()
    }

    fn device(&self, name: &str) -> DeviceState {
        let states = self.hub.states();
        let state = states
            .borrow()
            .iter()
            .find(|s| s.known.name == name)
            .cloned();
        state.unwrap()
    }

    /// The trainer holds nothing, because the last thing it was told is a way of
    /// letting go; the ride has given everything back, still connected.
    fn assert_free(&self, case: &str) {
        let last = self.sim.control_writes(TRAINER).pop();
        let last = ControlPointCommand::parse(&last.unwrap()).unwrap();
        assert!(
            matches!(
                last,
                ControlPointCommand::Reset | ControlPointCommand::StopOrPause(_)
            ),
            "{case}: {last:?}"
        );
        assert_eq!(self.sim.load(), None, "{case}");
        assert_eq!(self.device(TRAINER).lease, LeaseState::Free, "{case}");
        self.assert_connected(case);
    }

    /// How long from now until the trainer is given back.
    ///
    /// This is not the time until a session's outcome: that waits for the thread
    /// that writes the journal, in real time, while the simulated clock runs on
    /// with the devices.
    fn time_to_give_back(&self) -> tokio::task::JoinHandle<Duration> {
        let started = tokio::time::Instant::now();
        let mut states = self.hub.states();
        tokio::spawn(async move {
            let is_free = |state: &DeviceState| state.lease == LeaseState::Free;
            let _ = states.wait_for(|states| states.iter().all(is_free)).await;
            started.elapsed()
        })
    }

    fn assert_connected(&self, case: &str) {
        for name in [TRAINER, PEDALS, HEART_RATE] {
            assert!(self.sim.is_connected(name), "{case}: {name}");
            assert_eq!(self.device(name).link, Link::Connected, "{case}: {name}");
        }
    }
}

const STARTED_AT: &str = "2026-12-26T17:00:00Z";

/// These tests spell out the ladder from the standard's own way downwards,
/// whatever the default order is; the default is tested in coach-devices.
fn hub(sim: &SimTransport) -> DeviceHub {
    let options = HubOptions {
        control: ControlSettings {
            release_order: vec![
                ReleaseStep::Reset,
                ReleaseStep::Stop,
                ReleaseStep::LowestPower,
                ReleaseStep::LevelRoad,
            ],
            ..ControlSettings::default()
        },
        ..HubOptions::default()
    };
    DeviceHub::new(Arc::new(sim.clone()), options)
}

fn erg(workout: &Workout) -> RideMode {
    RideMode::workout(workout.resolve(FTP, &Limits::default()).unwrap())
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
    let workout = sweet_spot();
    let session = bench.ride(&workout).await;
    let given_back = bench.time_to_give_back();
    until(&session, |s| s.step.is_some_and(|step| step.index == 1)).await;
    seconds(300).await;
    let mid = session.snapshot();
    assert_eq!(mid.state, RideState::Riding);
    assert_eq!(mid.target, Some(Watts(170)));
    assert_eq!(mid.alerts[..], []);
    assert_eq!(&*mid.power.source, "Power meter");
    // Read before the ride began: the hub tells.
    assert_eq!(mid.devices[1].battery, Some(87));
    assert!(mid.devices.iter().all(|d| d.link == LinkState::Connected));
    assert!(mid.heart_rate.is_some() && mid.cadence.is_some() && mid.temperature.is_some());
    assert_eq!(mid.history.len(), 601);

    let outcome = session.outcome().await;
    assert_eq!(outcome.trainer, Ok(Released::By(ReleaseStep::Reset)));
    let took = given_back.await.unwrap().as_secs();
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
    // No hole in the power.
    let powers = decode(&ride.dir)[&MesgNum::Record.to_string()]
        .iter()
        .filter(|record| record.fields().iter().any(|f| f.name() == "power"))
        .count() as u64;
    assert_eq!(powers, ride.finalised.summary.totals.duration.as_secs());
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
async fn a_strap_that_falls_silent_is_told_until_it_is_back() {
    let bench = Bench::new();
    let session = bench.ride(&sweet_spot()).await;
    session.send(RideCommand::Start);
    seconds(60).await;
    assert_eq!(session.snapshot().alerts[..], []);
    bench.sim.mute(HEART_RATE, true);
    seconds(7).await;
    for passed in 0..300 {
        let snapshot = session.snapshot();
        assert_eq!(
            snapshot.alerts[..],
            [Alert::HeartRateLost],
            "after {passed} s"
        );
        assert_eq!(snapshot.state, RideState::Riding);
        seconds(1).await;
    }
    bench.sim.mute(HEART_RATE, false);
    seconds(35).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.alerts[..], []);
    assert!(snapshot.heart_rate.is_some());
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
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
    until(&session, |s| s.elapsed >= Duration::from_secs(177)).await;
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
    // The ride is kept all the same.
    let ride = outcome.ride.unwrap().unwrap();
    assert!(ride.fit.is_err());
    assert!(ride.finalised.summary.timer > Duration::from_secs(55));
    assert!(ride.dir.state().finished && !ride.dir.state().exported);
    assert_eq!(outcome.trainer, Err(ControlError::NotConnected));
}

#[tokio::test(start_paused = true)]
async fn a_ride_whose_start_was_not_written_is_kept() {
    let bench = Bench::new();
    bench.sim.set_cadence(0.0);
    let session = bench.ride(&short()).await;
    seconds(5).await;
    let dir = session.dir().clone();
    bench.sim.set_cadence(88.0);
    seconds(120).await;
    session.send(RideCommand::Pause);
    seconds(1).await;
    // As if the disk had been full, or bad, at that moment. The writer appends: it
    // does not mind.
    let whole = loop {
        let text = fs::read_to_string(dir.journal_path()).unwrap();
        if text.contains("\"pause\"") {
            break text;
        }
        std::thread::sleep(Duration::from_millis(1));
    };
    let holed = whole.replacen("\"k\":\"start\"", "\"k\":\"st", 1);
    assert_ne!(holed, whole);
    fs::write(dir.journal_path(), holed).unwrap();
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    assert_consistent(&ride.dir, &ride.finalised.summary);
    let ridden = ride.finalised.summary.timer.as_secs();
    assert!((115..=121).contains(&ridden), "{ridden} s");
}

#[tokio::test(start_paused = true)]
async fn pedals_that_count_nothing_do_not_pause_the_ride() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    bench.sim.stop_counting(PEDALS);
    seconds(60).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.state, RideState::Riding);
    assert_eq!(snapshot.cadence.unwrap().0.round(), 88.0);
    // Nor do they take the load off.
    let held = bench.sim.load();
    assert!(
        matches!(held, Some(Load::Power(watts)) if watts.0 > 100),
        "{held:?}"
    );
    // Legs that stop still do.
    bench.sim.set_cadence(0.0);
    seconds(10).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.state, RideState::Paused(PauseCause::NotPedalling));
    assert_eq!(bench.sim.load(), None);
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
}

#[tokio::test(start_paused = true)]
async fn another_app_on_the_trainer_is_told_while_it_lasts_and_after() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(30).await;
    // Its control asks for it again, and so does the light load that it is told at once.
    bench.sim.refuse_control(TRAINER, 2);
    bench.sim.revoke_control(TRAINER);
    tokio::time::sleep(Duration::from_millis(500)).await;
    let alerts = session.snapshot().alerts.to_vec();
    assert_eq!(alerts, [Alert::TrainerTaken]);
    assert!(
        alerts[0]
            .explanation()
            .contains("Close the other app on your phone")
    );
    seconds(10).await;
    assert_eq!(session.snapshot().alerts[..], [Alert::TrainerTakenBack]);
    assert!(bench.sim.load().is_some());
    seconds(20).await;
    assert_eq!(session.snapshot().alerts[..], []);
    // In a pause there is nothing to take.
    session.send(RideCommand::Pause);
    seconds(1).await;
    bench.sim.revoke_control(TRAINER);
    seconds(1).await;
    assert_eq!(session.snapshot().alerts[..], []);
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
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
    assert_eq!(
        snapshot.state,
        RideState::Paused(PauseCause::Slept(Missing::default()))
    );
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
                // Where another app has it, whoever may ask for it next does it: the release at the
                // end may find it done.
                let is_done = matches!(outcome.trainer, Ok(Released::By(_)))
                    || (case == "control refused" && outcome.trainer == Ok(Released::NotHeld));
                assert!(is_done, "{case}: {:?}", outcome.trainer);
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

    let unfinished = bench.store.unfinished().unwrap();
    assert_eq!(unfinished.len(), 1);
    let summary = finalise(&unfinished[0]).unwrap().summary;
    assert_eq!(summary.finished, Some(FinishCause::Recovered));
    assert_consistent(&unfinished[0], &summary);
}

#[tokio::test(start_paused = true)]
async fn a_trainer_that_is_gone_for_good_does_not_hold_the_end_up() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    seconds(30).await;
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    session.send(RideCommand::Finish);
    let given_back = bench.time_to_give_back();
    let Outcome { ride, trainer } = session.outcome().await;
    assert!(given_back.await.unwrap() < Duration::from_secs(30));
    // The caller learns that the trainer was not told.
    assert_eq!(trainer, Err(ControlError::NotConnected));
    assert!(ride.unwrap().is_some());
    // The others are as they were, and the hub goes on looking for this one.
    assert_eq!(bench.device(TRAINER).link, Link::Lost);
    assert_eq!(bench.device(TRAINER).lease, LeaseState::Free);
    assert!(bench.sim.is_connected(PEDALS) && bench.sim.is_connected(HEART_RATE));
    // It still holds the power: freed as soon as it is back, without a ride.
    assert!(bench.sim.load().is_some());
    bench.sim.fail_connects(TRAINER, 0);
    seconds(40).await;
    bench.assert_free("back after the ride");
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
async fn a_session_that_cannot_start_leaves_the_devices_as_they_were() {
    let bench = Bench::new();
    bench.connect().await;
    let mut setup = bench.setup(erg(&short()));
    setup.config.power_match.window = Duration::ZERO;
    assert!(matches!(
        Session::start(&bench.hub, setup).await,
        Err(StartError::Setup(_))
    ));

    let mut setup = bench.setup(erg(&short()));
    let file = tempfile::NamedTempFile::new().unwrap();
    setup.store = RideStore::new(file.path());
    assert!(matches!(
        Session::start(&bench.hub, setup).await,
        Err(StartError::Journal(_))
    ));

    // The control is given back, and the trainer was never touched.
    seconds(1).await;
    assert_eq!(bench.device(TRAINER).lease, LeaseState::Free);
    assert_eq!(bench.commands(), []);
    bench.assert_connected("after failed starts");
    assert!(bench.store.rides().unwrap().is_empty());
}

#[tokio::test(start_paused = true)]
async fn a_ride_needs_its_trainer_and_nobody_else_on_it() {
    let bench = Bench::new();
    let session = bench.ride(&short()).await;
    let second = Session::start(&bench.hub, bench.setup(erg(&short()))).await;
    assert!(matches!(second, Err(StartError::Trainer(HubError::InUse))));
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
    bench.sim.fail_connects(TRAINER, 1000);
    bench.sim.drop_link(TRAINER);
    seconds(1).await;
    let without = Session::start(&bench.hub, bench.setup(erg(&short()))).await;
    assert!(matches!(
        without,
        Err(StartError::Trainer(HubError::NotConnected))
    ));
    assert!(bench.store.rides().unwrap().is_empty());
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
    bench.assert_connected("never started");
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
    let unfinished = store.unfinished().unwrap();
    let finalised = finalise(&unfinished[0]).unwrap();
    let summary = &finalised.summary;
    assert_eq!(summary.finished, Some(FinishCause::Recovered));
    assert!(!finalised.skipped.torn_tail);
    let lost = before.elapsed.saturating_sub(summary.timer);
    assert!(lost < Duration::from_secs(1), "{lost:?}");
    assert_eq!(summary.laps.len(), 2);
    assert_consistent(&unfinished[0], summary);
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

// ---- The devices belong to the hub ----------------------------------------------

#[tokio::test(start_paused = true)]
async fn a_second_ride_follows_without_reconnecting() {
    let bench = Bench::new();
    let mut listener = bench.hub.listen();
    let session = bench.ride(&short()).await;
    seconds(60).await;
    session.send(RideCommand::Finish);
    let first = session.outcome().await.ride.unwrap().unwrap();
    bench.assert_free("after the first");
    // Between rides the devices are still heard.
    seconds(30).await;
    assert!(bench.device(HEART_RATE).readings.heart_rate.is_some());

    let mut setup = bench.setup(RideMode::free());
    setup.wall_clock.now = "2026-12-26T17:10:00Z".parse().unwrap();
    let session = Session::start(&bench.hub, setup).await.unwrap();
    seconds(60).await;
    assert_eq!(session.snapshot().state, RideState::Riding);
    assert!(session.snapshot().elapsed > Duration::from_secs(55));
    session.send(RideCommand::Finish);
    let second = session.outcome().await.ride.unwrap().unwrap();
    bench.assert_free("after the second");
    assert_consistent(&first.dir, &first.finalised.summary);
    assert_consistent(&second.dir, &second.finalised.summary);

    let links: Vec<Notice> = std::iter::from_fn(|| listener.try_recv().ok())
        .filter_map(|event| match event {
            DeviceEvent::Notice { notice, .. } => Some(notice),
            _ => None,
        })
        .collect();
    assert_eq!(links, vec![Notice::Connected; 3]);
    bench.hub.close().await;
    for name in [TRAINER, PEDALS, HEART_RATE] {
        assert!(!bench.sim.is_connected(name), "{name}");
    }
}

#[tokio::test(start_paused = true)]
async fn the_roles_given_at_the_hub_hold_and_a_sleeping_meter_joins_later() {
    let bench = Bench::new();
    bench.connect().await;
    let pedals = bench.device(PEDALS).source;
    bench
        .hub
        .assign(DeviceRole::PowerReference, Some(pedals))
        .unwrap();
    // They have fallen asleep before the ride.
    bench.sim.fail_connects(PEDALS, 5);
    bench.sim.drop_link(PEDALS);
    seconds(1).await;
    let session = Session::start(&bench.hub, bench.setup(erg(&short())))
        .await
        .unwrap();
    seconds(10).await;
    let snapshot = session.snapshot();
    assert_eq!(&*snapshot.power.source, "Trainer");
    assert!(matches!(
        snapshot.alerts[..],
        [Alert::ReferenceFallback { .. }]
    ));
    until(&session, |s| &*s.power.source == "Power meter").await;
    seconds(5).await;
    assert_eq!(session.snapshot().alerts[..], []);
}

// ---- Other rides than workouts ----------------------------------------------------

/// The gradient the trainer holds, in tenths of a percent.
fn grade(sim: &SimTransport) -> Option<i32> {
    match sim.load()? {
        Load::Road(road) => Some((road.grade.0 * 10.0).round() as i32),
        other => panic!("{other:?}"),
    }
}

#[tokio::test(start_paused = true)]
async fn a_slope_is_ridden_changed_paused_and_released() {
    let bench = Bench::new();
    let session = bench.ride_mode(RideMode::slope(GradePercent(6.0))).await;
    until(&session, |s| s.state == RideState::Riding).await;
    // From a level road upwards, as any load that he did not have.
    let mut grades = Vec::new();
    for _ in 0..24 {
        tokio::time::sleep(Duration::from_millis(500)).await;
        grades.extend(grade(&bench.sim));
    }
    assert!(grades[0] <= 20 && grades.is_sorted(), "{grades:?}");
    assert!(grades.windows(2).all(|pair| pair[1] - pair[0] <= 21));
    assert_eq!(grades.last(), Some(&60));
    seconds(20).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.workout_name, None);
    assert!(snapshot.steps.is_empty() && snapshot.step.is_none());
    assert_eq!((snapshot.target, snapshot.control), (None, None));
    // The simulated rider pushes harder; uphill he is slow all the same.
    assert!(snapshot.power_3s > Some(Watts(240)), "{snapshot:?}");
    assert!(snapshot.speed.unwrap().0 * 3.6 < 25.0, "{snapshot:?}");

    session.send(RideCommand::AdjustSlope(-2.5));
    seconds(1).await;
    assert_eq!(grade(&bench.sim), Some(35));
    session.send(RideCommand::Pause);
    tokio::time::sleep(Duration::from_millis(100)).await;
    assert_eq!(bench.sim.load(), None);
    session.send(RideCommand::Resume);
    tokio::time::sleep(Duration::from_millis(400)).await;
    assert!(grade(&bench.sim) <= Some(10));
    seconds(8).await;
    assert_eq!(grade(&bench.sim), Some(35));
    session.send(RideCommand::Finish);
    let outcome = session.outcome().await;
    assert_eq!(outcome.trainer, Ok(Released::By(ReleaseStep::Reset)));
    bench.assert_free("slope");
    let ride = outcome.ride.unwrap().unwrap();
    assert_consistent(&ride.dir, &ride.finalised.summary);
    let slopes: Vec<f32> = journal(&ride.dir)
        .iter()
        .filter_map(|entry| match entry.body {
            Body::Target(Setpoint::Slope { percent }) => Some(percent),
            _ => None,
        })
        .collect();
    assert_eq!(slopes, [6.0, 3.5, 3.5]);
}

#[tokio::test(start_paused = true)]
async fn a_fixed_level_of_the_brake() {
    let bench = Bench::new();
    let mode = RideMode::level(ResistanceLevel::percent(30.0));
    let session = bench.ride_mode(mode).await;
    seconds(10).await;
    let held = || match bench.sim.load() {
        Some(Load::Level(level)) => level.as_percent().round() as i32,
        other => panic!("{other:?}"),
    };
    assert_eq!(held(), 30);
    session.send(RideCommand::AdjustLevel(20.0));
    seconds(5).await;
    assert_eq!(held(), 50);
    let level = Load::Level(ResistanceLevel::percent(50.0));
    let shown = session.snapshot().resistance.unwrap();
    assert_eq!((shown.aim, shown.held), (Some(level), Some(level)));
    seconds(30).await;
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    assert_eq!(bench.sim.load(), None);
    assert_consistent(&ride.dir, &ride.finalised.summary);
}

/// 300 m flat, 500 m at 8 %, 500 m down at 6 %.
fn hill() -> Arc<Course> {
    let stretches = [(300.0, 0.0), (500.0, 8.0), (500.0, -6.0)];
    let stretches = stretches.map(|(length, grade)| (Metres(length), GradePercent(grade)));
    Arc::new(Course::from_gradients(&stretches).unwrap())
}

/// So many laps of a road of 1200 m, up and down again, against so many weaker riders.
fn race(laps: u32, riders: u32) -> RideMode {
    let stretches = [(400.0, 0.0), (400.0, 3.0), (400.0, -3.0)];
    let stretches = stretches.map(|(length, grade)| (Metres(length), GradePercent(grade)));
    let course = Course::from_gradients(&stretches).unwrap().repeating();
    let preset = Preset {
        level: FieldLevel::Easier,
        temper: Temper::Mixed,
    };
    let plan = preset.plan(riders, &Laps::new(&course, laps), 3);
    let race = plan.resolve(FTP, 60.0, &course).unwrap();
    RideMode::race(race, Arc::new(course))
}

/// From the first pedal stroke to some time after the line, with a pause, a trainer that goes
/// and comes back, and legs that rest.
#[tokio::test(start_paused = true)]
async fn a_race_is_ridden_paused_and_finished() {
    let bench = Bench::new();
    let session = bench.ride_mode(race(2, 6)).await;
    seconds(40).await;
    let racing = session.snapshot();
    assert_eq!(racing.state, RideState::Riding);
    assert!(bench.sim.load().is_some());

    session.ask(RideCommand::Pause).await.unwrap();
    seconds(1).await;
    let standing = session.snapshot().race.clone().unwrap();
    seconds(60).await;
    // The very same one: nothing has moved.
    assert_eq!(session.snapshot().race.as_ref(), Some(&standing));
    assert_eq!(bench.sim.load(), None);
    session.ask(RideCommand::Resume).await.unwrap();

    seconds(5).await;
    bench.sim.set_cadence(0.0);
    seconds(20).await;
    assert_eq!(session.snapshot().state, RideState::Riding);
    bench.sim.set_cadence(88.0);
    bench.sim.fail_connects(TRAINER, 8);
    bench.sim.drop_link(TRAINER);
    until(&session, |s| {
        s.state == RideState::Paused(PauseCause::TrainerLost)
    })
    .await;
    until(&session, |s| s.state == RideState::Riding).await;

    let stage = |session: &Session| session.snapshot().race.as_ref().unwrap().stage;
    until(&session, |s| {
        s.race.as_ref().unwrap().stage == RaceStage::Finished
            || s.race.as_ref().unwrap().stage == RaceStage::Over
    })
    .await;
    seconds(200).await;
    assert_eq!(session.snapshot().state, RideState::Riding);
    assert_eq!(stage(&session), RaceStage::Over);
    let shown = session.snapshot();
    session.send(RideCommand::Finish);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    bench.assert_free("race");

    let summary = &ride.finalised.summary;
    assert_consistent(&ride.dir, summary);
    let distance = shown.distance.unwrap().0;
    assert!(distance > 2700.0, "{distance}");
    assert!((summary.distance_m.unwrap() - distance).abs() < 12.0);
    let entries = journal(&ride.dir);
    let result = entries.iter().find_map(|entry| match &entry.body {
        Body::RaceResult { riders } => Some(riders),
        _ => None,
    });
    let me = result.unwrap().iter().find(|rider| rider.rider == 0);
    assert_eq!(me.unwrap().rank, shown.race.as_ref().unwrap().rank);
    assert!(result.unwrap().iter().all(|rider| rider.time_s.is_some()));
}

#[tokio::test(start_paused = true)]
async fn a_route_is_felt_and_can_end_the_ride() {
    let bench = Bench::new();
    bench.connect().await;
    // Which it does, unless told otherwise (decision 300).
    let setup = bench.setup(RideMode::route(hill()));
    let session = Session::start(&bench.hub, setup).await.unwrap();
    let at = |metres: f64| move |s: &RideSnapshot| s.distance > Some(Metres(metres));
    until(&session, at(200.0)).await;
    assert_eq!(grade(&bench.sim), Some(0));
    until(&session, at(500.0)).await;
    assert_eq!(grade(&bench.sim), Some(80));
    let uphill = session.snapshot().speed.unwrap();
    until(&session, at(900.0)).await;
    seconds(2).await;
    assert_eq!(grade(&bench.sim), Some(-60));
    assert!(session.snapshot().speed.unwrap() > uphill);
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let summary = &ride.finalised.summary;
    // Up to the last whole second.
    let distance = summary.distance_m.unwrap();
    assert!((1280.0..1300.0).contains(&distance), "{distance}");
    assert!(
        (summary.ascent_m.unwrap() - 39.9).abs() < 2.0,
        "{summary:?}"
    );
    assert_consistent(&ride.dir, summary);
    bench.assert_free("route");
}

#[tokio::test(start_paused = true)]
async fn the_end_of_a_route_does_not_cut_a_workout_short() {
    let bench = Bench::new();
    let road = Course::from_gradients(&[(Metres(300.0), GradePercent(0.0))]).unwrap();
    let session = bench.ride_mode(erg(&short()).along(Arc::new(road))).await;
    let ride = session.outcome().await.ride.unwrap().unwrap();
    let summary = &ride.finalised.summary;
    assert!(summary.distance_m.unwrap() > 600.0, "{summary:?}");
    assert_eq!(summary.timer, short().duration());
}

/// The trainer is around, but not among the devices of the app: nothing is ever told it.
#[tokio::test(start_paused = true)]
async fn a_ride_needs_no_trainer() {
    let bench = Bench::new();
    let mut scan = bench.hub.scan().await.unwrap();
    for _ in 0..3 {
        let device = scan.recv().await.unwrap();
        if device.name.as_deref() != Some(TRAINER) {
            bench.hub.remember(found(&device));
        }
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    let setup = bench.setup(RideMode::slope(GradePercent(3.0)));
    let session = Session::start(&bench.hub, setup).await.unwrap();
    seconds(60).await;
    let snapshot = session.snapshot();
    assert_eq!(snapshot.state, RideState::Riding);
    assert!(snapshot.speed.unwrap().0 > 1.0 && snapshot.distance.unwrap().0 > 50.0);
    assert_eq!(snapshot.resistance, None);
    assert_eq!(snapshot.history.len() as u64, snapshot.elapsed.as_secs());
    session.send(RideCommand::Finish);
    let outcome = session.outcome().await;
    assert_eq!(outcome.trainer, Ok(Released::NotHeld));
    assert!(outcome.ride.unwrap().is_some());
    assert_eq!(bench.commands(), []);
}

#[tokio::test(start_paused = true)]
async fn a_slope_is_safe_for_legs_at_rest_after_an_outage() {
    for stop in [true, false] {
        let bench = Bench::new();
        let session = bench.ride_mode(RideMode::slope(GradePercent(9.0))).await;
        seconds(30).await;
        assert_eq!(grade(&bench.sim), Some(90));
        bench.sim.fail_connects(TRAINER, 2);
        bench.sim.drop_link(TRAINER);
        if stop {
            bench.sim.set_cadence(0.0);
        }
        // What its control puts back when the link is there again is light.
        let mut grades = Vec::new();
        for _ in 0..100 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if bench.sim.is_connected(TRAINER) && bench.commands().len() > 5 {
                grades.push(grade(&bench.sim).unwrap_or(0));
            }
        }
        let after: Vec<i32> = grades.iter().copied().skip_while(|&g| g == 90).collect();
        if stop {
            assert!(after.iter().all(|&grade| grade <= 0), "{after:?}");
            assert_eq!(bench.sim.load(), None);
        } else {
            assert!(after.is_sorted(), "{after:?}");
            assert!(after.windows(2).all(|pair| pair[1] - pair[0] <= 21));
            assert_eq!(session.snapshot().state, RideState::Riding);
        }
    }
}

#[tokio::test(start_paused = true)]
async fn every_kind_of_ride_releases_the_trainer_however_it_ends() {
    let modes = [
        RideMode::slope(GradePercent(5.0)),
        RideMode::free(),
        RideMode::level(ResistanceLevel::percent(40.0)),
        RideMode::route(hill()),
        erg(&short()).along(hill()),
        race(1, 20),
    ];
    for mode in modes {
        for ending in ["finished", "discarded", "dropped", "aborted"] {
            let case = format!("{ending} {:?}", mode.resistance);
            let bench = Bench::new();
            let session = bench.ride_mode(mode.clone()).await;
            seconds(20).await;
            assert!(bench.sim.load().is_some(), "{case}");
            match ending {
                "finished" => session.send(RideCommand::Finish),
                "discarded" => session.send(RideCommand::Discard),
                "aborted" => session.abort(),
                _ => {}
            }
            drop(session);
            seconds(5).await;
            bench.assert_free(&case);
        }
    }
}

// ---- Carrying on after a crash -----------------------------------------------------

/// What is left of a ride whose process died after so many seconds, and how it
/// looked. The simulated trainer still holds what it held.
fn crash(mode: &RideMode, commands: &[(u64, RideCommand)], end: u64) -> (Bench, RideSnapshot) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    let (bench, before) = runtime.block_on(async {
        let bench = Bench::new();
        let session = bench.ride_mode(mode.clone()).await;
        let mut passed = 0;
        for (at, command) in commands {
            seconds(at - passed).await;
            passed = *at;
            session.send(command.clone());
        }
        seconds(end - passed).await;
        let before = RideSnapshot::clone(&session.snapshot());
        std::mem::forget(session);
        (bench, before)
    });
    drop(runtime);
    while bench.store.unfinished().unwrap().is_empty() {
        std::thread::sleep(Duration::from_millis(5));
    }
    for name in [TRAINER, PEDALS, HEART_RATE] {
        bench.sim.drop_link(name);
    }
    (bench, before)
}

/// The next run of the app, ten minutes after the start of the ride.
fn carry_on(bench: Bench, ride: impl AsyncFnOnce(&Bench)) {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .start_paused(true)
        .build()
        .unwrap();
    runtime.block_on(async {
        // The simulated rider's clock must not go back: every runtime has its own,
        // and the first one's ran ahead.
        seconds(600).await;
        let bench = Bench {
            hub: hub(&bench.sim),
            ..bench
        };
        bench.connect().await;
        ride(&bench).await;
    });
}

/// The rider says when it goes on.
const WHEN_ASKED: Resumption = Resumption {
    from: ResumeFrom::SameSecond,
    pedalling_resumes: false,
};

fn setup_to_carry_on(bench: &Bench, mode: RideMode, how: Resumption) -> Setup {
    let ride = bench.store.unfinished().unwrap().remove(0);
    let mut setup = bench.setup(mode);
    setup.beginning = Beginning::CarryOn { ride, how };
    setup.wall_clock.now = "2026-12-26T17:10:00Z".parse().unwrap();
    setup
}

#[test]
fn an_interrupted_workout_is_carried_on_in_the_same_second() {
    let mode = erg(&short());
    let commands = [
        (30, RideCommand::AdjustIntensity(10)),
        (60, RideCommand::Pause),
        (80, RideCommand::Resume),
        (90, RideCommand::SkipStep),
        (100, RideCommand::Back),
        (110, RideCommand::SkipStep),
        (120, RideCommand::ExtendStep(minutes(1))),
    ];
    let (bench, before) = crash(&mode, &commands, 200);
    assert_eq!(before.step.map(|step| step.index), Some(2));
    carry_on(bench, async |bench| {
        let setup = setup_to_carry_on(bench, mode, WHEN_ASKED);
        let session = Session::start(&bench.hub, setup).await.unwrap();
        // The trainer still holds what it was told before the crash.
        assert!(bench.sim.load().is_some());
        seconds(1).await;
        assert_eq!(bench.sim.load(), None);
        seconds(30).await;
        let after = session.snapshot();
        // It waits for the rider, whatever the legs do, without any load.
        assert_eq!(after.state, RideState::Paused(PauseCause::Rider));
        assert_eq!(bench.sim.load(), None);
        assert_eq!(after.intensity_percent, before.intensity_percent);
        assert_eq!(after.target, before.target);
        assert_eq!(after.step.unwrap().index, 2);
        for (what, before, after) in [
            ("elapsed", before.elapsed, after.elapsed),
            ("remaining", before.remaining, after.remaining),
            (
                "in the step",
                before.step.unwrap().elapsed,
                after.step.unwrap().elapsed,
            ),
        ] {
            let off = before.abs_diff(after);
            assert!(off < Duration::from_secs(1), "{what}: {off:?}");
        }
        let distances = [&before, &after].map(|s| s.distance.unwrap().0);
        assert!((distances[0] - distances[1]).abs() < 12.0, "{distances:?}");
        let averages = [&before, &after].map(|s| s.step_average.unwrap().0);
        assert!(averages[0].abs_diff(averages[1]) <= 1, "{averages:?}");
        assert!(after.history.len() + 1 >= before.history.len());

        session.send(RideCommand::Resume);
        let from = bench.commands().len();
        seconds(10).await;
        // As after any pause: light, then more.
        let powers = targets(&bench.commands()[from..]);
        assert!(powers[0] <= 50 && powers.is_sorted(), "{powers:?}");
        assert!(powers[powers.len() - 1] > 150, "{powers:?}");
        let outcome = session.outcome().await;
        bench.assert_free("carried on");

        // One ride, with a pause in it.
        let ride = outcome.ride.unwrap().unwrap();
        let summary = &ride.finalised.summary;
        assert_eq!(bench.store.rides().unwrap().len(), 1);
        assert_eq!(summary.finished, Some(FinishCause::Completed));
        assert_consistent(&ride.dir, summary);
        let paused = (summary.elapsed - summary.timer).as_secs();
        // 20 s asked for, then from the crash at about 3:20 to 10:30.
        assert!((440..460).contains(&paused), "{paused} s");
        let pauses = journal(&ride.dir)
            .iter()
            .filter(|entry| matches!(entry.body, Body::Pause { .. }))
            .count();
        assert_eq!(pauses, 2);
        assert!(bench.store.unfinished().unwrap().is_empty());
    });
}

#[test]
fn pedalling_is_enough_to_carry_on_also_out_of_a_pause() {
    let mode = erg(&short());
    for (commands, case) in [
        (&[][..], "while riding"),
        (&[(60, RideCommand::Pause)], "in a pause he had asked for"),
    ] {
        let (bench, before) = crash(&mode, commands, 90);
        let mode = mode.clone();
        carry_on(bench, async |bench| {
            bench.sim.set_cadence(0.0);
            seconds(5).await;
            let setup = setup_to_carry_on(bench, mode, Resumption::default());
            let session = Session::start(&bench.hub, setup).await.unwrap();
            seconds(30).await;
            // Nothing happens, and nothing is held, until the legs turn.
            let waiting = session.snapshot();
            assert_eq!(
                waiting.state,
                RideState::Paused(PauseCause::NotPedalling),
                "{case}"
            );
            assert_eq!(bench.sim.load(), None, "{case}");
            let off = before.elapsed.abs_diff(waiting.elapsed);
            assert!(off < Duration::from_secs(1), "{case}: {off:?}");
            let from = bench.commands().len();
            bench.sim.set_cadence(88.0);
            seconds(5).await;
            assert_eq!(session.snapshot().state, RideState::Riding, "{case}");
            assert!(targets(&bench.commands()[from..])[0] <= 50, "{case}");
            session.send(RideCommand::Finish);
            let ride = session.outcome().await.ride.unwrap().unwrap();
            assert_consistent(&ride.dir, &ride.finalised.summary);
        });
    }
}

#[test]
fn the_interrupted_step_can_begin_again() {
    let mode = erg(&short());
    // In the third step, well into it and just begun.
    for (end, commands) in [
        (300, &[][..]),
        (
            31,
            &[(20, RideCommand::SkipStep), (30, RideCommand::SkipStep)],
        ),
        (100, &[]),
    ] {
        let (bench, before) = crash(&mode, commands, end);
        let mode = mode.clone();
        carry_on(bench, async |bench| {
            let how = Resumption {
                from: ResumeFrom::StepStart,
                pedalling_resumes: true,
            };
            let setup = setup_to_carry_on(bench, mode, how);
            let session = Session::start(&bench.hub, setup).await.unwrap();
            let after = session.snapshot();
            let step = after.step.unwrap();
            assert_eq!(step.index, before.step.unwrap().index, "after {end} s");
            assert_eq!(step.elapsed, Duration::ZERO, "after {end} s");
            // Pedalling is enough here.
            seconds(5).await;
            assert_eq!(session.snapshot().state, RideState::Riding);
            session.send(RideCommand::Finish);
            let ride = session.outcome().await.ride.unwrap().unwrap();
            assert_consistent(&ride.dir, &ride.finalised.summary);
        });
    }
}

#[test]
fn a_route_is_carried_on_at_the_same_place_and_twice() {
    let mode = RideMode::route(hill());
    let (bench, before) = crash(&mode, &[], 90);
    let progress = before.course.unwrap();
    assert!(progress.climbed > Metres(5.0));
    let again = mode.clone();
    let mut reached = Metres(0.0);
    carry_on(bench, async |bench| {
        let setup = setup_to_carry_on(bench, mode, WHEN_ASKED);
        let session = Session::start(&bench.hub, setup).await.unwrap();
        let after = session.snapshot();
        let there = after.course.unwrap();
        assert!((there.altitude.0 - progress.altitude.0).abs() < 1.0);
        assert!((there.climbed.0 - progress.climbed.0).abs() < 1.0);
        session.send(RideCommand::Resume);
        seconds(16).await;
        assert_eq!(grade(&bench.sim), Some(80));
        reached = session.snapshot().distance.unwrap();
        assert!(reached > after.distance.unwrap());
        // Interrupted once more.
        session.abort();
        let _ = session.outcome().await;
        let mut setup = setup_to_carry_on(bench, again, WHEN_ASKED);
        setup.wall_clock.now = "2026-12-26T17:20:00Z".parse().unwrap();
        let session = Session::start(&bench.hub, setup).await.unwrap();
        let distance = session.snapshot().distance.unwrap();
        assert!((distance.0 - reached.0).abs() < 12.0);
        session.send(RideCommand::Finish);
        let ride = session.outcome().await.ride.unwrap().unwrap();
        assert_consistent(&ride.dir, &ride.finalised.summary);
    });
}

/// The rider and everybody else are where they were, and the race is ridden to its end.
#[test]
fn a_race_is_carried_on_with_everybody_in_his_place() {
    let mode = race(3, 8);
    let (bench, before) = crash(&mode, &[], 120);
    let before_it = before.race.clone().unwrap();
    let again = mode.clone();
    carry_on(bench, async |bench| {
        let setup = setup_to_carry_on(bench, mode, WHEN_ASKED);
        let session = Session::start(&bench.hub, setup).await.unwrap();
        let after = session.snapshot().race.clone().unwrap();
        assert_eq!(after.riders.len(), 9);
        // What was not written before the crash is less than a second.
        for rider in &after.riders {
            let same = |other: &&coach_core::race::race::RiderView| {
                other.ranked.rider == rider.ranked.rider
            };
            let known = before_it.riders.iter().find(same).unwrap();
            let moved = known.place.along_m - rider.place.along_m;
            assert!(moved.abs() < 15.0, "{moved}");
        }
        session.send(RideCommand::Resume);
        seconds(30).await;
        session.abort();
        let _ = session.outcome().await;
        let mut setup = setup_to_carry_on(bench, again, WHEN_ASKED);
        setup.wall_clock.now = "2026-12-26T17:20:00Z".parse().unwrap();
        let session = Session::start(&bench.hub, setup).await.unwrap();
        session.send(RideCommand::Resume);
        until(&session, |s| {
            s.race.as_ref().unwrap().stage == RaceStage::Over
        })
        .await;
        session.send(RideCommand::Finish);
        let ride = session.outcome().await.ride.unwrap().unwrap();
        assert_consistent(&ride.dir, &ride.finalised.summary);
    });
}

#[test]
fn what_cannot_be_carried_on_is_refused_and_left_alone() {
    let mode = erg(&short());
    let (bench, _) = crash(&mode, &[], 60);
    carry_on(bench, async |bench| {
        let content = |dir: &RideDir| fs::read(dir.journal_path()).unwrap();
        let dir = bench.store.unfinished().unwrap().remove(0);
        let before = content(&dir);
        let start = async |mode, change: fn(&mut Setup)| {
            let mut setup = setup_to_carry_on(bench, mode, WHEN_ASKED);
            change(&mut setup);
            match Session::start(&bench.hub, setup).await {
                Err(StartError::Resume(error)) => error,
                Err(error) => panic!("{error}"),
                Ok(_) => panic!("carried on"),
            }
        };
        let edited = short().step(Step::new(minutes(1), Target::FreeRide));
        let refused = start(erg(&edited), |_| {}).await;
        assert_eq!(refused, ResumeError::DifferentWorkout);
        let refused = start(RideMode::free(), |_| {}).await;
        assert_eq!(refused, ResumeError::DifferentRide);
        let refused = start(mode.clone().along(hill()), |_| {}).await;
        assert_eq!(refused, ResumeError::DifferentRide);
        let refused = start(mode.clone(), |setup| {
            setup.wall_clock.now = "2026-12-28T17:00:00Z".parse().unwrap();
        })
        .await;
        assert_eq!(refused, ResumeError::TooLongAgo);
        assert_eq!(content(&dir), before);
        assert_eq!(bench.device(TRAINER).lease, LeaseState::Free);

        // Saved as it is: finished, and no longer to be carried on.
        let setup = setup_to_carry_on(bench, mode, WHEN_ASKED);
        let unfinished = bench.store.unfinished().unwrap();
        assert_eq!(unfinished.len(), 1);
        finalise(&unfinished[0]).unwrap();
        assert!(matches!(
            Session::start(&bench.hub, setup).await,
            Err(StartError::Reopen(ReopenError::Finished))
        ));
    });
}

// ---- What comes back to the legs, through the real devices' layer --------------------------

const GRAVITY: f64 = 9.806_65;

/// What a load takes at the speed of the trainer's wheel, in watts.
fn watts(sim: &SimTransport) -> f64 {
    takes(sim.load(), sim.wheel_speed().0.into())
}

/// The same of a load at such a speed.
fn takes(load: Option<Load>, speed: f64) -> f64 {
    match load {
        None => 0.0,
        Some(Load::Road(road)) => {
            let slope = f64::from(road.grade.0) / 100.0 + f64::from(road.rolling_resistance);
            let wind = 0.5 * f64::from(road.wind_resistance) * speed * speed;
            (80.0 * GRAVITY * slope + wind).max(0.0) * speed
        }
        Some(Load::Power(watts)) => watts.as_f64(),
        Some(other) => panic!("{other:?}"),
    }
}

/// The first load among these commands: what a control puts back.
fn first_setting(commands: &[ControlPointCommand]) -> Option<Load> {
    commands.iter().find_map(|command| match *command {
        ControlPointCommand::SetTargetPower(watts) => Some(Load::Power(watts)),
        ControlPointCommand::SetSimulation(road) => Some(Load::Road(road)),
        _ => None,
    })
}

/// The most by which the load rises at once, looked at every 50 ms for so many seconds.
async fn largest_rise(sim: &SimTransport, seconds: u64) -> f64 {
    let (mut before, mut most) = (watts(sim), 0.0_f64);
    for _ in 0..seconds * 20 {
        tokio::time::sleep(Duration::from_millis(50)).await;
        let now = watts(sim);
        most = most.max(now - before);
        before = now;
    }
    most
}

/// On a trainer with one gear and a wheel that runs on, on the flat, with virtual gears or not.
async fn on_the_flat(with_gears: bool) -> (Bench, Session) {
    let mut bench = Bench::new();
    bench.sim = SimTransport::new(3).with_one_gear();
    bench.hub = hub(&bench.sim);
    bench.connect().await;
    let mut setup = bench.setup(RideMode::slope(GradePercent(0.0)));
    if with_gears {
        setup.config.gears = Some(GearsConfig::default());
    }
    let session = Session::start(&bench.hub, setup).await.unwrap();
    bench.sim.set_effort(220.0);
    until(&session, |s| s.state == RideState::Riding).await;
    seconds(40).await;
    (bench, session)
}

async fn end(session: Session) {
    session.send(RideCommand::Discard);
    let _ = session.outcome().await;
}

/// He sprints and pauses by hand; the wheel runs on, and he rides on.
#[tokio::test(start_paused = true)]
async fn after_a_sprint_and_a_pause_the_load_comes_back_bit_by_bit() {
    for with_gears in [true, false] {
        for pause in [2, 5, 10] {
            let (bench, session) = on_the_flat(with_gears).await;
            bench.sim.set_effort(650.0);
            seconds(8).await;
            let before = watts(&bench.sim);
            assert!(before > 250.0, "{before} W");
            session.send(RideCommand::Pause);
            bench.sim.set_cadence(0.0);
            bench.sim.set_effort(220.0);
            seconds(pause).await;
            assert!(
                bench.sim.wheel_speed().0 > 8.0,
                "{:?}",
                bench.sim.wheel_speed()
            );
            assert_eq!(bench.sim.load(), None);
            session.send(RideCommand::Resume);
            bench.sim.set_cadence(85.0);
            let most = largest_rise(&bench.sim, 30).await;
            assert!(
                most < 90.0,
                "{most} W at once, {pause} s, gears {with_gears}"
            );
            assert!(watts(&bench.sim) > 150.0, "{} W", watts(&bench.sim));
            end(session).await;
        }
    }
}

/// The link to the trainer drops in a pause, and he rides on as soon as it is back.
#[tokio::test(start_paused = true)]
async fn a_trainer_that_is_back_a_moment_ago_brings_no_blow() {
    for with_gears in [true, false] {
        for waits in [0, 200, 500, 900] {
            let (bench, session) = on_the_flat(with_gears).await;
            session.send(RideCommand::Pause);
            bench.sim.set_cadence(0.0);
            seconds(1).await;
            // So long that nobody knows its speed any more.
            bench.sim.fail_connects(TRAINER, 3);
            bench.sim.drop_link(TRAINER);
            // A real one takes a moment to tell its speed once it is back.
            bench.sim.mute(TRAINER, true);
            seconds(1).await;
            let is_back = |s: &RideSnapshot| s.devices[0].link == LinkState::Connected;
            until(&session, is_back).await;
            tokio::time::sleep(Duration::from_millis(waits)).await;
            session.send(RideCommand::Resume);
            bench.sim.set_cadence(85.0);
            let sim = bench.sim.clone();
            let speaks = async move {
                tokio::time::sleep(Duration::from_millis(900 - waits)).await;
                sim.mute(TRAINER, false);
            };
            tokio::spawn(speaks);
            let most = largest_rise(&bench.sim, 20).await;
            assert!(
                most < 90.0,
                "{most} W at once, {waits} ms, gears {with_gears}"
            );
            end(session).await;
        }
    }
}

/// The trainer answers slowly, and its link drops with an order under way. What its control puts
/// back is what was wanted last, and that is light.
#[tokio::test(start_paused = true)]
async fn an_order_that_was_under_way_does_not_come_back() {
    for with_gears in [true, false] {
        for under_way in [100, 600, 1100] {
            let (bench, session) = on_the_flat(with_gears).await;
            bench
                .sim
                .delay_responses(TRAINER, Duration::from_millis(1200));
            session.send(RideCommand::AdjustSlope(3.0));
            tokio::time::sleep(Duration::from_millis(under_way)).await;
            bench.sim.drop_link(TRAINER);
            let before = bench.commands().len();
            let is_back = |s: &RideSnapshot| s.devices[0].link == LinkState::Connected;
            tokio::time::sleep(Duration::from_millis(100)).await;
            assert!(!is_back(&session.snapshot()));
            until(&session, is_back).await;
            // The simulated trainer keeps its load meanwhile; what counts is what it is told.
            let speed = bench.sim.wheel_speed();
            seconds(4).await;
            let told = first_setting(&bench.commands()[before..]);
            let first = takes(told, speed.0.into());
            let most = largest_rise(&bench.sim, 20).await;
            let of = format!("{told:?}, {under_way} ms, gears {with_gears}");
            assert!(
                told.is_some() && first < 70.0,
                "{first} W are put back, {of}"
            );
            assert!(most < 90.0, "{most} W at once, {of}");
            end(session).await;
        }
    }
}

/// A refused order, and then another app takes the trainer, in a workout and in virtual gears:
/// what its control puts back is light, whatever failed before.
#[tokio::test(start_paused = true)]
async fn after_a_refusal_and_a_take_over_the_load_is_light() {
    for with_gears in [true, false] {
        let (bench, session) = if with_gears {
            on_the_flat(true).await
        } else {
            let bench = Bench::new();
            let step = |percent| Step::new(minutes(10), Target::percent(percent));
            let workout = Workout::new("two").step(step(110.0)).step(step(120.0));
            let session = bench.ride(&workout).await;
            seconds(40).await;
            (bench, session)
        };
        // So its control has the last load that was taken to put back.
        bench.sim.answer_next(TRAINER, ResultCode::InvalidParameter);
        // Something new to tell.
        session.send(if with_gears {
            RideCommand::Shift(3)
        } else {
            RideCommand::SkipStep
        });
        let was_refused = |s: &RideSnapshot| {
            let alerts = s.alerts.iter();
            alerts
                .into_iter()
                .any(|a| matches!(a, Alert::TrainerNotObeying { .. }))
        };
        until(&session, was_refused).await;
        let before = bench.commands().len();
        bench.sim.revoke_control(TRAINER);
        let most = largest_rise(&bench.sim, 20).await;
        let told = first_setting(&bench.commands()[before..]);
        let first = takes(told, bench.sim.wheel_speed().0.into());
        let of = format!("{told:?}, gears {with_gears}");
        assert!(
            told.is_some() && first < 70.0,
            "{first} W are put back, {of}"
        );
        assert!(most < 90.0, "{most} W at once, {of}");
        end(session).await;
    }
}

/// Another app takes the trainer back 0.3 s after every request. Coach asks at the pace of its
/// control, stays light, and says so all the time.
#[tokio::test(start_paused = true)]
async fn coach_does_not_fight_for_the_trainer() {
    for with_gears in [true, false] {
        let (bench, session) = if with_gears {
            on_the_flat(true).await
        } else {
            let bench = Bench::new();
            let session = bench.ride(&short()).await;
            seconds(40).await;
            (bench, session)
        };
        let is_request =
            |command: &&ControlPointCommand| **command == ControlPointCommand::RequestControl;
        let requests = || bench.commands().iter().filter(is_request).count();
        let before = requests();
        let mut seen = before;
        bench.sim.revoke_control(TRAINER);
        for tenth in 0..400 {
            tokio::time::sleep(Duration::from_millis(100)).await;
            if requests() > seen {
                seen = requests();
                tokio::time::sleep(Duration::from_millis(300)).await;
                bench.sim.revoke_control(TRAINER);
            }
            let alerts = session.snapshot().alerts.to_vec();
            if tenth > 60 {
                assert_eq!(alerts, [Alert::TrainerTaken], "{tenth}, gears {with_gears}");
            }
        }
        let asked = requests() - before;
        assert!(
            (5..=11).contains(&asked),
            "{asked} times, gears {with_gears}"
        );
        // The other app is closed.
        seconds(12).await;
        assert_eq!(session.snapshot().alerts[..], [Alert::TrainerTakenBack]);
        let load = watts(&bench.sim);
        assert!(load > 90.0, "{load} W, gears {with_gears}");
        end(session).await;
    }
}

/// Another app takes the trainer while Coach holds nothing, or he pauses while it has it. It keeps
/// it for a while after he has ridden on, and then lets go. Nobody has had a load since, so it
/// comes back bit by bit, however long that took.
#[tokio::test(start_paused = true)]
async fn a_trainer_taken_while_nothing_was_held_comes_back_lightly() {
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Ride {
        Workout,
        RealGears,
        VirtualGears,
    }
    #[derive(Debug, Clone, Copy, PartialEq)]
    enum Taken {
        /// The ride never hears of it: only that what it asks for is kept.
        BeforeTheSession,
        BeforeTheRide,
        InThePause,
        BeforeThePause,
    }
    let moments = [
        Taken::BeforeTheSession,
        Taken::BeforeTheRide,
        Taken::InThePause,
        Taken::BeforeThePause,
    ];
    for ride in [Ride::Workout, Ride::RealGears, Ride::VirtualGears] {
        for taken in moments {
            for keeps in [1, 12, 60] {
                let of = format!("{ride:?}, taken {taken:?}, {keeps} s");
                let mut bench = Bench::new();
                bench.sim = SimTransport::new(3).with_one_gear();
                bench.hub = hub(&bench.sim);
                bench.connect().await;
                let step = Step::new(minutes(30), Target::percent(110.0));
                let mode = if ride == Ride::Workout {
                    erg(&Workout::new("one").step(step))
                } else {
                    RideMode::slope(GradePercent(5.0))
                };
                let mut setup = bench.setup(mode);
                if ride == Ride::VirtualGears {
                    setup.config.gears = Some(GearsConfig::default());
                }
                bench.sim.set_effort(220.0);
                let is_ready = matches!(taken, Taken::BeforeTheSession | Taken::BeforeTheRide);
                if is_ready {
                    bench.sim.set_cadence(0.0);
                }
                let take = async |at| {
                    if at == taken {
                        bench.sim.revoke_control(TRAINER);
                        bench.sim.refuse_control(TRAINER, u32::MAX);
                        seconds(2).await;
                    }
                };
                take(Taken::BeforeTheSession).await;
                let session = Session::start(&bench.hub, setup).await.unwrap();
                if is_ready {
                    seconds(3).await;
                    assert_eq!(session.snapshot().state, RideState::Ready, "{of}");
                    take(Taken::BeforeTheRide).await;
                } else {
                    until(&session, |s| s.state == RideState::Riding).await;
                    seconds(30).await;
                    take(Taken::BeforeThePause).await;
                    session.send(RideCommand::Pause);
                    seconds(2).await;
                    take(Taken::InThePause).await;
                }
                // What Coach has told the trainer since it was taken: the other app's load stays on it.
                let before = bench.commands().len();
                let told = || first_setting(&bench.commands()[before..]);
                if taken != Taken::BeforeThePause {
                    let alerts = session.snapshot().alerts.to_vec();
                    assert_eq!(alerts, [], "nothing is missed yet, {of}");
                }
                bench.sim.set_cadence(85.0);
                session.send(if is_ready {
                    RideCommand::Start
                } else {
                    RideCommand::Resume
                });
                seconds(keeps).await;
                assert_eq!(told(), None, "{of}");
                if keeps > 5 {
                    let alerts = session.snapshot().alerts.to_vec();
                    assert_eq!(alerts, [Alert::TrainerTaken], "{of}");
                }
                bench.sim.refuse_control(TRAINER, 0);
                // The control waits for up to half a minute between two attempts.
                let mut waited = 0;
                while told().is_none() {
                    tokio::time::sleep(Duration::from_millis(50)).await;
                    waited += 1;
                    assert!(waited < 40 * 20, "it never comes back, {of}");
                }
                let first = watts(&bench.sim);
                assert!(first < 66.0, "{first} W at first, {of}");
                let most = largest_rise(&bench.sim, 25).await;
                assert!(most < 90.0, "{most} W at once, {of}");
                assert!(
                    watts(&bench.sim) > 120.0,
                    "{} W in the end, {of}",
                    watts(&bench.sim)
                );
                end(session).await;
            }
        }
    }
}

// ---- What earlier rides have shown of the trainer's flywheel ---------------------------

/// Two minutes in virtual gears from a standstill, with a stop, on a trainer with a flywheel of so many kg, recorded there. What
/// the trainer was told, and when; and the ride, which is broken off as by a crash.
async fn on_a_wheel(
    flywheel: f64,
    store: &RideStore,
    has_shown: Option<f64>,
) -> (Vec<(Duration, Option<Load>)>, RideDir) {
    let mut bench = Bench::new();
    bench.sim = SimTransport::new(3).with_one_gear();
    bench.sim.set_plant(RoadPlantConfig {
        flywheel,
        ..RoadPlantConfig::default()
    });
    (bench.hub, bench.store) = (hub(&bench.sim), store.clone());
    bench.connect().await;
    bench.sim.set_cadence(0.0);
    seconds(120).await;
    let mut setup = bench.setup(RideMode::slope(GradePercent(-1.0)));
    setup.config.gears = Some(GearsConfig::default());
    setup.config.resistance.trainer.shown_flywheel = has_shown;
    let session = Session::start(&bench.hub, setup).await.unwrap();
    let begun = tokio::time::Instant::now();
    session.send(RideCommand::Start);
    for (rides, rests) in [(50, 5), (65, 0)] {
        bench.sim.set_cadence(85.0);
        seconds(rides).await;
        bench.sim.set_cadence(0.0);
        seconds(rests).await;
    }
    let dir = session.dir().clone();
    session.abort();
    let _ = session.outcome().await;
    let told = bench.sim.loads().into_iter();
    let told = told.map(|held| (held.at.duration_since(begun), held.load));
    (told.collect(), dir)
}

/// What the journal of a ride has of the flywheel.
fn shown(dir: &RideDir) -> Vec<f64> {
    let of = |entry: Entry| match entry.body {
        Body::Flywheel(shown) => Some(shown.at_most_kg),
        _ => None,
    };
    journal(dir).into_iter().filter_map(of).collect()
}

/// A ride begins with what the last ones on this trainer have shown, also one that was never finished: every order is the
/// one of a ride that is told so. The journal of a ride has what it has shown itself, and not what it began with.
#[tokio::test(start_paused = true)]
async fn a_ride_begins_with_what_the_last_ones_have_shown_of_the_flywheel() {
    let store = |root: &tempfile::TempDir| RideStore::new(root.path().join("rides"));
    let (ours, other) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
    let (without, first) = on_a_wheel(8.0, &store(&ours), None).await;
    let first = shown(&first);
    let least = *first.last().unwrap();
    assert!(
        first.is_sorted_by(|before, after| after < before),
        "{first:?}"
    );
    assert!((8.0..20.0).contains(&least), "{first:?}");

    let (with, _) = on_a_wheel(8.0, &store(&ours), None).await;
    let (told_so, _) = on_a_wheel(8.0, &store(&other), Some(least)).await;
    assert_eq!(with, told_so);
    assert_ne!(with, without);
    // It learns as if it had begun with nothing: the memory of a lighter wheel is not in its journal.
    let (_, lighter) = on_a_wheel(8.0, &store(&other), Some(6.0)).await;
    let lighter = shown(&lighter);
    assert!(
        lighter.last().is_some_and(|most| *most >= 8.0),
        "{lighter:?}"
    );
}

/// A usual wheel is noted as well, for else a wrong memory of it would never be put right; and the next ride is told, order
/// for order and at the same moments, what the first was told that knew nothing.
#[tokio::test(start_paused = true)]
async fn a_ride_on_a_usual_wheel_is_the_same_after_others_have_shown_it() {
    let root = tempfile::tempdir().unwrap();
    let store = RideStore::new(root.path().join("rides"));
    let (first, dir) = on_a_wheel(62.0, &store, None).await;
    let most = shown(&dir).pop();
    assert!(most.is_some_and(|most| most >= 62.0), "{most:?}");
    let (second, _) = on_a_wheel(62.0, &store, None).await;
    assert_eq!(first, second);
}

/// Paused while the trainer is away, and the trainer comes back and does not take its RELEASE:
/// it holds the load of before. What the rider is told of it must not say the contrary.
#[tokio::test(start_paused = true)]
async fn a_release_that_is_refused_after_an_outage_is_not_told_as_a_load_that_is_missing() {
    for refusal in [
        Some(ResultCode::OperationFailed),
        Some(ResultCode::ControlNotPermitted),
        None,
    ] {
        let bench = Bench::new();
        let session = bench.ride(&short()).await;
        seconds(60).await;
        match refusal {
            Some(result) => {
                for op_code in 0x00..=0x14 {
                    bench.sim.always_answer(TRAINER, op_code, result);
                }
            }
            None => bench.sim.silence_control(TRAINER, true),
        }
        bench.sim.drop_link(TRAINER);
        tokio::time::sleep(Duration::from_millis(300)).await;
        session.send(RideCommand::Pause);
        let mut told = Vec::new();
        for _ in 0..20_000 {
            tokio::time::sleep(Duration::from_millis(5)).await;
            for alert in session.snapshot().alerts.iter() {
                if let Alert::TrainerNotObeying { reason } = alert {
                    let reason = reason.to_string();
                    match told.last_mut() {
                        Some((last, steps)) if *last == reason => *steps += 1,
                        _ => told.push((reason, 1)),
                    }
                }
            }
        }
        // The words, and for how many steps of 5 ms they stood.
        println!("{refusal:?}: {told:?}; it holds {:?}", bench.sim.load());
        assert!(bench.sim.load().is_some());
        for (reason, _) in &told {
            assert_ne!(reason, "it did not take its load back", "{refusal:?}");
        }
        let says_so = |(reason, _): &(String, _)| reason.ends_with("it may still hold its load");
        assert!(told.iter().all(says_so), "{refusal:?}: {told:?}");
        // One that refuses control was taken by another app: that has an alert of its own.
        let is_taken = refusal == Some(ResultCode::ControlNotPermitted);
        assert_eq!(told.is_empty(), is_taken, "{refusal:?}: {told:?}");
    }
}

/// The trainer drops out, and when it is back it does not do as it is told, in every way it
/// can, for a while: riding or paused, all of it or one kind of command. The rider is told
/// while it lasts and not after, and the alert does not come and go; and whatever is said of
/// a release ends by saying that the trainer may still hold its load.
#[tokio::test(start_paused = true)]
async fn what_is_told_of_a_trainer_that_is_back_and_does_not_obey_lasts_as_long_as_that() {
    use ResultCode as R;
    let every: Vec<u8> = (0x00..=0x14).collect();
    let faults: [(&str, &[u8]); 5] = [
        ("all", &every),
        ("control", &[0x00]),
        ("reset and stop", &[0x01, 0x08]),
        ("power", &[0x05]),
        ("start", &[0x07]),
    ];
    let answers = [
        Some(R::OperationFailed),
        Some(R::InvalidParameter),
        Some(R::NotSupported),
        Some(R::ControlNotPermitted),
        None,
    ];
    for (what, op_codes) in faults {
        for answer in answers {
            if answer.is_none() && what != "all" {
                // Silent is silent.
                continue;
            }
            for is_paused in [false, true] {
                let case = format!("{what}, {answer:?}, paused {is_paused}");
                let bench = Bench::new();
                let session = bench.ride(&short()).await;
                seconds(60).await;
                // In the end it says yes to all of it, whatever it then does.
                let set = |is_wrong: bool| match answer {
                    Some(answer) => {
                        for &op_code in op_codes {
                            let answer = if is_wrong { answer } else { R::Success };
                            bench.sim.always_answer(TRAINER, op_code, answer);
                        }
                    }
                    None => bench.sim.silence_control(TRAINER, is_wrong),
                };
                let begun = tokio::time::Instant::now();
                let mut writes = bench.sim.control_writes(TRAINER).len();
                let mut timeline = Vec::new();
                let mut spans = 0;
                let mut last: Option<String> = None;
                set(true);
                bench.sim.drop_link(TRAINER);
                tokio::time::sleep(Duration::from_millis(300)).await;
                if is_paused {
                    session.send(RideCommand::Pause);
                }
                for step in 0..24_000 {
                    if step == 10_000 {
                        set(false);
                    }
                    tokio::time::sleep(Duration::from_millis(5)).await;
                    let at = begun.elapsed().as_millis();
                    let all = bench.sim.control_writes(TRAINER);
                    for write in &all[writes..] {
                        timeline.push(format!("{at} {write:?}"));
                    }
                    writes = all.len();
                    let told = session
                        .snapshot()
                        .alerts
                        .iter()
                        .find_map(|alert| match alert {
                            Alert::TrainerNotObeying { reason } => Some(reason.to_string()),
                            _ => None,
                        });
                    if told.is_some() != last.is_some() {
                        spans += usize::from(told.is_some());
                        timeline.push(format!("{at} told: {}", told.is_some()));
                    }
                    if told != last
                        && let Some(told) = &told
                    {
                        println!("  WORDS {at} {told}");
                    }
                    if is_paused && let Some(told) = &told {
                        let says_so = told.ends_with("it may still hold its load");
                        assert!(says_so, "{case}: {told}");
                    }
                    last = told;
                }
                println!("CASE {case}: {spans}\n{}", timeline.join("\n"));
                assert_eq!(last, None, "{case}: still told");
                assert!(spans <= 1, "{case}: told {spans} times");
            }
        }
    }
}
