//! Every rule of a ride, on a scripted rider and devices.

use coach_core::codec::ftms::SupportedPowerRange;
use coach_core::control::PowerMatchConfig;
use coach_core::course::Course;
use coach_core::units::{GradePercent, Metres, MetresPerSecond};
use coach_core::workout::{self, Limits, Target, Workout};
use coach_devices::transport::TransportError;
use coach_record::journal::{ControllerRecord, FinishCause, PauseCause as Pause};

use super::*;
use crate::alert::Alert;
use crate::snapshot::{LinkState, PauseCause, RideState};

type TestResult = Result<(), Box<dyn core::error::Error>>;

const TRAINER: SourceId = SourceId(0);
const PEDALS: SourceId = SourceId(1);
const STRAP: SourceId = SourceId(2);

fn minutes(minutes: u64) -> Duration {
    Duration::from_secs(minutes * 60)
}

/// 5 min at 100 W, 2 min free, 5 min at 200 W, at an FTP of 200 W.
fn workout() -> Workout {
    Workout::new("test")
        .step(workout::Step::new(minutes(5), Target::percent(50.0)))
        .step(workout::Step::new(minutes(2), Target::FreeRide))
        .step(workout::Step::new(minutes(5), Target::percent(100.0)))
}

fn devices() -> Vec<DeviceInfo> {
    use Capability as C;
    let trainer = DeviceInfo {
        power_range: Some(SupportedPowerRange {
            minimum: Watts(10),
            maximum: Watts(350),
            increment: 1,
        }),
        ..DeviceInfo::new(
            TRAINER,
            "t",
            "Bench trainer",
            &[
                C::Power,
                C::Cadence,
                C::Speed,
                C::HeartRate,
                C::TrainerControl,
            ],
        )
    };
    vec![
        trainer,
        DeviceInfo::new(PEDALS, "p", "Bench pedals", &[C::Power, C::Cadence]),
        DeviceInfo::new(STRAP, "s", "Bench strap", &[C::HeartRate]),
    ]
}

/// A machine with devices that report once a second what they are set to.
struct Bench {
    machine: RideMachine,
    now: u64,
    effects: Vec<(u64, Effect)>,
    trainer: Option<(i16, f32)>,
    pedals: Option<(i16, f32)>,
    strap: Option<u16>,
}

impl Bench {
    fn with(
        workout: &Workout,
        devices: Vec<DeviceInfo>,
        roles: Roles,
        config: RideConfig,
    ) -> Result<Self, Box<dyn core::error::Error>> {
        let workout = workout.resolve(Watts(200), &Limits::default())?;
        let machine = RideMachine::new(workout, devices, roles, config, Instant(0))?;
        let mut bench = Self {
            machine,
            now: 0,
            effects: Vec::new(),
            trainer: Some((97, 85.0)),
            pedals: Some((103, 85.0)),
            strap: Some(120),
        };
        for source in [TRAINER, PEDALS, STRAP] {
            bench.notice(source, Notice::Connected);
        }
        Ok(bench)
    }

    /// Devices connected, the rider not pedalling yet.
    fn ready() -> Result<Self, Box<dyn core::error::Error>> {
        let mut bench = Self::with(
            &workout(),
            devices(),
            Roles::default(),
            RideConfig::default(),
        )?;
        bench.stop_pedalling();
        bench.run(2);
        assert_eq!(bench.state(), RideState::Ready);
        Ok(bench)
    }

    /// Riding the first step for `seconds`, started at 0 by command.
    fn riding(seconds: u64) -> Result<Self, Box<dyn core::error::Error>> {
        let mut bench = Self::with(
            &workout(),
            devices(),
            Roles::default(),
            RideConfig::default(),
        )?;
        bench.command(RideCommand::Start);
        bench.run(seconds);
        assert_eq!(bench.state(), RideState::Riding);
        Ok(bench)
    }

    fn input(&mut self, input: Input) {
        let effects = self.machine.handle(input, Instant(self.now));
        self.effects
            .extend(effects.into_iter().map(|effect| (self.now, effect)));
    }

    fn command(&mut self, command: RideCommand) {
        self.input(Input::Command(command));
    }

    fn notice(&mut self, source: SourceId, notice: Notice) {
        self.input(Input::Device(DeviceEvent::Notice {
            source,
            at: Instant(self.now),
            notice,
        }));
    }

    fn sample(&mut self, source: SourceId, reading: Reading) {
        self.input(Input::Device(DeviceEvent::Sample(Sample {
            source,
            at: Instant(self.now),
            reading,
        })));
    }

    fn lose(&mut self, source: SourceId) {
        match source {
            TRAINER => self.trainer = None,
            PEDALS => self.pedals = None,
            _ => self.strap = None,
        }
        self.notice(source, Notice::Lost);
    }

    fn stop_pedalling(&mut self) {
        self.trainer = self.trainer.map(|_| (0, 0.0));
        self.pedals = self.pedals.map(|_| (0, 0.0));
    }

    fn pedal(&mut self) {
        self.trainer = Some((97, 85.0));
        self.pedals = Some((103, 85.0));
    }

    /// Lets time pass, with four ticks and one report of each device a second.
    fn run(&mut self, seconds: u64) {
        for _ in 0..seconds * 4 {
            self.now += 250;
            if self.now % 1000 == 500 {
                if let Some((watts, rpm)) = self.trainer {
                    self.sample(TRAINER, Reading::Power(Watts(watts)));
                    self.sample(TRAINER, Reading::Cadence(Rpm(rpm)));
                    self.sample(TRAINER, Reading::Speed(MetresPerSecond(9.0)));
                }
                if let Some((watts, rpm)) = self.pedals {
                    self.sample(PEDALS, Reading::Power(Watts(watts)));
                    self.sample(PEDALS, Reading::Cadence(Rpm(rpm)));
                }
                if let Some(bpm) = self.strap {
                    self.sample(STRAP, Reading::HeartRate(Bpm(bpm)));
                }
            }
            self.input(Input::Tick);
        }
    }

    fn state(&self) -> RideState {
        self.machine.snapshot().state
    }

    fn alerts(&self) -> Vec<Alert> {
        self.machine.snapshot().alerts.to_vec()
    }

    fn orders(&self) -> Vec<Order> {
        self.effects
            .iter()
            .filter_map(|(_, effect)| match effect {
                Effect::Trainer(order) => Some(*order),
                _ => None,
            })
            .collect()
    }

