//! Plays a [`ResolvedWorkout`]: which step the rider is in and what the target
//! is now. Without a workout ([`Engine::open_ended`]) it only keeps the time,
//! with the same start, pauses and end; its one step has number 0, no target and
//! no end.
//!
//! A deterministic state machine. Every input carries the session time; the
//! engine first accounts for the time since the previous input, then applies
//! the input. Position is accumulated time, never a count of ticks, so the tick
//! rate, late ticks and long stalls do not make it drift: one late tick gives
//! the same laps, at the same times, as many punctual ones.
//!
//! Two clocks are kept, with the names FIT files use: *timer* time excludes
//! pauses, *elapsed* time includes them.
//!
//! An input that makes no sense in the current phase (skipping before the
//! start, resuming while running) is ignored.

use core::time::Duration;

use crate::units::{Instant, Watts};
use crate::workout::{ResolvedTarget, ResolvedWorkout, Step};

/// Behaviour of the [`Engine`] that a user may want to change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EngineConfig {
    /// Lowest intensity adjustment, in percent. Default 50.
    pub min_intensity: u16,
    /// Highest intensity adjustment, in percent. Default 150.
    pub max_intensity: u16,
    /// [`Input::Back`] restarts the current step once this much of it has been
    /// ridden, and goes to the previous step before. Default 3 s.
    pub back_threshold: Duration,
    /// Most that one step can be extended by. Default 1 h.
    pub max_extension: Duration,
}

impl Default for EngineConfig {
    fn default() -> Self {
        Self {
            min_intensity: 50,
            max_intensity: 150,
            back_threshold: Duration::from_secs(3),
            max_extension: Duration::from_secs(3600),
        }
    }
}

/// Something that happens to the ride.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Input {
    /// Time has passed.
    Tick,
    /// The rider starts the workout.
    Start,
    /// The rider asks for a pause. Only [`Input::Resume`] ends it.
    Pause,
    /// The rider asks to go on. Ends any pause.
    Resume,
    /// The caller found that the rider stopped pedalling: automatic pause.
    RiderStopped,
    /// The caller found that the rider pedals again. Ends an automatic pause,
    /// never one the rider asked for.
    RiderResumed,
    /// Go to the next step; past the last one, the workout is completed.
    Skip,
    /// Go to the step with this index further on; past the last one, the workout
    /// is completed. Ignored if it is not further on.
    SkipTo(usize),
    /// Restart the step, or go back one step if it has only just begun (see
    /// [`EngineConfig::back_threshold`]).
    Back,
    /// Scale all power targets, in percent of the plan. Limited to the
    /// configured range, and no target goes above the cap the workout was
    /// checked against.
    SetIntensity(u16),
    /// Make the current step longer. A ramp holds its end value.
    Extend(Duration),
    /// End the ride here.
    Stop,
}

/// Why the timer is stopped.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum PauseReason {
    /// The rider asked.
    User,
    /// The rider stopped pedalling.
    Auto,
}

/// How the ride ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum FinishReason {
    /// The end of the last step was reached.
    Completed,
    /// The rider stopped before.
    Stopped,
}

/// Where the ride stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Phase {
    /// Not started.
    Ready,
    /// The timer runs.
    Running,
    /// The timer is stopped.
    Paused(PauseReason),
    /// Over.
    Finished(FinishReason),
}

/// What the trainer should aim for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Setpoint {
    /// ERG at this power, intensity adjustment included.
    Power(Watts),
    /// ERG off.
    FreeRide,
}

/// How a lap ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LapEnd {
    /// Its step was ridden to the end.
    Completed,
    /// The rider skipped the rest of the step.
    Skipped,
    /// The rider restarted the step or went back.
    Abandoned,
    /// The ride was stopped.
    Stopped,
}

/// One pass through one step. A step that is restarted gives several laps.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Lap {
    /// Position among the laps of the ride, from 0.
    pub index: usize,
    /// Index of its step in the workout.
    pub step: usize,
    /// When it started.
    pub started_at: Instant,
    /// Time ridden, pauses excluded.
    pub timer: Duration,
    /// Time from start to end, pauses included.
    pub elapsed: Duration,
    /// How it ended.
    pub end: LapEnd,
}

/// Something worth recording.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Event {
    /// When it happened: the exact boundary, even when a later tick revealed
    /// it.
    pub at: Instant,
    /// What happened.
    pub kind: EventKind,
}

