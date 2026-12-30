//! One scripted GATT server.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};
use std::time::Duration;

use coach_core::codec::ftms::{
    ControlPointCommand, ControlPointResponse, FitnessMachineStatus, ResultCode,
    SimulationParameters, StopOrPause, SupportedResistanceRange,
};
use coach_core::gatt::{characteristic as ch, service as svc};
use coach_core::sample::Capability;
use tokio::sync::{mpsc, watch};
use tokio::time::Instant;
use uuid::Uuid;

use super::own_gears::Vendor;
use super::rider::{Noise, Rider, Written};
use crate::button::Button;
use crate::control::{Load, ResistanceLevel};
use crate::transport::{
    Characteristic, CharacteristicId, DeviceId, Discovery, Notifications, Properties, Service,
    TransportError, first_name, uuid16,
};
use crate::zwift::{self, Model, message};

/// The pedals read higher than the trainer, after drivetrain losses.
const PEDAL_GAIN: f64 = 1.03;
const MAX_TARGET: i16 = 1800;
/// Resistance levels 0 to 20 in steps of 0.1.
const LEVELS: &[u8] = &[0, 0, 200, 0, 1, 0];
/// How long after its last press the right pod of a Click v2 switches itself off.
const SHIFTER_SLEEP: Duration = Duration::from_secs(60);
/// How long the left one, unless Zwift has unlocked it, sends its buttons.
const SHIFTER_LOCK: Duration = Duration::from_secs(50);
/// Usual delay between a control point write and its indication.
const RESPONSE_DELAY: Duration = Duration::from_millis(20);
/// A power meter that measures whole turns repeats the last one for so long.
const TURN_KEPT: Duration = Duration::from_secs(3);
/// A speedometer is late by so much at most.
const LATEST: Duration = Duration::from_secs(5);

const READ: Properties = Properties {
    read: true,
    write: false,
    write_without_response: false,
    notify: false,
    indicate: false,
};
const NOTIFY: Properties = Properties {
    read: false,
    write: false,
    write_without_response: false,
    notify: true,
    indicate: false,
};
const CONTROL: Properties = Properties {
    read: false,
    write: true,
    write_without_response: false,
    notify: false,
    indicate: true,
};

/// How a trainer tells the speed of its wheel.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub enum Speedometer {
    /// As it is.
    #[default]
    Right,
    /// This one, whatever it is, in m/s.
    Stuck(f64),
    /// So many times what it is.
    Times(f64),
    /// What it was so many seconds ago.
    Late(usize),
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Kind {
    Trainer,
    PowerMeter,
    HeartRate,
    Shifter(Model),
}

pub(super) struct Indication {
    generation: u64,
    id: CharacteristicId,
    payload: Vec<u8>,
}

