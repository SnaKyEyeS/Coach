//! The devices: those remembered, those around, and what they say now.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use coach_core::gatt::service as svc;
use coach_core::model::{Device, DeviceRole, LONGEST_DEVICE_NAME, Source};
use coach_core::sample::Capability;
use coach_core::units::Instant;
use coach_devices::hub::{DeviceState, HubError, LeaseState, Link, Timed, found};
use coach_devices::profile::is_usable;
use coach_devices::select::{SelectError, find, one_of_each_kind, scan_for};
use coach_devices::transport::Discovery;
use coach_devices::transport::sim::is_simulated;
use coach_devices::zwift;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::prepare;
use crate::reply::{Reply, Watch};
use crate::ride::{ReleaseOffer, release_offer};

/// How long a search listens.
const SEARCH: Duration = Duration::from_secs(30);
/// How often what the devices measure is shown.
const READINGS_PACE: Duration = Duration::from_secs(1);
/// How old a value may be to be shown.
const FRESH_MS: u64 = 4000;
/// How long to listen for devices named, and for whatever is around.
const FIND: Duration = Duration::from_secs(12);
const LOOK_AROUND: Duration = Duration::from_secs(8);

/// The devices.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct DevicesState {
    /// Those remembered, in the order they were first used.
    pub remembered: Arc<[DeviceCard]>,
    /// Those a search has found that are not remembered.
    pub nearby: Arc<[NearbyDevice]>,
    /// As `search_state`, with the reason in it.
    pub search: Search,
    /// Where the search stands.
    pub search_state: SearchState,
    /// That in a sentence; none while there is none.
    pub search_text: Option<String>,
    /// As `bar`.
    pub status: Arc<[StatusItem]>,
    /// The status bar: who sets the resistance, gives the power and the heart
    /// rate.
    pub bar: Arc<[StatusItem]>,
    /// To search, or to stop that.
    pub offers: Vec<Offer>,
    /// That the trainer's power counts because there is no power meter, whatever the
    /// rider prefers. None with a meter, or without a trainer.
    pub stand_in_text: Option<String>,
}

impl DevicesState {
    fn set_search(&mut self, search: Search) {
        self.search_text = match &search {
            Search::Idle => None,
            Search::Searching => Some("Searching…".to_owned()),
            Search::Failed(why) => Some(format!("Devices cannot be searched for. {why}")),
        };
        self.search_state = match &search {
            Search::Idle => SearchState::Idle,
            Search::Searching => SearchState::Searching,
            Search::Failed(_) => SearchState::Failed,
        };
        self.search = search;
        self.offers = vec![if self.search_state == SearchState::Searching {
            Offer::new(Action::StopSearch, "Stop searching", Command::StopSearch)
        } else {
            Offer::new(Action::Search, "Search again", Command::SearchDevices)
        }];
    }
}

/// Where a search for devices stands, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SearchState {
    /// None is going on.
    #[default]
    Idle,
    /// Looking.
    Searching,
    /// It could not be done.
    Failed,
}

/// Where a search for devices stands.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Search {
    /// None is going on.
    #[default]
    Idle,
    /// Looking.
    Searching,
    /// It could not be done. Why.
    Failed(String),
}

/// How a device is connected.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Connection {
    /// Connected, and what it is needed for arrives.
    Connected,
    /// Connected, but it says nothing.
    Silent,
    /// Not in reach yet; it is connected as soon as it is.
    Searching,
    /// It was connected and dropped out; it is connected again as soon as it is
    /// back.
    Lost,
}

impl Connection {
    /// It in words, for the page of the devices.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Connected => "connected",
            Self::Silent => "connected, no signal",
            Self::Searching => "not in reach yet",
            Self::Lost => "lost, connecting again",
        }
    }

    /// What is wrong with it, in a word or two; none if nothing is.
    fn trouble(self) -> Option<&'static str> {
        match self {
            Self::Connected => None,
            Self::Silent => Some("no signal"),
            Self::Searching => Some("not seen yet"),
            Self::Lost => Some("lost"),
        }
    }
}

/// What a role is called on the screen.
#[must_use]
pub fn role_label(role: DeviceRole) -> &'static str {
    match role {
        DeviceRole::Trainer => "Trainer",
        DeviceRole::PowerReference => "Power",
        DeviceRole::HeartRate => "Heart rate",
        DeviceRole::Cadence => "Cadence",
    }
}

fn capability_label(capability: Capability) -> &'static str {
    match capability {
        Capability::Power => "Power",
        Capability::Cadence => "Cadence",
        Capability::HeartRate => "Heart rate",
        Capability::Speed => "Speed",
        Capability::Temperature => "Temperature",
        Capability::TrainerControl => "Resistance",
        Capability::Buttons => "Shifting",
    }
}

/// The value that shows that a device works.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LiveValue {
    /// In watts.
    #[serde(rename = "power_w")]
    Power(i16),
    /// In beats per minute.
    #[serde(rename = "heart_rate")]
    HeartRate(u16),
    /// In revolutions per minute.
    #[serde(rename = "cadence_rpm")]
    Cadence(f32),
    /// In °C.
    #[serde(rename = "temperature_c")]
    Temperature(f32),
}

impl std::fmt::Display for LiveValue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Power(watts) => write!(f, "{watts} W"),
            Self::HeartRate(bpm) => write!(f, "{bpm} bpm"),
            Self::Cadence(rpm) => write!(f, "{rpm:.0} rpm"),
            Self::Temperature(celsius) => write!(f, "{celsius:.1} °C"),
        }
    }
}

/// What the devices measure now. Apart from what else there is to say about them,
/// because it changes every second.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct ReadingsState {
    /// One for each device that says something.
    pub devices: Vec<DeviceReading>,
}

impl ReadingsState {
    /// What a device measures.
    #[must_use]
    pub fn of(&self, address: &str) -> Option<LiveValue> {
        let reading = self.devices.iter().find(|r| r.address == address);
        reading.map(|reading| reading.value)
    }
}

/// What one device measures now.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceReading {
    /// The device's address.
    pub address: String,
    /// The value that shows that it works.
    pub value: LiveValue,
    /// That as text: "172 W".
    pub text: String,
    /// What it measures, in a word.
    pub kind: ReadingKind,
    /// The number, in the unit of the text.
    pub number: f32,
}

/// What a reading measures.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReadingKind {
    /// Power, in watts.
    Power,
    /// Heart rate, in beats a minute.
    HeartRate,
    /// Cadence, in revolutions a minute.
    Cadence,
    /// Temperature, in °C.
    Temperature,
}