/// The kinds of [`Event`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EventKind {
    /// The ride started.
    Started,
    /// The step with this index began.
    StepStarted(usize),
    /// A lap ended. Laps without any riding are not reported.
    LapCompleted(Lap),
    /// The timer stopped.
    Paused(PauseReason),
    /// The timer runs again.
    Resumed,
    /// The intensity adjustment is now this percentage.
    IntensityChanged(u16),
    /// The current step was made longer by this much.
    StepExtended(Duration),
    /// The ride ended.
    Finished(FinishReason),
}

/// The state of the ride at one moment.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    /// Where the ride stands.
    pub phase: Phase,
    /// Index of the current step; `None` once finished, or without a workout.
    pub step: Option<usize>,
    /// Index of the step after this one.
    pub next_step: Option<usize>,
    /// Counts how many times a step has begun. A change means the target may
    /// jump, also when a step is restarted and its index stays the same. This
    /// is what the power controller wants as its segment.
    pub segment: u32,
    /// Time ridden in the step.
    pub time_in_step: Duration,
    /// Time left in the step, extension included; zero without a workout.
    pub time_left_in_step: Duration,
    /// Time ridden, pauses excluded.
    pub timer: Duration,
    /// Time since the start, pauses included.
    pub elapsed: Duration,
    /// Time left in the whole workout; zero without one.
    pub time_left: Duration,
    /// Target for the trainer. `None` unless running: while paused there is
    /// nothing to hold.
    pub setpoint: Option<Setpoint>,
    /// Intensity adjustment in percent.
    pub intensity: u16,
}

/// What an [`Input`] led to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Update {
    /// The state after the input.
    pub snapshot: Snapshot,
    /// What happened since the previous input, in order.
    pub events: Vec<Event>,
}

#[derive(Debug, Clone, Copy)]
struct LapStart {
    at: Duration,
    timer: Duration,
}

/// What is played.
#[derive(Debug, Clone)]
enum Program {
    Workout(ResolvedWorkout),
    OpenEnded { ftp: Watts },
}

/// The workout player.
#[derive(Debug, Clone)]
pub struct Engine {
    program: Program,
    config: EngineConfig,
    phase: Phase,
    /// Session time up to which everything is accounted for. A `Duration`
    /// because steps may end between two milliseconds.
    now: Duration,
    started_at: Duration,
    timer: Duration,
    step: usize,
    time_in_step: Duration,
    extension: Duration,
    /// What was added to each step the last time it was ridden.
    added: Vec<Duration>,
    segment: u32,
    lap: LapStart,
    laps: usize,
    intensity: u16,
}

impl Engine {
    /// An engine ready to play `workout`.
    #[must_use]
    pub fn new(workout: ResolvedWorkout, config: EngineConfig) -> Self {
        Self::with(Program::Workout(workout), config)
    }

    /// An engine for a ride without a workout, which goes on until it is stopped.
    /// What only makes sense in a workout (skipping, going back, making longer,
    /// the intensity) is ignored.
    #[must_use]
    pub fn open_ended(ftp: Watts, config: EngineConfig) -> Self {
        Self::with(Program::OpenEnded { ftp }, config)
    }

    fn with(program: Program, config: EngineConfig) -> Self {
        Self {
            program,
            config,
            phase: Phase::Ready,
            now: Duration::ZERO,
            started_at: Duration::ZERO,
            timer: Duration::ZERO,
            step: 0,
            time_in_step: Duration::ZERO,
            extension: Duration::ZERO,
            added: Vec::new(),
            segment: 0,
            lap: LapStart {
                at: Duration::ZERO,
                timer: Duration::ZERO,
            },
            laps: 0,
            intensity: 100,
        }
    }

    /// The workout being played, if there is one.
    #[must_use]
    pub fn workout(&self) -> Option<&ResolvedWorkout> {
        match &self.program {
            Program::Workout(workout) => Some(workout),
            Program::OpenEnded { .. } => None,
        }
    }

    /// The rider's FTP. Zero in a ride without a workout if it is not known.
    #[must_use]
    pub fn ftp(&self) -> Watts {
        match &self.program {
            Program::Workout(workout) => workout.ftp(),
            Program::OpenEnded { ftp } => *ftp,
        }
    }

    /// Accounts for the time up to `at`, then applies `input`. A time earlier
    /// than that of the previous input counts as no time passed.
    pub fn handle(&mut self, input: Input, at: Instant) -> Update {
        let mut events = Vec::new();
        self.advance(Duration::from_millis(at.0), &mut events);
        self.apply(input, &mut events);
        Update {
            snapshot: self.snapshot(),
            events,
        }
    }