    /// Orders since the last call; forgets everything else.
    fn new_orders(&mut self) -> Vec<Order> {
        let orders = self.orders();
        self.effects.clear();
        orders
    }

    /// The load is taken up: low at first, then in full.
    fn assert_load_grows_to(&mut self, watts: i16) {
        self.run(7);
        let orders = self.new_orders();
        assert!(
            matches!(orders.first(), Some(Order::SetPower(first)) if first.0 <= 55),
            "{orders:?}"
        );
        assert!(is_power(orders.last(), watts), "{orders:?}");
    }

    fn records(&self) -> Vec<Body> {
        self.effects
            .iter()
            .filter_map(|(_, effect)| match effect {
                Effect::Record(entry) => Some(entry.body.clone()),
                _ => None,
            })
            .collect()
    }

    fn references(&self) -> Vec<(u32, ReferenceReason)> {
        self.records()
            .into_iter()
            .filter_map(|body| match body {
                Body::Reference { src, reason } => Some((src, reason)),
                _ => None,
            })
            .collect()
    }

    fn pauses(&self) -> Vec<Pause> {
        self.records()
            .into_iter()
            .filter_map(|body| match body {
                Body::Pause { reason } => Some(reason),
                _ => None,
            })
            .collect()
    }
}

const RELEASED: Order = Order::Release;

fn failed(order: Order, reason: &str) -> Input {
    Input::TrainerAnswer(Answer {
        order,
        reply: Reply::Failed(reason.to_owned()),
    })
}

fn done() -> Input {
    Input::TrainerAnswer(Answer {
        order: RELEASED,
        reply: Reply::Done(Some("reset")),
    })
}

/// Whether it asks for about this power: the bench's meters differ by 6 %, which
/// the controller corrects.
fn is_power(order: Option<&Order>, watts: i16) -> bool {
    matches!(order, Some(Order::SetPower(w)) if w.0.abs_diff(watts) <= watts.unsigned_abs() / 14)
}

// ---- Commands in every state ---------------------------------------------------

const RIDER: RideState = RideState::Paused(PauseCause::Rider);
const STILL: RideState = RideState::Paused(PauseCause::NotPedalling);
const GONE: RideState = RideState::Paused(PauseCause::TrainerLost);

/// A bench in each state a ride can be in.
fn in_state(state: RideState) -> Result<Bench, Box<dyn core::error::Error>> {
    let mut bench = match state {
        RideState::Ready => Bench::ready()?,
        _ => Bench::riding(60)?,
    };
    match state {
        RideState::Ready | RideState::Riding => {}
        RideState::Paused(PauseCause::Rider) => bench.command(RideCommand::Pause),
        RideState::Paused(PauseCause::NotPedalling) => {
            bench.stop_pedalling();
            bench.run(5);
        }
        RideState::Paused(PauseCause::TrainerLost) => {
            bench.lose(TRAINER);
            bench.run(12);
        }
        RideState::Finished => bench.command(RideCommand::Finish),
    }
    assert_eq!(bench.state(), state);
    bench.effects.clear();
    Ok(bench)
}

#[test]
fn every_command_in_every_state() -> TestResult {
    use RideCommand as C;
    use RideState::{Finished, Ready, Riding};
    let all = [Ready, Riding, RIDER, STILL, GONE, Finished];
    // The state each command leads to, in the order of `all`.
    let table: [(RideCommand, [RideState; 6]); 14] = [
        (C::Start, [Riding, Riding, RIDER, STILL, GONE, Finished]),
        (C::Pause, [Ready, RIDER, RIDER, RIDER, RIDER, Finished]),
        (C::Resume, [Ready, Riding, Riding, Riding, Riding, Finished]),
        (
            C::TogglePause,
            [Riding, RIDER, Riding, Riding, Riding, Finished],
        ),
        (C::SkipStep, [Ready, Riding, RIDER, STILL, GONE, Finished]),
        (C::Back, [Ready, Riding, RIDER, STILL, GONE, Finished]),
        (
            C::ExtendStep(minutes(1)),
            [Ready, Riding, RIDER, STILL, GONE, Finished],
        ),
        (
            C::AdjustIntensity(5),
            [Ready, Riding, RIDER, STILL, GONE, Finished],
        ),
        (
            C::SetReference(TRAINER),
            [Ready, Riding, RIDER, STILL, GONE, Finished],
        ),
        (
            C::SwitchReference,
            [Ready, Riding, RIDER, STILL, GONE, Finished],
        ),
        (
            C::ToggleMatching,
            [Ready, Riding, RIDER, STILL, GONE, Finished],
        ),
        (
            C::Mark("note".into()),
            [Ready, Riding, RIDER, STILL, GONE, Finished],
        ),
        (C::Finish, [Finished; 6]),
        (C::Discard, [Finished; 6]),
    ];
    for (command, expected) in table {
        for (from, to) in all.into_iter().zip(expected) {
            let mut bench = in_state(from)?;
            bench.command(command.clone());
            assert_eq!(bench.state(), to, "{command:?} when {from:?}");
            // Nothing is ever held for a rider who is not riding, and the end is
            // told exactly once.
            if to != Riding {
                assert!(
                    !matches!(bench.orders().last(), Some(Order::SetPower(_))),
                    "{command:?} when {from:?}"
                );
            }
            let ends = bench
                .effects
                .iter()
                .filter(|(_, effect)| matches!(effect, Effect::End(_)))
                .count();
            let is_new_end = to == Finished && from != Finished;
            assert_eq!(ends, usize::from(is_new_end), "{command:?} when {from:?}");
            if is_new_end {
                assert!(matches!(bench.effects.last(), Some((_, Effect::End(_)))));
            }
            if from == Finished {
                assert!(bench.effects.is_empty(), "{command:?}");
            }
        }
    }
    Ok(())
}

#[test]
fn how_a_ride_ends_depends_on_whether_there_was_one() -> TestResult {
    for (state, command, end) in [
        (RideState::Ready, RideCommand::Finish, End::NothingRidden),
        (RideState::Ready, RideCommand::Discard, End::Discarded),
        (RideState::Riding, RideCommand::Finish, End::Finished),
        (RideState::Riding, RideCommand::Discard, End::Discarded),
        (RIDER, RideCommand::Finish, End::Finished),
        (STILL, RideCommand::Finish, End::Finished),
        (GONE, RideCommand::Finish, End::Finished),
    ] {
        let mut bench = in_state(state)?;
        bench.command(command);
        assert_eq!(bench.machine.end(), Some(end), "{state:?}");
        assert_eq!(bench.alerts(), [], "{state:?}");
        // Whatever happens afterwards is of no interest.
        bench.effects.clear();
        bench.run(5);
        bench.lose(TRAINER);
        assert!(bench.effects.is_empty());
        assert_eq!(bench.state(), RideState::Finished);
    }
    Ok(())
}

