//! Every rule of a ride, on a scripted rider and devices.

mod gears;
mod memory_reviewed;
mod race;
mod shelter;

use coach_core::codec::ftms::SupportedPowerRange;
use coach_core::control::{MatchState, PowerMatchConfig};
use coach_core::course::Course;
use coach_core::gears::GearsConfig;
use coach_core::units::{GradePercent, Metres, MetresPerSecond};
use coach_core::workout::{self, Limits, Target, Workout};
use coach_devices::control::{
    Asked, ControlError, NotRestored, RELEASE_ANSWERED_WITHIN, ResistanceLevel,
};
use coach_devices::transport::TransportError;
use coach_record::journal::{ControllerRecord, FinishCause, PauseCause as Pause};

use super::*;
use crate::alert::Alert;
use crate::snapshot::{LinkState, Missing, PauseCause, RideState, total_duration};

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
    /// What the trainer says of the speed of its wheel.
    wheel: f32,
    pedals: Option<(i16, f32)>,
    strap: Option<u16>,
    /// How the trainer answers. What it answers by itself is left out of the
    /// effects.
    answers: Answers,
    /// The answer on its way, and when it arrives.
    answer: Option<(u64, Answer)>,
    /// The number of the last order.
    given: u64,
}

/// How the trainer answers the orders it carries out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Answers {
    AtOnce,
    /// After so many milliseconds. As in the ride, an answer that a newer order
    /// overtakes is never heard.
    Late(u64),
    /// Never: the test does it.
    ByHand,
}

impl Bench {
    fn with(
        workout: &Workout,
        devices: Vec<DeviceInfo>,
        roles: Roles,
        config: RideConfig,
    ) -> Result<Self, Box<dyn core::error::Error>> {
        let workout = workout.resolve(Watts(200), &Limits::default())?;
        Self::in_mode(RideMode::workout(workout), devices, roles, config)
    }