/// What a device is used for, as one choice for the panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceUse {
    /// Its power is that of the ride, and its cadence as long as it gives one: a
    /// ride takes the cadence from the power reference by itself, and from the
    /// trainer when that is lost. A role of its own would take the second away.
    Power,
    /// It is the trainer that is controlled.
    Trainer,
    /// It gives the heart rate.
    HeartRate,
    /// It gives the cadence only.
    Cadence,
    /// It stays connected and has no part of its own.
    Nothing,
}

impl DeviceUse {
    /// Every use.
    pub const ALL: [Self; 5] = [
        Self::Power,
        Self::Trainer,
        Self::HeartRate,
        Self::Cadence,
        Self::Nothing,
    ];

    /// Its name on the screen.
    #[must_use]
    pub fn label(self) -> &'static str {
        match self {
            Self::Power => "Power reference and cadence",
            Self::Trainer => "Trainer",
            Self::HeartRate => "Heart rate",
            Self::Cadence => "Cadence",
            Self::Nothing => "Not used",
        }
    }

    /// The roles it stands for, as far as a device can fill them.
    fn roles(self, capabilities: &[Capability]) -> Vec<DeviceRole> {
        let roles: &[DeviceRole] = match self {
            Self::Power => &[DeviceRole::PowerReference],
            Self::Trainer => &[DeviceRole::Trainer],
            Self::HeartRate => &[DeviceRole::HeartRate],
            Self::Cadence => &[DeviceRole::Cadence],
            Self::Nothing => &[],
        };
        let can = |role: &&DeviceRole| capabilities.contains(&role.capability());
        roles.iter().filter(can).copied().collect()
    }

    fn of(roles: &[DeviceRole]) -> Self {
        let has = |role| roles.contains(&role);
        if has(DeviceRole::Trainer) {
            Self::Trainer
        } else if has(DeviceRole::PowerReference) {
            Self::Power
        } else if has(DeviceRole::HeartRate) {
            Self::HeartRate
        } else if has(DeviceRole::Cadence) {
            Self::Cadence
        } else {
            Self::Nothing
        }
    }

    /// Whether a device can be used so.
    fn is_possible(self, capabilities: &[Capability]) -> bool {
        match self {
            Self::Power => capabilities.contains(&Capability::Power),
            Self::Trainer => capabilities.contains(&Capability::TrainerControl),
            Self::HeartRate => capabilities.contains(&Capability::HeartRate),
            Self::Cadence => capabilities.contains(&Capability::Cadence),
            Self::Nothing => true,
        }
    }
}

/// A use of a device to choose.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct UseItem {
    /// What the command takes.
    pub used_as: DeviceUse,
    /// What is shown.
    pub label: String,
}

/// A device that is remembered.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DeviceCard {
    /// Its address, by which commands name it.
    pub address: String,
    /// What to call it.
    pub name: String,
    /// As `kind_text`.
    pub kind: String,
    /// What it is: "Trainer", "Power meter", "Heart-rate strap".
    pub kind_text: String,
    /// How it is connected.
    pub connection: Connection,
    /// That in words: "not in reach yet".
    pub connection_text: String,
    /// As `problem_text`.
    pub problem: Option<String>,
    /// Why it cannot be connected, once that was tried, or what may keep it silent.
    pub problem_text: Option<String>,
    /// What it is used for.
    pub used_as: DeviceUse,
    /// That in words: "Power reference and cadence".
    pub used_as_text: String,
    /// As `use_offers`.
    pub uses: Vec<UseItem>,
    /// What it could be used for, one of which holds. Only "Not used" until it has been
    /// connected once.
    pub use_offers: Vec<Offer>,
    /// As `capabilities_text`, one by one.
    pub capabilities: Vec<String>,
    /// What it measures and does: "Power, cadence". Empty until it has been connected
    /// once.
    pub capabilities_text: String,
    /// It is made up, for trying the app without devices.
    pub is_simulated: bool,
    /// What it is and how it is connected, in a line: "Trainer · connected".
    pub about_text: String,
    /// What it could be used for. Only [`DeviceUse::Nothing`] until it has been
    /// connected once.
    pub possible_uses: Vec<DeviceUse>,
    /// Charge of its battery in percent, now or when last heard; none from a
    /// device that does not say, such as a trainer on the mains.
    pub battery_percent: Option<u8>,
    /// Said when that is getting low, and only then: "Battery low, 15 %".
    pub battery_low_text: Option<String>,
    /// It is lent to a ride and cannot be forgotten now.
    pub is_in_use: bool,
    /// Taking the load off it, if it is a trainer that can be released now.
    pub release: Option<ReleaseOffer>,
    /// To release it, give it another name, or forget it.
    pub offers: Vec<Offer>,
}

/// A device that was found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct NearbyDevice {
    /// Its address, by which commands name it.
    pub address: String,
    /// Its name.
    pub name: String,
    /// As `kind_text`.
    pub kind: String,
    /// What it seems to be, from what it says about itself.
    pub kind_text: String,
    /// How strong it is heard, in dBm.
    pub signal_dbm: Option<i16>,
    /// It is made up, for trying the app without devices.
    pub is_simulated: bool,
    /// What it is and how it is heard, in a line: "Power meter · signal -62 dBm".
    pub about_text: String,
    /// To use it.
    pub offers: Vec<Offer>,
}

/// One entry of the status bar.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct StatusItem {
    /// What for.
    pub role: DeviceRole,
    /// That in words: "Heart rate".
    pub role_text: String,
    /// The whole entry in words: "Heart rate · Polar H10, not seen yet".
    pub text: String,
    /// The device that fills the role; none if there is none.
    pub device: Option<String>,
    /// How that is connected.
    pub connection: Option<Connection>,
    /// That in words.
    pub connection_text: Option<String>,
}

/// Which device fills each role: the one chosen for it, else the one a ride would
/// take by itself.
pub(crate) fn holder(states: &[DeviceState], role: DeviceRole) -> Option<&DeviceState> {
    let can = |state: &&DeviceState| state.can(role.capability());
    let is_trainer = |state: &&DeviceState| state.can(Capability::TrainerControl);
    states
        .iter()
        .filter(can)
        .find(|state| state.known.roles.contains(&role))
        .or_else(|| match role {
            DeviceRole::Trainer => states.iter().find(can),
            // A trainer only relays a strap, and is the last to ask for power.
            _ => states
                .iter()
                .filter(can)
                .find(|state| !is_trainer(state))
                .or_else(|| match role {
                    DeviceRole::PowerReference | DeviceRole::Cadence => states.iter().find(can),
                    _ => None,
                }),
        })
}