#[test]
fn finishing_while_paused_closes_the_lap_and_the_ride() -> TestResult {
    let mut bench = in_state(RIDER)?;
    bench.run(30);
    bench.effects.clear();
    bench.command(RideCommand::Finish);
    let records = bench.records();
    let Some(Body::Lap {
        timer_ms,
        elapsed_ms,
        ..
    }) = records.first()
    else {
        return Err(format!("{records:?}").into());
    };
    assert_eq!((*timer_ms, *elapsed_ms), (60_000, 90_000));
    assert!(records.contains(&Body::Finished {
        reason: FinishCause::Stopped
    }));
    // Released when the pause began: nothing left to tell the trainer.
    assert_eq!(bench.orders(), []);
    Ok(())
}

// ---- Resistance ----------------------------------------------------------------

#[test]
fn nothing_is_commanded_before_the_start() -> TestResult {
    let bench = Bench::ready()?;
    assert_eq!(bench.orders(), []);
    Ok(())
}

#[test]
fn a_whole_workout_engages_and_releases_at_the_right_times() -> TestResult {
    let mut bench = Bench::riding(0)?;
    bench.assert_load_grows_to(100);
    bench.run(292);
    bench.effects.clear();
    // The free ride at 5 min.
    bench.run(1);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.run(119);
    assert_eq!(bench.new_orders(), []);
    // ERG again at 7 min.
    bench.assert_load_grows_to(200);
    bench.run(294);
    assert_eq!(bench.state(), RideState::Finished);
    assert_eq!(bench.new_orders().last(), Some(&RELEASED));
    assert_eq!(bench.machine.end(), Some(End::Finished));
    Ok(())
}

#[test]
fn a_pause_releases_and_resuming_engages_again() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.command(RideCommand::Pause);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.run(20);
    assert_eq!(bench.new_orders(), []);
    bench.command(RideCommand::Resume);
    bench.assert_load_grows_to(100);
    Ok(())
}

#[test]
fn a_pause_in_a_free_ride_has_nothing_to_release() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.command(RideCommand::SkipStep);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.command(RideCommand::Pause);
    bench.command(RideCommand::Resume);
    bench.run(3);
    assert_eq!(bench.new_orders(), []);
    // Skipped while paused: engaged only when the timer runs.
    bench.command(RideCommand::Pause);
    bench.command(RideCommand::SkipStep);
    assert_eq!(bench.machine.snapshot().step.map(|s| s.index), Some(2));
    assert_eq!(bench.new_orders(), []);
    bench.command(RideCommand::Resume);
    bench.assert_load_grows_to(200);
    Ok(())
}

#[test]
fn intensity_acts_at_once_and_stops_at_every_limit() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.run(3);
    bench.effects.clear();
    bench.command(RideCommand::AdjustIntensity(10));
    assert_eq!(bench.machine.snapshot().target, Some(Watts(110)));
    bench.run(2);
    assert!(is_power(bench.new_orders().last(), 110));
    for _ in 0..40 {
        bench.command(RideCommand::AdjustIntensity(10));
    }
    assert_eq!(bench.machine.snapshot().intensity_percent, 150);
    for _ in 0..40 {
        bench.command(RideCommand::AdjustIntensity(-10));
    }
    assert_eq!(bench.machine.snapshot().intensity_percent, 50);

    // 180 % of 200 W at 150 % would be 540 W: above the workout's cap of 400 W,
    // and the trainer takes 350 W.
    let hard = Workout::new("hard").step(workout::Step::new(minutes(5), Target::percent(180.0)));
    let mut bench = Bench::with(&hard, devices(), Roles::default(), RideConfig::default())?;
    bench.command(RideCommand::AdjustIntensity(50));
    bench.command(RideCommand::Start);
    bench.run(30);
    assert_eq!(bench.machine.snapshot().target, Some(Watts(400)));
    assert!(bench.orders().iter().all(|order| match order {
        Order::SetPower(watts) => *watts <= Watts(350),
        Order::Release => true,
    }));
    Ok(())
}

#[test]
fn a_failed_command_is_given_again_and_told_to_the_rider() -> TestResult {
    let mut bench = Bench::riding(0)?;
    assert_eq!(bench.new_orders().len(), 1);
    bench.input(failed(Order::SetPower(Watts(100)), "busy"));
    assert_eq!(
        bench.alerts(),
        [Alert::TrainerNotObeying {
            reason: "busy".into()
        }]
    );
    bench.run(1);
    assert_eq!(bench.orders(), []);
    bench.run(6);
    assert!(is_power(bench.new_orders().last(), 100));
    // Every failure is recorded, and counted.
    bench.input(failed(Order::SetPower(Watts(100)), "busy"));
    assert!(matches!(
        &bench.records()[..],
        [Body::Answer(AnswerRecord { count: Some(2), error: Some(reason), .. })] if reason == "busy"
    ));
    bench.run(3);
    bench.input(done());
    assert_eq!(bench.alerts(), []);
    Ok(())
}

#[test]
fn a_failed_release_is_given_again() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.command(RideCommand::Pause);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.input(failed(RELEASED, "timeout"));
    bench.run(4);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.input(done());
    bench.run(10);
    assert_eq!(bench.new_orders(), []);
    Ok(())
}

// ---- Start and pause by themselves ---------------------------------------------

#[test]
fn pedalling_starts_the_workout() -> TestResult {
    let mut bench = Bench::ready()?;
    bench.run(30);
    assert_eq!(bench.state(), RideState::Ready);
    bench.pedal();
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    bench.assert_load_grows_to(100);

    let config = RideConfig {
        auto_start: false,
        ..RideConfig::default()
    };
    let mut bench = Bench::with(&workout(), devices(), Roles::default(), config)?;
    bench.run(30);
    assert_eq!(bench.state(), RideState::Ready);
    Ok(())
}

