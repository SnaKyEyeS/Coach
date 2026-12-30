//! An in-memory transport with scripted peripherals: a trainer, a power meter
//! and a heart-rate strap ridden by one simulated rider. Deterministic for a
//! given seed (under tokio's paused time). Hooks let tests break things. On request
//! there are shifters as well.

mod own_gears;
mod peripheral;
mod rider;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::ftms::ResultCode;
use coach_core::gears::sim::RoadPlantConfig;
use coach_core::sample::Capability;
use coach_core::units::MetresPerSecond;
use tokio::sync::{mpsc, watch};
use tokio::task::JoinHandle;

use super::{
    CharacteristicId, Connection, DeviceId, Discovery, LinkState, Notifications, Scan, Service,
    Transport, TransportError, WriteKind, uuid16,
};
use crate::button::Button;
use crate::control::Load;
use crate::zwift::Model;
use peripheral::Peripheral;
use rider::Rider;

pub use own_gears::OwnGears;
pub use peripheral::Speedometer;
pub use rider::{Held, Written};

/// Name of the simulated trainer.
pub const TRAINER: &str = "SIM Trainer";
/// Name of the simulated power meter pedals.
pub const PEDALS: &str = "SIM Pedals";
/// Name of the simulated heart-rate strap.
pub const HEART_RATE: &str = "SIM HR Strap";

/// Name of the simulated Zwift Click.
pub const CLICK: &str = "SIM Click";
/// Name of the simulated right pod of a Zwift Click v2.
pub const CLICK_RIGHT: &str = "SIM Click right";
/// Name of the simulated left one.
pub const CLICK_LEFT: &str = "SIM Click left";

/// How the address of every simulated device begins, and that of no real one.
const PREFIX: &str = "SIM:";

/// Whether a device with this address is a simulated one.
#[must_use]
pub fn is_simulated(address: &str) -> bool {
    address.starts_with(PREFIX)
}

/// Address of the simulated trainer.
pub const TRAINER_ADDRESS: &str = "SIM:00:00:00:00:01";
/// Address of the simulated pedals.
pub const PEDALS_ADDRESS: &str = "SIM:00:00:00:00:02";
/// Address of the simulated strap.
pub const HEART_RATE_ADDRESS: &str = "SIM:00:00:00:00:03";

/// Delay between sensor notifications.
const PERIOD: Duration = Duration::from_secs(1);

struct World {
    rider: Rider,
    peripherals: Vec<Peripheral>,
}

impl World {
    fn peripheral(&mut self, id: &DeviceId) -> Option<&mut Peripheral> {
        self.peripherals.iter_mut().find(|p| p.id == *id)
    }

    fn named(&mut self, name: &str) -> Option<&mut Peripheral> {
        self.peripherals.iter_mut().find(|p| p.name == name)
    }
}

fn lock(world: &Mutex<World>) -> MutexGuard<'_, World> {
    world.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The simulated world. Clones share it.
#[derive(Clone)]
pub struct SimTransport {
    world: Arc<Mutex<World>>,
}

impl SimTransport {
    /// Builds the three devices. Must be called inside a tokio runtime for the
    /// sake of the rider's clock.
    #[must_use]
    pub fn new(seed: u64) -> Self {
        let world = World {
            rider: Rider::new(),
            peripherals: vec![
                Peripheral::trainer(TRAINER_ADDRESS, TRAINER, seed),
                Peripheral::power_meter(PEDALS_ADDRESS, PEDALS, seed.wrapping_add(1)),
                Peripheral::heart_rate(HEART_RATE_ADDRESS, HEART_RATE, seed.wrapping_add(2)),
            ],
        };
        Self {
            world: Arc::new(Mutex::new(world)),
        }
    }

    /// On a road the trainer behaves like one with a single gear and a flywheel, and the
    /// rider makes a constant power: the cadence tells the road and the virtual gear.
    #[must_use]
    pub fn with_one_gear(self) -> Self {
        lock(&self.world).rider.has_one_gear = true;
        self
    }

    /// Adds a Zwift Click and both pods of a v2.
    #[must_use]
    pub fn with_shifters(self) -> Self {
        let shifters = [
            ("SIM:00:00:00:00:04", CLICK, Model::Click),
            ("SIM:00:00:00:00:05", CLICK_RIGHT, Model::V2Right),
            ("SIM:00:00:00:00:06", CLICK_LEFT, Model::V2Left),
        ]
        .map(|(address, name, model)| Peripheral::shifter(address, name, 0, model));
        lock(&self.world).peripherals.extend(shifters);
        self
    }