pub(crate) fn connection(state: &DeviceState) -> Connection {
    match state.link {
        Link::Connected if state.missing().is_none() => Connection::Connected,
        Link::Connected | Link::Mute => Connection::Silent,
        Link::Lost => Connection::Lost,
        Link::Connecting | Link::Off => Connection::Searching,
    }
}

/// What to say of a device that connects and does not give what it is there for; none
/// if that is not the trouble. The causes cannot be told apart from here.
pub(crate) fn silence(state: &DeviceState) -> Option<String> {
    if connection(state) != Connection::Silent {
        return None;
    }
    let (what, cure) = match state.missing() {
        Some(Capability::HeartRate) => ("no heart rate", "Wet the strap; accept"),
        Some(Capability::Power | Capability::Cadence) => ("no power", "Turn the cranks; accept"),
        _ => ("nothing arrives", "Accept"),
    };
    Some(format!(
        "Connected, but {what}. {cure} any pairing request."
    ))
}

pub(crate) fn display_name(state: &DeviceState) -> String {
    let known = &state.known;
    known.label.clone().unwrap_or_else(|| known.name.clone())
}

fn kind(capabilities: &[Capability]) -> &'static str {
    let can = |capability| capabilities.contains(&capability);
    if can(Capability::TrainerControl) {
        "Trainer"
    } else if can(Capability::Power) {
        "Power meter"
    } else if can(Capability::HeartRate) {
        "Heart-rate strap"
    } else if can(Capability::Cadence) {
        "Cadence sensor"
    } else if can(Capability::Temperature) {
        "Temperature sensor"
    } else if can(Capability::Buttons) {
        "Shifter"
    } else {
        "Device"
    }
}

fn advertised_kind(discovery: &Discovery) -> &'static str {
    if zwift::model(discovery).is_some() {
        return "Shifter";
    }
    [
        (svc::FITNESS_MACHINE, "Trainer"),
        (svc::CYCLING_POWER, "Power meter"),
        (svc::HEART_RATE, "Heart-rate strap"),
        (svc::ENVIRONMENTAL_SENSING, "Temperature sensor"),
    ]
    .into_iter()
    .find(|(service, _)| discovery.advertises(*service))
    .map_or("Sensor", |(_, kind)| kind)
}

fn live(state: &DeviceState, now: Instant) -> Option<LiveValue> {
    fn fresh<T: Copy>(value: Option<Timed<T>>, now: Instant) -> Option<T> {
        value
            .filter(|value| now.millis_since(value.at) <= FRESH_MS)
            .map(|value| value.value)
    }
    let readings = &state.readings;
    let power = || fresh(readings.power, now).map(|watts| LiveValue::Power(watts.0));
    let heart_rate = || fresh(readings.heart_rate, now).map(|bpm| LiveValue::HeartRate(bpm.0));
    let cadence = || fresh(readings.cadence, now).map(|rpm| LiveValue::Cadence(rpm.0));
    let temperature = || fresh(readings.temperature, now).map(|c| LiveValue::Temperature(c.0));
    let first = match DeviceUse::of(&state.known.roles) {
        DeviceUse::HeartRate => heart_rate(),
        DeviceUse::Cadence => cadence(),
        _ => None,
    };
    first
        .or_else(power)
        .or_else(heart_rate)
        .or_else(cadence)
        .or_else(temperature)
}

/// What can be done with a device that is remembered, beside using it.
fn offers(core: &Core, state: &DeviceState) -> Vec<Offer> {
    let address = &state.known.address;
    let release = release_offer(core, state).map(|release| Offer {
        about_text: Some(release.text),
        is_advised: release.is_advised,
        ..Offer::new(
            Action::Release,
            release.label,
            Command::ReleaseTrainer {
                address: address.clone(),
            },
        )
    });
    let is_in_use = state.lease != LeaseState::Free;
    let forget = Offer::new(
        Action::Forget,
        "Forget",
        Command::ForgetDevice {
            address: address.clone(),
        },
    );
    let mut offers: Vec<Offer> = release.into_iter().collect();
    offers.push(Offer::to_ask(Action::Rename, "Rename"));
    offers.push(forget.unless(is_in_use.then_some("In use by the ride.")));
    offers
}

/// The line about a device: what it is, how it is connected, whether it is made up, how
/// strong it is heard.
fn about(kind: &str, link: Option<String>, is_simulated: bool, signal: Option<i16>) -> String {
    let parts = [
        Some(kind.to_owned()),
        link,
        is_simulated.then(|| "simulated".to_owned()),
        signal.map(|dbm| format!("signal {dbm} dBm")),
    ];
    parts.into_iter().flatten().collect::<Vec<_>>().join(" · ")
}

/// What to say of a pod that Zwift has locked, as it tells itself. Coach does nothing
/// about the lock.
fn lock_text(state: &DeviceState) -> Option<String> {
    state
        .is_locked
        .then(|| "Locked by Zwift: connect this pod once in the Zwift app.".to_owned())
}

fn card(core: &Core, state: &DeviceState) -> DeviceCard {
    let known = &state.known;
    // Shifters have no use to choose: whichever is there shifts.
    let is_shifter = state.can(Capability::Buttons);
    let possible = |using: &DeviceUse| !is_shifter && using.is_possible(&known.capabilities);
    let used_as = DeviceUse::of(&known.roles);
    let capabilities: Vec<String> = known
        .capabilities
        .iter()
        .map(|capability| capability_label(*capability).to_owned())
        .collect();
    let problem = silence(state)
        .or_else(|| lock_text(state))
        .or_else(|| state.error.as_ref().map(ToString::to_string));
    DeviceCard {
        address: known.address.clone(),
        name: display_name(state),
        kind: kind(&known.capabilities).to_owned(),
        kind_text: kind(&known.capabilities).to_owned(),
        connection: connection(state),
        connection_text: connection(state).label().to_owned(),
        problem_text: problem.clone(),
        problem,
        used_as,
        used_as_text: if is_shifter {
            "Shifts gears".to_owned()
        } else {
            used_as.label().to_owned()
        },
        use_offers: DeviceUse::ALL
            .into_iter()
            .filter(possible)
            .map(|using| {
                let command = Command::UseDevice {
                    address: known.address.clone(),
                    used_as: using,
                };
                Offer {
                    is_chosen: using == used_as,
                    ..Offer::new(Action::UseAs, using.label(), command)
                }
            })
            .collect(),
        uses: DeviceUse::ALL
            .into_iter()
            .filter(possible)
            .map(|used_as| UseItem {
                used_as,
                label: used_as.label().to_owned(),
            })
            .collect(),
        capabilities_text: sentence_of(&capabilities),
        capabilities,
        is_simulated: is_simulated(&known.address),
        about_text: about(
            kind(&known.capabilities),
            Some(connection(state).label().to_owned()),
            is_simulated(&known.address),
            None,
        ),
        possible_uses: DeviceUse::ALL.into_iter().filter(possible).collect(),
        battery_percent: known.battery_percent,
        battery_low_text: battery_low_text(known.battery_percent),
        is_in_use: state.lease != LeaseState::Free,
        release: release_offer(core, state),
        offers: offers(core, state),
    }
}