#[test]
fn stopping_the_legs_pauses_and_moving_them_resumes() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.stop_pedalling();
    bench.run(2);
    assert_eq!(bench.state(), RideState::Riding);
    bench.run(2);
    assert_eq!(bench.state(), STILL);
    assert_eq!(bench.pauses(), [Pause::Auto]);
    assert_eq!(bench.orders().last(), Some(&RELEASED));
    let elapsed = bench.machine.snapshot().elapsed;
    bench.run(60);
    assert_eq!(bench.machine.snapshot().elapsed, elapsed);
    bench.effects.clear();
    bench.pedal();
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    bench.assert_load_grows_to(100);
    Ok(())
}

#[test]
fn a_pause_of_the_rider_is_not_ended_by_pedalling() -> TestResult {
    let mut bench = in_state(RIDER)?;
    bench.run(60);
    assert_eq!(bench.state(), RIDER);
    // Also when it began by itself and the rider then asked for it.
    let mut bench = in_state(STILL)?;
    bench.command(RideCommand::Pause);
    bench.pedal();
    bench.run(10);
    assert_eq!(bench.state(), RIDER);
    Ok(())
}

#[test]
fn after_resuming_by_hand_the_rider_has_time_to_start() -> TestResult {
    let mut bench = in_state(STILL)?;
    bench.command(RideCommand::Resume);
    bench.run(9);
    assert_eq!(bench.state(), RideState::Riding);
    bench.run(2);
    assert_eq!(bench.state(), STILL);
    Ok(())
}

#[test]
fn automatic_pause_can_be_turned_off() -> TestResult {
    let config = RideConfig {
        auto_pause: None,
        ..RideConfig::default()
    };
    let mut bench = Bench::with(&workout(), devices(), Roles::default(), config)?;
    bench.command(RideCommand::Start);
    bench.run(20);
    bench.stop_pedalling();
    bench.run(60);
    assert_eq!(bench.state(), RideState::Riding);
    // The trainer is still waited for, and its return is no reason to load legs
    // at rest.
    bench.lose(TRAINER);
    bench.run(12);
    assert_eq!(bench.state(), GONE);
    bench.trainer = Some((0, 0.0));
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(10);
    assert_eq!(bench.state(), STILL);
    bench.pedal();
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    Ok(())
}

#[test]
fn a_trainer_that_always_says_zero_cadence_is_not_believed() -> TestResult {
    let mut bench = Bench::with(
        &workout(),
        devices().into_iter().take(1).collect(),
        Roles::default(),
        RideConfig::default(),
    )?;
    bench.trainer = Some((100, 0.0));
    bench.run(30);
    assert_eq!(bench.state(), RideState::Riding);
    bench.trainer = Some((0, 0.0));
    bench.run(4);
    assert_eq!(bench.state(), STILL);
    Ok(())
}

#[test]
fn silence_of_every_meter_is_no_reason_to_pause() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    (bench.trainer, bench.pedals) = (None, None);
    bench.run(30);
    assert_eq!(bench.state(), RideState::Riding);
    assert!(matches!(bench.alerts()[..], [Alert::NoPower { .. }, ..]));
    Ok(())
}

// ---- Trainer loss --------------------------------------------------------------

#[test]
fn a_short_loss_of_the_trainer_does_not_stop_the_timer() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.lose(TRAINER);
    bench.run(8);
    assert_eq!(bench.state(), RideState::Riding);
    assert!(matches!(bench.alerts()[..], [Alert::TrainerLost { .. }]));
    // Told all the same: its control keeps the last wish for its return.
    bench.command(RideCommand::AdjustIntensity(20));
    let orders = bench.new_orders();
    assert!(is_power(orders.last(), 120), "{orders:?}");
    bench.input(Input::TrainerAnswer(Answer {
        order: orders[0],
        reply: Reply::Kept,
    }));
    bench.pedal();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(2);
    assert_eq!(bench.new_orders(), []);
    assert_eq!(bench.alerts(), []);
    Ok(())
}

#[test]
fn a_long_loss_waits_for_the_trainer() -> TestResult {
    let mut bench = in_state(GONE)?;
    let paused_at = bench.machine.snapshot().elapsed;
    // The rider keeps pedalling; that does not bring the trainer back.
    bench.run(60);
    assert_eq!(bench.state(), GONE);
    assert_eq!(bench.machine.snapshot().elapsed, paused_at);
    bench.pedal();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    bench.assert_load_grows_to(100);
    Ok(())
}

#[test]
fn a_trainer_that_returns_during_a_pause_is_released() -> TestResult {
    // Told while it was away: its control sees to it.
    let mut bench = in_state(RideState::Riding)?;
    bench.lose(TRAINER);
    bench.run(12);
    assert_eq!(bench.state(), GONE);
    assert_eq!(bench.new_orders().last(), Some(&RELEASED));
    bench.stop_pedalling();
    bench.run(1);
    bench.trainer = Some((0, 0.0));
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(2);
    assert_eq!(bench.state(), STILL);
    assert_eq!(bench.new_orders(), []);
    bench.pedal();
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    Ok(())
}

#[test]
fn the_rider_may_ride_on_without_the_trainer() -> TestResult {
    let mut bench = in_state(GONE)?;
    bench.command(RideCommand::Resume);
    bench.assert_load_grows_to(100);
    bench.run(60);
    assert_eq!(bench.state(), RideState::Riding);
    bench.pedal();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    // The next loss is a new one.
    bench.lose(TRAINER);
    bench.run(12);
    assert_eq!(bench.state(), GONE);
    Ok(())
}

#[test]
fn losing_the_trainer_in_each_phase() -> TestResult {
    // Before the start: pedalling alone does not start a workout without it.
    let mut bench = Bench::ready()?;
    bench.lose(TRAINER);
    bench.pedals = Some((100, 85.0));
    bench.run(20);
    assert_eq!(bench.state(), RideState::Ready);
    bench.pedal();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);

    // During a pause of the rider: stays the rider's.
    let mut bench = in_state(RIDER)?;
    bench.lose(TRAINER);
    bench.run(30);
    assert_eq!(bench.state(), RIDER);

    // In a free ride: the trainer still matters for what comes next.
    let mut bench = in_state(RideState::Riding)?;
    bench.command(RideCommand::SkipStep);
    bench.lose(TRAINER);
    bench.run(12);
    assert_eq!(bench.state(), GONE);
    Ok(())
}

// ---- Power reference -----------------------------------------------------------

