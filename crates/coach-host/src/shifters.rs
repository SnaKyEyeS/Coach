//! What passes between the app and the shifters, line by line in the log: their protocol
//! is not published, and what one of them really sends is the way to find a fault.

use std::collections::HashMap;

use coach_devices::device::{DeviceEvent, Direction};
use coach_devices::hub::Listener;
use coach_devices::zwift::is_traffic;

use crate::log::log;

/// Writes down what the shifters do until the devices are gone. What is sent again and
/// again without a change is written once.
pub(crate) async fn watch(mut events: Listener) {
    let mut last = HashMap::new();
    while let Some(event) = events.recv().await {
        if let Some(line) = line(&event, &mut last) {
            log(line);
        }
    }
}

type Last = HashMap<(u32, u128), Vec<u8>>;

fn line(event: &DeviceEvent, last: &mut Last) -> Option<String> {
    let source = event.source().0;
    match event {
        DeviceEvent::Raw {
            direction,
            characteristic,
            payload,
            ..
        } if is_traffic(*characteristic) => {
            let way = match direction {
                Direction::Write => "to",
                Direction::Read | Direction::Notification | Direction::Indication => "from",
            };
            let key = (source, characteristic.characteristic.as_u128());
            // Every write counts: a hello said again is news.
            let is_same = last.insert(key, payload.clone()).as_ref() == Some(payload);
            if is_same && *direction != Direction::Write {
                return None;
            }
            Some(format!("shifter {source}: {way} it {payload:02X?}"))
        }
        DeviceEvent::Button { change, .. } => {
            let what = if change.is_pressed {
                "pressed"
            } else {
                "let go"
            };
            Some(format!("shifter {source}: {:?} {what}", change.button))
        }
        DeviceEvent::Notice { notice, .. } if last.keys().any(|(known, _)| *known == source) => {
            Some(format!("shifter {source}: {notice:?}"))
        }
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use coach_core::sample::SourceId;
    use coach_core::units::Instant;
    use coach_devices::button::{Button, ButtonChange};
    use coach_devices::device::Notice;
    use coach_devices::transport::CharacteristicId;
    use coach_devices::zwift::EVENTS;

    use super::*;

    #[test]
    fn news_of_shifters_is_written_once() {
        let pod = SourceId(3);
        let raw = |characteristic, payload: &[u8]| DeviceEvent::Raw {
            source: pod,
            at: Instant(0),
            direction: Direction::Notification,
            characteristic,
            payload: payload.to_vec(),
        };
        let mut other = CharacteristicId::standard(0x1826, 0x2AD2);
        let trainer = raw(other, &[1]);
        other.characteristic = EVENTS;
        let lost = DeviceEvent::Notice {
            source: pod,
            at: Instant(0),
            notice: Notice::Lost,
        };
        let pressed = DeviceEvent::Button {
            source: pod,
            at: Instant(0),
            change: ButtonChange {
                button: Button::Plus,
                is_pressed: true,
            },
        };
        let mut last = Last::new();
        let mut written = |event: &DeviceEvent| line(event, &mut last);
        assert_eq!(written(&trainer), None);
        // Not known to be a shifter yet.
        assert_eq!(written(&lost), None);
        let first = written(&raw(other, &[0x23, 0x08]));
        assert_eq!(first.as_deref(), Some("shifter 3: from it [23, 08]"));
        assert_eq!(written(&raw(other, &[0x23, 0x08])), None);
        assert_eq!(
            written(&pressed).as_deref(),
            Some("shifter 3: Plus pressed")
        );
        assert_eq!(written(&lost).as_deref(), Some("shifter 3: Lost"));
    }
}