/// From this charge on a battery is said to be low, in percent. Early enough to charge it or
/// to buy a new cell before it matters: a fifth of a power meter that lasts some fifty hours
/// is ten hours, a week or two of riding; and a coin cell does not fall evenly, but quickly
/// at its end. Late enough not to be there all the time.
const LOW_BATTERY_PERCENT: u8 = 20;

/// What to say of a battery that is getting low; nothing of another, nor of a device that
/// does not say how its battery is.
pub(crate) fn battery_low_text(percent: Option<u8>) -> Option<String> {
    let percent = percent.filter(|percent| *percent <= LOW_BATTERY_PERCENT)?;
    Some(format!("Battery low, {percent} %"))
}

/// Words in a row: "Power, cadence". Empty without any.
fn sentence_of(words: &[String]) -> String {
    let mut text = words.join(", ").to_lowercase();
    if let Some(first) = text.get_mut(..1) {
        first.make_ascii_uppercase();
    }
    text
}

/// That the trainer's power counts for want of a meter: said where the rider's choice
/// of the pedals is shown, which stays as it is.
pub(crate) fn stand_in(states: &[DeviceState]) -> Option<String> {
    let trainer =
        holder(states, DeviceRole::Trainer).filter(|trainer| trainer.can(Capability::Power))?;
    holder(states, DeviceRole::PowerReference)
        .is_none_or(|meter| meter.source == trainer.source)
        .then(|| "No power meter: the trainer's power counts for now.".to_owned())
}

/// Takes a look at the hub for something that is shown of it, and has it published
/// before the next look is taken. What is shown is made by several: the watcher of the hub,
/// the commands, a search. Without this, one that looked earlier could publish later, and
/// what is shown would go back in time.
///
/// `showing` is the first lock: whoever holds `prepared`, `home_seen`, the store or a
/// state's area does not come here, and `show` does not come here again. A state that
/// takes its look inside the write of its own area (the interrupted rides) needs none
/// of this.
pub(crate) fn from_hub<T>(core: &Core, show: impl FnOnce(&[DeviceState]) -> T) -> T {
    let _one_at_a_time = lock(&core.showing);
    let states = Arc::clone(&core.hub.states().borrow());
    #[cfg(test)]
    {
        let held = lock(&core.after_look).take();
        if let Some(held) = held {
            held();
        }
    }
    show(&states)
}

/// Shows the devices, and all that says something of them, as they are now. A command
/// does this before it is answered: its effect is seen then, not a moment later.
fn show(core: &Core) {
    from_hub(core, |states| show_area(core, states));
    prepare::show(core);
    crate::launch::show_devices(core);
    crate::home::devices_changed(core);
}

fn show_area(core: &Core, states: &[DeviceState]) {
    let remembered: Arc<[DeviceCard]> = states.iter().map(|s| card(core, s)).collect();
    let status = [
        DeviceRole::Trainer,
        DeviceRole::PowerReference,
        DeviceRole::HeartRate,
    ]
    .into_iter()
    .map(|role| {
        let device = holder(states, role);
        let text = match device {
            None => format!("{} · not set", role_label(role)),
            Some(device) => {
                let trouble = connection(device).trouble();
                let trouble = trouble.map(|what| format!(", {what}")).unwrap_or_default();
                format!("{} · {}{trouble}", role_label(role), display_name(device))
            }
        };
        StatusItem {
            role,
            text,
            role_text: role_label(role).to_owned(),
            device: device.map(display_name),
            connection: device.map(connection),
            connection_text: device.map(|state| connection(state).label().to_owned()),
        }
    })
    .collect::<Arc<[_]>>();
    core.states.devices.change(|shown| {
        shown.nearby = shown
            .nearby
            .iter()
            .filter(|near| remembered.iter().all(|card| card.address != near.address))
            .cloned()
            .collect();
        shown.remembered = remembered;
        shown.bar = Arc::clone(&status);
        shown.stand_in_text = stand_in(states);
        shown.status = status;
        if shown.offers.is_empty() {
            shown.set_search(shown.search.clone());
        }
    });
}

fn show_readings(core: &Core, states: &[DeviceState]) {
    let now = core.hub.clock().now();
    let devices = states.iter().filter_map(|state| {
        let value = live(state, now)?;
        let (kind, number) = match value {
            LiveValue::Power(watts) => (ReadingKind::Power, f32::from(watts)),
            LiveValue::HeartRate(bpm) => (ReadingKind::HeartRate, f32::from(bpm)),
            LiveValue::Cadence(rpm) => (ReadingKind::Cadence, rpm),
            LiveValue::Temperature(celsius) => (ReadingKind::Temperature, celsius),
        };
        Some(DeviceReading {
            kind,
            number,
            address: state.known.address.clone(),
            value,
            text: value.to_string(),
        })
    });
    core.states.readings.publish(ReadingsState {
        devices: devices.collect(),
    });
}

/// The home page says whether a trainer is being looked for.
fn search_changed(app: &App) {
    let seen = |core: &Arc<Core>| {
        crate::home::devices_changed(core);
        Ok(())
    };
    app.submit(seen).forget();
}

/// Gives a device its natural role when it is seen to be up to it for the first
/// time, unless another has it.
fn take_natural_role(core: &Core, states: &[DeviceState], state: &DeviceState) {
    let can = |capability| state.can(capability);
    let natural: &[DeviceRole] = if can(Capability::TrainerControl) {
        &[DeviceRole::Trainer]
    } else if can(Capability::Power) {
        &[DeviceRole::PowerReference]
    } else if can(Capability::HeartRate) {
        &[DeviceRole::HeartRate]
    } else {
        &[DeviceRole::Cadence]
    };
    for &role in natural {
        let is_free = states
            .iter()
            .all(|other| !other.known.roles.contains(&role));
        if is_free && can(role.capability()) {
            // It is there and can do it: nothing to go wrong.
            let _ = core.hub.assign(role, Some(state.source));
        }
    }
}