pub(super) struct Peripheral {
    pub(super) id: DeviceId,
    pub(super) name: &'static str,
    /// What it says its name is: that one, unless a test has it say another.
    pub(super) advertised_name: &'static str,
    kind: Kind,
    pub(super) services: Vec<Service>,
    values: HashMap<Uuid, Vec<u8>>,
    advertised: Vec<Uuid>,
    noise: Noise,
    /// Counts connections, so that a stale one cannot act on a new one.
    pub(super) generation: u64,
    link: Option<watch::Sender<bool>>,
    subscribers: HashMap<CharacteristicId, mpsc::UnboundedSender<Vec<u8>>>,
    has_control: bool,
    pub(super) control_writes: Vec<Vec<u8>>,
    /// When it was asked for control.
    pub(super) asked_at: Vec<Instant>,
    pub(super) failing_connects: u32,
    pub(super) silent_control: bool,
    pub(super) next_result: Option<ResultCode>,
    pub(super) refusals: u32,
    pub(super) ignored_writes: u32,
    pub(super) failing_writes: u32,
    /// Commands always answered like this, by op code; with "success", they
    /// are accepted without any effect.
    pub(super) fixed_answers: HashMap<u8, ResultCode>,
    pub(super) response_delay: Duration,
    /// How many more subscriptions to each characteristic fail.
    pub(super) failing_subscriptions: HashMap<Uuid, u32>,
    /// What the crank counter reads for good.
    pub(super) stuck_crank: Option<(u16, u16)>,
    pub(super) muted: bool,
    /// What it does not tell, while it tells the rest.
    pub(super) hushed: HashSet<Capability>,
    /// What it makes of the speed of its wheel.
    pub(super) speedometer: Speedometer,
    /// The true speeds of the last seconds, the latest last.
    speeds: VecDeque<(Instant, f64)>,
    /// It waits to be paired: it sends nothing and drops the link after this long.
    pub(super) unpaired: Option<Duration>,
    /// The heart rate a trainer has from a strap paired with it.
    pub(super) relayed: Option<u8>,
    connected_at: Option<Instant>,
    pub(super) connect_delay: Duration,
    /// Buttons held on a shifter, for the left pod those of the right one as well.
    held: BTreeSet<Button>,
    /// Zwift has unlocked the left pod.
    pub(super) is_unlocked: bool,
    /// The left pod is there, which keeps the right one awake.
    pub(super) has_company: bool,
    /// The right pod falls asleep even so.
    pub(super) is_sleepy: bool,
    /// A shifter sends nothing before it is greeted.
    is_greeted: bool,
    /// When a shifter was last pressed or connected.
    awake_since: Option<Instant>,
    /// It has switched itself off, until a press.
    is_asleep: bool,
    /// Every write that a trainer has had, with what the legs did then.
    pub(super) written: Vec<Written>,
    /// It repeats what it said last, whatever happens.
    pub(super) is_stuck: bool,
    /// What a power meter said last.
    last_said: Vec<u8>,
    /// It measures whole turns of the cranks: of the last one that ended, how manyeth it was,
    /// when it told it first, and its power.
    pub(super) by_the_turn: Option<(u64, Instant, f64)>,
    /// So many of its next messages arrive cut short.
    pub(super) garbled: u32,
    /// A trainer's own gears, if it offers them.
    pub(super) vendor: Option<Vendor>,
}

fn service(uuid: u16, characteristics: &[(u16, Properties)]) -> Service {
    Service {
        uuid: uuid16(uuid),
        characteristics: characteristics
            .iter()
            .map(|&(uuid, properties)| Characteristic {
                uuid: uuid16(uuid),
                properties,
            })
            .collect(),
    }
}

fn device_information() -> Service {
    service(
        svc::DEVICE_INFORMATION,
        &[
            (ch::MANUFACTURER_NAME, READ),
            (ch::MODEL_NUMBER, READ),
            (ch::FIRMWARE_REVISION, READ),
        ],
    )
}

fn battery() -> Service {
    service(svc::BATTERY, &[(ch::BATTERY_LEVEL, READ)])
}

fn base_id(service: u16, characteristic: u16) -> CharacteristicId {
    CharacteristicId::standard(service, characteristic)
}