    /// Gives the trainer the vendor service of a trainer that does the gears itself,
    /// behaving like this.
    #[must_use]
    pub fn with_own_gears(self, behaviour: OwnGears) -> Self {
        if let Some(trainer) = lock(&self.world).named(TRAINER) {
            trainer.offer_own_gears(own_gears::Vendor::new(behaviour));
        }
        self
    }

    /// Test hook: the real gear that the trainer with own gears believes, times 10 000.
    pub fn set_trainer_gear(&self, gear: u32) {
        self.with(TRAINER, |p| {
            if let Some(vendor) = &mut p.vendor {
                vendor.real_gear = gear;
            }
        });
    }

    /// Test hook: in a gear harder than its real one the trainer brakes so many times as
    /// much as the model says.
    pub fn set_harder_gear_gain(&self, gain: f64) {
        self.with(TRAINER, |p| {
            if let Some(vendor) = &mut p.vendor {
                vendor.harder_gain = gain;
            }
        });
    }

    fn with_vendor(&self, change: impl FnOnce(&mut own_gears::Vendor)) {
        self.with(TRAINER, |p| {
            if let Some(vendor) = &mut p.vendor {
                change(vendor);
            }
        });
    }

    /// Test hook: the trainer with own gears reckons with a gear so many times as hard as the
    /// one it is told, as one would that believes in another real gear.
    pub fn set_own_gear_factor(&self, factor: f64) {
        self.with_vendor(|vendor| vendor.factor = factor);
    }

    /// Test hook: the trainer with own gears brakes for a slope so many times as steep as the
    /// one it is told.
    pub fn set_own_slope_factor(&self, factor: f64) {
        self.with_vendor(|vendor| vendor.slope_factor = factor);
    }

    /// Test hook: the brake of the trainer with own gears follows with this time constant.
    pub fn set_own_gear_lag(&self, lag: Duration) {
        self.with_vendor(|vendor| vendor.lag = lag.as_secs_f64());
    }

    /// Test hook: the trainer with own gears sends this every second from now on, or no more.
    pub fn set_vendor_chatter(&self, payload: Option<&[u8]>) {
        self.with_vendor(|vendor| vendor.chatter = payload.map(<[u8]>::to_vec));
    }

    /// Test hook: the next `count` writes to the vendor service never arrive, and nobody is
    /// told.
    pub fn lose_vendor_writes(&self, count: u32) {
        self.with_vendor(|vendor| vendor.lost_writes = count);
    }

    /// Test hook: the trainer with own gears sends this as an event.
    pub fn send_vendor_event(&self, payload: &[u8]) {
        self.with(TRAINER, |p| p.send_vendor_event(payload.to_vec()));
    }

    /// Test hook: everything written to the vendor service so far.
    #[must_use]
    pub fn vendor_writes(&self) -> Vec<Vec<u8>> {
        lock(&self.world)
            .named(TRAINER)
            .and_then(|p| p.vendor.as_ref().map(|v| v.writes.clone()))
            .unwrap_or_default()
    }

    /// Test hook: the rider holds a button of a shifter, or lets it go.
    /// The left pod of a v2 passes on what is pressed on the right one.
    pub fn press(&self, name: &str, button: Button, is_held: bool) {
        self.with(name, |p| p.press(button, is_held));
        if name == CLICK_RIGHT {
            self.with(CLICK_LEFT, |p| p.hold(button, is_held));
        }
    }

    /// Test hook: Zwift has unlocked the left pod.
    pub fn unlock(&self, name: &str) {
        self.with(name, |p| p.is_unlocked = true);
    }

    /// Test hook: the right pod falls asleep although the left one is there.
    pub fn make_sleepy(&self, name: &str) {
        self.with(name, |p| p.is_sleepy = true);
    }

    fn with(&self, name: &str, change: impl FnOnce(&mut Peripheral)) {
        if let Some(peripheral) = lock(&self.world).named(name) {
            change(peripheral);
        }
    }

    /// Test hook: a device advertises another name, or a blank one. The hooks still know
    /// it by its own.
    pub fn advertise_as(&self, name: &str, advertised: &'static str) {
        self.with(name, |p| p.advertised_name = advertised);
    }

    /// Test hook: the link to a device drops.
    pub fn drop_link(&self, name: &str) {
        self.with(name, Peripheral::close);
    }

    /// Test hook: the next `count` connection attempts fail.
    pub fn fail_connects(&self, name: &str, count: u32) {
        self.with(name, |p| p.failing_connects = count);
    }