/// Whether a device is worth writing down again. When it was last seen changes all
/// the time: that is noted when something else is, and when the link does.
fn has_changed(old: &Device, new: &Device) -> bool {
    let without_time = |device: &Device| Device {
        last_seen: None,
        ..device.clone()
    };
    without_time(old) != without_time(new)
}

/// Hands the remembered devices to the hub and follows what becomes of them.
pub(crate) fn start(app: &App) -> Result<()> {
    let core = app.core();
    let known = core.store.read(|reader| reader.all::<Device>())?;
    for device in &known {
        core.hub.remember(device.data.clone());
    }
    show(core);
    let mut kept: BTreeMap<String, (Device, Link)> = known
        .into_iter()
        .map(|record| (record.data.address.clone(), (record.data, Link::Connecting)))
        .collect();
    let mut changes = core.hub.states();
    let core = Arc::downgrade(core);
    tokio::spawn(async move {
        let mut readings_due = tokio::time::Instant::now();
        loop {
            {
                let Some(core) = core.upgrade() else { break };
                let states = Arc::clone(&changes.borrow_and_update());
                for state in states.iter() {
                    let old = kept.get(&state.known.address);
                    let is_first_time = !state.known.capabilities.is_empty()
                        && old.is_none_or(|(device, _)| device.capabilities.is_empty());
                    if is_first_time {
                        take_natural_role(&core, &states, state);
                    }
                    let is_news = old.is_none_or(|(device, link)| {
                        has_changed(device, &state.known) || *link != state.link
                    });
                    if is_news {
                        let address = state.known.address.clone();
                        kept.insert(address.clone(), (state.known.clone(), state.link));
                        App::of(&core)
                            .submit(move |core| keep(core, &address))
                            .forget();
                    }
                }
                kept.retain(|address, _| states.iter().any(|s| s.known.address == *address));
                show(&core);
                let now = tokio::time::Instant::now();
                if now >= readings_due {
                    show_readings(&core, &states);
                    readings_due = now + READINGS_PACE;
                }
            }
            if changes.changed().await.is_err() {
                break;
            }
        }
    });
    Ok(())
}

/// Writes down what a device has told of itself, unless it was forgotten meanwhile. As it
/// is by now, not as it was when this was asked for: a command may have written since.
fn keep(core: &Core, address: &str) -> Result<()> {
    match state_of(core, address) {
        Ok(state) => write_down(core, vec![state.known]),
        Err(_) => Ok(()),
    }
}

/// Writes devices down, all or none. One that is there like this already stays as it is.
///
/// A command that changes what is remembered does this before it changes the hub and
/// before it answers: what the rider was told is kept, whatever becomes of the app, and
/// where it cannot be kept, he is told that and nothing has changed.
fn write_down(core: &Core, devices: Vec<Device>) -> Result<()> {
    core.store.write(|writer| {
        let known = writer.all::<Device>()?;
        for device in devices {
            let old = known.iter().find(|old| old.data.address == device.address);
            match old {
                Some(old) if old.data == device => {}
                Some(old) => {
                    writer.update(old.id, device, None)?;
                }
                None => {
                    writer.insert(Source::User, device)?;
                }
            }
        }
        Ok(())
    })?;
    Ok(())
}

/// Which devices to look for, for [`App::find_devices`].
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    /// Parts of names, or addresses; none for one of each kind of whatever is
    /// around.
    pub selectors: Vec<String>,
    /// Whether a trainer has to be among them.
    pub needs_trainer: bool,
    /// How long to go on searching.
    pub patience: Duration,
}

impl App {
    /// What the devices measure now, once a second.
    #[must_use]
    pub fn readings(&self) -> Watch<ReadingsState> {
        self.core().states.readings.watch()
    }

    /// The devices.
    #[must_use]
    pub fn devices(&self) -> Watch<DevicesState> {
        self.core().states.devices.watch()
    }

    /// Looks around for devices, for half a minute. Those remembered are connected
    /// by themselves and need no search.
    pub fn search_devices(&self) {
        self.stop_search();
        self.core().hub.try_now();
        let core = Arc::downgrade(self.core());
        let Some(this) = core.upgrade() else { return };
        this.states.devices.change(|state| {
            state.set_search(Search::Searching);
            state.nearby = Arc::default();
        });
        search_changed(self);
        let task = this.handle().spawn(async move {
            let end = match search(&core).await {
                Ok(()) => Search::Idle,
                Err(error) => Search::Failed(error.to_string()),
            };
            if let Some(core) = core.upgrade() {
                core.states.devices.change(|state| state.set_search(end));
                search_changed(&App::of(&core));
            }
        });
        *lock(&this.search) = Some(task.abort_handle());
    }

    /// Ends a search. What it has found stays.
    pub fn stop_search(&self) {
        let core = self.core();
        if let Some(search) = lock(&core.search).take() {
            search.abort();
        }
        core.states.devices.change(|state| {
            if state.search == Search::Searching {
                state.set_search(Search::Idle);
            }
        });
        search_changed(self);
    }

    /// Uses a device that was found: it is connected and remembered.
    pub fn remember_device(&self, address: impl Into<String>) -> Reply<()> {
        let address = address.into();
        self.submit(move |core| {
            let shown = core.states.devices.latest();
            let device = shown
                .nearby
                .iter()
                .find(|device| device.address == address)
                .ok_or(AppError::UnknownDevice)?;
            let device = Device {
                address: device.address.clone(),
                name: device.name.clone(),
                label: None,
                capabilities: Vec::new(),
                roles: Vec::new(),
                last_seen: None,
                battery_percent: None,
            };
            write_down(core, vec![device.clone()])?;
            core.hub.remember(device);
            show(core);
            Ok(())
        })
    }

    /// Says what a device is used for. Whoever had the same use loses it.
    pub fn use_device(&self, address: impl Into<String>, used_as: DeviceUse) -> Reply<()> {
        let address = address.into();
        self.submit(move |core| {
            let state = state_of(core, &address)?;
            if !used_as.is_possible(&state.known.capabilities) {
                return Err(HubError::Incapable.into());
            }
            let roles = used_as.roles(&state.known.capabilities);
            let changed = core.hub.known().into_iter().filter_map(|mut device| {
                if device.address == address {
                    device.roles.clone_from(&roles);
                    return Some(device);
                }
                let had = device.roles.len();
                device.roles.retain(|role| !roles.contains(role));
                (device.roles.len() < had).then_some(device)
            });
            write_down(core, changed.collect())?;
            for role in &state.known.roles {
                core.hub.assign(*role, None)?;
            }
            for role in roles {
                core.hub.assign(role, Some(state.source))?;
            }
            show(core);
            Ok(())
        })
    }