impl Peripheral {
    fn new(
        id: &str,
        name: &'static str,
        kind: Kind,
        seed: u64,
        advertised: &[u16],
        services: Vec<Service>,
        values: &[(u16, &[u8])],
    ) -> Self {
        let mut values: HashMap<Uuid, Vec<u8>> = values
            .iter()
            .map(|&(uuid, value)| (uuid16(uuid), value.to_vec()))
            .collect();
        values.insert(uuid16(ch::MANUFACTURER_NAME), b"Coach".to_vec());
        values.insert(uuid16(ch::MODEL_NUMBER), name.as_bytes().to_vec());
        values.insert(uuid16(ch::FIRMWARE_REVISION), b"1.0".to_vec());
        values.insert(uuid16(ch::BATTERY_LEVEL), vec![87]);
        Self {
            id: DeviceId(id.to_owned()),
            name,
            advertised_name: name,
            kind,
            services,
            values,
            advertised: advertised.iter().map(|&u| uuid16(u)).collect(),
            noise: Noise::new(seed),
            generation: 0,
            link: None,
            subscribers: HashMap::new(),
            has_control: false,
            control_writes: Vec::new(),
            asked_at: Vec::new(),
            failing_connects: 0,
            silent_control: false,
            next_result: None,
            refusals: 0,
            ignored_writes: 0,
            failing_writes: 0,
            fixed_answers: HashMap::new(),
            response_delay: RESPONSE_DELAY,
            failing_subscriptions: HashMap::new(),
            stuck_crank: None,
            muted: false,
            hushed: HashSet::new(),
            speedometer: Speedometer::Right,
            speeds: VecDeque::new(),
            unpaired: None,
            relayed: None,
            connected_at: None,
            connect_delay: Duration::ZERO,
            held: BTreeSet::new(),
            is_unlocked: false,
            has_company: false,
            is_sleepy: false,
            is_greeted: false,
            awake_since: None,
            is_asleep: false,
            written: Vec::new(),
            is_stuck: false,
            last_said: Vec::new(),
            by_the_turn: None,
            garbled: 0,
            vendor: None,
        }
    }

    /// Gives a trainer the vendor service of own gears.
    pub(super) fn offer_own_gears(&mut self, vendor: Vendor) {
        self.services.push(Vendor::service());
        self.vendor = Some(vendor);
    }

    pub(super) fn trainer(id: &str, name: &'static str, seed: u64) -> Self {
        Self::new(
            id,
            name,
            Kind::Trainer,
            seed,
            &[svc::FITNESS_MACHINE, svc::CYCLING_POWER],
            vec![
                device_information(),
                service(
                    svc::FITNESS_MACHINE,
                    &[
                        (ch::FITNESS_MACHINE_FEATURE, READ),
                        (ch::INDOOR_BIKE_DATA, NOTIFY),
                        (ch::SUPPORTED_POWER_RANGE, READ),
                        (ch::SUPPORTED_RESISTANCE_LEVEL_RANGE, READ),
                        (ch::FITNESS_MACHINE_CONTROL_POINT, CONTROL),
                        (ch::FITNESS_MACHINE_STATUS, NOTIFY),
                    ],
                ),
                service(
                    svc::CYCLING_POWER,
                    &[
                        (ch::CYCLING_POWER_MEASUREMENT, NOTIFY),
                        (ch::CYCLING_POWER_FEATURE, READ),
                    ],
                ),
                // As real ones: there without a strap paired with it as well.
                service(svc::HEART_RATE, &[(ch::HEART_RATE_MEASUREMENT, NOTIFY)]),
            ],
            &[
                // Cadence, power; resistance and power targets, simulation.
                (
                    ch::FITNESS_MACHINE_FEATURE,
                    &[0x02, 0x40, 0, 0, 0x0C, 0x20, 0, 0],
                ),
                (ch::SUPPORTED_RESISTANCE_LEVEL_RANGE, LEVELS),
                (ch::SUPPORTED_POWER_RANGE, &[0, 0, 0x08, 0x07, 1, 0]),
                (ch::CYCLING_POWER_FEATURE, &[0x08, 0, 0, 0]),
            ],
        )
    }

    pub(super) fn power_meter(id: &str, name: &'static str, seed: u64) -> Self {
        Self::new(
            id,
            name,
            Kind::PowerMeter,
            seed,
            &[svc::CYCLING_POWER],
            vec![
                device_information(),
                battery(),
                service(
                    svc::CYCLING_POWER,
                    &[
                        (ch::CYCLING_POWER_MEASUREMENT, NOTIFY),
                        (ch::CYCLING_POWER_FEATURE, READ),
                    ],
                ),
                // Whether real pedals offer this is an open question; the
                // simulated ones do, to exercise the temperature path.
                service(svc::ENVIRONMENTAL_SENSING, &[(ch::TEMPERATURE, NOTIFY)]),
            ],
            &[(ch::CYCLING_POWER_FEATURE, &[0x09, 0, 0, 0])],
        )
    }