#[test]
fn a_lost_reference_is_replaced_and_comes_back() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    assert_eq!(&*bench.machine.snapshot().power.source, "Power meter");
    bench.lose(PEDALS);
    bench.run(1);
    let snapshot = bench.machine.snapshot();
    assert_eq!(&*snapshot.power.source, "Trainer");
    assert_eq!(snapshot.power_3s, Some(Watts(97)));
    // Cadence follows.
    assert_eq!(snapshot.cadence, Some(Rpm(85.0)));
    assert!(matches!(
        snapshot.alerts[..],
        [Alert::ReferenceFallback { .. }]
    ));
    assert_eq!(snapshot.state, RideState::Riding);
    bench.run(30);
    // Reconnected is not yet heard.
    bench.notice(PEDALS, Notice::Reconnected);
    assert_eq!(bench.references().len(), 1);
    bench.pedals = Some((103, 85.0));
    bench.run(1);
    assert_eq!(
        bench.references(),
        [
            (TRAINER.0, ReferenceReason::Fallback),
            (PEDALS.0, ReferenceReason::Restored)
        ]
    );
    assert_eq!(bench.machine.snapshot().power_3s, Some(Watts(103)));
    assert_eq!(bench.alerts(), []);
    Ok(())
}

#[test]
fn a_silent_reference_is_lost_as_well() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.pedals = None;
    bench.run(4);
    assert_eq!(bench.references(), []);
    bench.run(3);
    assert_eq!(bench.references(), [(TRAINER.0, ReferenceReason::Fallback)]);
    Ok(())
}

#[test]
fn a_fallback_keeps_what_was_learned() -> TestResult {
    let mut bench = Bench::riding(0)?;
    // A trainer that follows its command, pedals that read 6 W more.
    let follow = |bench: &mut Bench| {
        for second in 0..60 {
            if let Some(Order::SetPower(watts)) = bench.orders().last() {
                let noise = [2, -2, 0][second % 3];
                bench.trainer = Some((watts.0 + noise, 85.0));
                if bench.pedals.is_some() {
                    bench.pedals = Some((watts.0 + 6, 85.0));
                }
            }
            bench.run(1);
        }
    };
    follow(&mut bench);
    let learned = bench.machine.snapshot().control.map(|c| c.correction);
    assert!(
        learned.is_some_and(|c| (-7.0..-3.0).contains(&c)),
        "{learned:?}"
    );
    bench.lose(PEDALS);
    bench.run(10);
    let held = bench.machine.snapshot().control.ok_or("no control")?;
    assert_eq!(held.state, MatchState::ReferenceLost);
    let drift = held.correction - learned.unwrap_or_default();
    assert!(drift.abs() < 0.3, "{drift}");
    assert_eq!(held.matching, Matching::On);
    Ok(())
}

#[test]
fn a_third_meter_stands_in_but_teaches_the_controller_nothing() -> TestResult {
    const SPARE: SourceId = SourceId(3);
    let mut all = devices();
    all.push(DeviceInfo::new(
        SPARE,
        "x",
        "Spare meter",
        &[Capability::Power],
    ));
    let mut bench = Bench::with(&workout(), all, Roles::default(), RideConfig::default())?;
    bench.run(30);
    // The trainer obeys but no longer reports, and the pedals are gone.
    bench.trainer = None;
    bench.lose(PEDALS);
    for _ in 0..10 {
        bench.sample(SPARE, Reading::Power(Watts(250)));
        bench.run(1);
    }
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.power_3s, Some(Watts(250)));
    assert_eq!(
        bench.references().last(),
        Some(&(SPARE.0, ReferenceReason::Fallback))
    );
    assert_eq!(
        snapshot.control.map(|control| control.state),
        Some(MatchState::ReferenceLost)
    );
    Ok(())
}

#[test]
fn without_a_stand_in_the_reference_stays_and_the_rider_is_told() -> TestResult {
    let only_pedals = devices().into_iter().skip(1).collect();
    let mut bench = Bench::with(
        &workout(),
        only_pedals,
        Roles::default(),
        RideConfig::default(),
    )?;
    bench.trainer = None;
    bench.run(10);
    assert_eq!(bench.state(), RideState::Riding);
    // No trainer, no orders: a workout to follow by eye.
    assert_eq!(bench.orders(), []);
    assert_eq!(bench.machine.snapshot().control, None);
    bench.lose(PEDALS);
    bench.run(5);
    assert_eq!(bench.references(), []);
    assert_eq!(
        bench.alerts(),
        [Alert::NoPower {
            lost: "Bench pedals".into()
        }]
    );
    Ok(())
}

#[test]
fn the_rider_can_switch_the_reference() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.command(RideCommand::SwitchReference);
    let snapshot = bench.machine.snapshot();
    assert_eq!(&*snapshot.power.source, "Trainer");
    assert_eq!(
        snapshot.second_power.map(|p| p.source),
        Some("Power meter".into())
    );
    assert_eq!(
        snapshot.control.map(|c| c.matching),
        Some(Matching::TrainerIsReference)
    );
    assert_eq!(bench.references(), [(TRAINER.0, ReferenceReason::User)]);
    // Losing the other meter does not matter now.
    bench.lose(PEDALS);
    bench.run(10);
    assert_eq!(bench.references().len(), 1);
    // Choosing a lost one falls back at once.
    bench.command(RideCommand::SwitchReference);
    assert_eq!(
        bench.references()[1..],
        [
            (PEDALS.0, ReferenceReason::User),
            (TRAINER.0, ReferenceReason::Fallback)
        ]
    );
    // A strap measures no power, and this one is not there.
    bench.effects.clear();
    bench.command(RideCommand::SetReference(STRAP));
    bench.command(RideCommand::SetReference(SourceId(9)));
    assert_eq!(bench.references(), []);
    Ok(())
}

#[test]
fn matching_can_be_turned_off_and_on() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    let matching = |bench: &Bench| bench.machine.snapshot().control.map(|c| c.matching);
    assert_eq!(matching(&bench), Some(Matching::On));
    bench.command(RideCommand::ToggleMatching);
    assert_eq!(matching(&bench), Some(Matching::Off));
    bench.command(RideCommand::ToggleMatching);
    assert_eq!(matching(&bench), Some(Matching::On));

    let config = RideConfig {
        matching: false,
        ..RideConfig::default()
    };
    let bench = Bench::with(&workout(), devices(), Roles::default(), config)?;
    assert_eq!(matching(&bench), Some(Matching::Off));
    Ok(())
}