    /// Gives a device a name of the rider's own. None, or one with nothing in it, takes that
    /// away: the device's own shows again.
    pub fn name_device(&self, address: impl Into<String>, name: Option<String>) -> Reply<()> {
        let address = address.into();
        self.submit(move |core| {
            let state = state_of(core, &address)?;
            let name = name.map(|name| name.trim().to_owned());
            let name = name.filter(|name| !name.is_empty());
            let length = name.as_ref().map_or(0, |name| name.chars().count());
            if length > LONGEST_DEVICE_NAME {
                return Err(AppError::Invalid(format!(
                    "A name has at most {LONGEST_DEVICE_NAME} characters, not {length}."
                )));
            }
            let device = Device {
                label: name,
                ..state.known
            };
            write_down(core, vec![device.clone()])?;
            core.hub.remember(device);
            show(core);
            Ok(())
        })
    }

    /// Forgets a device: it is disconnected and no longer looked for. Refused
    /// while a ride uses it.
    pub fn forget_device(&self, address: impl Into<String>) -> Reply<()> {
        let address = address.into();
        self.submit(move |core| {
            let state = state_of(core, &address)?;
            if state.lease != LeaseState::Free {
                return Err(HubError::InUse.into());
            }
            core.store.write(|writer| {
                let known = writer.all::<Device>()?;
                let known = known.iter().find(|known| known.data.address == address);
                known.map_or(Ok(()), |known| writer.delete::<Device>(known.id))
            })?;
            if let Err(refusal) = core.hub.forget(state.source) {
                // It was lent in between: it stays.
                write_down(core, vec![state.known])?;
                return Err(refusal.into());
            }
            show(core);
            Ok(())
        })
    }

    /// Searches until everything wanted is there, for development tools: the app
    /// itself shows what is around and lets the rider choose. `progress` is told
    /// what is still missing after each round.
    ///
    /// # Errors
    /// What is missing at the end, or why two that fit cannot be told apart.
    pub async fn find_devices(
        &self,
        wanted: &Wanted,
        mut progress: impl FnMut(&str),
    ) -> std::result::Result<Vec<Discovery>, String> {
        let deadline = tokio::time::Instant::now() + wanted.patience;
        loop {
            let scan = self.core().hub.scan().await.map_err(|e| e.to_string())?;
            let missing = if wanted.selectors.is_empty() {
                let around = scan_for(scan, LOOK_AROUND, |_| None).await;
                let chosen = one_of_each_kind(around).map_err(|error| match error {
                    SelectError::SeveralOfAKind { .. } => {
                        format!("{error}. Name your devices with --device")
                    }
                    error => error.to_string(),
                })?;
                let has_trainer = chosen.iter().any(|d| d.advertises(svc::FITNESS_MACHINE));
                if has_trainer || (!wanted.needs_trainer && !chosen.is_empty()) {
                    return Ok(chosen);
                }
                let what = if wanted.needs_trainer {
                    "trainer"
                } else {
                    "sensor"
                };
                format!("no {what} found")
            } else {
                match find(scan, &wanted.selectors, FIND).await {
                    Ok(mut found) => {
                        // Two names may mean the same device.
                        found.sort_by(|a, b| a.id.cmp(&b.id));
                        found.dedup_by(|a, b| a.id == b.id);
                        return Ok(found);
                    }
                    Err(SelectError::NotFound(name)) => format!("\"{name}\" not found"),
                    Err(error) => return Err(error.to_string()),
                }
            };
            if tokio::time::Instant::now() >= deadline {
                return Err(format!(
                    "{missing} (is it awake, and not connected to a phone, a head unit or \
                     another app?)"
                ));
            }
            progress(&missing);
        }
    }
}

pub(crate) fn state_of(core: &Core, address: &str) -> Result<DeviceState> {
    let states = core.hub.states();
    let state = states
        .borrow()
        .iter()
        .find(|state| state.known.address == address)
        .cloned();
    state.ok_or(AppError::UnknownDevice)
}