    pub(super) fn heart_rate(id: &str, name: &'static str, seed: u64) -> Self {
        Self::new(
            id,
            name,
            Kind::HeartRate,
            seed,
            &[svc::HEART_RATE],
            vec![
                device_information(),
                battery(),
                service(svc::HEART_RATE, &[(ch::HEART_RATE_MEASUREMENT, NOTIFY)]),
            ],
            &[],
        )
    }

    /// A Zwift Click, or one pod of a v2.
    pub(super) fn shifter(id: &str, name: &'static str, seed: u64, model: Model) -> Self {
        let uuid = match model {
            Model::Click => zwift::SERVICE,
            Model::V2Right | Model::V2Left => uuid16(zwift::NEW_SERVICE),
        };
        let offers = |uuid, properties| Characteristic { uuid, properties };
        let service = Service {
            uuid,
            characteristics: vec![
                offers(zwift::EVENTS, NOTIFY),
                offers(
                    zwift::COMMANDS,
                    Properties {
                        write_without_response: true,
                        ..Properties::default()
                    },
                ),
                offers(
                    zwift::ANSWERS,
                    Properties {
                        read: true,
                        indicate: true,
                        ..Properties::default()
                    },
                ),
            ],
        };
        let mut shifter = Self::new(
            id,
            name,
            Kind::Shifter(model),
            seed,
            &[],
            vec![device_information(), battery(), service],
            &[],
        );
        shifter.advertised = vec![uuid];
        shifter
    }

    /// The rider holds a button of a shifter, or lets it go. That wakes it.
    pub(super) fn press(&mut self, button: Button, is_held: bool) {
        self.is_asleep = false;
        self.awake_since = Some(Instant::now());
        self.hold(button, is_held);
    }

    /// A button is held or let go: its own, or one of the other pod that it passes on.
    pub(super) fn hold(&mut self, button: Button, is_held: bool) {
        if is_held {
            self.held.insert(button);
        } else {
            self.held.remove(&button);
        }
        self.tell_buttons();
    }

    fn up_for(&self) -> Duration {
        self.connected_at.map_or(Duration::ZERO, |at| at.elapsed())
    }

    fn is_locked(&self, model: Model) -> bool {
        model == Model::V2Left && !self.is_unlocked && self.up_for() >= SHIFTER_LOCK
    }

    fn tell_buttons(&self) {
        let Kind::Shifter(model) = self.kind else {
            return;
        };
        if !self.is_greeted || self.muted || self.is_locked(model) {
            return;
        }
        let state = match model {
            Model::Click => message::two_buttons(&self.held),
            Model::V2Right | Model::V2Left => message::button_map(&self.held),
        };
        self.tell_shifter_event(state);
    }

    fn tell_shifter_event(&self, payload: Vec<u8>) {
        if let Some(id) = self.vendor_id(zwift::EVENTS) {
            self.notify(id, payload);
        }
    }

    fn vendor_id(&self, characteristic: Uuid) -> Option<CharacteristicId> {
        let service = *self.advertised.first()?;
        Some(CharacteristicId {
            service,
            characteristic,
        })
    }

    fn command_shifter(&mut self, model: Model, data: &[u8]) -> Option<Indication> {
        match data {
            message::RESTART => {
                self.close();
                None
            }
            message::HELLO => {
                self.is_greeted = true;
                let version = if model == Model::Click { 1 } else { 2 };
                Some(Indication {
                    generation: self.generation,
                    id: self.vendor_id(zwift::ANSWERS)?,
                    payload: [message::HELLO, &[version, 3]].concat(),
                })
            }
            _ => None,
        }
    }

