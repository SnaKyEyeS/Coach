//! Zwift's Click: the shifters that come with a Zwift Cog. A vendor's protocol, kept to
//! this module; what comes out are [buttons](crate::button) as of any other device.
//!
//! There are two generations. The first is one unit with `+` and `−`. The second (v2)
//! is a pair of pods, each a Bluetooth device: the right one has `+`, `A`, `B`, `Y` and
//! `Z`, the left one `−` and the arrows. Zwift locks the left one to its own app: unless
//! that has unlocked it in the last day or so, it falls silent a minute after it was
//! connected. This is left as it is; `B` stands in for `−`.
//!
//! The right pod switches itself off a minute after its last press. It is restarted just
//! before that, which takes some seconds in which a press is lost.

pub(crate) mod message;

use std::collections::BTreeSet;
use std::future::pending;
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use coach_core::codec::CodecError;
use coach_core::gatt::service as svc;
use coach_core::sample::Capability;
use coach_core::units::Instant;
use tokio::sync::mpsc;
use tokio::time::{Instant as Clock, sleep_until};
use uuid::Uuid;

use crate::button::{Button, ButtonChange};
use crate::profile::{Heard, ProfileDriver};
use crate::transport::{
    Characteristic, CharacteristicId, Connection, Discovery, Notifications, Service,
    TransportError, WriteKind, uuid16,
};
use message::{ACKNOWLEDGE, HELLO, Message, RESTART};

/// Zwift's number among the makers of Bluetooth devices.
pub(crate) const COMPANY: u16 = 0x094A;

const fn vendor(short: u32) -> Uuid {
    Uuid::from_u128(((short as u128) << 96) | 0x19CA_4651_86E5_FA29_DCDD_09D1)
}

/// The service of the first Click.
pub(crate) const SERVICE: Uuid = vendor(1);
/// The assigned number of the service in newer devices, with the same characteristics.
pub(crate) const NEW_SERVICE: u16 = 0xFC82;
/// The characteristic that notifies what happens.
pub const EVENTS: Uuid = vendor(2);
/// Takes commands.
pub(crate) const COMMANDS: Uuid = vendor(3);
/// Indicates the answers to them.
pub(crate) const ANSWERS: Uuid = vendor(4);

/// How long the hello may go unanswered before it is said again.
const HELLO_PATIENCE: Duration = Duration::from_secs(5);
/// How often it is said.
const HELLOS: u32 = 3;
/// How long after the last press the right pod is restarted. It switches itself off
/// after about 60 s.
const RESTART_AFTER: Duration = Duration::from_secs(55);
/// How long a restarted pod may keep the link before it is dropped from here.
const RESTART_PATIENCE: Duration = Duration::from_secs(5);

/// The kinds of Click.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Model {
    /// The first one.
    Click,
    /// The pod of a v2 with `+`.
    V2Right,
    /// The pod of a v2 with `−`.
    V2Left,
}

impl Model {
    /// From what it advertises as its maker's own data. Others of Zwift's (Play, Ride,
    /// trainers) are none.
    #[must_use]
    pub fn of(maker_data: &[u8]) -> Option<Self> {
        match maker_data.first()? {
            0x09 => Some(Self::Click),
            0x0A => Some(Self::V2Right),
            0x0B => Some(Self::V2Left),
            _ => None,
        }
    }

    /// The first byte of its maker's own data.
    pub(crate) fn code(self) -> u8 {
        match self {
            Self::Click => 0x09,
            Self::V2Right => 0x0A,
            Self::V2Left => 0x0B,
        }
    }

    /// What to call it: both pods of a pair give themselves the same name.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Click => "Zwift Click",
            Self::V2Right => "Zwift Click, right (+)",
            Self::V2Left => "Zwift Click, left (−)",
        }
    }

    /// Whether the button is its own. The left pod also passes on what is pressed on the
    /// right one, which says so itself.
    fn has(self, button: Button) -> bool {
        use Button::{A, B, Down, Left, Minus, Plus, Right, Up, Y, Z};
        match self {
            Self::Click => true,
            Self::V2Right => matches!(button, Plus | A | B | Y | Z),
            Self::V2Left => matches!(button, Minus | Up | Down | Left | Right),
        }
    }
}

/// Which Click was found, if it is one.
#[must_use]
pub fn model(discovery: &Discovery) -> Option<Model> {
    Model::of(discovery.maker_data.get(&COMPANY)?)
}