    /// What the current step asks for, intensity included, whether or not the
    /// timer runs; `None` once finished. For display: what the trainer should
    /// be told is [`Snapshot::setpoint`].
    #[must_use]
    pub fn planned_setpoint(&self) -> Option<Setpoint> {
        (!matches!(self.phase, Phase::Finished(_))).then(|| self.setpoint())
    }

    /// The state after the last input.
    #[must_use]
    pub fn snapshot(&self) -> Snapshot {
        let finished = matches!(self.phase, Phase::Finished(_));
        let steps = self.steps();
        let time_left_in_step = if finished {
            Duration::ZERO
        } else {
            self.time_left_in_step().unwrap_or_default()
        };
        let later = if finished {
            &[]
        } else {
            steps.get(self.step + 1..).unwrap_or_default()
        };
        Snapshot {
            phase: self.phase,
            step: (!finished && !steps.is_empty()).then_some(self.step),
            next_step: (!later.is_empty()).then_some(self.step + 1),
            segment: self.segment,
            time_in_step: self.time_in_step,
            time_left_in_step,
            timer: self.timer,
            elapsed: if self.phase == Phase::Ready {
                Duration::ZERO
            } else {
                self.now - self.started_at
            },
            time_left: time_left_in_step + later.iter().map(|step| step.duration).sum::<Duration>(),
            setpoint: (self.phase == Phase::Running).then(|| self.setpoint()),
            intensity: self.intensity,
        }
    }

    /// None without a workout.
    fn steps(&self) -> &[Step<ResolvedTarget>] {
        self.workout().map_or(&[], ResolvedWorkout::steps)
    }

    /// By how much a step was made longer the last time it was ridden, or is now.
    #[must_use]
    pub fn added(&self, step: usize) -> Duration {
        self.added.get(step).copied().unwrap_or_default()
    }

    /// `None` without a workout: there is no end to it.
    fn time_left_in_step(&self) -> Option<Duration> {
        let length = self.steps().get(self.step)?.duration + self.extension;
        Some(length.saturating_sub(self.time_in_step))
    }

    fn setpoint(&self) -> Setpoint {
        let Program::Workout(workout) = &self.program else {
            return Setpoint::FreeRide;
        };
        let step = &workout.steps()[self.step];
        // Over the planned duration: extending a ramp must not make the target
        // jump back.
        let progress = self.time_in_step.div_duration_f64(step.duration);
        match step.target.watts_at(progress) {
            Some(watts) => {
                let scaled = Watts::rounded(watts * f64::from(self.intensity) / 100.0);
                Setpoint::Power(scaled.min(workout.max_power()))
            }
            None => Setpoint::FreeRide,
        }
    }

    fn advance(&mut self, to: Duration, events: &mut Vec<Event>) {
        while self.phase == Phase::Running && self.now < to {
            let left = self.time_left_in_step();
            let passed = left.unwrap_or(Duration::MAX).min(to - self.now);
            self.now += passed;
            self.timer += passed;
            self.time_in_step += passed;
            if left == Some(passed) {
                self.leave_step(LapEnd::Completed, events);
                self.enter_step(self.step + 1, events);
            }
        }
        // Once finished, the clock stands: elapsed time ends with the ride.
        if !matches!(self.phase, Phase::Finished(_)) {
            self.now = self.now.max(to);
        }
    }