    fn in_mode(
        mode: RideMode,
        devices: Vec<DeviceInfo>,
        roles: Roles,
        config: RideConfig,
    ) -> Result<Self, Box<dyn core::error::Error>> {
        let machine = RideMachine::new(mode, devices, roles, config, Instant(0))?;
        let mut bench = Self {
            machine,
            now: 0,
            effects: Vec::new(),
            trainer: Some((97, 85.0)),
            wheel: 9.0,
            pedals: Some((103, 85.0)),
            strap: Some(120),
            answers: Answers::AtOnce,
            answer: None,
            given: 0,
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
        for effect in self.machine.handle(input, Instant(self.now)) {
            if let Effect::Trainer { number, order } = effect {
                self.given = number;
                // A trainer that is only silent does what it is told.
                let reply = if self.machine.is_trainer_lost() {
                    Reply::Kept
                } else {
                    Reply::Done(None)
                };
                let after = match self.answers {
                    Answers::AtOnce => Some(0),
                    Answers::Late(after) => Some(after),
                    Answers::ByHand => None,
                };
                self.answer = after.map(|after| {
                    let answer = Answer {
                        number,
                        order,
                        reply,
                    };
                    (self.now + after, answer)
                });
                self.hear_answer();
            }
            self.effects.push((self.now, effect));
        }
    }

    fn hear_answer(&mut self) {
        if let Some((_, answer)) = self.answer.take_if(|(at, _)| *at <= self.now) {
            let input = Input::TrainerAnswer(answer);
            self.machine.handle(input, Instant(self.now));
        }
    }

    /// The trainer's answer to the last order, which is this one.
    fn answers_with(&mut self, order: Order, reply: Reply) {
        self.answer_to(self.given, order, reply);
    }

    fn answer_to(&mut self, number: u64, order: Order, reply: Reply) {
        self.input(Input::TrainerAnswer(Answer {
            number,
            order,
            reply,
        }));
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
            self.hear_answer();
            if self.now % 1000 == 500 {
                if let Some((watts, rpm)) = self.trainer {
                    self.sample(TRAINER, Reading::Power(Watts(watts)));
                    self.sample(TRAINER, Reading::Cadence(Rpm(rpm)));
                    self.sample(TRAINER, Reading::Speed(MetresPerSecond(self.wheel)));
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
                Effect::Trainer { order, .. } => Some(*order),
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
            matches!(orders.first(), Some(Order::Hold(Load::Power(first))) if first.0 <= 55),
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

fn power(watts: i16) -> Order {
    Order::Hold(Load::Power(Watts(watts)))
}

fn failed(reason: &str) -> Reply {
    Reply::Failed(reason.to_owned())
}

/// Whether it asks for about this power: the bench's meters differ by 6 %, which
/// the controller corrects.
fn is_power(order: Option<&Order>, watts: i16) -> bool {
    matches!(order, Some(Order::Hold(Load::Power(w))) if w.0.abs_diff(watts) <= watts.unsigned_abs() / 14)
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
        RideState::Paused(PauseCause::Slept(_)) => {
            bench.input(Input::Slept(Duration::from_secs(600)));
        }
        RideState::Paused(PauseCause::PowerLost) => return Err("only in a race".into()),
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
    let table: [(RideCommand, [RideState; 6]); 13] = [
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
                    !matches!(bench.orders().last(), Some(Order::Hold(_))),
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
        Order::Hold(Load::Power(watts)) => *watts <= Watts(350),
        Order::Hold(_) => false,
        Order::Release => true,
    }));
    Ok(())
}

#[test]
fn a_failed_command_is_given_again_and_told_to_the_rider() -> TestResult {
    let mut bench = Bench::riding(0)?;
    assert_eq!(bench.new_orders().len(), 1);
    bench.answers = Answers::ByHand;
    bench.answers_with(power(50), failed("busy"));
    assert_eq!(
        bench.alerts(),
        [Alert::TrainerNotObeying {
            reason: "busy".into()
        }]
    );
    bench.run(1);
    assert_eq!(bench.orders(), []);
    bench.run(2);
    assert!(!bench.new_orders().is_empty());
    // Every failure is recorded, and counted.
    bench.answers_with(power(50), failed("busy"));
    assert!(matches!(
        &bench.records()[..],
        [Body::Answer(AnswerRecord { count: Some(2), error: Some(reason), .. })] if reason == "busy"
    ));
    bench.answers = Answers::AtOnce;
    bench.run(8);
    assert!(is_power(bench.new_orders().last(), 100));
    assert_eq!(bench.alerts(), []);
    Ok(())
}

/// The powers it was asked to hold since the last call.
fn new_powers(bench: &mut Bench) -> Vec<i16> {
    let powers = |order: Order| match order {
        Order::Hold(Load::Power(watts)) => Some(watts.0),
        _ => None,
    };
    bench.new_orders().into_iter().filter_map(powers).collect()
}

#[test]
fn the_load_does_not_jump_after_a_write_that_failed_or_hung() -> TestResult {
    let hard = Workout::new("hard").step(workout::Step::new(minutes(20), Target::watts(270.0)));
    for hangs in [false, true] {
        for lost in [1, 3, 8] {
            let label = format!("{lost} s, hanging {hangs}");
            let mut bench = Bench::with(&hard, devices(), Roles::default(), RideConfig::default())?;
            bench.trainer = Some((270, 85.0));
            bench.pedals = Some((270, 85.0));
            bench.command(RideCommand::Start);
            bench.run(40);
            // The rider nearly stops and comes back to 52 rpm.
            for rpm in [40.0, 25.0, 15.0, 52.0, 52.0] {
                bench.pedals = Some((100, rpm));
                bench.run(1);
            }
            let mut held = *new_powers(&mut bench).last().ok_or("no load")?;
            assert!((30..100).contains(&held), "{held}");
            bench.answers = Answers::ByHand;
            for _ in 0..lost {
                bench.run(1);
                if let (Some(&watts), false) = (new_powers(&mut bench).last(), hangs) {
                    bench.answers_with(power(watts), failed("busy"));
                }
            }
            if hangs {
                // At last it answers, to the last order.
                let last = bench.machine.snapshot().control.and_then(|c| c.commanded);
                let last = last.ok_or("nothing commanded")?;
                assert!(last.0 - held <= 20, "{label}: {held} to {last:?}");
                held = last.0;
                bench.answers_with(power(last.0), Reply::Done(None));
            }
            bench.answers = Answers::AtOnce;
            bench.run(20);
            for watts in new_powers(&mut bench) {
                assert!(watts - held <= 20, "{label}: {held} to {watts} W");
                held = watts;
            }
            assert!(held > 250, "{label}: only {held} W in the end");
        }
    }
    Ok(())
}

/// Riding at 270 W for a while.
fn riding_hard() -> Result<Bench, Box<dyn core::error::Error>> {
    let hard = Workout::new("hard").step(workout::Step::new(minutes(60), Target::watts(270.0)));
    let mut bench = Bench::with(&hard, devices(), Roles::default(), RideConfig::default())?;
    bench.trainer = Some((270, 85.0));
    bench.pedals = Some((270, 85.0));
    bench.command(RideCommand::Start);
    bench.run(40);
    assert!(is_power(bench.new_orders().last(), 270));
    Ok(bench)
}

#[test]
fn the_load_does_not_jump_when_nothing_is_heard_of_the_relief() -> TestResult {
    #[derive(Debug, Clone, Copy)]
    enum Relief {
        Answered,
        /// Slower than the orders follow each other.
        Late(u64),
        /// Carried out, and never answered.
        Unheard,
        /// Carried out, and counted as failed.
        Failed,
    }
    for relief in [
        Relief::Answered,
        Relief::Late(900),
        Relief::Late(1500),
        Relief::Late(4000),
        Relief::Unheard,
        Relief::Failed,
    ] {
        for back_at in [52.0, 60.0, 85.0] {
            let mut bench = riding_hard()?;
            bench.answers = match relief {
                Relief::Answered => Answers::AtOnce,
                Relief::Late(after) => Answers::Late(after),
                Relief::Unheard | Relief::Failed => Answers::ByHand,
            };
            let mut held = 270;
            let mut least = held;
            for second in 0..40 {
                let rpm = [40.0, 25.0, 15.0].get(second).copied().unwrap_or(back_at);
                bench.pedals = Some((100, rpm));
                bench.run(1);
                // Every order arrives; only the answers may not.
                for watts in new_powers(&mut bench) {
                    assert!(
                        watts - held <= 20,
                        "{relief:?}: {held} to {watts} W at {rpm} rpm"
                    );
                    held = watts;
                    least = least.min(held);
                    if matches!(relief, Relief::Failed) && second < 6 {
                        bench.answers_with(power(watts), failed("no answer in time"));
                    }
                }
                // The link is well again after a while.
                if second == 10 {
                    bench.answers = Answers::AtOnce;
                    bench.answers_with(power(held), Reply::Done(None));
                }
            }
            assert!(least < 80, "{relief:?}: {least}");
            assert!(held > 250, "{relief:?}: only {held} W in the end");
        }
    }
    Ok(())
}

#[test]
fn a_trainer_that_comes_back_is_loaded_as_at_a_start() -> TestResult {
    // It is told the last wish at once on its return. After 10 s the ride waits
    // for it, unless the rider goes on without.
    for (label, gone, goes_on, slows_down) in [
        ("short", 2, false, false),
        ("short, at a slow cadence", 9, false, true),
        ("long, with a pause", 60, false, false),
        ("without the trainer", 60, true, false),
        ("without the trainer, for long", 1200, true, false),
    ] {
        let mut bench = riding_hard()?;
        if slows_down {
            for rpm in [40.0, 25.0, 15.0] {
                bench.pedals = Some((60, rpm));
                bench.run(1);
            }
        }
        bench.new_orders();
        bench.lose(TRAINER);
        bench.pedals = Some((100, 85.0));
        if goes_on {
            bench.run(12);
            assert_eq!(bench.state(), GONE, "{label}");
            bench.command(RideCommand::Resume);
        }
        bench.run(gone);
        let state = if gone > 10 && !goes_on {
            GONE
        } else {
            RideState::Riding
        };
        assert_eq!(bench.state(), state, "{label}");
        // What its control sends when it is back.
        if let Some(Order::Hold(Load::Power(wish))) = bench.new_orders().last() {
            assert!(wish.0 <= 50, "{label}: {wish:?} at once");
        } else {
            assert_eq!(state, GONE, "{label}");
        }
        bench.trainer = Some((50, 85.0));
        bench.notice(TRAINER, Notice::Reconnected);
        let mut held = 50;
        for _ in 0..30 {
            bench.run(1);
            for watts in new_powers(&mut bench) {
                // To 270 W in 5 s, as after any pause.
                assert!(watts - held <= 60, "{label}: {held} to {watts} W");
                held = watts;
            }
        }
        assert!(held > 250, "{label}: only {held} W in the end");
    }
    Ok(())
}

#[test]
fn a_command_that_failed_just_before_or_during_the_loss_brings_no_load_back() -> TestResult {
    // After a failure orders wait for 2 s; what a lost trainer is to be told on
    // its return does not.
    for fails_when_gone in [false, true] {
        for gone in [0, 1, 2, 3] {
            let mut bench = riding_hard()?;
            bench.answers = Answers::ByHand;
            bench.command(RideCommand::AdjustIntensity(-5));
            bench.run(1);
            // What its control keeps for it: the last order it was given.
            let mut wish = *new_powers(&mut bench).last().ok_or("no order")?;
            assert!(wish > 200);
            if !fails_when_gone {
                bench.answers_with(power(wish), failed("no answer in time"));
            }
            bench.lose(TRAINER);
            for watts in new_powers(&mut bench) {
                wish = watts;
                if fails_when_gone {
                    bench.answers_with(power(watts), failed("no answer in time"));
                }
            }
            bench.run(gone);
            let orders = new_powers(&mut bench);
            // One a second at most, however often it fails.
            assert!(orders.len() as u64 <= gone + 1, "{orders:?}");
            wish = orders.last().copied().unwrap_or(wish);
            assert!(wish <= 50, "{wish} W at once, gone for {gone} s");
        }
    }
    Ok(())
}

#[test]
fn one_slow_turn_of_the_pedals_takes_no_load_off_and_a_second_does() -> TestResult {
    let mut bench = riding_hard()?;
    // A short coast: the pedals read one turn at 39 rpm, the trainer goes on.
    bench.pedals = Some((226, 39.0));
    bench.run(1);
    bench.pedals = Some((270, 85.0));
    bench.run(3);
    let told = new_powers(&mut bench);
    assert!(told.iter().all(|&watts| watts > 250), "{told:?}");
    // Legs that do slow down.
    bench.pedals = Some((226, 39.0));
    bench.run(2);
    let told = new_powers(&mut bench);
    assert!(told.last().is_some_and(|&watts| watts < 200), "{told:?}");
    Ok(())
}

#[test]
fn a_new_step_while_the_load_comes_back_does_not_jump() -> TestResult {
    let step = || workout::Step::new(Duration::from_secs(60), Target::watts(270.0));
    let steps = Workout::new("steps").step(step()).step(step());
    let mut bench = Bench::with(&steps, devices(), Roles::default(), RideConfig::default())?;
    bench.trainer = Some((270, 85.0));
    bench.pedals = Some((270, 85.0));
    bench.command(RideCommand::Start);
    bench.run(55);
    let mut held = *new_powers(&mut bench).last().ok_or("no load")?;
    // The rider nearly stops in the last seconds of the first step.
    for second in 0..30 {
        let rpm = if second < 3 { 15.0 } else { 53.0 };
        bench.pedals = Some((60, rpm));
        bench.run(1);
        for watts in new_powers(&mut bench) {
            assert!(watts - held <= 20, "{held} to {watts} W after {second} s");
            held = watts;
        }
    }
    assert!(held > 250, "{held}");
    Ok(())
}

#[test]
fn a_trainer_lost_right_after_the_order_is_told_a_light_load_in_time() -> TestResult {
    // Back within the second: before the next decision was due.
    let mut bench = riding_hard()?;
    bench.lose(TRAINER);
    let wish = new_powers(&mut bench);
    assert!(wish.last().is_some_and(|&watts| watts <= 50), "{wish:?}");
    Ok(())
}

#[test]
fn a_slope_does_not_jump_after_writes_that_failed() -> TestResult {
    for hangs in [false, true] {
        let mut bench = on(slope(15.0), config())?;
        bench.run(2);
        let before = *grades(&mut bench).last().ok_or("no slope")?;
        bench.answers = Answers::ByHand;
        for _ in 0..8 {
            bench.run(1);
            if let (Some(&last), false) = (bench.new_orders().last(), hangs) {
                bench.answers_with(last, failed("busy"));
            }
        }
        if hangs {
            let held = bench.machine.snapshot().resistance.and_then(|r| r.held);
            let order = Order::Hold(held.ok_or("nothing held")?);
            let reply = Reply::Done(None);
            bench.answers_with(order, reply);
        }
        bench.answers = Answers::AtOnce;
        bench.run(20);
        let after = grades(&mut bench);
        // It grows by 2 % a second; two steps if the last one arrived unseen.
        let first = *after.first().ok_or("nothing asked for")?;
        assert!(
            first - before <= 4.1,
            "{before} to {first}, hanging {hangs}"
        );
        assert!(after.windows(2).all(|pair| pair[1] - pair[0] <= 2.1));
        assert_eq!(after.last(), Some(&15.0));
    }
    Ok(())
}

#[test]
fn a_failed_release_is_given_again() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.command(RideCommand::Pause);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.answers_with(RELEASED, failed("timeout"));
    bench.run(4);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.answers_with(RELEASED, Reply::Done(Some("reset")));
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
    // Told all the same: its control keeps the last wish for its return. So that
    // is a light one, whatever the workout asks for meanwhile.
    bench.command(RideCommand::AdjustIntensity(20));
    bench.run(2);
    let wishes = new_powers(&mut bench);
    assert!(wishes.iter().all(|&watts| watts <= 50), "{wishes:?}");
    assert!(!wishes.is_empty());
    bench.pedal();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.assert_load_grows_to(120);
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
    bench.run(60);
    assert_eq!(bench.state(), RideState::Riding);
    bench.pedal();
    bench.notice(TRAINER, Notice::Reconnected);
    bench.notice(TRAINER, Notice::ControlRestored);
    bench.effects.clear();
    bench.assert_load_grows_to(100);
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

/// To the tick: at five seconds of silence it still counts, and at the next look it does not.
#[test]
fn a_power_meter_is_silent_after_five_seconds() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.sample(PEDALS, Reading::Power(Watts(103)));
    bench.pedals = None;
    let heard = bench.now;
    let mut lost = None;
    while lost.is_none() && bench.now < heard + 10_000 {
        bench.now += 250;
        bench.sample(TRAINER, Reading::Power(Watts(97)));
        bench.input(Input::Tick);
        lost = (!bench.references().is_empty()).then(|| bench.now - heard);
    }
    assert_eq!(lost, Some(5250));
    Ok(())
}

#[test]
fn a_fallback_keeps_what_was_learned() -> TestResult {
    let mut bench = Bench::riding(0)?;
    // A trainer that follows its command, pedals that read 6 W more.
    let follow = |bench: &mut Bench| {
        for second in 0..60 {
            if let Some(Order::Hold(Load::Power(watts))) = bench.orders().last() {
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

#[test]
fn a_zero_of_the_pedals_is_not_believed_beside_a_trainer_that_shows_pedalling() -> TestResult {
    for cadence in [None, Some(PEDALS)] {
        let roles = Roles {
            cadence,
            ..Roles::default()
        };
        let mut bench = Bench::with(&workout(), devices(), roles, RideConfig::default())?;
        bench.run(60);
        assert_eq!(bench.state(), RideState::Riding);
        bench.pedals = Some((103, 0.0));
        bench.run(60);
        assert_eq!(bench.pauses(), []);
        assert_eq!(bench.machine.snapshot().cadence, Some(Rpm(85.0)));
        bench.effects.clear();

        // The legs stop. The trainer repeats its cadence for three seconds but reads
        // no power, as a KICKR CORE 2 does (`data/erg-release-2.jsonl`).
        bench.pedals = Some((0, 0.0));
        bench.trainer = Some((0, 85.0));
        bench.run(3);
        assert_eq!(bench.state(), STILL);
        assert_eq!(bench.orders().last(), Some(&RELEASED));
        bench.stop_pedalling();
        bench.run(10);
        // They turn again, and the pedals still count nothing.
        bench.trainer = Some((97, 85.0));
        bench.pedals = Some((103, 0.0));
        bench.run(3);
        assert_eq!(bench.state(), RideState::Riding);
    }
    Ok(())
}

#[test]
fn a_command_that_does_nothing_says_why() -> TestResult {
    use RideCommand as C;
    let refused = |bench: &mut Bench, command: RideCommand| {
        bench.effects.clear();
        bench.command(command);
        bench.effects.iter().find_map(|(_, effect)| match effect {
            Effect::Refuse(refusal) => Some(*refusal),
            _ => None,
        })
    };
    let mut bench = Bench::ready()?;
    for command in [C::SkipStep, C::Back, C::ExtendStep(minutes(1)), C::Pause] {
        assert_eq!(refused(&mut bench, command), Some(Refusal::NotStarted));
    }
    assert_eq!(refused(&mut bench, C::AdjustIntensity(5)), None);
    bench.pedal();
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    // The clock has only just started.
    assert_eq!(
        refused(&mut bench, C::SkipStep),
        Some(Refusal::StepJustBegun)
    );
    assert_eq!(refused(&mut bench, C::Back), None);
    assert_eq!(refused(&mut bench, C::ExtendStep(minutes(1))), None);
    assert_eq!(refused(&mut bench, C::SwitchReference), None);
    bench.run(2);
    assert_eq!(refused(&mut bench, C::SkipStep), None);
    assert_eq!(refused(&mut bench, C::SkipTo(0)), Some(Refusal::StepIsPast));
    assert_eq!(refused(&mut bench, C::ExtendStep(minutes(600))), None);
    let longer = refused(&mut bench, C::ExtendStep(minutes(1)));
    assert_eq!(longer, Some(Refusal::StepIsLongest));
    assert_eq!(refused(&mut bench, C::AdjustIntensity(500)), None);
    let harder = refused(&mut bench, C::AdjustIntensity(1));
    assert_eq!(harder, Some(Refusal::AtTheLimit));
    // Already so is no refusal.
    assert_eq!(refused(&mut bench, C::Pause), None);
    assert_eq!(refused(&mut bench, C::Pause), None);

    // Without a workout, and with the trainer alone.
    let alone = devices()[..1].to_vec();
    let mut bench = Bench::in_mode(slope(3.0), alone, Roles::default(), config())?;
    bench.command(C::Start);
    bench.run(5);
    for (command, refusal) in [
        (C::SkipStep, Some(Refusal::NoSteps)),
        (C::Back, Some(Refusal::NoSteps)),
        (C::ExtendStep(minutes(1)), Some(Refusal::NoSteps)),
        (C::AdjustIntensity(1), Some(Refusal::NotUpToTheRider)),
        (C::AdjustLevel(1.0), Some(Refusal::NotUpToTheRider)),
        (C::AdjustSlope(100.0), None),
        (C::AdjustSlope(1.0), Some(Refusal::AtTheLimit)),
        (C::SwitchReference, Some(Refusal::NoOtherMeter)),
        (C::ToggleMatching, Some(Refusal::NothingToMatch)),
    ] {
        assert_eq!(refused(&mut bench, command.clone()), refusal, "{command:?}");
    }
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
fn a_strap_that_connects_but_says_nothing_is_silent_not_lost() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.strap = None;
    bench.notice(STRAP, Notice::Mute);
    bench.run(30);
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.heart_rate, None);
    assert_eq!(snapshot.devices[2].link, LinkState::Silent);
    assert_eq!(bench.alerts(), [Alert::HeartRateLost]);
    bench.notice(
        STRAP,
        Notice::ReconnectFailed {
            attempt: 1,
            error: TransportError::NotConnected,
        },
    );
    assert_eq!(bench.machine.snapshot().devices[2].link, LinkState::Lost);
    bench.notice(STRAP, Notice::Mute);
    bench.strap = Some(118);
    bench.notice(STRAP, Notice::Reconnected);
    bench.run(1);
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.heart_rate, Some(Bpm(118)));
    assert_eq!(snapshot.devices[2].link, LinkState::Connected);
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
        (Notice::Mute, link(LinkStatus::Lost, None)),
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
    assert_eq!(status.describe(), "power does not follow the trainer");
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
        if let Some(Order::Hold(Load::Power(watts))) = bench.orders().last() {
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
fn what_the_trainer_answered_is_told_in_our_words_and_journalled_in_its_own() -> TestResult {
    let mut bench = Bench::riding(0)?;
    bench.new_orders();
    bench.answers = Answers::ByHand;
    bench.answers_with(power(50), Reply::Error(ControlError::UnknownResult(5)));
    assert_eq!(
        bench.alerts(),
        [Alert::TrainerNotObeying {
            reason: "its answer was not understood".into()
        }]
    );
    let records = format!("{:?}", bench.records());
    assert!(records.contains("unknown result code 0x05"), "{records}");
    Ok(())
}

fn every_control_error() -> Vec<ControlError> {
    vec![
        ControlError::NotConnected,
        ControlError::Taken,
        ControlError::NotSupported,
        ControlError::InvalidParameter,
        ControlError::OperationFailed,
        ControlError::ControlNotPermitted,
        ControlError::UnknownResult(5),
        ControlError::Timeout,
        ControlError::Overtaken,
        ControlError::Transport(TransportError::NotConnected),
    ]
}

/// Whether a failure comes as its kind or as its words changes nothing but the words of the
/// alert: the orders, the journal, their moments and when the alert is up are the same.
#[test]
fn a_failure_told_by_its_kind_gives_the_same_orders_at_the_same_moments() -> TestResult {
    let slope = |has_gears: bool| {
        let config = RideConfig {
            gears: has_gears.then(coach_core::gears::GearsConfig::default),
            ..config()
        };
        let mode = RideMode::slope(GradePercent(6.0));
        Bench::in_mode(mode, devices(), Roles::default(), config)
    };
    for error in every_control_error() {
        for kind in ["workout", "slope", "gears"] {
            let ride = |by_kind: bool| -> Result<_, Box<dyn core::error::Error>> {
                let mut bench = match kind {
                    "workout" => Bench::riding(0)?,
                    kind => slope(kind == "gears")?,
                };
                bench.answers = Answers::ByHand;
                bench.command(RideCommand::Start);
                let mut told = Vec::new();
                for second in 0..40 {
                    let given = bench.given;
                    bench.run(1);
                    if bench.given > given {
                        let order = *bench.orders().last().ok_or("no order")?;
                        let reply = match (second % 7 == 6, by_kind) {
                            (true, _) => Reply::Done(None),
                            (_, true) => Reply::Error(error.clone()),
                            (_, false) => Reply::Failed(error.to_string()),
                        };
                        bench.answers_with(order, reply);
                    }
                    told.push(bench.alerts().len());
                }
                Ok((format!("{:?}", bench.effects), told))
            };
            let (by_kind, by_words) = (ride(true)?, ride(false)?);
            assert!(by_kind.0.contains("Failed") && by_kind.1.contains(&1));
            assert_eq!(by_kind, by_words, "{kind}: {error}");
        }
    }
    Ok(())
}

/// The trainer is there again and does not take its load back: the same alert as for an order
/// that failed, and the same rule for its words.
#[test]
fn a_load_that_is_not_put_back_is_told_in_our_words_as_well() -> TestResult {
    let mut bench = Bench::riding(5)?;
    // As the control of a trainer says it (`control/ftms.rs`, `restore`).
    let error = ControlError::UnknownResult(5);
    bench.notice(TRAINER, not_restored(Asked::Load, error));
    let alerts = format!("{:?}", bench.alerts());
    assert!(alerts.contains("TrainerNotObeying"), "{alerts}");
    assert!(!alerts.contains("0x05"), "{alerts}");
    let records = format!("{:?}", bench.records());
    assert!(records.contains("unknown result code 0x05"), "{records}");
    Ok(())
}

fn not_restored(asked: Asked, error: ControlError) -> Notice {
    Notice::ControlNotRestored(NotRestored { asked, error })
}

/// What he reads says why, and of a release that was not taken what the trainer may still do.
/// The journal keeps the control's own words of all.
#[test]
fn what_a_trainer_did_not_do_when_it_was_back_is_told_as_it_is() -> TestResult {
    for error in every_control_error() {
        let why = error.in_plain_words();
        for (asked, said) in [
            (Asked::Load, why.to_owned()),
            (Asked::Release, format!("{why}; it may still hold its load")),
        ] {
            let mut bench = Bench::riding(5)?;
            bench.notice(TRAINER, not_restored(asked, error.clone()));
            let reason = said.as_str().into();
            assert_eq!(bench.alerts(), [Alert::TrainerNotObeying { reason }]);
            let records = format!("{:?}", bench.records());
            assert!(records.contains(&error.to_string()), "{records}");
        }
    }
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

/// An order was on its way when another app took the trainer: that it was still carried out
/// does not mean that the trainer is back, not even if there is a newer order by then.
#[test]
fn an_answer_from_before_does_not_bring_the_trainer_back() -> TestResult {
    for is_told_again in [false, true] {
        let mut bench = in_state(RideState::Riding)?;
        bench.run(5);
        bench.answers = Answers::ByHand;
        let (before, number) = (*bench.orders().last().ok_or("no order")?, bench.given);
        bench.notice(TRAINER, Notice::ControlLost);
        if is_told_again {
            let refused = not_restored(Asked::Load, ControlError::OperationFailed);
            bench.notice(TRAINER, refused);
            bench.run(5);
            assert!(bench.given > number);
        }
        bench.answer_to(number, before, Reply::Done(None));
        assert_eq!(bench.alerts(), [Alert::TrainerTaken], "{is_told_again}");
        // Told since, it obeys.
        if !is_told_again {
            let refused = not_restored(Asked::Load, ControlError::OperationFailed);
            bench.notice(TRAINER, refused);
            bench.run(5);
        }
        let last = *bench.orders().last().ok_or("no order")?;
        bench.answers_with(last, Reply::Done(None));
        assert_eq!(bench.alerts(), [Alert::TrainerTakenBack], "{is_told_again}");
    }
    Ok(())
}

/// Slope, virtual gears and a workout: the load waits for the answer to the last order. If that
/// never comes the order counts as failed: the rider is told, it is given again, and the load
/// goes on.
/// What an order brought is there when it is answered. If that took seconds the next rise is a
/// second away from then, and not from when the order was given.
#[test]
fn after_an_answer_that_was_late_the_load_waits_a_second() -> TestResult {
    for gears in [None, Some(coach_core::gears::GearsConfig::default())] {
        for late in 0..4 {
            let config = RideConfig {
                gears: gears.clone(),
                ..config()
            };
            let mode = RideMode::slope(GradePercent(6.0));
            let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
            bench.command(RideCommand::Start);
            if gears.is_some() {
                // In the gear that he sets off in all of it is there too soon.
                bench.command(RideCommand::Shift(8));
            }
            bench.run(2);
            bench.answers = Answers::ByHand;
            bench.run(5);
            bench.now += 250 * late;
            let last = *bench.orders().last().ok_or("no order")?;
            bench.answers_with(last, Reply::Done(None));
            let (answered, given) = (bench.now, bench.given);
            while bench.given == given {
                assert!(bench.now < answered + 5000, "nothing more comes");
                bench.now += 50;
                bench.input(Input::Tick);
                if bench.now % 1000 == 0 {
                    bench.sample(PEDALS, Reading::Cadence(Rpm(85.0)));
                    bench.sample(PEDALS, Reading::Power(Watts(150)));
                }
            }
            let after = bench.now - answered;
            assert!(after >= 1000, "{after} ms");
        }
    }
    Ok(())
}

/// The link is back, and the trainer has just told that it has its light load again. The next step is a
/// second away from that moment, and not from when the light load was worked out, long before.
#[test]
fn after_a_link_is_back_the_load_waits_a_second() -> TestResult {
    for gears in [None, Some(coach_core::gears::GearsConfig::default())] {
        for late in 1..8 {
            let config = RideConfig {
                gears: gears.clone(),
                ..config()
            };
            let mode = RideMode::slope(GradePercent(6.0));
            let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
            bench.command(RideCommand::Start);
            bench.run(10);
            bench.lose(TRAINER);
            bench.run(3);
            bench.trainer = Some((97, 85.0));
            bench.notice(TRAINER, Notice::Reconnected);
            bench.answers = Answers::ByHand;
            // Its control takes a moment.
            for _ in 0..late {
                bench.now += 125;
                bench.input(Input::Tick);
            }
            let last = *bench.orders().last().ok_or("no order")?;
            bench.answers_with(last, Reply::Done(None));
            let (answered, given) = (bench.now, bench.given);
            while bench.given == given {
                assert!(bench.now < answered + 5000, "nothing more comes");
                bench.now += 50;
                bench.input(Input::Tick);
                if bench.now % 1000 == 0 {
                    bench.sample(PEDALS, Reading::Cadence(Rpm(85.0)));
                    bench.sample(PEDALS, Reading::Power(Watts(150)));
                }
            }
            let after = bench.now - answered;
            assert!(after >= 1000, "{after} ms, gears {}", gears.is_some());
        }
    }
    Ok(())
}

/// A road that stays as it is is told again every ten seconds: a trainer that was taken without a word
/// would refuse it, and else nobody would notice. Not while an answer is awaited, and not a power target.
#[test]
fn a_road_that_stays_is_told_again() -> TestResult {
    let mut bench = on(slope(2.0), config())?;
    bench.run(20);
    let last = *bench.new_orders().last().ok_or("no order")?;
    bench.run(60);
    let again = bench.new_orders();
    assert_eq!(again.len(), 6, "{again:?}");
    assert!(again.iter().all(|order| *order == last), "{again:?}");
    bench.answers = Answers::ByHand;
    bench.run(15);
    assert_eq!(bench.new_orders().len(), 1);

    let mut bench = Bench::riding(60)?;
    bench.command(RideCommand::ToggleMatching);
    bench.run(20);
    bench.new_orders();
    bench.run(60);
    assert_eq!(bench.new_orders(), []);
    Ok(())
}

/// What is under way to a slow trainer when he stops is no load that he had: it is taken back, and
/// comes under the bound when he pedals again.
#[test]
fn legs_that_stop_have_not_had_what_is_still_under_way() -> TestResult {
    let slopes = |bench: &mut Bench| grades(bench).last().copied();
    let mut bench = on(slope(2.0), config())?;
    bench.run(20);
    bench.answers = Answers::ByHand;
    bench.command(RideCommand::AdjustSlope(4.0));
    bench.run(2);
    let under_way = slopes(&mut bench).ok_or("no order")?;
    assert!(under_way > 2.5, "{under_way}");
    // The trainer says nothing. He turns the cranks without pushing.
    bench.pedals = Some((0, 85.0));
    bench.trainer = Some((0, 85.0));
    bench.run(4);
    let rests = slopes(&mut bench).ok_or("no order")?;
    assert!(rests <= 2.0, "{rests}");
    Ok(())
}

/// The link is back, its control has not told the trainer anything yet, and then another app has it. No
/// load was taken from his legs by that, so he is not told before he has missed one for a while.
#[test]
fn a_trainer_that_is_taken_before_it_held_anything_is_no_loss_yet() -> TestResult {
    let mut bench = on(slope(2.0), config())?;
    bench.run(20);
    bench.lose(TRAINER);
    bench.run(3);
    bench.trainer = Some((97, 85.0));
    bench.answers = Answers::ByHand;
    bench.notice(TRAINER, Notice::Reconnected);
    bench.now += 250;
    bench.notice(TRAINER, Notice::ControlLost);
    assert!(!bench.alerts().contains(&Alert::TrainerTaken));
    // The order was given before the link was lost.
    bench.run(3);
    assert!(bench.alerts().contains(&Alert::TrainerTaken));
    Ok(())
}

#[test]
fn an_order_that_is_never_answered_is_given_up() -> TestResult {
    let steep = || RideMode::slope(GradePercent(6.0));
    let with_gears = RideConfig {
        gears: Some(coach_core::gears::GearsConfig::default()),
        ..config()
    };
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    for (mode, config) in [
        (steep(), config()),
        (steep(), with_gears),
        (RideMode::workout(workout), config()),
    ] {
        let load = |bench: &Bench| match bench.orders().last() {
            Some(Order::Hold(Load::Power(watts))) => watts.as_f64(),
            Some(Order::Hold(Load::Road(road))) => f64::from(road.grade.0),
            // Fails every comparison.
            _ => f64::NAN,
        };
        let mut answered =
            Bench::in_mode(mode.clone(), devices(), Roles::default(), config.clone())?;
        answered.command(RideCommand::Start);
        answered.run(60);

        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        bench.command(RideCommand::Start);
        bench.run(1);
        bench.answers = Answers::ByHand;
        bench.run(3);
        let stuck = load(&bench);
        assert!(
            stuck < load(&answered) * 0.95,
            "it is still to grow: {stuck}"
        );
        bench.run(15);
        assert_eq!(bench.alerts(), []);
        assert!(
            load(&bench) < load(&answered) * 0.95,
            "it waits: {}",
            load(&bench)
        );
        let given = bench.given;
        bench.run(12);
        let reason = "the trainer does not answer".into();
        assert_eq!(bench.alerts(), [Alert::TrainerNotObeying { reason }]);
        assert!(bench.given > given, "it is told again");
        // Now it hears, and does what it is told.
        bench.answers = Answers::AtOnce;
        let last = *bench.orders().last().ok_or("no order")?;
        bench.answers_with(last, Reply::Done(None));
        for bench in [&mut bench, &mut answered] {
            while bench.now < 95_000 {
                if let Some(Order::Hold(Load::Power(watts))) = bench.orders().last() {
                    bench.trainer = Some((watts.0, 85.0));
                    bench.pedals = Some((watts.0 + watts.0 / 17, 85.0));
                }
                bench.run(1);
            }
        }
        assert_eq!(bench.alerts(), []);
        let (load, expected) = (load(&bench), load(&answered));
        assert!(
            (load / expected - 1.0).abs() < 0.05,
            "{load}, not {expected}"
        );
    }
    Ok(())
}

/// A trainer that takes its time and is told something new meanwhile, again and again, answers
/// all the same: only silence is a failure, and an answer that something failed is no sign of
/// life.
#[test]
fn a_slow_trainer_is_not_taken_for_a_silent_one() -> TestResult {
    let failed = || Reply::Failed("no answer in time".to_owned());
    for (reply, is_told) in [
        (Some(Reply::Done(None)), false),
        (Some(failed()), true),
        (None, true),
    ] {
        let mut bench = Bench::in_mode(
            RideMode::slope(GradePercent(1.0)),
            devices(),
            Roles::default(),
            config(),
        )?;
        bench.command(RideCommand::Start);
        bench.run(5);
        bench.answers = Answers::ByHand;
        let mut alerts = 0;
        for second in 0..60 {
            let (number, last) = (bench.given, *bench.orders().last().ok_or("no order")?);
            let by = if second % 2 == 0 { -0.5 } else { 0.3 };
            bench.command(RideCommand::AdjustSlope(by));
            bench.run(1);
            if let Some(reply) = reply.clone().filter(|_| bench.given > number) {
                bench.answer_to(number, last, reply);
            }
            alerts += bench.alerts().len();
        }
        assert_eq!(alerts > 0, is_told, "{alerts} {reply:?}");
    }
    Ok(())
}

/// A release may take longer than a setting: control asked for, and every step of the ladder.
/// It is given up as well in the end, and given again.
#[test]
fn a_release_that_is_never_answered_is_given_up_later() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.run(5);
    bench.answers = Answers::ByHand;
    bench.command(RideCommand::Pause);
    assert_eq!(bench.orders().last(), Some(&RELEASED));
    let given = bench.given;
    bench.run(RELEASE_ANSWERED_WITHIN.as_secs() - 1);
    assert_eq!((bench.given, bench.alerts()), (given, vec![]));
    bench.run(6);
    assert!(bench.given > given, "it is told again");
    assert_eq!(bench.orders().last(), Some(&RELEASED));
    let reason = "the trainer does not answer".into();
    assert_eq!(bench.alerts(), [Alert::TrainerNotObeying { reason }]);
    Ok(())
}

/// The last order has been answered, and then an older one is: nobody waits for anything.
#[test]
fn a_late_answer_begins_no_waiting() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.run(5);
    bench.answers = Answers::ByHand;
    let (number, before) = (bench.given, *bench.orders().last().ok_or("no order")?);
    bench.command(RideCommand::Pause);
    let released = Reply::Done(Some("level-road"));
    bench.answers_with(RELEASED, released);
    bench.answer_to(number, before, Reply::Done(None));
    bench.run(RELEASE_ANSWERED_WITHIN.as_secs() + 10);
    assert_eq!(bench.alerts(), []);
    Ok(())
}

/// What became of an order that a newer one has overtaken goes to the journal and nowhere else;
/// and so does an answer to one that was never given.
#[test]
fn an_answer_to_another_order_than_the_last_changes_nothing() -> TestResult {
    let failed = || Reply::Failed("busy".to_owned());
    for (ahead, reply) in [
        (-1, failed()),
        (-1, Reply::Kept),
        (-1, Reply::Done(None)),
        (1, failed()),
        (1, Reply::Done(None)),
    ] {
        let mut bench = in_state(RideState::Riding)?;
        bench.run(5);
        bench.answers = Answers::ByHand;
        let given = bench.given;
        bench.command(RideCommand::AdjustIntensity(-20));
        bench.run(3);
        assert!(bench.given > given, "a newer one is under way");
        let mut untouched = bench.machine.clone();
        let (number, last) = (bench.given, *bench.orders().last().ok_or("no order")?);
        bench.answer_to(number.saturating_add_signed(ahead), last, reply.clone());
        let Some(Body::Answer(record)) = bench.records().pop() else {
            return Err("not in the journal".into());
        };
        assert_eq!(record.count, None);
        // From here on it is as if nothing had been heard.
        for quarter in 1..40 {
            let at = Instant(bench.now + quarter * 250);
            let with = bench.machine.handle(Input::Tick, at);
            assert_eq!(with, untouched.handle(Input::Tick, at), "{ahead} {reply:?}");
        }
        assert_eq!(bench.machine.snapshot().alerts, untouched.snapshot().alerts);
    }
    // Not even that the trainer is back.
    let mut bench = in_state(RideState::Riding)?;
    bench.run(5);
    let last = *bench.orders().last().ok_or("no order")?;
    bench.answers = Answers::ByHand;
    bench.notice(TRAINER, Notice::ControlLost);
    bench.answer_to(bench.given + 5, last, Reply::Done(None));
    assert_eq!(bench.alerts(), [Alert::TrainerTaken]);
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
        Alert::TrainerTaken,
        Alert::TrainerTakenBack,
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
        // Not every ride has one.
        assert!(!alert.explanation().contains("workout"), "{alert:?}");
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
    let kmh = snapshot.speed.unwrap_or_default().0 * 3.6;
    assert!((25.0..27.0).contains(&kmh), "{kmh}");
    assert!(
        (550.0..700.0).contains(&snapshot.distance.unwrap_or_default().0),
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

    // What is added is part of the step, and of the workout: the position goes on.
    bench.command(RideCommand::ExtendStep(minutes(1)));
    bench.run(150);
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.position(), Duration::from_secs(300 + 151));
    assert_eq!(snapshot.step.map(|s| s.remaining.as_secs()), Some(29));
    let step = snapshot.current_step().ok_or("no step")?;
    assert_eq!((step.added, step.length()), (minutes(1), minutes(3)));
    let position = snapshot.position() + snapshot.remaining;
    assert_eq!(total_duration(&snapshot.steps), position);
    Ok(())
}

#[test]
fn a_course_gives_position_and_climbing() -> TestResult {
    let hill = Course::from_gradients(&[(Metres(5000.0), GradePercent(5.0))])?;
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    let mode = RideMode::workout(workout).along(hill.into());
    let mut bench = Bench::in_mode(mode, devices(), Roles::default(), RideConfig::default())?;
    bench.run(61);
    let snapshot = bench.machine.snapshot();
    let course = snapshot.course.ok_or("no course")?;
    let distance = snapshot.distance.ok_or("no distance")?.0;
    assert!(distance > 50.0);
    let share = course.climbed.0 / distance;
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
            RideMode::workout(workout.clone()),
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
            .all(|order| matches!(order, Order::Hold(Load::Power(watts)) if watts.0 <= 50)),
        "{orders:?}"
    );
    assert!(bench.alerts().contains(&Alert::LoadHeldBack));
    Ok(())
}

/// To the tick, for whatever holds it back: nobody tells from the first moment on whether he
/// pedals. All three kinds of load share the figure.
#[test]
fn a_load_held_back_is_told_after_ten_seconds() -> TestResult {
    let workout = || workout().resolve(Watts(200), &Limits::default());
    let geared = RideConfig {
        gears: Some(GearsConfig::default()),
        ..config()
    };
    for (kind, mode, config) in [
        ("ERG", RideMode::workout(workout()?), config()),
        ("virtual gears", slope(5.0), geared),
        ("real gears", slope(5.0), config()),
    ] {
        let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
        (bench.trainer, bench.pedals) = (None, None);
        bench.command(RideCommand::Start);
        let mut told = None;
        while told.is_none() && bench.now < 20_000 {
            bench.now += 250;
            bench.input(Input::Tick);
            let is_told = bench.alerts().contains(&Alert::LoadHeldBack);
            told = is_told.then_some(bench.now);
        }
        assert_eq!(told, Some(10_000), "{kind}");
    }
    Ok(())
}

#[test]
fn a_release_is_given_during_the_hold_after_a_failure() -> TestResult {
    let mut bench = in_state(RideState::Riding)?;
    bench.answers_with(power(100), failed("timeout"));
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
    let asleep = RideState::Paused(PauseCause::Slept(Missing::default()));
    assert_eq!(bench.state(), asleep);
    // Twice in a row it is still that.
    bench.input(Input::Slept(Duration::from_secs(600)));
    assert_eq!(bench.state(), asleep);
    assert_eq!(bench.machine.snapshot().elapsed, elapsed);
    bench.run(1);
    assert_eq!(bench.state(), RideState::Riding);
    // The trainer does not come back with him: pedalling is not enough until it does.
    bench.lose(TRAINER);
    bench.input(Input::Slept(Duration::from_secs(600)));
    let missing = Missing {
        trainer: true,
        power: false,
    };
    bench.run(20);
    let is_waiting = RideState::Paused(PauseCause::Slept(missing));
    assert_eq!(bench.state(), is_waiting);
    bench.trainer = Some((0, 0.0));
    bench.notice(TRAINER, Notice::Reconnected);
    assert_eq!(bench.state(), asleep);
    bench.trainer = Some((150, 85.0));
    bench.run(2);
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
        let Some(Order::Hold(Load::Power(command))) = bench.orders().last().copied() else {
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
    assert!(before.speed > ride(90.0)?.machine.snapshot().speed);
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
    assert_eq!(paused.speed, Some(MetresPerSecond(0.0)));
    assert_eq!(paused.distance, before.distance);
    Ok(())
}

// ---- Other sources of resistance -------------------------------------------------

/// With an FTP, which rides without a workout need.
fn config() -> RideConfig {
    RideConfig {
        ftp: Some(Watts(200)),
        ..RideConfig::default()
    }
}

/// A ride in this mode, started by command.
fn on(mode: RideMode, config: RideConfig) -> Result<Bench, Box<dyn core::error::Error>> {
    let mut bench = Bench::in_mode(mode, devices(), Roles::default(), config)?;
    bench.command(RideCommand::Start);
    Ok(bench)
}

/// The gradients asked for since the last call.
fn grades(bench: &mut Bench) -> Vec<f32> {
    bench
        .new_orders()
        .into_iter()
        .filter_map(|order| match order {
            Order::Hold(Load::Road(road)) => Some(road.grade.0),
            _ => None,
        })
        .collect()
}

fn slope(percent: f32) -> RideMode {
    RideMode::slope(GradePercent(percent))
}

#[test]
fn a_slope_grows_to_its_gradient_and_falls_at_once() -> TestResult {
    let mut bench = on(slope(5.0), config())?;
    // From nothing it grows as any load, 60 W a second.
    bench.run(12);
    let mut climbs = grades(&mut bench);
    climbs.dedup();
    assert_eq!(climbs, [0.0, 0.8, 1.7, 2.5, 3.4, 4.2, 5.0]);
    // Then it is only told again.
    bench.run(60);
    let mut again = grades(&mut bench);
    assert_eq!(again.len(), 6, "{again:?}");
    again.dedup();
    assert_eq!(again, [5.0]);
    bench.command(RideCommand::AdjustSlope(-6.5));
    assert_eq!(grades(&mut bench), [-1.5]);
    // While he pedals it comes at the road's pace, out of a descent as into a climb.
    bench.command(RideCommand::AdjustSlope(5.5));
    bench.run(4);
    let climbs = grades(&mut bench);
    assert!(
        climbs.windows(2).all(|pair| pair[1] - pair[0] < 2.6),
        "{climbs:?}"
    );
    assert_eq!(climbs.last(), Some(&4.0));
    // Never beyond what may be asked for.
    for _ in 0..10 {
        bench.command(RideCommand::AdjustSlope(9.0));
    }
    bench.run(30);
    assert_eq!(grades(&mut bench).last(), Some(&20.0));
    bench.command(RideCommand::Pause);
    assert_eq!(bench.new_orders(), [RELEASED]);
    bench.run(30);
    assert_eq!(bench.new_orders(), []);
    // Then lightly, and without the wind that the bicycle still meets.
    bench.command(RideCommand::Resume);
    let orders = bench.new_orders();
    assert!(
        matches!(orders[..], [Order::Hold(Load::Road(road))]
            if road.grade.0 == 0.0 && road.rolling_resistance > 0.0 && road.wind_resistance < 0.01),
        "{orders:?}"
    );
    Ok(())
}

#[test]
fn legs_at_rest_meet_no_slope() -> TestResult {
    // The cranks do not turn.
    let mut bench = Bench::in_mode(slope(8.0), devices(), Roles::default(), config())?;
    bench.stop_pedalling();
    bench.run(2);
    bench.command(RideCommand::Start);
    bench.run(8);
    assert_eq!(grades(&mut bench), [0.0]);
    let arrives = |bench: &mut Bench| {
        bench.run(12);
        let grades = grades(bench);
        assert_eq!(grades.last(), Some(&8.0));
        assert!(
            grades.windows(2).all(|pair| pair[1] - pair[0] < 1.0),
            "{grades:?}"
        );
        assert!(grades[0] < 1.0, "{grades:?}");
    };
    bench.pedal();
    arrives(&mut bench);

    // Nobody knows whether they turn.
    (bench.trainer, bench.pedals) = (None, None);
    bench.run(8);
    assert_eq!(grades(&mut bench), [0.0]);
    bench.run(12);
    assert!(bench.alerts().contains(&Alert::LoadHeldBack));
    bench.pedal();
    bench.run(12);
    assert!(!bench.alerts().contains(&Alert::LoadHeldBack));

    // The trainer is gone: its control is left with a light load to put back.
    bench.new_orders();
    bench.lose(TRAINER);
    bench.run(3);
    assert_eq!(grades(&mut bench), [0.0]);
    bench.trainer = Some((97, 85.0));
    bench.notice(TRAINER, Notice::Reconnected);
    bench.notice(TRAINER, Notice::ControlRestored);
    arrives(&mut bench);
    Ok(())
}

#[test]
fn a_failed_slope_is_asked_for_again() -> TestResult {
    let mut bench = on(slope(5.0), config())?;
    bench.run(10);
    let last = *bench.new_orders().last().ok_or("no order")?;
    bench.answers_with(last, failed("busy"));
    assert!(matches!(
        bench.alerts()[..],
        [Alert::TrainerNotObeying { .. }]
    ));
    bench.run(1);
    assert_eq!(bench.new_orders(), []);
    bench.run(3);
    assert_eq!(bench.new_orders(), [last]);
    Ok(())
}

#[test]
fn a_level_grows_too() -> TestResult {
    let mode = RideMode::level(ResistanceLevel::percent(25.0));
    let mut bench = on(mode, config())?;
    bench.run(5);
    let levels: Vec<Load> = [0.0, 10.0, 20.0, 25.0]
        .map(|percent| Load::Level(ResistanceLevel::percent(percent)))
        .to_vec();
    let orders: Vec<Order> = levels.iter().copied().map(Order::Hold).collect();
    assert_eq!(bench.new_orders(), orders);
    // What is up to the rider here is not the slope.
    bench.command(RideCommand::AdjustSlope(3.0));
    bench.command(RideCommand::AdjustLevel(-5.0));
    bench.run(2);
    let level = Load::Level(ResistanceLevel::percent(20.0));
    assert_eq!(bench.new_orders(), [Order::Hold(level)]);
    assert!(bench.records().is_empty());
    let shown = bench.machine.snapshot().resistance;
    assert_eq!(shown.and_then(|r| r.held), Some(level));
    Ok(())
}

/// For a little more than two seconds nobody has looked at the ride: a slope has the road's own 2 %
/// for each of two seconds then, and a level of the brake its 10 %, and not for the time beyond.
#[test]
fn after_a_stall_a_load_rises_by_two_seconds_at_most() -> TestResult {
    let value = |bench: &Bench| match bench.orders().last() {
        Some(Order::Hold(Load::Road(road))) => road.grade.0,
        Some(Order::Hold(Load::Level(level))) => level.as_percent(),
        _ => f32::NAN,
    };
    let level = RideMode::level(ResistanceLevel::percent(90.0));
    for (mode, most) in [(slope(0.0), 4.0), (level, 20.0)] {
        let mut bench = on(mode, config())?;
        bench.pedals = Some((200, 85.0));
        bench.run(4);
        bench.command(RideCommand::AdjustSlope(15.0));
        // From two and a half seconds without a word of them on, legs count as rested.
        bench.sample(PEDALS, Reading::Power(Watts(200)));
        bench.sample(PEDALS, Reading::Cadence(Rpm(85.0)));
        let before = value(&bench);
        bench.now += 2250;
        bench.input(Input::Tick);
        let risen = value(&bench) - before;
        assert!((risen - most).abs() < 0.01, "{before} and {risen} more");
    }
    Ok(())
}

/// The percent of a level are no percent of a slope, and nobody knows what a level takes. They are
/// taken for it where it is asked whether his legs drive the wheel. Too little load, never too much.
#[test]
#[ignore = "open: at 50 % who gives 40 W stays at no load at all"]
fn a_level_comes_to_who_gives_few_watts_too() -> TestResult {
    let level = ResistanceLevel::percent(50.0);
    for watts in [60, 40] {
        let mut bench = on(RideMode::level(level), config())?;
        bench.trainer = Some((watts, 80.0));
        bench.pedals = Some((watts, 80.0));
        bench.run(30);
        let held = bench.machine.snapshot().resistance.and_then(|r| r.held);
        assert_eq!(held, Some(Load::Level(level)), "{watts} W");
    }
    Ok(())
}

fn climb() -> Result<Arc<Course>, Box<dyn core::error::Error>> {
    let stretches = [(100.0, 0.0), (400.0, 10.0), (200.0, -30.0)];
    let stretches = stretches.map(|(length, grade)| (Metres(length), GradePercent(grade)));
    Ok(Arc::new(Course::from_gradients(&stretches)?))
}

#[test]
fn a_ride_without_a_workout_needs_no_ftp() -> TestResult {
    let config = RideConfig {
        ftp: None,
        ..RideConfig::default()
    };
    let modes = [
        RideMode::free(),
        slope(3.0),
        RideMode::level(ResistanceLevel::percent(30.0)),
        RideMode::route(climb()?),
    ];
    for mode in modes {
        let mut bench = on(mode.clone(), config.clone())?;
        bench.run(60);
        let snapshot = bench.machine.snapshot();
        assert_eq!(snapshot.state, RideState::Riding);
        assert_eq!(snapshot.power.watts, Some(Watts(103)));
        assert_eq!(snapshot.time_in_zones, [Duration::ZERO; 7]);
        assert_eq!(snapshot.ftp, None);
        // It is carried on as what it was, also if the rider has one by now.
        let header = head(&bench.machine)?;
        let now = bench.now + 60_000;
        let later = RideConfig {
            ftp: Some(Watts(200)),
            ..config.clone()
        };
        let (machine, _) = carried_on(&mode, &later, &written(&bench), &header, now)?;
        assert_eq!(essence(&machine), essence(&bench.machine));
        assert_eq!(machine.snapshot().ftp, snapshot.ftp);
    }
    Ok(())
}

#[test]
fn a_route_rolls_on_with_legs_at_rest_while_the_bicycle_moves() -> TestResult {
    let hill = [(300.0, 0.0), (2000.0, -5.0), (5000.0, 0.0)];
    let hill = hill.map(|(length, grade)| (Metres(length), GradePercent(grade)));
    let hill = Arc::new(Course::from_gradients(&hill)?);
    let mut bench = on(RideMode::route(Arc::clone(&hill)), config())?;
    bench.run(60);
    bench.stop_pedalling();
    bench.run(60);
    let rolling = bench.machine.snapshot();
    assert_eq!(rolling.state, RideState::Riding);
    assert_eq!(rolling.elapsed.as_secs(), 120);
    assert!(
        rolling.speed > Some(MetresPerSecond(8.0)),
        "{:?}",
        rolling.speed
    );
    // The trainer brakes no legs at rest.
    assert!(matches!(
        bench.orders().last(),
        Some(Order::Hold(Load::Road(road))) if road.grade.0 <= 0.0
    ));
    // On the level it comes to a stop, and so does the clock.
    bench.run(600);
    let standing = bench.machine.snapshot();
    assert_eq!(standing.state, STILL);
    assert!(standing.distance > Some(Metres(2300.0)));
    assert_eq!(bench.orders().last(), Some(&RELEASED));
    bench.pedal();
    bench.run(3);
    assert_eq!(bench.state(), RideState::Riding);

    // A workout waits for the legs, wherever it is ridden.
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    let mut bench = on(RideMode::workout(workout).along(hill), config())?;
    bench.run(60);
    bench.stop_pedalling();
    bench.run(5);
    assert_eq!(bench.state(), STILL);
    Ok(())
}

#[test]
fn a_course_is_felt_as_configured() -> TestResult {
    for (share, uphill) in [(1.0, 10.0), (0.5, 5.0)] {
        let mut config = config();
        config.resistance.gradient_share = share;
        config.finish_at_course_end = false;
        let mut bench = on(RideMode::route(climb()?), config)?;
        (bench.trainer, bench.pedals) = (Some((200, 85.0)), Some((200, 85.0)));
        bench.run(400);
        let asked = grades(&mut bench);
        let steepest = asked.iter().copied().fold(0.0, f32::max);
        assert!((steepest - uphill).abs() < 0.11, "{steepest}");
        // Recorded courses have steps that no road has.
        let lowest = asked.iter().copied().fold(0.0, f32::min);
        assert!(
            (lowest - (-30.0 * share).max(-20.0)).abs() < 0.11,
            "{lowest}"
        );
        // Past the end the road is level, and the ride goes on.
        assert_eq!(asked.last(), Some(&0.0));
        let snapshot = bench.machine.snapshot();
        assert_eq!(snapshot.state, RideState::Riding);
        assert!(snapshot.distance > Some(Metres(800.0)));
        // The whole climb was climbed, whatever share of it was felt.
        let climbed = snapshot.course.ok_or("no course")?.climbed.0;
        // Less a little where the top is rounded.
        assert!((climbed - 39.8).abs() < 1.0, "{climbed}");
    }
    Ok(())
}

/// The owner's own remark (decision 133).
#[test]
fn in_a_workout_a_climb_changes_the_speed_and_not_the_target() -> TestResult {
    let workout = workout().resolve(Watts(200), &Limits::default())?;
    let hill: Arc<Course> = Course::from_gradients(&[(Metres(5000.0), GradePercent(6.0))])?.into();
    let ride = |mode| -> Result<Bench, Box<dyn core::error::Error>> {
        let mut bench = on(mode, RideConfig::default())?;
        bench.run(120);
        Ok(bench)
    };
    let flat = ride(RideMode::workout(workout.clone()))?;
    let uphill = ride(RideMode::workout(workout).along(hill))?;
    assert_eq!(flat.orders(), uphill.orders());
    let speed = |bench: &Bench| bench.machine.snapshot().speed.unwrap_or_default().0;
    assert!(speed(&uphill) < speed(&flat) / 2.5);
    Ok(())
}

#[test]
fn a_slope_decides_the_speed_as_well() -> TestResult {
    let speed = |percent| -> Result<f32, Box<dyn core::error::Error>> {
        let mut bench = on(slope(percent), config())?;
        bench.run(120);
        Ok(bench.machine.snapshot().speed.unwrap_or_default().0)
    };
    assert!(speed(5.0)? < speed(0.0)? / 2.0);
    Ok(())
}

#[test]
fn commands_about_a_workout_mean_nothing_without_one() -> TestResult {
    let mut bench = on(slope(2.0), config())?;
    bench.run(30);
    bench.effects.clear();
    for command in [
        RideCommand::SkipStep,
        RideCommand::Back,
        RideCommand::ExtendStep(minutes(5)),
        RideCommand::AdjustIntensity(10),
        RideCommand::ToggleMatching,
        RideCommand::AdjustLevel(10.0),
    ] {
        bench.command(command.clone());
        assert!(
            matches!(bench.effects[..], [(_, Effect::Refuse(_))]),
            "{command:?}: {:?}",
            bench.effects
        );
        bench.effects.clear();
    }
    let snapshot = bench.machine.snapshot();
    assert_eq!(snapshot.state, RideState::Riding);
    assert_eq!(snapshot.intensity_percent, 100);
    assert_eq!(snapshot.workout_name, None);
    assert_eq!(snapshot.remaining, Duration::ZERO);
    assert_eq!(snapshot.position(), Duration::ZERO);
    assert_eq!(bench.machine.workout(), None);
    bench.command(RideCommand::Finish);
    assert_eq!(bench.machine.end(), Some(End::Finished));
    Ok(())
}

#[test]
fn a_mode_that_makes_no_sense_is_refused() -> TestResult {
    let build = |mode, config| {
        RideMachine::new(mode, devices(), Roles::default(), config, Instant(0)).err()
    };
    let nowhere = RideMode {
        resistance: ResistanceSource::Course,
        position: PositionSource::Road,
    };
    assert_eq!(build(nowhere, config()), Some(SetupError::NoCourse));
    let absurd = RideConfig {
        ftp: Some(Watts(9)),
        ..RideConfig::default()
    };
    assert!(matches!(
        build(RideMode::free(), absurd),
        Some(SetupError::Ftp(_))
    ));
    Ok(())
}

// ---- Carrying on -----------------------------------------------------------------

/// What the ride has written so far.
fn written(bench: &Bench) -> Vec<Entry> {
    bench
        .effects
        .iter()
        .filter_map(|(_, effect)| match effect {
            Effect::Record(entry) => Some(entry.clone()),
            _ => None,
        })
        .collect()
}

fn head(machine: &RideMachine) -> Result<journal::Header, Box<dyn core::error::Error>> {
    let athlete = journal::Athlete {
        ftp_w: machine.ftp().map_or(0, |ftp| ftp.0),
        weight_kg: machine.weight_kg(),
    };
    Ok(journal::Header {
        workout: machine.workout().map(Into::into),
        mode: Some(machine.mode()),
        race: machine.race(),
        devices: machine.device_records(),
        ..journal::Header::new("test", "2026-12-26T17:00:00Z".parse()?, athlete)
    })
}

fn carried_on(
    mode: &RideMode,
    config: &RideConfig,
    entries: &[Entry],
    header: &journal::Header,
    now: u64,
) -> Result<(RideMachine, Vec<Effect>), ResumeError> {
    RideMachine::carry_on(
        mode.clone(),
        devices(),
        Roles::default(),
        config.clone(),
        (header, entries),
        Instant(now),
        Resumption {
            pedalling_resumes: false,
            ..Resumption::default()
        },
    )
}

/// What of a ride has to survive an interruption.
fn essence(machine: &RideMachine) -> impl PartialEq + core::fmt::Debug + use<> {
    let snapshot = machine.snapshot();
    (
        (snapshot.elapsed, snapshot.remaining, snapshot.step),
        (snapshot.intensity_percent, snapshot.target),
        (snapshot.step_average, snapshot.time_in_zones),
        snapshot.distance,
        snapshot.resistance.map(|r| r.aim),
        (machine.chosen, machine.matching),
        snapshot.history,
    )
}

#[test]
fn the_journal_brings_back_the_ride_as_it_was_at_every_moment() -> TestResult {
    let workout = || workout().resolve(Watts(200), &Limits::default());
    let modes = [
        RideMode::workout(workout()?),
        RideMode::workout(workout()?).along(climb()?),
        slope(3.0),
        RideMode::route(climb()?),
        RideMode::level(ResistanceLevel::percent(30.0)),
    ];
    // One after the other, seven seconds apart.
    let commands = [
        RideCommand::AdjustIntensity(7),
        RideCommand::SkipStep,
        RideCommand::Back,
        RideCommand::Pause,
        RideCommand::SkipStep,
        RideCommand::Back,
        RideCommand::Resume,
        RideCommand::AdjustSlope(1.5),
        RideCommand::AdjustLevel(5.0),
        RideCommand::ExtendStep(Duration::from_secs(30)),
        RideCommand::SwitchReference,
        RideCommand::ToggleMatching,
        RideCommand::Back,
        RideCommand::SkipTo(2),
        RideCommand::Back,
        RideCommand::Back,
        RideCommand::Mark("note".to_owned()),
    ];
    for mode in modes {
        let config = config();
        let mut bench = on(mode.clone(), config.clone())?;
        let header = head(&bench.machine)?;
        let mut moments = 0;
        'ride: for command in commands.iter().cycle().take(48) {
            for _ in 0..7 {
                bench.run(1);
                if bench.state() == RideState::Finished {
                    break 'ride;
                }
                moments += 1;
                let (machine, first) = carried_on(
                    &mode,
                    &config,
                    &written(&bench),
                    &header,
                    bench.now + 60_000,
                )?;
                assert_eq!(
                    essence(&machine),
                    essence(&bench.machine),
                    "{:?} at {} ms",
                    mode.resistance,
                    bench.now
                );
                assert_eq!(machine.snapshot().state, RIDER);
                // Whatever it was doing, it is stopped where the journal ends.
                assert!(
                    first
                        .iter()
                        .all(|effect| matches!(effect, Effect::Record(_)))
                );
            }
            bench.command(command.clone());
        }
        assert!(moments > 100, "{moments}");
    }
    Ok(())
}

#[test]
fn a_ride_carried_on_starts_like_any_other_after_a_pause() -> TestResult {
    let mode = RideMode::workout(workout().resolve(Watts(200), &Limits::default())?);
    let mut bench = on(mode.clone(), RideConfig::default())?;
    // In the last step, at 200 W.
    bench.run(430);
    let header = head(&bench.machine)?;
    let now = bench.now + 3_600_000;
    let entries = written(&bench);
    let (machine, first) = carried_on(&mode, &RideConfig::default(), &entries, &header, now)?;
    let recorded: Vec<(u64, Body)> = first
        .into_iter()
        .filter_map(|effect| match effect {
            Effect::Record(entry) => Some((entry.at.0, entry.body)),
            _ => None,
        })
        .collect();
    assert_eq!(
        recorded[..2],
        [
            (
                430_000,
                Body::Pause {
                    reason: Pause::User
                }
            ),
            (430_000, Body::Target(journal::Setpoint::None)),
        ]
    );
    assert!(matches!(recorded[2..], [(at, Body::Diagnostic { .. })] if at == now));

    let mut resumed = Bench {
        machine,
        now,
        effects: Vec::new(),
        ..bench
    };
    for source in [TRAINER, PEDALS, STRAP] {
        resumed.notice(source, Notice::Connected);
    }
    // Pedalling is not enough, and nothing is held.
    resumed.run(20);
    assert_eq!(resumed.state(), RIDER);
    assert!(resumed.new_orders().iter().all(|order| *order == RELEASED));
    resumed.command(RideCommand::Resume);
    resumed.assert_load_grows_to(200);
    let step = resumed.machine.snapshot().step.ok_or("no step")?;
    assert_eq!((step.index, step.elapsed.as_secs()), (2, 17));
    Ok(())
}

#[test]
fn a_journal_that_does_not_add_up_is_refused() -> TestResult {
    let mode = RideMode::workout(workout().resolve(Watts(200), &Limits::default())?);
    let config = RideConfig::default();
    let mut bench = on(mode.clone(), config.clone())?;
    bench.run(60);
    bench.command(RideCommand::SkipStep);
    bench.run(60);
    let header = head(&bench.machine)?;
    let entries = written(&bench);
    let refused = |entries: &[Entry], after: u64| {
        carried_on(&mode, &config, entries, &header, 120_000 + after).err()
    };
    assert_eq!(refused(&entries, 0), None);
    // Lines were lost.
    let holed: Vec<Entry> = entries
        .iter()
        .filter(|entry| !matches!(entry.body, Body::Lap { .. }))
        .cloned()
        .collect();
    assert!(matches!(
        refused(&holed, 0),
        Some(ResumeError::Damaged {
            at: Instant(60_000)
        })
    ));
    assert_eq!(refused(&[], 0), Some(ResumeError::NothingRidden));
    let day = 24 * 3_600_000;
    assert_eq!(refused(&entries, day), None);
    assert_eq!(refused(&entries, day + 1), Some(ResumeError::TooLongAgo));
    bench.command(RideCommand::Finish);
    let finished = written(&bench);
    assert_eq!(refused(&finished, 0), Some(ResumeError::Finished));
    // Interrupted right after the last step, before that was written.
    let mut bench = on(mode.clone(), config.clone())?;
    bench.run(720);
    assert_eq!(bench.state(), RideState::Finished);
    let mut entries = written(&bench);
    let last = entries
        .iter()
        .rposition(|e| matches!(e.body, Body::Lap { .. }));
    entries.truncate(last.ok_or("no lap")?);
    entries.push(Entry::new(Instant(720_100), Body::Power { src: 0, w: 1 }));
    assert_eq!(refused(&entries, 720_000), Some(ResumeError::Finished));
    Ok(())
}