/// Whether bytes that crossed a link belong to this protocol, for a log.
#[must_use]
pub fn is_traffic(id: CharacteristicId) -> bool {
    [EVENTS, COMMANDS, ANSWERS].contains(&id.characteristic)
}

/// What the driver writes with, shared with the task that tends the link.
#[derive(Clone)]
struct Commands {
    connection: Arc<dyn Connection>,
    id: CharacteristicId,
    kind: WriteKind,
}

impl Commands {
    async fn write(&self, data: &[u8]) -> Result<(), TransportError> {
        self.connection.write(self.id, data, self.kind).await
    }
}

struct Click {
    service: Uuid,
    kind: WriteKind,
    model: Option<Model>,
    held: BTreeSet<Button>,
}

/// For a device with the service and nothing of a trainer: some trainers have it too,
/// for their own control, and a hello would open a session there.
pub(crate) fn click(services: &[Service]) -> Option<Box<dyn ProfileDriver>> {
    let is_trainer = |service: &Service| {
        [svc::FITNESS_MACHINE, svc::CYCLING_POWER]
            .map(uuid16)
            .contains(&service.uuid)
    };
    if services.iter().any(is_trainer) {
        return None;
    }
    let find = |service: &Service, wanted: Uuid| -> Option<Characteristic> {
        let mut all = service.characteristics.iter();
        all.find(|c| c.uuid == wanted).copied()
    };
    services
        .iter()
        .filter(|service| [SERVICE, uuid16(NEW_SERVICE)].contains(&service.uuid))
        .find_map(|service| {
            find(service, EVENTS)?;
            let commands = find(service, COMMANDS)?;
            let kind = if commands.properties.write_without_response {
                WriteKind::WithoutResponse
            } else {
                WriteKind::WithResponse
            };
            Some(Box::new(Click {
                service: service.uuid,
                kind,
                model: None,
                held: BTreeSet::new(),
            }) as _)
        })
}

impl Click {
    fn id(&self, characteristic: Uuid) -> CharacteristicId {
        CharacteristicId {
            service: self.service,
            characteristic,
        }
    }
}

#[async_trait]
impl ProfileDriver for Click {
    fn characteristic(&self) -> CharacteristicId {
        self.id(EVENTS)
    }

    fn capabilities(&self) -> &'static [Capability] {
        &[Capability::Buttons]
    }

    fn expected(&self) -> &'static [Capability] {
        &[]
    }

    fn is_talkative(&self) -> bool {
        false
    }

    async fn connect(
        &mut self,
        connection: &Arc<dyn Connection>,
    ) -> Result<Notifications, TransportError> {
        self.model = connection
            .maker_data(COMPANY)
            .and_then(|data| Model::of(&data));
        let events = connection.subscribe(self.id(EVENTS)).await?;
        // Only the hello is answered there: one that does not let itself be heard is no
        // reason to do without the buttons.
        let answers = match connection.subscribe(self.id(ANSWERS)).await {
            Ok(answers) => Some(answers),
            Err(TransportError::NotConnected) => return Err(TransportError::NotConnected),
            Err(_) => None,
        };
        let commands = Commands {
            connection: Arc::clone(connection),
            id: self.id(COMMANDS),
            kind: self.kind,
        };
        commands.write(HELLO).await?;
        if self.model == Some(Model::V2Left) {
            commands.write(ACKNOWLEDGE).await?;
        }
        let (to, payloads) = mpsc::unbounded_channel();
        let falls_asleep = self.model == Some(Model::V2Right);
        tokio::spawn(tend(commands, events, answers, to, falls_asleep));
        Ok(payloads)
    }

    fn decode(&mut self, payload: &[u8], _at: Instant) -> Result<Vec<Heard>, CodecError> {
        let held = match Message::parse(payload)? {
            Message::Held(held) => held,
            // The left pod gives the charge of the right one as its own. Where there is
            // a pair, the standard service has the right figures.
            Message::Battery(percent) if self.model == Some(Model::Click) => {
                return Ok(vec![Heard::Battery(percent)]);
            }
            Message::Battery(_) | Message::Other => return Ok(Vec::new()),
        };
        let is_own = |button: &Button| self.model.is_none_or(|model| model.has(*button));
        let held: BTreeSet<Button> = held.into_iter().filter(is_own).collect();
        let change =
            |is_pressed| move |&button: &Button| Heard::Button(ButtonChange { button, is_pressed });
        let released = self.held.difference(&held).map(change(false));
        let pressed = held.difference(&self.held).map(change(true));
        let changes = released.chain(pressed).collect();
        self.held = held;
        Ok(changes)
    }
}