async fn search(core: &std::sync::Weak<Core>) -> Result<()> {
    let scan = match core.upgrade() {
        Some(core) => core.hub.scan().await,
        None => return Ok(()),
    };
    let mut scan = scan.map_err(AppError::Search)?;
    let end = tokio::time::Instant::now() + SEARCH;
    while let Ok(Some(discovery)) = tokio::time::timeout_at(end, scan.recv()).await {
        let Some(core) = core.upgrade() else { break };
        // Those the system only remembers are not around, and what cannot be used
        // (the second of a pair of pedals) would only confuse.
        if discovery.rssi.is_none() || !is_usable(&discovery) {
            continue;
        }
        let device = NearbyDevice {
            name: found(&discovery).name,
            kind: advertised_kind(&discovery).to_owned(),
            kind_text: advertised_kind(&discovery).to_owned(),
            offers: vec![Offer::new(
                Action::Remember,
                "Use it",
                Command::RememberDevice {
                    address: discovery.id.0.clone(),
                },
            )],
            signal_dbm: discovery.rssi,
            is_simulated: is_simulated(&discovery.id.0),
            about_text: about(
                advertised_kind(&discovery),
                None,
                is_simulated(&discovery.id.0),
                discovery.rssi,
            ),
            address: discovery.id.0,
        };
        // One that is remembered by now is not among those found.
        from_hub(&core, |states| {
            let address = &device.address;
            if states.iter().any(|state| state.known.address == *address) {
                return;
            }
            core.states.devices.change(|state| {
                let mut nearby = state.nearby.to_vec();
                match nearby
                    .iter_mut()
                    .find(|near| near.address == device.address)
                {
                    Some(near) => *near = device,
                    None => nearby.push(device),
                }
                state.nearby = nearby.into();
            });
        });
    }
    Ok(())
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use std::sync::Mutex;

    use coach_devices::hub::ControlLease;
    use coach_devices::transport::sim::{
        HEART_RATE, HEART_RATE_ADDRESS, PEDALS, SimTransport, TRAINER, TRAINER_ADDRESS,
    };
    use coach_store::DataDir;
    use tempfile::TempDir;

    use super::*;
    use crate::app::{DeviceSource, Options};

    /// An app on simulated devices, with all three of them found.
    async fn app_with_devices_around() -> (App, TempDir) {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let app = App::attach(Options::new(data, DeviceSource::Simulated { seed: 1 })).unwrap();
        app.search_devices();
        let mut devices = app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        assert!(found.is_some());
        app.stop_search();
        (app, root)
    }

    /// The same with all three used, connected and written down.
    async fn app_with_devices() -> (App, TempDir) {
        let (app, root) = app_with_devices_around().await;
        for near in app.devices().latest().nearby.iter() {
            app.remember_device(&*near.address).await.unwrap();
        }
        let mut devices = app.devices();
        let connected = devices
            .until(|state| {
                state.remembered.len() == 3
                    && state
                        .remembered
                        .iter()
                        .all(|card| card.used_as != DeviceUse::Nothing)
            })
            .await;
        assert!(connected.is_some());
        tokio::time::sleep(Duration::from_secs(5)).await;
        assert_eq!(stored(&app).await.unwrap().len(), 3);
        (app, root)
    }

    fn address_of(app: &App, name: &str) -> String {
        let state = app.devices().latest();
        let card = state.remembered.iter().find(|card| card.name == name);
        card.unwrap().address.clone()
    }

    /// What the store has once every command given before is answered, and nothing later.
    ///
    /// The commands are carried out in the order in which they were given. Given right after
    /// another command, without waiting for that one, this one comes before whatever that
    /// one sets off elsewhere: it sees what the store would keep if the app ended with the
    /// other's answer, as closing does with its last command.
    fn stored(app: &App) -> Reply<Vec<Device>> {
        app.submit(|core| {
            let known = core.store.read(|reader| reader.all::<Device>())?;
            Ok(known.into_iter().map(|record| record.data).collect())
        })
    }

    /// What is shown of the hub never goes back in time: the first publisher is held
    /// right after its look, the devices change, and a second one comes.
    #[tokio::test]
    async fn an_older_look_at_the_hub_is_never_published_over_a_newer_one() {
        type Publisher = fn(&Core);
        type Shown = fn(&App) -> serde_json::Value;
        let publishers: [(&str, Publisher, Shown); 3] = [
            ("devices", show, |app| {
                serde_json::to_value(app.devices().latest()).unwrap()
            }),
            ("preparation", prepare::show, |app| {
                serde_json::to_value(app.preparation().latest()).unwrap()
            }),
            ("home", crate::home::refresh, |app| {
                serde_json::to_value(app.home().latest()).unwrap()
            }),
        ];
        for (name, publish, shown) in publishers {
            let (app, _root) = app_with_devices().await;
            app.launched()
                .until(|launch| launch.is_ready)
                .await
                .unwrap();
            // The commands queued are done. From here on the test does not wait, so the
            // watcher of the hub, on this same thread, does not come in between.
            app.submit(|_| Ok(())).await.unwrap();
            let core = Arc::clone(app.core());
            publish(&core);
            let before = shown(&app);

            let (looked, has_looked) = std::sync::mpsc::channel();
            let (go_on, gone_on) = std::sync::mpsc::channel::<()>();
            *lock(&core.after_look) = Some(Box::new(move || {
                looked.send(()).unwrap();
                gone_on.recv().unwrap();
            }));
            let first = {
                let core = Arc::clone(&core);
                std::thread::spawn(move || publish(&core))
            };
            has_looked.recv().unwrap();
            let states = Arc::clone(&core.hub.states().borrow());
            let trainer = holder(&states, DeviceRole::Trainer).unwrap().source;
            core.hub.forget(trainer).unwrap();
            let (published, is_published) = std::sync::mpsc::channel();
            let second = {
                let core = Arc::clone(&core);
                std::thread::spawn(move || {
                    publish(&core);
                    published.send(()).unwrap();
                })
            };
            // It waits for the first one. Were it not made to, it would be done by now.
            let _ = is_published.recv_timeout(Duration::from_secs(1));
            go_on.send(()).unwrap();
            first.join().unwrap();
            second.join().unwrap();

            let left = shown(&app);
            publish(&core);
            assert_eq!(left, shown(&app), "{name}: an older look was left");
            assert_ne!(before, left, "{name}: the change is to be seen");
        }
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_is_written_down_when_its_use_is_answered() {
        let (app, _root) = app_with_devices_around().await;
        let near = app.devices().latest().nearby[0].clone();
        let (used, stored) = (app.remember_device(&*near.address), stored(&app));
        used.await.unwrap();
        let stored = stored.await.unwrap();
        let addresses: Vec<_> = stored.iter().map(|device| &*device.address).collect();
        assert_eq!(addresses, [&*near.address]);
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_s_name_is_written_down_when_it_is_answered() {
        let (app, _root) = app_with_devices().await;
        let strap = address_of(&app, HEART_RATE);
        let named = app.name_device(&*strap, Some("My strap".to_owned()));
        let stored = stored(&app);
        named.await.unwrap();
        let stored = stored.await.unwrap();
        let strap = stored.iter().find(|device| device.address == strap);
        assert_eq!(strap.unwrap().label.as_deref(), Some("My strap"));
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn what_a_device_is_used_for_is_written_down_when_it_is_answered() {
        let (app, _root) = app_with_devices().await;
        let (trainer, pedals) = (address_of(&app, TRAINER), address_of(&app, PEDALS));
        let used = app.use_device(&*trainer, DeviceUse::Power);
        let stored = stored(&app);
        used.await.unwrap();
        let stored = stored.await.unwrap();
        let roles = |address: &str| {
            let device = stored.iter().find(|device| device.address == address);
            device.unwrap().roles.clone()
        };
        // Whoever had the use loses it in the same write.
        assert_eq!(
            (roles(&trainer), roles(&pedals)),
            (vec![DeviceRole::PowerReference], Vec::new())
        );
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn what_cannot_be_written_down_is_told_and_changes_nothing() {
        let (app, root) = app_with_devices().await;
        let (trainer, strap) = (address_of(&app, TRAINER), address_of(&app, HEART_RATE));
        app.forget_device(&*strap).await.unwrap();
        app.search_devices();
        let mut devices = app.devices();
        let found = devices.until(|state| state.nearby.len() == 1).await;
        assert!(found.is_some());
        app.stop_search();
        // Another program, or a full disk: no device can be written any more.
        let database = rusqlite::Connection::open(root.path().join("data/coach.db")).unwrap();
        for what in ["INSERT", "UPDATE", "DELETE"] {
            let refuse = format!(
                "CREATE TRIGGER no_{what} BEFORE {what} ON device
                 BEGIN SELECT RAISE(ABORT, 'refused'); END"
            );
            database.execute(&refuse, []).unwrap();
        }

        let rows = |devices: Vec<Device>| -> Vec<_> {
            let row = |device: Device| (device.address, device.label, device.roles);
            devices.into_iter().map(row).collect()
        };
        let before = (
            rows(app.core().hub.known()),
            rows(stored(&app).await.unwrap()),
        );
        assert_eq!(before.0, before.1);
        for refused in [
            app.remember_device(&*strap),
            app.name_device(&*trainer, Some("Mine".to_owned())),
            app.use_device(&*trainer, DeviceUse::Power),
            app.forget_device(&*trainer),
        ] {
            let error = refused.await.unwrap_err();
            assert!(matches!(error, AppError::Store(_)), "{error:?}");
        }
        let after = (
            rows(app.core().hub.known()),
            rows(stored(&app).await.unwrap()),
        );
        assert_eq!(after, before);
        let shown = app.devices().latest();
        assert_eq!((shown.remembered.len(), shown.nearby.len()), (2, 1));
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn an_emptied_name_gives_the_device_its_own_again() {
        let (app, _root) = app_with_devices().await;
        let strap = address_of(&app, HEART_RATE);
        let shown = || {
            let state = app.devices().latest();
            let mut cards = state.remembered.iter();
            cards
                .find(|card| card.address == strap)
                .unwrap()
                .name
                .clone()
        };
        for emptied in [None, Some(""), Some("  \t")] {
            let mine = Some("  My strap ".to_owned());
            app.name_device(&*strap, mine).await.unwrap();
            assert_eq!(shown(), "My strap");
            let emptied = emptied.map(str::to_owned);
            app.name_device(&*strap, emptied).await.unwrap();
            assert_eq!(shown(), HEART_RATE);
            let stored = stored(&app).await.unwrap();
            let strap = stored.iter().find(|device| device.address == strap);
            assert_eq!(strap.unwrap().label, None);
        }
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_name_that_is_too_long_is_refused_in_words() {
        let (app, _root) = app_with_devices().await;
        let strap = address_of(&app, HEART_RATE);
        // Letters are counted, not bytes, and not the spaces around.
        let longest = "é".repeat(LONGEST_DEVICE_NAME);
        let named = app.name_device(&*strap, Some(format!(" {longest} ")));
        named.await.unwrap();
        let refused = app.name_device(&*strap, Some(format!("{longest}é")));
        assert_eq!(
            refused.await.unwrap_err().to_string(),
            "A name has at most 200 characters, not 201."
        );
        assert_eq!(address_of(&app, &longest), strap);
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_device_with_a_blank_name_is_used_like_one_without() {
        let root = tempfile::tempdir().unwrap();
        let data = DataDir::at(root.path().join("data"));
        let sim = SimTransport::new(1);
        sim.advertise_as(TRAINER, "");
        sim.advertise_as(HEART_RATE, "  ");
        let devices = DeviceSource::Other(Arc::new(sim));
        let app = App::attach(Options::new(data, devices)).unwrap();
        app.search_devices();
        let mut devices = app.devices();
        let found = devices.until(|state| state.nearby.len() == 3).await;
        let nearby = Arc::clone(&found.unwrap().nearby);
        for address in [TRAINER_ADDRESS, HEART_RATE_ADDRESS] {
            let near = nearby.iter().find(|near| near.address == address);
            assert_eq!(near.unwrap().name, address);
            let (used, stored) = (app.remember_device(address), stored(&app));
            used.await.unwrap();
            let stored = stored.await.unwrap();
            let device = stored.iter().find(|device| device.address == address);
            assert_eq!(device.unwrap().name, address);
        }
        app.stop_search();
        // Each is seen for what it is, and takes its part.
        let used = devices.until(|state| {
            let uses: Vec<_> = state.remembered.iter().map(|card| card.used_as).collect();
            uses == [DeviceUse::Trainer, DeviceUse::HeartRate]
        });
        for card in used.await.unwrap().remembered.iter() {
            assert_eq!(card.name, card.address);
        }
        app.close().await;
    }

    /// What is new of a device may be seen before a command changes it, and be written
    /// after: it must not bring back what was before the command.
    #[tokio::test(start_paused = true)]
    async fn news_of_a_device_take_no_command_back() {
        let (app, _root) = app_with_devices().await;
        let strap = address_of(&app, HEART_RATE);
        // The queue stands still, the name waits in it.
        let (go_on, gate) = std::sync::mpsc::channel();
        let standing = app.submit(move |_| Ok(gate.recv().is_ok()));
        let named = app.name_device(&*strap, Some("My strap".to_owned()));
        // The follower sees the strap with its old name, and queues that behind.
        let hub = &app.core().hub;
        hub.assign(DeviceRole::HeartRate, None).unwrap();
        for _ in 0..100 {
            tokio::task::yield_now().await;
        }
        let stored = stored(&app);
        go_on.send(()).unwrap();
        assert!(standing.await.unwrap());
        named.await.unwrap();
        let stored = stored.await.unwrap();
        let strap = stored.iter().find(|device| device.address == strap);
        assert_eq!(strap.unwrap().label.as_deref(), Some("My strap"));
        app.close().await;
    }

    #[tokio::test(start_paused = true)]
    async fn a_trainer_that_is_lent_while_it_is_being_forgotten_stays() {
        let (app, _root) = app_with_devices().await;
        let trainer = address_of(&app, TRAINER);
        let source = state_of(app.core(), &trainer).unwrap().source;
        // As the store has let go of it, and before the hub does, a ride takes it.
        let lease: Arc<Mutex<Option<ControlLease>>> = Arc::default();
        let (hub, lent) = (app.core().hub.clone(), Arc::clone(&lease));
        app.core().store.on_change(move |_| {
            let mut lent = lock(&lent);
            if lent.is_none() {
                let runtime = tokio::runtime::Handle::current();
                *lent = Some(runtime.block_on(hub.lease(source)).unwrap());
            }
        });
        let refused = app.forget_device(&*trainer).await.unwrap_err();
        assert!(matches!(refused, AppError::Device(HubError::InUse)));
        assert!(state_of(app.core(), &trainer).is_ok());
        let stored = stored(&app).await.unwrap();
        assert!(stored.iter().any(|device| device.address == trainer));
        lock(&lease).take();
        app.close().await;
    }
}