// ---- Other devices -------------------------------------------------------------

#[test]
fn a_lost_strap_only_shows() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    assert_eq!(bench.machine.snapshot().heart_rate, Some(Bpm(120)));
    bench.lose(STRAP);
    bench.run(30);
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.state, RideState::Riding);
    assert_eq!(snapshot.heart_rate, None);
    assert_eq!(snapshot.devices[2].link, LinkState::Lost);
    assert_eq!(bench.alerts(), [Alert::HeartRateLost]);
    // What the trainer relays will do.
    bench.sample(TRAINER, Reading::HeartRate(Bpm(130)));
    assert_eq!(bench.machine.snapshot().heart_rate, Some(Bpm(130)));
    bench.strap = Some(125);
    bench.notice(STRAP, Notice::Reconnected);
    bench.run(1);
    assert_eq!(bench.machine.snapshot().heart_rate, Some(Bpm(125)));
    assert_eq!(bench.alerts(), []);
    Ok(())
}

#[test]
fn roles_can_be_pinned() -> TestResult {
    let roles = Roles {
        power_reference: Some(TRAINER),
        cadence: Some(PEDALS),
        heart_rate: Some(TRAINER),
        ..Roles::default()
    };
    let mut bench = Bench::with(&workout(), devices(), roles, RideConfig::default())?;
    bench.trainer = Some((100, 60.0));
    bench.run(3);
    let snapshot = bench.machine.snapshot();
    assert_eq!(&*snapshot.power.source, "Trainer");
    assert_eq!(snapshot.cadence, Some(Rpm(85.0)));
    assert_eq!(snapshot.heart_rate, None);
    bench.lose(PEDALS);
    assert_eq!(bench.machine.snapshot().cadence, None);
    Ok(())
}

#[test]
fn device_states_and_batteries_are_shown() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.input(Input::Device(DeviceEvent::Battery {
        source: PEDALS,
        at: Instant(0),
        percent: 34,
    }));
    bench.notice(STRAP, Notice::Stale(Capability::HeartRate));
    let devices = bench.machine.snapshot().devices;
    let shown: Vec<_> = devices
        .iter()
        .map(|d| (&*d.role, d.link, d.battery))
        .collect();
    assert_eq!(
        shown,
        [
            ("trainer", LinkState::Connected, None),
            ("power · cadence", LinkState::Connected, Some(34)),
            ("heart rate", LinkState::Silent, None),
        ]
    );
    // Something unknown to the ride is ignored.
    bench.effects.clear();
    bench.sample(SourceId(7), Reading::Power(Watts(999)));
    bench.notice(SourceId(7), Notice::Lost);
    assert!(bench.effects.is_empty());
    Ok(())
}

#[test]
fn every_change_of_a_link_is_recorded() -> TestResult {
    let mut bench = Bench::ready()?;
    bench.effects.clear();
    let link = |state, capability| Body::Link {
        src: PEDALS.0,
        state,
        capability,
    };
    let power = Some(journal::Capability::Power);
    for (notice, expected) in [
        (
            Notice::Stale(Capability::Power),
            link(LinkStatus::Stale, power),
        ),
        (
            Notice::Resumed(Capability::Power),
            link(LinkStatus::Resumed, power),
        ),
        (Notice::Lost, link(LinkStatus::Lost, None)),
        (Notice::Reconnected, link(LinkStatus::Connected, None)),
    ] {
        bench.notice(PEDALS, notice);
        assert!(bench.records().contains(&expected), "{expected:?}");
        bench.effects.clear();
    }
    bench.notice(
        PEDALS,
        Notice::ReconnectFailed {
            attempt: 1,
            error: TransportError::NotConnected,
        },
    );
    assert!(matches!(
        &bench.records()[..],
        [Body::Diagnostic { message }] if message.contains("Bench pedals")
    ));
    Ok(())
}

// ---- What the rider is told ----------------------------------------------------

#[test]
fn a_trainer_at_its_limit_is_explained() -> TestResult {
    let mut bench = Bench::riding(0)?;
    // Told 100 W, it holds 130 and says so as little as it obeys.
    bench.trainer = Some((100, 85.0));
    bench.pedals = Some((130, 85.0));
    bench.run(20);
    assert_eq!(bench.alerts(), []);
    bench.run(20);
    assert_eq!(bench.alerts(), [Alert::TrainerNotFollowing]);
    let status = bench.machine.snapshot().control.ok_or("no control")?;
    assert_eq!(status.describe(), "trainer at its limit");
    assert_eq!(status.correction, 0.0);
    // The rider slows down, the flywheel with it.
    bench.pedals = Some((101, 70.0));
    bench.run(40);
    assert_eq!(bench.alerts(), []);
    Ok(())
}

#[test]
fn a_meter_that_reads_half_is_reported() -> TestResult {
    let mut bench = Bench::riding(0)?;
    for second in 0..60 {
        if let Some(Order::SetPower(watts)) = bench.orders().last() {
            bench.trainer = Some((watts.0 + [2, -2][second % 2], 85.0));
            // One pedal asleep.
            bench.pedals = Some((watts.0 / 2, 85.0));
        }
        bench.run(1);
    }
    assert_eq!(bench.alerts(), [Alert::ReferenceImplausible]);
    let control = bench.machine.snapshot().control.ok_or("no control")?;
    assert_eq!(control.correction, 0.0);
    Ok(())
}

#[test]
fn a_journal_that_cannot_be_written_is_shown_until_it_can() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.input(Input::Journal(Err("no space left".into())));
    assert_eq!(
        bench.alerts(),
        [Alert::NotRecording {
            reason: "no space left".into()
        }]
    );
    bench.run(5);
    assert_eq!(bench.state(), RideState::Riding);
    bench.input(Input::Journal(Ok(())));
    assert_eq!(bench.alerts(), []);
    Ok(())
}

#[test]
fn every_alert_has_words() {
    let name: Arc<str> = "X".into();
    for alert in [
        Alert::TrainerLost { name: name.clone() },
        Alert::TrainerNotObeying {
            reason: name.clone(),
        },
        Alert::ReferenceFallback {
            lost: name.clone(),
            using: name.clone(),
        },
        Alert::NoPower { lost: name.clone() },
        Alert::TrainerNotFollowing,
        Alert::ReferenceImplausible,
        Alert::LoadHeldBack,
        Alert::HeartRateLost,
        Alert::NotRecording { reason: name },
    ] {
        assert!(alert.title().len() <= 45, "{}", alert.title());
        assert!(alert.explanation().len() > alert.title().len());
    }
}