    /// Test hook: the trainer takes control away and says so.
    pub fn revoke_control(&self, name: &str) {
        self.with(name, Peripheral::revoke_control);
    }

    /// Test hook: another app takes control, and the trainer does not say so.
    pub fn take_control_silently(&self, name: &str) {
        self.with(name, Peripheral::take_control);
    }

    /// Test hook: control point writes are accepted but never answered.
    pub fn silence_control(&self, name: &str, silent: bool) {
        self.with(name, |p| p.silent_control = silent);
    }

    /// Test hook: the next command other than "request control" gets this
    /// result.
    pub fn answer_next(&self, name: &str, result: ResultCode) {
        self.with(name, |p| p.next_result = Some(result));
    }

    /// Test hook: every command with this op code gets this answer and has no
    /// effect. A trainer that answers "success" to a reset and keeps its load
    /// is one too.
    pub fn always_answer(&self, name: &str, op_code: u8, result: ResultCode) {
        self.with(name, |p| {
            p.fixed_answers.insert(op_code, result);
        });
    }

    /// Test hook: what the rider gives on a trainer with one gear while it simulates a road,
    /// in watts.
    pub fn set_effort(&self, watts: f64) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        world.rider.set_effort(watts);
    }

    /// Test hook: the trainer with one gear is this one, and what is said of the rider is so. He
    /// pushes with his power whatever it holds, also if that is nothing.
    pub fn set_plant(&self, config: RoadPlantConfig) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        world.rider.pushes_on = true;
        world.rider.set_plant(config);
    }

    /// Test hook: another sprocket on the bicycle itself, so many times as hard: the wheel turns
    /// as before, the legs do not.
    pub fn shift_the_bicycle(&self, ratio: f64) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        let mut config = world.rider.plant();
        config.development *= ratio;
        world.rider.set_plant(config);
    }

    /// Test hook: the legs turn at this cadence, or more slowly with the wheel, and hardly push:
    /// the meters say these few watts. Until [`set_cadence`](Self::set_cadence).
    pub fn pedal_softly(&self, rpm: f64, watts: f64) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        world.rider.pedal_softly(rpm, watts);
    }

    /// Test hook: the sensors count this cadence, whatever the legs do; none for the true one.
    pub fn miscount(&self, rpm: Option<f64>) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        world.rider.counted = rpm;
    }

    /// Test hook: the device does not tell this, or tells it again. The rest goes on. A power
    /// meter that does not tell the power tells nothing.
    pub fn hush(&self, name: &str, what: Capability, is_hushed: bool) {
        self.with(name, |p| {
            if is_hushed {
                p.hushed.insert(what);
            } else {
                p.hushed.remove(&what);
            }
        });
    }

    /// Test hook: how the trainer tells the speed of its wheel.
    pub fn set_speedometer(&self, name: &str, speedometer: Speedometer) {
        self.with(name, |p| p.speedometer = speedometer);
    }

    /// Test hook: the trainer holds nothing any more, whoever took that off.
    pub fn drop_load(&self) {
        let mut world = lock(&self.world);
        let now = tokio::time::Instant::now();
        world.rider.advance(now);
        world.rider.meets(None, now);
    }

    /// Test hook: everything that the trainer was given to hold so far.
    #[must_use]
    pub fn loads(&self) -> Vec<Held> {
        lock(&self.world).rider.loads.clone()
    }

    /// Test hook: the power of the legs and their cadence now.
    #[must_use]
    pub fn legs(&self) -> (f64, f64) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        (world.rider.power, world.rider.cadence)
    }

    /// Test hook: how fast the trainer's wheel turns now. It runs on while the legs rest.
    #[must_use]
    pub fn wheel_speed(&self) -> MetresPerSecond {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        MetresPerSecond(world.rider.wheel_speed() as f32)
    }

    /// Test hook: what the trainer makes the rider push against; `None` when it
    /// is free.
    #[must_use]
    pub fn load(&self) -> Option<Load> {
        lock(&self.world).rider.load
    }

    /// Test hook: the next `count` requests for control are refused.
    pub fn refuse_control(&self, name: &str, count: u32) {
        self.with(name, |p| p.refusals = count);
    }

    /// Test hook: the next `count` control point writes are accepted but never
    /// answered.
    pub fn ignore_writes(&self, name: &str, count: u32) {
        self.with(name, |p| p.ignored_writes = count);
    }

    /// Test hook: the next `count` control point writes fail.
    pub fn fail_writes(&self, name: &str, count: u32) {
        self.with(name, |p| p.failing_writes = count);
    }

    /// Test hook: answers to commands take this long.
    pub fn delay_responses(&self, name: &str, delay: Duration) {
        self.with(name, |p| p.response_delay = delay);
    }

    /// Test hook: subscribing to this characteristic fails, always.
    pub fn fail_subscription(&self, name: &str, characteristic: u16) {
        self.fail_subscriptions(name, characteristic, u32::MAX);
    }

    /// Test hook: the next `count` subscriptions to this characteristic fail.
    pub fn fail_subscriptions(&self, name: &str, characteristic: u16, count: u32) {
        self.with(name, |p| {
            p.failing_subscriptions
                .insert(uuid16(characteristic), count);
        });
    }

    /// Test hook: the device no longer counts the turns of the cranks: it reads no
    /// cadence, whatever the legs do, and its power goes on.
    pub fn stop_counting(&self, name: &str) {
        let mut world = lock(&self.world);
        let crank = world.rider.crank();
        if let Some(peripheral) = world.named(name) {
            peripheral.stuck_crank = Some(crank);
        }
    }

    /// Test hook: sensors stop (or resume) notifying, the link staying up.
    pub fn mute(&self, name: &str, muted: bool) {
        self.with(name, |p| p.muted = muted);
    }

    /// Test hook: a power meter repeats what it said last (or measures again), whatever the
    /// legs do.
    pub fn stick(&self, name: &str, is_stuck: bool) {
        self.with(name, |p| p.is_stuck = is_stuck);
    }

    /// Test hook: a power meter measures whole turns of the cranks, as pedals do: 0 W until the
    /// first one from rest has ended, and the last one again for 3 s after they stop.
    pub fn measure_whole_turns(&self, name: &str) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        let turns = world.rider.turns();
        if let Some(peripheral) = world.named(name) {
            peripheral.by_the_turn = Some((turns, tokio::time::Instant::now(), 0.0));
        }
    }

    /// Test hook: the next `count` messages of a power meter arrive cut short.
    pub fn garble(&self, name: &str, count: u32) {
        self.with(name, |p| p.garbled = count);
    }

    /// Test hook: every write that a trainer has had so far, lost ones too, with what the
    /// legs did at that moment.
    #[must_use]
    pub fn written(&self, name: &str) -> Vec<Written> {
        lock(&self.world)
            .named(name)
            .map(|p| p.written.clone())
            .unwrap_or_default()
    }

    /// Test hook: until it is [paired](Self::pair), the device takes connections and
    /// subscriptions, sends nothing, and drops the link after this long.
    pub fn require_pairing(&self, name: &str, patience: Duration) {
        self.with(name, |p| p.unpaired = Some(patience));
    }

    /// Test hook: the rider accepts the pairing.
    pub fn pair(&self, name: &str) {
        self.with(name, |p| p.unpaired = None);
    }

    /// Test hook: the trainer passes on the heart rate of a strap paired with it, or
    /// no longer.
    pub fn relay_heart_rate(&self, name: &str, bpm: Option<u8>) {
        self.with(name, |p| p.relayed = bpm);
    }

    /// Test hook: how often a central has connected so far.
    #[must_use]
    pub fn connections(&self, name: &str) -> u64 {
        lock(&self.world).named(name).map_or(0, |p| p.generation)
    }

    /// Test hook: the temperature can be read but not subscribed to.
    pub fn make_temperature_read_only(&self, name: &str) {
        self.with(name, Peripheral::make_temperature_read_only);
    }

    /// Test hook: the rider pedals at this cadence from now on; zero stops the
    /// legs, and with them the power.
    pub fn set_cadence(&self, rpm: f64) {
        let mut world = lock(&self.world);
        world.rider.advance(tokio::time::Instant::now());
        world.rider.set_cadence(rpm);
    }

    /// Test hook: connecting takes this long.
    pub fn delay_connects(&self, name: &str, delay: Duration) {
        self.with(name, |p| p.connect_delay = delay);
    }

    /// Test hook: every control point write received so far.
    #[must_use]
    pub fn control_writes(&self, name: &str) -> Vec<Vec<u8>> {
        lock(&self.world)
            .named(name)
            .map(|p| p.control_writes.clone())
            .unwrap_or_default()
    }

    /// Test hook: when the trainer was asked for control so far.
    #[must_use]
    pub fn asked_for_control(&self, name: &str) -> Vec<tokio::time::Instant> {
        lock(&self.world)
            .named(name)
            .map(|p| p.asked_at.clone())
            .unwrap_or_default()
    }

    /// Test hook: whether a central is connected.
    #[must_use]
    pub fn is_connected(&self, name: &str) -> bool {
        lock(&self.world)
            .named(name)
            .is_some_and(|p| p.is_connected())
    }
}