/// Passes on what a Click sends until the link drops or nobody listens. Says hello again
/// if nothing answers, and restarts one that would fall asleep.
async fn tend(
    commands: Commands,
    mut events: Notifications,
    mut answers: Option<Notifications>,
    to: mpsc::UnboundedSender<Vec<u8>>,
    falls_asleep: bool,
) {
    let mut hellos = 1;
    let mut has_answered = false;
    let mut hello_at = Clock::now() + HELLO_PATIENCE;
    let mut restart_at = Clock::now() + RESTART_AFTER;
    loop {
        let answer = async {
            match &mut answers {
                Some(answers) => answers.recv().await,
                None => pending().await,
            }
        };
        let payload = tokio::select! {
            () = to.closed() => return,
            payload = events.recv() => {
                let Some(payload) = payload else { return };
                if Message::parse(&payload).is_ok_and(|message| message.is_press()) {
                    restart_at = Clock::now() + RESTART_AFTER;
                }
                payload
            }
            answer = answer => {
                let Some(answer) = answer else {
                    answers = None;
                    continue;
                };
                answer
            }
            () = sleep_until(hello_at), if !has_answered && hellos < HELLOS => {
                hellos += 1;
                hello_at = Clock::now() + HELLO_PATIENCE;
                // One that fails is said again; a lost link ends this.
                let _ = commands.write(HELLO).await;
                continue;
            }
            () = sleep_until(restart_at), if falls_asleep => break,
        };
        has_answered = true;
        if to.send(payload).is_err() {
            return;
        }
    }
    let _ = commands.write(RESTART).await;
    let mut link = commands.connection.link();
    let is_down = link.wait_for(|&up| !up);
    if tokio::time::timeout(RESTART_PATIENCE, is_down)
        .await
        .is_err()
    {
        // It has started anew and knows nothing of this session. The supervisor makes
        // the next.
        let _ = commands.connection.disconnect().await;
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use crate::transport::Properties;

    fn service(uuid: Uuid, characteristics: &[Uuid]) -> Service {
        let characteristic = |&uuid: &Uuid| Characteristic {
            uuid,
            properties: Properties::default(),
        };
        Service {
            uuid,
            characteristics: characteristics.iter().map(characteristic).collect(),
        }
    }

    #[test]
    fn a_trainer_with_the_same_service_is_left_alone() {
        let click_services = service(uuid16(NEW_SERVICE), &[EVENTS, COMMANDS, ANSWERS]);
        assert!(click(std::slice::from_ref(&click_services)).is_some());
        assert!(click(&[service(SERVICE, &[EVENTS, COMMANDS, ANSWERS])]).is_some());
        for sensor in [svc::FITNESS_MACHINE, svc::CYCLING_POWER] {
            let trainer = [click_services.clone(), service(uuid16(sensor), &[])];
            assert!(click(&trainer).is_none());
        }
        assert!(click(&[service(uuid16(NEW_SERVICE), &[EVENTS])]).is_none());
    }

    #[test]
    fn the_kinds_are_told_apart_by_what_they_advertise() {
        for model in [Model::Click, Model::V2Right, Model::V2Left] {
            assert_eq!(Model::of(&[model.code(), 0x12, 0x34]), Some(model));
        }
        // Trainer, Play and Ride.
        for other in [&[][..], &[1], &[2], &[3], &[7], &[8], &[14]] {
            assert_eq!(Model::of(other), None);
        }
    }

    #[test]
    fn a_pod_reports_its_own_buttons_once() {
        let mut driver = Click {
            service: SERVICE,
            kind: WriteKind::WithoutResponse,
            model: Some(Model::V2Left),
            held: BTreeSet::new(),
        };
        let both = message::button_map(&BTreeSet::from([Button::Plus, Button::Minus]));
        let none = message::button_map(&BTreeSet::new());
        let minus = |is_pressed| {
            vec![Heard::Button(ButtonChange {
                button: Button::Minus,
                is_pressed,
            })]
        };
        assert_eq!(driver.decode(&both, Instant(0)).unwrap(), minus(true));
        assert_eq!(driver.decode(&both, Instant(100)).unwrap(), []);
        assert_eq!(driver.decode(&none, Instant(200)).unwrap(), minus(false));
    }
}