// ---- Numbers -------------------------------------------------------------------

#[test]
fn the_snapshot_follows_the_ride() -> TestResult {
    let mut bench = Bench::ready()?;
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.elapsed, Duration::ZERO);
    assert_eq!(snapshot.target, Some(Watts(100)));
    assert!(!snapshot.is_in_progress());
    assert!(snapshot.history.is_empty());

    bench.pedal();
    bench.command(RideCommand::Start);
    bench.run(100);
    let snapshot = bench.machine.snapshot();
    assert!(snapshot.is_in_progress());
    assert_eq!(snapshot.elapsed, Duration::from_secs(100));
    assert_eq!(snapshot.position(), Duration::from_secs(100));
    assert_eq!(snapshot.remaining, Duration::from_secs(620));
    assert_eq!(snapshot.step_average, Some(Watts(103)));
    assert_eq!(snapshot.history.len(), 100);
    // At 103 W a rider of 70 kg gets close to 26 km/h, not the 32 km/h of the
    // trainer's flywheel.
    let kmh = snapshot.speed.0 * 3.6;
    assert!((25.0..27.0).contains(&kmh), "{kmh}");
    assert!(
        (550.0..700.0).contains(&snapshot.distance.0),
        "{snapshot:?}"
    );
    assert_eq!(snapshot.course, None);

    bench.command(RideCommand::SkipStep);
    bench.run(1);
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.position(), Duration::from_secs(301));
    assert_eq!(snapshot.elapsed, Duration::from_secs(101));
    assert_eq!(snapshot.target, None);
    assert_eq!(snapshot.current_step().map(|s| &*s.name), Some("Free ride"));
    assert_eq!(snapshot.next_step().map(|s| s.duration), Some(minutes(5)));

    // Extending holds the position at the planned end of the step.
    bench.command(RideCommand::ExtendStep(minutes(1)));
    bench.run(150);
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.position(), minutes(7));
    assert_eq!(snapshot.step.map(|s| s.remaining.as_secs()), Some(29));
    Ok(())
}

#[test]
fn a_course_gives_position_and_climbing() -> TestResult {
    let hill = Course::from_gradients(&[(Metres(5000.0), GradePercent(5.0))])?;
    let config = RideConfig {
        course: Some(hill.into()),
        ..RideConfig::default()
    };
    let mut bench = Bench::with(&workout(), devices(), Roles::default(), config)?;
    bench.run(61);
    let snapshot = bench.machine.snapshot();
    let course = snapshot.course.ok_or("no course")?;
    assert!(snapshot.distance.0 > 50.0);
    let share = course.climbed.0 / snapshot.distance.0;
    assert!((share - 0.05).abs() < 0.001, "{share}");
    assert!((course.altitude.0 - course.climbed.0).abs() < 0.1);
    let positions = bench
        .records()
        .iter()
        .filter(|body| matches!(body, Body::Position(_)))
        .count();
    assert_eq!(positions as u64, snapshot.elapsed.as_secs());
    Ok(())
}

#[test]
fn an_unusable_setup_is_refused() -> TestResult {
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    let build = |devices, config| {
        RideMachine::new(
            workout.clone(),
            devices,
            Roles::default(),
            config,
            Instant(0),
        )
        .err()
    };
    assert_eq!(
        build(Vec::new(), RideConfig::default()),
        Some(SetupError::Roles(RoleError::NoPower))
    );
    let config = RideConfig {
        power_match: PowerMatchConfig {
            max_correction_rate: -1.0,
            ..PowerMatchConfig::default()
        },
        ..RideConfig::default()
    };
    assert!(matches!(
        build(devices(), config),
        Some(SetupError::Controller(_))
    ));
    Ok(())
}

// ---- After the safety review ----------------------------------------------------

#[test]
fn a_returning_trainer_alone_does_not_resume_the_ride() -> TestResult {
    // Nobody can tell whether the rider pedals: the pedals are gone, and the
    // trainer that is back says nothing.
    let mut bench = in_state(GONE)?;
    bench.lose(PEDALS);
    bench.run(6);
    bench.effects.clear();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.run(30);
    assert_eq!(bench.state(), STILL);
    assert_eq!(bench.new_orders(), []);
    // Its power is a sign, where cadence is unknown.
    bench.sample(TRAINER, Reading::Power(Watts(45)));
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    Ok(())
}

#[test]
fn resuming_by_hand_without_any_cadence_starts_light() -> TestResult {
    let mut bench = in_state(RIDER)?;
    (bench.trainer, bench.pedals) = (None, None);
    bench.run(6);
    bench.effects.clear();
    bench.command(RideCommand::Resume);
    bench.run(9);
    assert!(bench.alerts().iter().all(|a| *a != Alert::LoadHeldBack));
    bench.run(6);
    let orders = bench.new_orders();
    assert!(!orders.is_empty());
    assert!(
        orders
            .iter()
            .all(|order| matches!(order, Order::SetPower(watts) if watts.0 <= 50)),
        "{orders:?}"
    );
    assert!(bench.alerts().contains(&Alert::LoadHeldBack));
    Ok(())
}

#[test]
fn a_release_is_given_during_the_hold_after_a_failure() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.input(failed(Order::SetPower(Watts(100)), "timeout"));
    bench.command(RideCommand::AdjustIntensity(10));
    assert_eq!(bench.new_orders(), []);
    bench.command(RideCommand::Pause);
    assert_eq!(bench.new_orders(), [RELEASED]);
    Ok(())
}

#[test]
fn skipping_right_after_a_step_has_begun_is_ignored() -> TestResult {
    let mut bench = Bench::riding(299)?;
    let step = |bench: &Bench| bench.machine.snapshot().step.map(|s| s.index);
    bench.run(1);
    assert_eq!(step(&bench), Some(1));
    // Meant for the step that has just ended by itself.
    bench.now += 400;
    bench.command(RideCommand::SkipStep);
    assert_eq!(step(&bench), Some(1));
    bench.run(1);
    bench.command(RideCommand::SkipStep);
    // Pressed twice.
    bench.now += 200;
    bench.command(RideCommand::SkipStep);
    assert_eq!(step(&bench), Some(2));
    // Also without the timer running, once the moment is over.
    bench.command(RideCommand::Pause);
    bench.run(2);
    bench.command(RideCommand::SkipStep);
    assert_eq!(bench.state(), RideState::Finished);
    Ok(())
}