#[async_trait]
impl Transport for SimTransport {
    async fn scan(&self) -> Result<Scan, TransportError> {
        let (sender, receiver) = mpsc::unbounded_channel();
        let discoveries: Vec<Discovery> = lock(&self.world)
            .peripherals
            .iter()
            .map(Peripheral::discovery)
            .collect();
        tokio::spawn(async move {
            for discovery in discoveries {
                if sender.send(discovery).is_err() {
                    return;
                }
            }
            // A real scan lasts until the caller gives up.
            sender.closed().await;
        });
        Ok(receiver)
    }

    async fn connect(&self, id: &DeviceId) -> Result<Box<dyn Connection>, TransportError> {
        let delay = lock(&self.world)
            .peripheral(id)
            .map_or(Duration::ZERO, |p| p.connect_delay);
        tokio::time::sleep(delay).await;
        let (generation, link) = lock(&self.world)
            .peripheral(id)
            .ok_or_else(|| TransportError::DeviceNotFound(id.clone()))?
            .open()?;
        let world = Arc::clone(&self.world);
        let device = id.clone();
        let ticker = tokio::spawn(async move {
            let mut interval = tokio::time::interval(PERIOD);
            loop {
                interval.tick().await;
                let mut guard = lock(&world);
                let World { rider, peripherals } = &mut *guard;
                rider.advance(tokio::time::Instant::now());
                let has_left = peripherals
                    .iter()
                    .any(|p| p.name == CLICK_LEFT && p.is_connected());
                match peripherals.iter_mut().find(|p| p.id == device) {
                    Some(p) if p.generation == generation && p.is_connected() => {
                        p.has_company = has_left;
                        p.tick(rider);
                    }
                    _ => break,
                }
            }
        });
        Ok(Box::new(SimConnection {
            world: Arc::clone(&self.world),
            id: id.clone(),
            generation,
            link,
            ticker,
        }))
    }
}