    fn apply(&mut self, input: Input, events: &mut Vec<Event>) {
        match (input, self.phase) {
            (
                Input::Skip
                | Input::SkipTo(_)
                | Input::Back
                | Input::Extend(_)
                | Input::SetIntensity(_),
                _,
            ) if self.workout().is_none() => {}
            (Input::Start, Phase::Ready) => {
                self.phase = Phase::Running;
                self.started_at = self.now;
                self.emit(EventKind::Started, events);
                self.enter_step(0, events);
            }
            (Input::Pause, Phase::Running) => self.pause(PauseReason::User, events),
            (Input::RiderStopped, Phase::Running) => self.pause(PauseReason::Auto, events),
            // The timer already stands; the pause becomes the rider's.
            (Input::Pause, Phase::Paused(_)) => self.phase = Phase::Paused(PauseReason::User),
            (Input::Resume, Phase::Paused(_))
            | (Input::RiderResumed, Phase::Paused(PauseReason::Auto)) => {
                self.phase = Phase::Running;
                self.emit(EventKind::Resumed, events);
            }
            (Input::Skip, Phase::Running | Phase::Paused(_)) => {
                self.leave_step(LapEnd::Skipped, events);
                self.enter_step(self.step + 1, events);
            }
            (Input::SkipTo(step), Phase::Running | Phase::Paused(_)) if step > self.step => {
                self.leave_step(LapEnd::Skipped, events);
                self.enter_step(step, events);
            }
            (Input::Back, Phase::Running | Phase::Paused(_)) => {
                let target = if self.time_in_step >= self.config.back_threshold {
                    self.step
                } else {
                    self.step.saturating_sub(1)
                };
                self.leave_step(LapEnd::Abandoned, events);
                self.enter_step(target, events);
            }
            (Input::Extend(by), Phase::Running | Phase::Paused(_)) => {
                let extension = self
                    .extension
                    .saturating_add(by)
                    .min(self.config.max_extension.max(self.extension));
                let added = extension - self.extension;
                self.extension = extension;
                self.note_extension();
                if !added.is_zero() {
                    self.emit(EventKind::StepExtended(added), events);
                }
            }
            (Input::Stop, Phase::Running | Phase::Paused(_)) => {
                self.leave_step(LapEnd::Stopped, events);
                self.finish(FinishReason::Stopped, events);
            }
            (Input::SetIntensity(percent), phase) if !matches!(phase, Phase::Finished(_)) => {
                // Not `clamp`, which panics on an inverted configuration.
                let percent = percent
                    .min(self.config.max_intensity)
                    .max(self.config.min_intensity);
                if percent != self.intensity {
                    self.intensity = percent;
                    self.emit(EventKind::IntensityChanged(percent), events);
                }
            }
            _ => {}
        }
    }

    fn pause(&mut self, reason: PauseReason, events: &mut Vec<Event>) {
        self.phase = Phase::Paused(reason);
        self.emit(EventKind::Paused(reason), events);
    }

    fn leave_step(&mut self, end: LapEnd, events: &mut Vec<Event>) {
        let timer = self.timer - self.lap.timer;
        if timer.is_zero() {
            return;
        }
        let lap = Lap {
            index: self.laps,
            step: self.step,
            started_at: to_instant(self.lap.at),
            timer,
            elapsed: self.now - self.lap.at,
            end,
        };
        self.laps += 1;
        self.emit(EventKind::LapCompleted(lap), events);
    }

    fn note_extension(&mut self) {
        self.added.resize(self.steps().len(), Duration::ZERO);
        if let Some(added) = self.added.get_mut(self.step) {
            *added = self.extension;
        }
    }

    fn enter_step(&mut self, step: usize, events: &mut Vec<Event>) {
        if self
            .workout()
            .is_some_and(|workout| step >= workout.steps().len())
        {
            self.finish(FinishReason::Completed, events);
            return;
        }
        self.step = step;
        self.time_in_step = Duration::ZERO;
        self.extension = Duration::ZERO;
        self.note_extension();
        self.segment += 1;
        self.lap = LapStart {
            at: self.now,
            timer: self.timer,
        };
        self.emit(EventKind::StepStarted(step), events);
    }

    fn finish(&mut self, reason: FinishReason, events: &mut Vec<Event>) {
        self.phase = Phase::Finished(reason);
        self.emit(EventKind::Finished(reason), events);
    }

    fn emit(&self, kind: EventKind, events: &mut Vec<Event>) {
        events.push(Event {
            at: to_instant(self.now),
            kind,
        });
    }
}