    fn tick_shifter(&mut self, model: Model) {
        let idle = self.awake_since.map_or(Duration::ZERO, |at| at.elapsed());
        match model {
            Model::Click if self.is_greeted => self.tell_shifter_event(vec![0x15]),
            Model::V2Right if idle >= SHIFTER_SLEEP && (self.is_sleepy || !self.has_company) => {
                self.is_asleep = true;
                self.close();
            }
            Model::V2Left if self.is_greeted && !self.muted => {
                let up_for = self.up_for().as_secs().min(127) as u8;
                self.tell_shifter_event(message::status(self.is_locked(model), up_for));
            }
            Model::Click | Model::V2Right | Model::V2Left => {}
        }
    }

    pub(super) fn make_temperature_read_only(&mut self) {
        let uuid = uuid16(ch::TEMPERATURE);
        for characteristic in self
            .services
            .iter_mut()
            .flat_map(|s| &mut s.characteristics)
        {
            if characteristic.uuid == uuid {
                characteristic.properties = READ;
            }
        }
        self.values.insert(uuid, 1850i16.to_le_bytes().to_vec());
    }

    pub(super) fn discovery(&self) -> Discovery {
        Discovery {
            id: self.id.clone(),
            name: first_name([Some(self.advertised_name.to_owned())]),
            rssi: Some(-55),
            services: self.advertised.clone(),
            maker_data: self.maker_data(),
        }
    }

    /// What it adds to its advertisement as its maker's own.
    pub(super) fn maker_data(&self) -> BTreeMap<u16, Vec<u8>> {
        match self.kind {
            Kind::Shifter(model) => BTreeMap::from([(zwift::COMPANY, vec![model.code(), 0, 1])]),
            Kind::Trainer | Kind::PowerMeter | Kind::HeartRate => BTreeMap::new(),
        }
    }

    pub(super) fn is_connected(&self) -> bool {
        self.link.is_some()
    }

    pub(super) fn open(&mut self) -> Result<(u64, watch::Receiver<bool>), TransportError> {
        if self.failing_connects > 0 {
            self.failing_connects -= 1;
            return Err(TransportError::ConnectionFailed("simulated failure".into()));
        }
        if self.is_connected() {
            return Err(TransportError::Busy("already connected".into()));
        }
        if self.is_asleep {
            return Err(TransportError::ConnectionFailed("it is asleep".into()));
        }
        let (sender, receiver) = watch::channel(true);
        self.awake_since = Some(Instant::now());
        self.generation += 1;
        self.link = Some(sender);
        self.connected_at = Some(Instant::now());
        Ok((self.generation, receiver))
    }

    pub(super) fn close(&mut self) {
        self.subscribers.clear();
        self.is_greeted = false;
        self.has_control = false;
        if let Some(link) = self.link.take() {
            link.send_replace(false);
        }
    }

    fn characteristic(&self, id: CharacteristicId) -> Result<Properties, TransportError> {
        self.services
            .iter()
            .filter(|s| s.uuid == id.service)
            .flat_map(|s| &s.characteristics)
            .find(|c| c.uuid == id.characteristic)
            .map(|c| c.properties)
            .ok_or_else(|| {
                TransportError::NotSupported(format!("no characteristic {}", id.characteristic))
            })
    }