struct SimConnection {
    world: Arc<Mutex<World>>,
    id: DeviceId,
    generation: u64,
    link: watch::Receiver<bool>,
    ticker: JoinHandle<()>,
}

impl SimConnection {
    /// Runs on the peripheral if this connection is still its current one.
    fn with<T>(
        &self,
        action: impl FnOnce(&mut Peripheral, &mut Rider) -> Result<T, TransportError>,
    ) -> Result<T, TransportError> {
        let mut guard = lock(&self.world);
        let World { rider, peripherals } = &mut *guard;
        let peripheral = peripherals
            .iter_mut()
            .find(|p| p.id == self.id && p.generation == self.generation && p.is_connected())
            .ok_or(TransportError::NotConnected)?;
        action(peripheral, rider)
    }
}

#[async_trait]
impl Connection for SimConnection {
    fn services(&self) -> Vec<Service> {
        lock(&self.world)
            .peripheral(&self.id)
            .map(|p| p.services.clone())
            .unwrap_or_default()
    }

    fn maker_data(&self, company: u16) -> Option<Vec<u8>> {
        let mut world = lock(&self.world);
        world.peripheral(&self.id)?.maker_data().remove(&company)
    }

    async fn read(&self, id: CharacteristicId) -> Result<Vec<u8>, TransportError> {
        self.with(|p, _| p.read(id))
    }

    async fn write(
        &self,
        id: CharacteristicId,
        data: &[u8],
        _kind: WriteKind,
    ) -> Result<(), TransportError> {
        let (indication, delay) = self.with(|p, rider| {
            let indication = p.write(id, data, rider)?;
            Ok((indication, p.response_delay))
        })?;
        if let Some(indication) = indication {
            let world = Arc::clone(&self.world);
            let device = self.id.clone();
            tokio::spawn(async move {
                tokio::time::sleep(delay).await;
                if let Some(p) = lock(&world).peripheral(&device) {
                    p.deliver(indication);
                }
            });
        }
        Ok(())
    }

    async fn subscribe(&self, id: CharacteristicId) -> Result<Notifications, TransportError> {
        self.with(|p, _| p.subscribe(id))
    }

    async fn disconnect(&self) -> Result<(), TransportError> {
        self.ticker.abort();
        // Already gone is fine.
        let _ = self.with(|p, _| {
            p.close();
            Ok(())
        });
        Ok(())
    }

    fn link(&self) -> LinkState {
        self.link.clone()
    }
}

impl Drop for SimConnection {
    fn drop(&mut self) {
        self.ticker.abort();
    }
}