fn to_instant(time: Duration) -> Instant {
    Instant(time.as_millis() as u64)
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::workout::{Limits, Target, Workout, WorkoutError};

    type TestResult = Result<(), WorkoutError>;

    const fn s(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    const fn at(seconds: u64) -> Instant {
        Instant(seconds * 1000)
    }

    /// At an FTP of 200 W: 60 s ramp from 100 to 200 W, 30 s at 180 W, 30 s
    /// free, 60 s between 100 and 120 W.
    fn engine() -> Result<Engine, WorkoutError> {
        let workout = Workout::new("w")
            .step(crate::workout::Step::new(
                s(60),
                Target::percent_ramp(50.0, 100.0),
            ))
            .step(crate::workout::Step::new(s(30), Target::percent(90.0)))
            .step(crate::workout::Step::new(s(30), Target::FreeRide))
            .step(crate::workout::Step::new(
                s(60),
                Target::percent_range(50.0, 60.0),
            ));
        Ok(Engine::new(
            workout.resolve(Watts(200), &Limits::default())?,
            EngineConfig::default(),
        ))
    }

    fn started() -> Result<Engine, WorkoutError> {
        let mut engine = engine()?;
        engine.handle(Input::Start, at(0));
        Ok(engine)
    }

    fn laps(events: &[Event]) -> Vec<Lap> {
        events
            .iter()
            .filter_map(|event| match event.kind {
                EventKind::LapCompleted(lap) => Some(lap),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn waits_for_the_start() -> TestResult {
        let mut engine = engine()?;
        let update = engine.handle(Input::Tick, at(100));
        assert_eq!(update.events, []);
        assert_eq!(update.snapshot.phase, Phase::Ready);
        assert_eq!(update.snapshot.step, Some(0));
        assert_eq!(update.snapshot.setpoint, None);
        assert_eq!(update.snapshot.time_left, s(180));
        assert_eq!(update.snapshot.elapsed, Duration::ZERO);

        let update = engine.handle(Input::Start, at(130));
        assert_eq!(
            update
                .events
                .iter()
                .map(|e| (e.at, e.kind))
                .collect::<Vec<_>>(),
            [
                (at(130), EventKind::Started),
                (at(130), EventKind::StepStarted(0))
            ]
        );
        assert_eq!(engine.handle(Input::Tick, at(140)).snapshot.timer, s(10));
        Ok(())
    }

    #[test]
    fn follows_the_targets() -> TestResult {
        let mut engine = started()?;
        let mut setpoint = |seconds| engine.handle(Input::Tick, at(seconds)).snapshot.setpoint;
        assert_eq!(setpoint(0), Some(Setpoint::Power(Watts(100))));
        assert_eq!(setpoint(15), Some(Setpoint::Power(Watts(125))));
        assert_eq!(setpoint(59), Some(Setpoint::Power(Watts(198))));
        assert_eq!(setpoint(60), Some(Setpoint::Power(Watts(180))));
        assert_eq!(setpoint(95), Some(Setpoint::FreeRide));
        assert_eq!(setpoint(130), Some(Setpoint::Power(Watts(110))));
        assert_eq!(setpoint(180), None);
        Ok(())
    }

    #[test]
    fn reports_where_the_rider_is() -> TestResult {
        let mut engine = started()?;
        let snapshot = engine.handle(Input::Tick, at(70)).snapshot;
        assert_eq!(snapshot.step, Some(1));
        assert_eq!(snapshot.next_step, Some(2));
        assert_eq!(snapshot.time_in_step, s(10));
        assert_eq!(snapshot.time_left_in_step, s(20));
        assert_eq!(snapshot.time_left, s(110));
        assert_eq!(engine.handle(Input::Tick, at(125)).snapshot.next_step, None);
        Ok(())
    }

    #[test]
    fn one_late_tick_finds_every_boundary() -> TestResult {
        let mut engine = started()?;
        let update = engine.handle(Input::Tick, at(1000));
        let laps = laps(&update.events);
        assert_eq!(
            laps.iter()
                .map(|l| (l.index, l.step, l.started_at, l.timer, l.end))
                .collect::<Vec<_>>(),
            [
                (0, 0, at(0), s(60), LapEnd::Completed),
                (1, 1, at(60), s(30), LapEnd::Completed),
                (2, 2, at(90), s(30), LapEnd::Completed),
                (3, 3, at(120), s(60), LapEnd::Completed),
            ]
        );
        assert_eq!(
            update.events.last().map(|e| (e.at, e.kind)),
            Some((at(180), EventKind::Finished(FinishReason::Completed)))
        );
        assert_eq!(
            update.snapshot.phase,
            Phase::Finished(FinishReason::Completed)
        );
        assert_eq!(update.snapshot.timer, s(180));
        assert_eq!(update.snapshot.elapsed, s(180));
        assert_eq!(update.snapshot.step, None);
        assert_eq!(update.snapshot.time_left, Duration::ZERO);

        // Nothing moves afterwards.
        let after = engine.handle(Input::Skip, at(2000));
        assert_eq!(after.events, []);
        assert_eq!(after.snapshot, update.snapshot);
        Ok(())
    }

    #[test]
    fn a_pause_stops_the_timer_but_not_elapsed_time() -> TestResult {
        let mut engine = started()?;
        let paused = engine.handle(Input::Pause, at(20));
        assert_eq!(
            paused.events,
            [Event {
                at: at(20),
                kind: EventKind::Paused(PauseReason::User)
            }]
        );
        assert_eq!(paused.snapshot.setpoint, None);
        let snapshot = engine.handle(Input::Tick, at(500)).snapshot;
        assert_eq!((snapshot.timer, snapshot.elapsed), (s(20), s(500)));
        engine.handle(Input::Resume, at(520));
        let update = engine.handle(Input::Tick, at(560));
        let laps = laps(&update.events);
        assert_eq!((laps[0].timer, laps[0].elapsed), (s(60), s(560)));
        assert_eq!(update.snapshot.step, Some(1));
        Ok(())
    }

    #[test]
    fn pedalling_only_ends_an_automatic_pause() -> TestResult {
        let mut engine = started()?;
        let phase =
            |engine: &mut Engine, input, seconds| engine.handle(input, at(seconds)).snapshot.phase;
        let auto = Phase::Paused(PauseReason::Auto);
        let user = Phase::Paused(PauseReason::User);
        assert_eq!(phase(&mut engine, Input::RiderStopped, 10), auto);
        assert_eq!(phase(&mut engine, Input::RiderResumed, 15), Phase::Running);
        assert_eq!(phase(&mut engine, Input::Pause, 20), user);
        assert_eq!(phase(&mut engine, Input::RiderStopped, 21), user);
        assert_eq!(phase(&mut engine, Input::RiderResumed, 22), user);
        assert_eq!(phase(&mut engine, Input::Resume, 25), Phase::Running);
        // A pause asked for during an automatic one stays.
        assert_eq!(phase(&mut engine, Input::RiderStopped, 30), auto);
        assert_eq!(phase(&mut engine, Input::Pause, 31), user);
        assert_eq!(phase(&mut engine, Input::RiderResumed, 32), user);
        assert_eq!(engine.snapshot().timer, s(20));
        Ok(())
    }

    #[test]
    fn skipping_ends_the_lap_and_past_the_last_step_the_workout() -> TestResult {
        let mut engine = started()?;
        let update = engine.handle(Input::Skip, at(10));
        assert_eq!(laps(&update.events)[0].end, LapEnd::Skipped);
        assert_eq!(update.snapshot.step, Some(1));
        assert_eq!(update.snapshot.time_in_step, Duration::ZERO);
        // Skipping at once: a step without riding is no lap.
        assert_eq!(laps(&engine.handle(Input::Skip, at(10)).events), []);
        engine.handle(Input::Skip, at(20));
        let update = engine.handle(Input::Skip, at(30));
        assert_eq!(laps(&update.events)[0].index, 2);
        assert_eq!(
            update.snapshot.phase,
            Phase::Finished(FinishReason::Completed)
        );
        assert_eq!(update.snapshot.timer, s(30));
        Ok(())
    }

    #[test]
    fn back_restarts_the_step_then_goes_to_the_previous_one() -> TestResult {
        let mut engine = started()?;
        let before = engine.handle(Input::Tick, at(75)).snapshot;
        let update = engine.handle(Input::Back, at(75));
        assert_eq!(update.snapshot.step, Some(1));
        assert_eq!(update.snapshot.time_in_step, Duration::ZERO);
        assert_ne!(update.snapshot.segment, before.segment);
        assert_eq!(laps(&update.events)[0].end, LapEnd::Abandoned);
        assert_eq!(engine.handle(Input::Back, at(77)).snapshot.step, Some(0));
        assert_eq!(engine.handle(Input::Back, at(78)).snapshot.step, Some(0));
        // Riding again counts: the timer never goes back.
        assert_eq!(engine.snapshot().timer, s(78));
        Ok(())
    }

    #[test]
    fn steps_can_be_changed_during_a_pause() -> TestResult {
        let mut engine = started()?;
        engine.handle(Input::Pause, at(10));
        let snapshot = engine.handle(Input::Skip, at(20)).snapshot;
        assert_eq!(snapshot.step, Some(1));
        assert_eq!(snapshot.phase, Phase::Paused(PauseReason::User));
        engine.handle(Input::Resume, at(30));
        assert_eq!(
            engine.handle(Input::Tick, at(40)).snapshot.time_in_step,
            s(10)
        );
        Ok(())
    }

    #[test]
    fn intensity_scales_every_target_within_bounds() -> TestResult {
        let mut engine = started()?;
        let update = engine.handle(Input::SetIntensity(110), at(30));
        assert_eq!(update.snapshot.setpoint, Some(Setpoint::Power(Watts(165))));
        assert_eq!(
            update.events.iter().map(|e| e.kind).collect::<Vec<_>>(),
            [EventKind::IntensityChanged(110)]
        );
        assert_eq!(engine.handle(Input::SetIntensity(110), at(31)).events, []);
        assert_eq!(
            engine
                .handle(Input::SetIntensity(u16::MAX), at(32))
                .snapshot
                .intensity,
            150
        );
        assert_eq!(
            engine
                .handle(Input::SetIntensity(0), at(33))
                .snapshot
                .intensity,
            50
        );
        // Kept across steps.
        assert_eq!(
            engine.handle(Input::Tick, at(70)).snapshot.setpoint,
            Some(Setpoint::Power(Watts(90)))
        );
        Ok(())
    }

    #[test]
    fn intensity_does_not_lift_a_target_above_the_cap() -> TestResult {
        let workout = Workout::new("w").step(Step::new(s(60), Target::percent(200.0)));
        let mut engine = Engine::new(
            workout.resolve(Watts(190), &Limits::default())?,
            EngineConfig::default(),
        );
        engine.handle(Input::Start, at(0));
        assert_eq!(
            engine
                .handle(Input::SetIntensity(150), at(1))
                .snapshot
                .setpoint,
            Some(Setpoint::Power(Watts(380)))
        );
        Ok(())
    }

    #[test]
    fn an_extended_ramp_holds_its_end() -> TestResult {
        let mut engine = started()?;
        engine.handle(Input::Extend(s(20)), at(50));
        let snapshot = engine.handle(Input::Tick, at(70)).snapshot;
        assert_eq!(snapshot.step, Some(0));
        assert_eq!(snapshot.setpoint, Some(Setpoint::Power(Watts(200))));
        assert_eq!(snapshot.time_left_in_step, s(10));
        assert_eq!(engine.added(0), s(20));
        // The extension belongs to that step only.
        assert_eq!(
            engine
                .handle(Input::Tick, at(80))
                .snapshot
                .time_left_in_step,
            s(30)
        );
        Ok(())
    }

    #[test]
    fn an_extension_is_bounded() -> TestResult {
        let mut engine = started()?;
        engine.handle(Input::Extend(Duration::MAX), at(0));
        let update = engine.handle(Input::Extend(s(1)), at(0));
        assert_eq!(update.events, []);
        assert_eq!(update.snapshot.time_left_in_step, s(3660));
        Ok(())
    }

    #[test]
    fn stopping_closes_the_lap() -> TestResult {
        let mut engine = started()?;
        let update = engine.handle(Input::Stop, at(65));
        let laps = laps(&update.events);
        assert_eq!((laps[1].timer, laps[1].end), (s(5), LapEnd::Stopped));
        assert_eq!(
            update.snapshot.phase,
            Phase::Finished(FinishReason::Stopped)
        );
        Ok(())
    }

    #[test]
    fn time_never_runs_backwards() -> TestResult {
        let mut engine = started()?;
        engine.handle(Input::Tick, at(50));
        assert_eq!(engine.handle(Input::Tick, at(20)).snapshot.timer, s(50));
        assert_eq!(engine.handle(Input::Tick, at(55)).snapshot.timer, s(55));
        Ok(())
    }

    #[test]
    fn steps_of_fractional_milliseconds_do_not_drift() -> TestResult {
        let third = Duration::from_secs(4) / 3;
        let workout = Workout::new("w").repeat(300, &[Step::new(third, Target::FreeRide)]);
        let mut engine = Engine::new(
            workout.resolve(Watts(200), &Limits::default())?,
            EngineConfig::default(),
        );
        engine.handle(Input::Start, at(0));
        for tick in 1..=399 {
            assert_eq!(
                engine.handle(Input::Tick, at(tick)).snapshot.phase,
                Phase::Running
            );
        }
        assert!(matches!(
            engine.handle(Input::Tick, at(400)).snapshot.phase,
            Phase::Finished(_)
        ));
        Ok(())
    }

    fn any_input() -> impl Strategy<Value = Input> {
        prop_oneof![
            Just(Input::Tick),
            Just(Input::Start),
            Just(Input::Pause),
            Just(Input::Resume),
            Just(Input::RiderStopped),
            Just(Input::RiderResumed),
            Just(Input::Skip),
            Just(Input::Back),
            any::<u16>().prop_map(Input::SetIntensity),
            (0_u64..100).prop_map(|seconds| Input::Extend(s(seconds))),
        ]
    }

    proptest! {
        /// Extra ticks between the inputs change nothing: same events, same
        /// state.
        #[test]
        fn the_tick_rate_does_not_matter(
            inputs in proptest::collection::vec((any_input(), 0_u64..40_000), 0..40),
            tick in 100_u64..5000,
        ) {
            let (Ok(mut sparse), Ok(mut dense)) = (started(), started()) else {
                return Err(TestCaseError::fail("invalid workout"));
            };
            let (mut sparse_events, mut dense_events) = (Vec::new(), Vec::new());
            let mut now = 0;
            for (input, wait) in inputs {
                let next = now + wait;
                while now + tick < next {
                    now += tick;
                    dense_events.extend(dense.handle(Input::Tick, Instant(now)).events);
                }
                now = next;
                dense_events.extend(dense.handle(input, Instant(now)).events);
                sparse_events.extend(sparse.handle(input, Instant(now)).events);
                prop_assert_eq!(dense.snapshot(), sparse.snapshot());
            }
            prop_assert_eq!(dense_events, sparse_events);
        }

        /// The laps account for every ridden second.
        #[test]
        fn laps_add_up_to_the_timer(
            inputs in proptest::collection::vec((any_input(), 0_u64..40_000), 0..40),
        ) {
            let Ok(mut engine) = started() else {
                return Err(TestCaseError::fail("invalid workout"));
            };
            let mut events = Vec::new();
            let mut now = 0;
            for (input, wait) in inputs {
                now += wait;
                events.extend(engine.handle(input, Instant(now)).events);
            }
            let end = engine.handle(Input::Stop, Instant(now));
            events.extend(end.events);
            let laps = laps(&events);
            prop_assert_eq!(laps.iter().map(|lap| lap.timer).sum::<Duration>(), end.snapshot.timer);
            prop_assert!(end.snapshot.timer <= end.snapshot.elapsed);
            prop_assert!(laps.iter().enumerate().all(|(index, lap)| lap.index == index));
        }
    }

    #[test]
    fn a_step_further_on_is_reached_in_one_leap() -> TestResult {
        let mut engine = started()?;
        engine.handle(Input::RiderStopped, at(20));
        let update = engine.handle(Input::SkipTo(3), at(25));
        let laps = laps(&update.events);
        assert_eq!(laps.len(), 1);
        assert_eq!((laps[0].step, laps[0].timer), (0, s(20)));
        assert_eq!(laps[0].end, LapEnd::Skipped);
        assert_eq!(update.snapshot.step, Some(3));
        assert_eq!(update.snapshot.phase, Phase::Paused(PauseReason::Auto));
        // Neither back nor to itself.
        for step in [0, 3] {
            assert!(engine.handle(Input::SkipTo(step), at(26)).events.is_empty());
        }
        let update = engine.handle(Input::SkipTo(9), at(27));
        assert_eq!(
            update.snapshot.phase,
            Phase::Finished(FinishReason::Completed)
        );
        Ok(())
    }

    #[test]
    fn without_a_workout_only_the_time_is_kept() {
        let mut engine = Engine::open_ended(Watts(190), EngineConfig::default());
        assert_eq!(engine.ftp(), Watts(190));
        assert_eq!(engine.planned_setpoint(), Some(Setpoint::FreeRide));
        let begun = engine.handle(Input::Start, at(10));
        let kinds: Vec<_> = begun.events.iter().map(|event| event.kind).collect();
        assert_eq!(kinds, [EventKind::Started, EventKind::StepStarted(0)]);
        for input in [
            Input::Skip,
            Input::SkipTo(1),
            Input::Back,
            Input::Extend(s(60)),
            Input::SetIntensity(110),
        ] {
            assert!(engine.handle(input, at(20)).events.is_empty(), "{input:?}");
        }
        engine.handle(Input::RiderStopped, at(3610));
        engine.handle(Input::RiderResumed, at(3620));
        // Longer than any workout may last.
        let later = engine.handle(Input::Tick, at(400_000)).snapshot;
        assert_eq!(later.phase, Phase::Running);
        assert_eq!(later.timer, s(399_980));
        assert_eq!((later.step, later.next_step), (None, None));
        assert_eq!(later.time_left, Duration::ZERO);
        assert_eq!(later.setpoint, Some(Setpoint::FreeRide));
        let end = engine.handle(Input::Stop, at(400_010));
        let laps = laps(&end.events);
        assert_eq!((laps[0].step, laps[0].timer), (0, s(399_990)));
        assert_eq!(end.snapshot.phase, Phase::Finished(FinishReason::Stopped));
    }
}
