//! A road in a virtual gear: the slope that [`Direct`] would pass on, felt through the
//! gear. How that is made, and what keeps the legs safe, is in [`coach_core::gears`];
//! here is when the trainer is told.

use coach_core::codec::ftms::SimulationParameters;
use coach_core::engine::{Engine, Phase};
use coach_core::gears::{
    self, Gear, GearStatus, GearsConfig, Riding, ShiftMode, ShiftReason, VirtualGears,
};
use coach_core::physics::RidingParameters;
use coach_core::units::{GradePercent, Instant};
use coach_devices::control::Load;
use coach_record::journal::{self, Body, GearReason, GearRecord, GearTrimRecord};

use super::direct::Direct;
use super::erg::{HELD_BACK_ALERT, keep};
use super::{Decision, Order, PERIOD_MS, Situation};
use crate::alert::Alert;
use crate::device::elapsed;
use crate::refusal::Refusal;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Told {
    /// Nothing yet, or it may have been lost.
    Unknown,
    Released,
    Road(SimulationParameters),
}

#[derive(Debug, Clone)]
pub(in crate::machine) struct Geared {
    /// The road itself: the rider's slope, or the course's.
    pub(super) road: Direct,
    pub(super) gears: VirtualGears,
    told: Told,
    /// The trainer has not answered to the last road yet.
    is_pending: bool,
    is_running: bool,
    decided_at: Instant,
    held_back_since: Option<Instant>,
    /// The gear as the journal has it.
    recorded: Option<(Gear, ShiftMode)>,
    /// For the journal.
    records: Vec<Body>,
}

impl Geared {
    pub(super) fn new(
        road: Direct,
        config: GearsConfig,
        riding: &RidingParameters,
        now: Instant,
    ) -> Self {
        Self {
            road,
            gears: VirtualGears::new(config, *riding, now),
            told: Told::Unknown,
            is_pending: false,
            is_running: false,
            decided_at: now,
            held_back_since: None,
            recorded: None,
            records: Vec::new(),
        }
    }

    pub(super) fn decide(
        &mut self,
        engine: &Engine,
        situation: &Situation,
        force: bool,
    ) -> Decision {
        let now = situation.now;
        let is_running = engine.snapshot().phase == Phase::Running;
        if !force && is_running == self.is_running && now.millis_since(self.decided_at) < PERIOD_MS
        {
            return Decision::NotDue;
        }
        let has_begun = is_running && !self.is_running;
        self.is_running = is_running;
        self.decided_at = now;
        if !is_running {
            return if self.let_go() {
                Decision::Tell(Order::Release)
            } else {
                Decision::Unchanged
            };
        }

        let grade = self.road.gradient(situation.gradient);
        if has_begun {
            self.gears.begin(grade, situation.speed, now);
        }
        let is_unknown = situation.is_pedalling.is_none();
        keep(&mut self.held_back_since, is_unknown, now);
        let riding = Riding {
            grade,
            ahead: situation.ahead.map(|ahead| self.road.gradient(ahead)),
            is_light: has_begun
                || situation.is_trainer_lost
                || situation.is_pedalling != Some(true),
            is_pending: self.is_pending,
        };
        let road = self.gears.road(riding, now);
        self.note();
        if self.told == Told::Road(road) {
            return Decision::Unchanged;
        }
        self.told = Told::Road(road);
        self.is_pending = true;
        Decision::Tell(Order::Hold(Load::Road(road)))
    }

    /// Nothing is held from now on. Returns whether the trainer has to be told.
    pub(super) fn let_go(&mut self) -> bool {
        self.is_running = false;
        self.held_back_since = None;
        self.is_pending = false;
        core::mem::replace(&mut self.told, Told::Released) != Told::Released
    }

    /// Whether the trainer may hold a road of it.
    pub(super) fn is_engaged(&self) -> bool {
        matches!(self.told, Told::Road(_)) || self.is_running
    }

    pub(super) fn forget_command(&mut self) {
        self.told = Told::Unknown;
        self.is_pending = false;
        self.gears.road_lost();
    }

    pub(super) fn command_taken(&mut self) {
        self.is_pending = false;
        self.gears.road_taken();
    }

    // ---- The rider's gears ---------------------------------------------------------

    pub(in crate::machine) fn shift(&mut self, by: i8, now: Instant) -> Result<(), Refusal> {
        did(self.gears.shift(by, now))?;
        self.note();
        Ok(())
    }

    pub(in crate::machine) fn shift_front(&mut self, by: i8, now: Instant) -> Result<(), Refusal> {
        if self.gears.mode() != ShiftMode::Manual {
            return Err(Refusal::FrontFollows);
        }
        did(self.gears.shift_front(by, now))?;
        self.note();
        Ok(())
    }

    pub(super) fn set_mode(&mut self, mode: ShiftMode) {
        self.gears.set_mode(mode);
        self.note();
    }

    pub(super) fn restore(&mut self, record: GearRecord) {
        let gear = Gear {
            front: record.front,
            rear: record.rear,
        };
        self.gears.restore(gear, mode(record.mode));
    }

    pub(super) fn status(&self) -> GearStatus {
        self.gears.status()
    }

    /// Notes for the journal what has changed.
    fn note(&mut self) {
        let shifted = self.gears.take_shifts().last().copied();
        let status = self.gears.status();
        let is_new = self.recorded.map(|(gear, _)| gear) != Some(status.gear);
        if self.recorded != Some((status.gear, status.mode)) {
            let reason = match shifted {
                Some(ShiftReason::Rider) => GearReason::Rider,
                Some(ShiftReason::Automatic) => GearReason::Automatic,
                Some(ShiftReason::Start) => GearReason::Start,
                None if is_new => GearReason::Start,
                None => GearReason::Mode,
            };
            self.recorded = Some((status.gear, status.mode));
            self.records.push(Body::Gear(GearRecord {
                front: status.gear.front,
                rear: status.gear.rear,
                mode: match status.mode {
                    ShiftMode::Manual => journal::ShiftMode::Manual,
                    ShiftMode::Synchro => journal::ShiftMode::Synchro,
                    ShiftMode::Automatic => journal::ShiftMode::Automatic,
                },
                reason,
            }));
        }
        if let Some(reading) = self.gears.take_trim_reading() {
            let gears::TrimReading {
                expected,
                measured,
                trim,
            } = reading;
            self.records.push(Body::GearTrim(GearTrimRecord {
                expected_w: expected,
                measured_w: measured,
                trim,
                applied: self.gears.trim(),
                development_m: self.gears.development(),
            }));
        }
    }

    /// What there is for the journal since the last call.
    pub(super) fn take_records(&mut self) -> Vec<Body> {
        core::mem::take(&mut self.records)
    }

    pub(super) fn alerts(&self, now: Instant, alerts: &mut Vec<Alert>) {
        let since = self.held_back_since;
        if since.is_some_and(|since| elapsed(since, now) >= HELD_BACK_ALERT) {
            alerts.push(Alert::LoadHeldBack);
        }
    }

    pub(super) fn aim(&self, gradient: GradePercent) -> Load {
        self.road.aim(gradient)
    }
}

fn did(has_shifted: bool) -> Result<(), Refusal> {
    if has_shifted {
        Ok(())
    } else {
        Err(Refusal::NoFurtherGear)
    }
}

fn mode(mode: journal::ShiftMode) -> ShiftMode {
    match mode {
        journal::ShiftMode::Manual => ShiftMode::Manual,
        journal::ShiftMode::Synchro => ShiftMode::Synchro,
        journal::ShiftMode::Automatic => ShiftMode::Automatic,
    }
}