#[test]
fn a_sleep_stops_the_timer_and_frees_the_trainer() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    let elapsed = bench.machine.snapshot().elapsed;
    bench.input(Input::Slept(Duration::from_secs(600)));
    assert_eq!(bench.new_orders(), [RELEASED]);
    // The clock is put right after that; what was last heard is long ago.
    bench.now += 600_000;
    bench.input(Input::Tick);
    assert_eq!(bench.state(), STILL);
    assert_eq!(bench.machine.snapshot().elapsed, elapsed);
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    // Asleep during a pause of the rider: nothing changes.
    let mut bench = in_state(RIDER)?;
    bench.input(Input::Slept(Duration::from_secs(600)));
    assert_eq!(bench.new_orders(), []);
    assert_eq!(bench.state(), RIDER);
    Ok(())
}

// ---- After the first tests on real devices --------------------------------------

#[test]
fn a_real_smoothed_trainer_is_matched_to_the_pedals() -> TestResult {
    // KICKR CORE 2 told to hold 120 W, 2026-12-23: power and cadence once a
    // second, from 10 s after the target to its release. The rider coasted once.
    const READINGS: [(i16, u8); 58] = [
        (122, 46),
        (121, 48),
        (120, 50),
        (120, 51),
        (121, 52),
        (121, 54),
        (120, 54),
        (122, 55),
        (122, 57),
        (121, 60),
        (121, 63),
        (121, 66),
        (119, 68),
        (120, 70),
        (122, 71),
        (121, 73),
        (120, 75),
        (121, 78),
        (121, 81),
        (121, 81),
        (121, 82),
        (121, 84),
        (119, 85),
        (120, 87),
        (119, 86),
        (120, 87),
        (119, 87),
        (119, 88),
        (0, 88),
        (0, 88),
        (103, 0),
        (121, 83),
        (120, 85),
        (119, 87),
        (120, 89),
        (119, 89),
        (119, 90),
        (120, 91),
        (121, 92),
        (119, 92),
        (119, 93),
        (119, 93),
        (120, 93),
        (119, 90),
        (119, 89),
        (119, 89),
        (120, 94),
        (120, 94),
        (119, 93),
        (119, 92),
        (120, 92),
        (119, 92),
        (120, 93),
        (120, 94),
        (119, 94),
        (120, 94),
        (119, 95),
        (119, 95),
    ];
    let steady = Workout::new("steady").step(workout::Step::new(minutes(20), Target::watts(120.0)));
    let mut bench = Bench::with(&steady, devices(), Roles::default(), RideConfig::default())?;
    bench.command(RideCommand::Start);
    // As recorded, then on and on as in the steady part after the coast. The
    // trainer really delivers 5 % and 3 W more than it was told and reports.
    let delivers = |command: i16| f64::from(command) * 1.05 + 3.0;
    let mut pedals = Vec::new();
    let steadily = READINGS[34..].iter().cycle();
    for (second, &(watts, rpm)) in READINGS.iter().chain(steadily).take(300).enumerate() {
        let Some(Order::SetPower(command)) = bench.orders().last().copied() else {
            return Err("not in ERG".into());
        };
        let is_coasting = watts == 0;
        let reading = command.0 + watts - 120;
        bench.trainer = Some((if is_coasting { 0 } else { reading }, f32::from(rpm)));
        let noise = [3, -4, 1, 0][second % 4];
        let power = if is_coasting {
            0
        } else {
            delivers(command.0).round() as i16 + noise
        };
        bench.pedals = Some((power, f32::from(rpm)));
        bench.run(1);
        assert_eq!(bench.alerts(), [], "after {second} s");
        pedals.push(f64::from(power));
    }
    // Told 120 W it would be 129 at the pedals.
    let steady = pedals[120..].iter().sum::<f64>() / 180.0;
    assert!((steady - 120.0).abs() < 1.5, "{steady}");

    // Once a second the journal has what it takes to judge the matching.
    let records: Vec<ControllerRecord> = bench
        .records()
        .into_iter()
        .filter_map(|body| match body {
            Body::Controller(record) => Some(record),
            _ => None,
        })
        .collect();
    assert!(records.len() >= 300, "{}", records.len());
    let last = records.last().ok_or("nothing recorded")?;
    assert_eq!((last.state.as_str(), last.target), ("tracking", Some(120)));
    for average in [
        last.command_average,
        last.reference_average,
        last.trainer_average,
    ] {
        assert!(average.is_some_and(|watts| (105.0..125.0).contains(&watts)));
    }
    assert!(last.uncertainty_w.is_some_and(|watts| watts < 1.5));
    assert!(last.gain.zip(last.offset_w).is_some());
    assert!(last.cadence_rpm.is_some());
    Ok(())
}

#[test]
fn speed_and_distance_come_from_the_power_alone() -> TestResult {
    let ride = |weight_kg: f32| -> Result<Bench, Box<dyn core::error::Error>> {
        let config = RideConfig {
            weight_kg: Some(weight_kg),
            ..RideConfig::default()
        };
        let mut bench = Bench::with(&workout(), devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        bench.run(120);
        Ok(bench)
    };
    let mut bench = ride(60.0)?;
    let before = bench.machine.snapshot();
    assert!(before.speed.0 > ride(90.0)?.machine.snapshot().speed.0);
    // Flat road: no course to show or to record.
    assert_eq!(before.course, None);
    let records = bench.records();
    assert!(!records.iter().any(|body| matches!(body, Body::Position(_))));
    let travelled = records
        .iter()
        .filter(|body| matches!(body, Body::Travel(_)));
    assert_eq!(travelled.count(), 120);
    // The flywheel's speed is recorded as a sample all the same.
    assert!(
        records
            .iter()
            .any(|body| matches!(body, Body::Speed { .. }))
    );

    // Paused, nothing moves, whatever the flywheel says.
    bench.command(RideCommand::Pause);
    bench.run(60);
    let paused = bench.machine.snapshot();
    assert_eq!(paused.speed, MetresPerSecond(0.0));
    assert_eq!(paused.distance, before.distance);
    Ok(())
}