    pub(super) fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        if !self.characteristic(id)?.read {
            return Err(TransportError::NotSupported("not readable".into()));
        }
        Ok(self
            .values
            .get(&id.characteristic)
            .cloned()
            .unwrap_or_default())
    }

    pub(super) fn subscribe(
        &mut self,
        id: CharacteristicId,
    ) -> Result<Notifications, TransportError> {
        if let Some(left) = self.failing_subscriptions.get_mut(&id.characteristic)
            && *left > 0
        {
            // "Always" does not run out in the life of a test.
            *left -= 1;
            return Err(TransportError::Backend(
                "insufficient authentication".into(),
            ));
        }
        if !self.characteristic(id)?.can_subscribe() {
            return Err(TransportError::NotSupported("cannot subscribe".into()));
        }
        let (sender, receiver) = mpsc::unbounded_channel();
        self.subscribers.insert(id, sender);
        Ok(receiver)
    }

    fn notify(&self, id: CharacteristicId, payload: Vec<u8>) {
        if let Some(subscriber) = self.subscribers.get(&id) {
            let _ = subscriber.send(payload);
        }
    }

    pub(super) fn deliver(&mut self, indication: Indication) {
        if indication.generation == self.generation {
            self.notify(indication.id, indication.payload);
        }
    }

    fn status(&self, status: &FitnessMachineStatus) {
        self.notify(
            base_id(svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_STATUS),
            status.encode(),
        );
    }

    pub(super) fn take_control(&mut self) {
        self.has_control = false;
    }

    pub(super) fn revoke_control(&mut self) {
        self.take_control();
        self.status(&FitnessMachineStatus::ControlPermissionLost);
    }

    fn execute(&mut self, command: ControlPointCommand, rider: &mut Rider) -> ResultCode {
        use ControlPointCommand as C;
        if command == C::RequestControl {
            if self.refusals > 0 {
                self.refusals -= 1;
                return ResultCode::ControlNotPermitted;
            }
            self.has_control = true;
            return ResultCode::Success;
        }
        if let Some(result) = self.next_result.take() {
            if result == ResultCode::ControlNotPermitted {
                self.has_control = false;
            }
            return result;
        }
        if !self.has_control {
            return ResultCode::ControlNotPermitted;
        }
        if let Some(&answer) = self.fixed_answers.get(&command.op_code()) {
            return answer;
        }
        match command {
            C::RequestControl => {}
            C::Reset => {
                rider.meets(None, Instant::now());
                self.has_control = false;
                self.status(&FitnessMachineStatus::Reset);
            }
            C::SetTargetResistance(target) => {
                let range = SupportedResistanceRange::parse(LEVELS).unwrap_or_default();
                let Some(share) = range.share_of(target) else {
                    return ResultCode::InvalidParameter;
                };
                let level = ResistanceLevel::percent(share * 100.0);
                rider.meets(Some(Load::Level(level)), Instant::now());
            }
            C::SetTargetPower(watts) => {
                if !(0..=MAX_TARGET).contains(&watts.0) {
                    return ResultCode::InvalidParameter;
                }
                rider.meets(Some(Load::Power(watts)), Instant::now());
            }
            C::StartOrResume => {}
            C::StopOrPause(StopOrPause::Stop) => rider.meets(None, Instant::now()),
            C::StopOrPause(StopOrPause::Pause) => {}
            // Without gradient, wind and friction there is nothing to push
            // against.
            C::SetSimulation(road) => {
                let is_road = road != SimulationParameters::default();
                rider.meets(is_road.then_some(Load::Road(road)), Instant::now());
            }
        }
        ResultCode::Success
    }

    /// Accepts a control point write; returns the indication to send later.
    pub(super) fn write(
        &mut self,
        id: CharacteristicId,
        data: &[u8],
        rider: &mut Rider,
    ) -> Result<Option<Indication>, TransportError> {
        if let Kind::Shifter(model) = self.kind {
            self.characteristic(id)?;
            self.control_writes.push(data.to_vec());
            return Ok(self.command_shifter(model, data));
        }
        self.written.push(Written {
            data: data.to_vec(),
            is_vendors: id == Vendor::commands(),
            cadence: rider.cadence,
            turning_for: rider.turning_for(),
        });
        if id == Vendor::commands() && self.vendor.is_some() {
            return Ok(self.command_vendor(data, rider));
        }
        if id != base_id(svc::FITNESS_MACHINE, ch::FITNESS_MACHINE_CONTROL_POINT)
            || self.characteristic(id).is_err()
        {
            return Err(TransportError::NotSupported("not writable".into()));
        }
        if !self.subscribers.contains_key(&id) {
            return Err(TransportError::Backend(
                "client characteristic configuration improperly configured".into(),
            ));
        }
        if self.failing_writes > 0 {
            self.failing_writes -= 1;
            return Err(TransportError::Backend("write failed".into()));
        }
        self.control_writes.push(data.to_vec());
        if ControlPointCommand::parse(data) == Ok(ControlPointCommand::RequestControl) {
            self.asked_at.push(Instant::now());
        }
        if self.ignored_writes > 0 {
            self.ignored_writes -= 1;
            return Ok(None);
        }
        if self.silent_control {
            return Ok(None);
        }
        let (request, result) = match ControlPointCommand::parse(data) {
            Ok(command) => (command.op_code(), self.execute(command, rider)),
            Err(_) => (
                data.first().copied().unwrap_or_default(),
                ResultCode::NotSupported,
            ),
        };
        let response = ControlPointResponse {
            request,
            result,
            parameter: Vec::new(),
        };
        Ok(Some(Indication {
            generation: self.generation,
            id,
            payload: response.encode(),
        }))
    }

    fn command_vendor(&mut self, data: &[u8], rider: &mut Rider) -> Option<Indication> {
        let vendor = self.vendor.as_mut()?;
        let reaction = vendor.command(data, rider);
        for event in reaction.events {
            self.notify(Vendor::events(), event);
        }
        if reaction.drops {
            self.close();
            return None;
        }
        reaction.answer.map(|payload| Indication {
            generation: self.generation,
            id: Vendor::answers(),
            payload,
        })
    }

    /// Test hook: the trainer sends this as an event.
    pub(super) fn send_vendor_event(&self, payload: Vec<u8>) {
        self.notify(Vendor::events(), payload);
    }

    /// Sends one round of sensor notifications.
    pub(super) fn tick(&mut self, rider: &Rider) {
        if let Some(patience) = self.unpaired {
            if self.connected_at.is_some_and(|at| at.elapsed() >= patience) {
                self.close();
            }
            return;
        }
        self.see_the_wheel(rider.wheel_speed());
        if self.muted {
            return;
        }
        match self.kind {
            Kind::Trainer => self.tick_trainer(rider),
            Kind::PowerMeter => self.tick_power_meter(rider),
            Kind::HeartRate => self.tick_heart_rate(rider),
            Kind::Shifter(model) => self.tick_shifter(model),
        }
    }

    /// Remembers its speed for as long as a speedometer can be late.
    fn see_the_wheel(&mut self, speed: f64) {
        let now = Instant::now();
        self.speeds.push_back((now, speed));
        self.speeds
            .retain(|(at, _)| now.duration_since(*at) <= LATEST);
    }

    /// Its speed so long ago, or as long ago as it is known.
    fn wheel_before(&self, seconds: usize) -> f64 {
        let ago = Duration::from_secs(seconds as u64);
        let then = self.speeds.iter().rev().find(|(at, _)| at.elapsed() >= ago);
        let then = then.or(self.speeds.front());
        then.map_or(0.0, |&(_, speed)| speed)
    }

    /// What it measures of this power: no legs, no noise.
    fn measured(&mut self, watts: f64, noise: i16) -> i16 {
        let jitter = self.noise.jitter(noise);
        if watts == 0.0 {
            0
        } else {
            (watts.round() as i16).saturating_add(jitter)
        }
    }

    fn tick_trainer(&mut self, rider: &Rider) {
        let power = self.measured(rider.power, 3);
        // Speed, cadence and power.
        let speed = match self.speedometer {
            Speedometer::Right => rider.wheel_speed(),
            Speedometer::Stuck(speed) => speed,
            Speedometer::Times(times) => rider.wheel_speed() * times,
            Speedometer::Late(seconds) => self.wheel_before(seconds),
        };
        let speed = (speed * 360.0).round() as u16;
        let cadence = (rider.counted_cadence() * 2.0).round() as u16;
        // The speed is there unless the first bit says that it is not.
        let mut flags = 0x0001u16;
        let mut values = Vec::new();
        for (capability, flag, value) in [
            (Capability::Speed, 0x0001, speed),
            (Capability::Cadence, 0x0004, cadence),
            (Capability::Power, 0x0040, power.cast_unsigned()),
        ] {
            if !self.hushed.contains(&capability) {
                flags ^= flag;
                values.extend(value.to_le_bytes());
            }
        }
        let mut data = flags.to_le_bytes().to_vec();
        data.extend(values);
        self.notify(base_id(svc::FITNESS_MACHINE, ch::INDOOR_BIKE_DATA), data);
        if !self.hushed.contains(&Capability::Power) {
            let mut data = 0x0000u16.to_le_bytes().to_vec();
            data.extend(power.to_le_bytes());
            self.notify(
                base_id(svc::CYCLING_POWER, ch::CYCLING_POWER_MEASUREMENT),
                data,
            );
        }
        if let Some(vendor) = &self.vendor {
            let has_cadence = !self.hushed.contains(&Capability::Cadence);
            let told = [vendor.riding(rider, has_cadence), vendor.chatter.clone()];
            for data in told.into_iter().flatten() {
                self.notify(Vendor::events(), data);
            }
        }
        if let Some(bpm) = self.relayed {
            let id = base_id(svc::HEART_RATE, ch::HEART_RATE_MEASUREMENT);
            self.notify(id, vec![0, bpm]);
        }
    }

    /// The power of the last whole turn, if that is all it measures: 0 W until the first one has
    /// ended, and the same again until no other has followed for a while.
    fn power_of_the_turn(&mut self, rider: &Rider) -> f64 {
        let Some((turns, at, _)) = self.by_the_turn else {
            return rider.power;
        };
        if rider.turns() != turns {
            self.by_the_turn = Some((rider.turns(), Instant::now(), rider.power));
        } else if at.elapsed() >= TURN_KEPT {
            self.by_the_turn = Some((turns, at, 0.0));
        }
        self.by_the_turn.map_or(0.0, |(_, _, power)| power)
    }

    fn tick_power_meter(&mut self, rider: &Rider) {
        let power = self.power_of_the_turn(rider);
        let power = self.measured(power * PEDAL_GAIN, 4);
        let balance = (99 + self.noise.jitter(2)) as u8;
        let (revolutions, time) = self.stuck_crank.unwrap_or_else(|| rider.crank());
        // Balance with left reference, crank data.
        let counts = !self.hushed.contains(&Capability::Cadence);
        let flags = if counts { 0x0023u16 } else { 0x0003 };
        let mut data = flags.to_le_bytes().to_vec();
        data.extend(power.to_le_bytes());
        data.push(balance);
        if counts {
            data.extend(revolutions.to_le_bytes());
            data.extend(time.to_le_bytes());
        }
        // The power is what such a measurement is about: without it there is none.
        if !self.hushed.contains(&Capability::Power) {
            if !self.is_stuck || self.last_said.is_empty() {
                self.last_said = data;
            }
            let mut said = self.last_said.clone();
            if self.garbled > 0 {
                self.garbled -= 1;
                said.truncate(3);
            }
            self.notify(
                base_id(svc::CYCLING_POWER, ch::CYCLING_POWER_MEASUREMENT),
                said,
            );
        }
        let temperature = 2150 + self.noise.jitter(5);
        self.notify(
            base_id(svc::ENVIRONMENTAL_SENSING, ch::TEMPERATURE),
            temperature.to_le_bytes().to_vec(),
        );
    }

    fn tick_heart_rate(&mut self, rider: &Rider) {
        let bpm = (90.0 + rider.power / 4.0).clamp(40.0, 200.0).round() as u8;
        let rr = (60.0 / f64::from(bpm) * 1024.0).round() as u16;
        // Contact supported and detected, one RR interval.
        let jitter = self.noise.jitter(1) as i8;
        let mut data = vec![0x16, bpm.saturating_add_signed(jitter)];
        data.extend(rr.to_le_bytes());
        self.notify(base_id(svc::HEART_RATE, ch::HEART_RATE_MEASUREMENT), data);
    }
}
