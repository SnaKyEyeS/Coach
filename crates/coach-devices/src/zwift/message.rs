//! The messages of Zwift's controllers: an opcode, then fields in the wire format of
//! protocol buffers. Zwift publishes none of this; it is known from the public work of
//! others (among it the articles on makinolo.com and the code of
//! github.com/ajchellew/zwiftplay and github.com/OpenBikeControl/bikecontrol).

use std::collections::BTreeSet;

use coach_core::codec::CodecError;

use crate::button::Button;

/// Starts a session when written, and is the start of the answer. With a public key
/// after it the session would be encrypted; without one the Click talks in the clear.
pub(crate) const HELLO: &[u8] = b"RideOn";
/// Restarts a controller.
pub(crate) const RESTART: &[u8] = &[0x18];
/// The empty answer to what the left half of a Click v2 asks. It does not unlock it;
/// one that Zwift has unlocked goes on after it.
pub(crate) const ACKNOWLEDGE: &[u8] = &[0xFF, 0x04, 0x00];

/// State of the buttons of the first Click: one field for each.
const TWO_BUTTONS: u8 = 0x37;
/// State of the buttons of the Click v2 (and of the Zwift Ride): one bit for each.
const BUTTON_MAP: u8 = 0x23;
/// Charge of the battery.
const BATTERY: u8 = 0x19;

/// How the status of the left pod of a Click v2 begins.
const STATUS: &[u8] = &[0xFF, 0x05, 0x00, 0xEA, 0x05];
/// Its field that says whether Zwift has locked it: 0 or 1.
const LOCK: u64 = 2;

/// The bit of each button of a Click v2. It is cleared while the button is held.
const BITS: [(Button, u32); 10] = [
    (Button::Left, 0x0001),
    (Button::Up, 0x0002),
    (Button::Right, 0x0004),
    (Button::Down, 0x0008),
    (Button::A, 0x0010),
    (Button::B, 0x0020),
    (Button::Y, 0x0040),
    (Button::Z, 0x0080),
    (Button::Minus, 0x0100),
    (Button::Plus, 0x1000),
];

/// What a controller says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Message {
    /// The buttons held now, all of them.
    Held(BTreeSet<Button>),
    /// Charge of the battery in percent.
    Battery(u8),
    /// Whether Zwift has locked it: it then tells of no button any more.
    Locked(bool),
    /// Anything else: the answer to the hello, a sign of life, things unknown.
    Other,
}

/// The number and the value of a field; `None` for one that is not a number.
type Field = (u64, Option<u64>);

fn truncated(data: &[u8], needed: usize) -> CodecError {
    CodecError::Truncated {
        needed,
        len: data.len(),
    }
}

/// Reads a number of variable length, seven bits a byte, the lowest first.
fn number(data: &[u8], at: &mut usize) -> Result<u64, CodecError> {
    let mut value = 0;
    for shift in (0..64).step_by(7) {
        let byte = *data.get(*at).ok_or_else(|| truncated(data, *at + 1))?;
        *at += 1;
        value |= u64::from(byte & 0x7F) << shift;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    Err(CodecError::Invalid {
        field: "number",
        value: u32::MAX,
    })
}

/// What a field holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Value<'a> {
    Number(u64),
    /// A string, a message within, or one of the kinds of fixed length.
    Bytes(&'a [u8]),
}

/// Every field of a message with what it holds.
pub(super) fn all_fields(data: &[u8]) -> Result<Vec<(u64, Value<'_>)>, CodecError> {
    let mut fields = Vec::new();
    let mut at = 0;
    while at < data.len() {
        let tag = number(data, &mut at)?;
        let length = match tag & 7 {
            0 => {
                fields.push((tag >> 3, Value::Number(number(data, &mut at)?)));
                continue;
            }
            1 => 8,
            2 => usize::try_from(number(data, &mut at)?).unwrap_or(usize::MAX),
            5 => 4,
            kind => {
                return Err(CodecError::Invalid {
                    field: "kind of field",
                    value: kind as u32,
                });
            }
        };
        let end = at.saturating_add(length);
        let Some(bytes) = data.get(at..end) else {
            return Err(truncated(data, end));
        };
        at = end;
        fields.push((tag >> 3, Value::Bytes(bytes)));
    }
    Ok(fields)
}

fn fields(data: &[u8]) -> Result<Vec<Field>, CodecError> {
    let number = |(field, value)| match value {
        Value::Number(number) => (field, Some(number)),
        Value::Bytes(_) => (field, None),
    };
    Ok(all_fields(data)?.into_iter().map(number).collect())
}

/// Writes a number of variable length, as [`number`] reads it.
pub(super) fn put_number(out: &mut Vec<u8>, mut value: u64) {
    while value >= 0x80 {
        out.push(value as u8 | 0x80);
        value >>= 7;
    }
    out.push(value as u8);
}

/// A field that is a number, if it is there.
fn value(fields: &[Field], wanted: u64) -> Option<u64> {
    fields
        .iter()
        .find(|(number, _)| *number == wanted)
        .and_then(|(_, value)| *value)
}

/// Reads the lock from the length and the fields of a status. Its form is known from the
/// descriptions of others only, so what does not look like them tells nothing.
fn is_locked(status: &[u8]) -> Option<bool> {
    let mut at = 0;
    let length = usize::try_from(number(status, &mut at).ok()?).ok()?;
    let inner = status.get(at..at.checked_add(length)?)?;
    match value(&fields(inner).ok()?, LOCK)? {
        0 => Some(false),
        1 => Some(true),
        _ => None,
    }
}

impl Message {
    /// Decodes what a controller sent.
    ///
    /// # Errors
    ///
    /// If a message of a known kind is malformed.
    pub(crate) fn parse(data: &[u8]) -> Result<Self, CodecError> {
        if let Some(status) = data.strip_prefix(STATUS) {
            return Ok(is_locked(status).map_or(Self::Other, Self::Locked));
        }
        let Some((&opcode, body)) = data.split_first() else {
            return Ok(Self::Other);
        };
        // What does not say which buttons are held presses none.
        Ok(match opcode {
            TWO_BUTTONS => {
                let fields = fields(body)?;
                let buttons = [(Button::Plus, 1), (Button::Minus, 2)];
                let held = buttons
                    .into_iter()
                    .filter(|&(_, field)| value(&fields, field) == Some(0));
                Self::Held(held.map(|(button, _)| button).collect())
            }
            BUTTON_MAP => value(&fields(body)?, 1).map_or(Self::Other, |map| {
                let held = BITS.iter().filter(|(_, bit)| map & u64::from(*bit) == 0);
                Self::Held(held.map(|&(button, _)| button).collect())
            }),
            BATTERY => value(&fields(body)?, 2)
                .and_then(|percent| u8::try_from(percent).ok())
                .filter(|percent| *percent <= 100)
                .map_or(Self::Other, Self::Battery),
            _ => Self::Other,
        })
    }

    /// Whether a button is held.
    pub(crate) fn is_press(&self) -> bool {
        matches!(self, Self::Held(held) if !held.is_empty())
    }
}

/// What the first Click sends with these buttons held.
pub(crate) fn two_buttons(held: &BTreeSet<Button>) -> Vec<u8> {
    let state = |button| u8::from(!held.contains(&button));
    let (plus, minus) = (state(Button::Plus), state(Button::Minus));
    vec![TWO_BUTTONS, 0x08, plus, 0x10, minus]
}

/// What the left pod of a Click v2 sends about itself: only what is read of it, with the
/// seconds it has been up.
pub(crate) fn status(is_locked: bool, up_for: u8) -> Vec<u8> {
    let inner = [0x10, u8::from(is_locked), 0x18, up_for & 0x7F];
    [STATUS, &[inner.len() as u8], &inner].concat()
}

/// What a Click v2 sends with these buttons held.
pub(crate) fn button_map(held: &BTreeSet<Button>) -> Vec<u8> {
    let pressed = BITS.iter().filter(|(button, _)| held.contains(button));
    let map = pressed.fold(u32::MAX, |map, (_, bit)| map & !bit);
    let mut data = vec![BUTTON_MAP, 0x08];
    put_number(&mut data, map.into());
    data
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;

    fn held(data: &[u8]) -> Vec<Button> {
        match Message::parse(data).unwrap() {
            Message::Held(held) => held.into_iter().collect(),
            other => panic!("{other:?}"),
        }
    }

    /// Captured from a Click by the author of QZ (ajchellew/zwiftplay, pull request 3).
    #[test]
    fn frames_of_a_real_click() {
        assert_eq!(held(&[0x37, 0x08, 0x01, 0x10, 0x01]), []);
        assert_eq!(held(&[0x37, 0x08, 0x00, 0x10, 0x01]), [Button::Plus]);
        assert_eq!(held(&[0x37, 0x08, 0x01, 0x10, 0x00]), [Button::Minus]);
    }

    /// Captured from a Zwift Ride, whose messages the Click v2 shares (makinolo.com):
    /// the levers follow the map, in a field of their own.
    #[test]
    fn a_frame_of_a_real_ride() {
        let data = [
            0x23, 0x08, 0xFE, 0xFF, 0xFF, 0xFF, 0x0F, 0x12, 0x18, 0x0A, 0x04, 0x08, 0x00, 0x10,
            0x00, 0x0A, 0x04, 0x08, 0x01, 0x10, 0x00, 0x0A, 0x04, 0x08, 0x02, 0x10, 0x00, 0x0A,
            0x04, 0x08, 0x03, 0x10, 0x00,
        ];
        assert_eq!(held(&data), [Button::Left]);
    }

    /// The maps that other projects test their Click v2 decoders with.
    #[test]
    fn frames_of_a_click_v2() {
        let map = |low: u8, next: u8| [0x23, 0x08, low, next, 0xFF, 0xFF, 0x0F];
        assert_eq!(held(&map(0xFF, 0xFF)), []);
        assert_eq!(held(&map(0xFF, 0xDF)), [Button::Plus]);
        assert_eq!(held(&map(0xFF, 0xFD)), [Button::Minus]);
        assert_eq!(held(&map(0xDF, 0xFF)), [Button::B]);
        assert_eq!(held(&map(0xEF, 0xFF)), [Button::A]);
        assert_eq!(held(&map(0xDF, 0xDF)), [Button::Plus, Button::B]);
    }

    #[test]
    fn the_battery_and_the_rest() {
        assert_eq!(
            Message::parse(&[0x19, 0x10, 0x50]),
            Ok(Message::Battery(80))
        );
        for other in [
            &[][..],
            &[0x15],
            b"RideOn\x02\x03",
            &[0xFF, 0x05, 0x00, 0xEA, 0x05, 0x19, 0x0A],
            // Without a map, nothing is known of the buttons.
            &[0x23, 0x1A, 0x00],
        ] {
            assert_eq!(Message::parse(other), Ok(Message::Other));
        }
    }

    /// Built from the descriptions of others (sources in the notes named above), not from a
    /// frame that was captured.
    #[test]
    fn the_lock_of_the_left_pod() {
        let status = |inner: &[u8]| [STATUS, &[inner.len() as u8], inner].concat();
        let read = |inner: &[u8]| Message::parse(&status(inner)).unwrap();
        assert_eq!(read(&[0x10, 0, 0x18, 0x84, 0x07]), Message::Locked(false));
        assert_eq!(read(&[0x10, 1, 0x18, 0x84, 0x07]), Message::Locked(true));
        assert_eq!(read(&[0x0A, 2, 0x10, 1, 0x10, 0]), Message::Locked(false));
        // What says nothing of it, or not as described.
        assert_eq!(read(&[0x18, 0x01]), Message::Other);
        assert_eq!(read(&[0x10, 7]), Message::Other);
        assert_eq!(read(&[0x12, 1, 1]), Message::Other);
        let whole = status(&[0x10, 1]);
        for end in 0..whole.len() {
            assert_eq!(Message::parse(&whole[..end]), Ok(Message::Other), "{end}");
        }
        assert_eq!(
            Message::parse(&super::status(true, 50)),
            Ok(Message::Locked(true))
        );
    }

    #[test]
    fn what_is_cut_off_presses_nothing() {
        let whole = [
            0x23, 0x08, 0xFF, 0xDF, 0xFF, 0xFF, 0x0F, 0x1A, 0x02, 0x08, 0x00,
        ];
        for end in [3, 4, 5, 6, 8, 9, 10] {
            assert!(Message::parse(&whole[..end]).is_err(), "{end}");
        }
        let endless = [
            0x23, 0x08, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF,
        ];
        assert!(Message::parse(&endless).is_err());
        assert!(Message::parse(&[0x23, 0x0B]).is_err());
    }

    #[test]
    fn frames_are_made_as_they_are_read() {
        for (button, _) in BITS {
            let one = BTreeSet::from([button]);
            assert_eq!(held(&button_map(&one)), [button]);
        }
        let both = BTreeSet::from([Button::Plus, Button::Minus]);
        assert_eq!(held(&two_buttons(&both)), [Button::Plus, Button::Minus]);
        assert_eq!(held(&two_buttons(&BTreeSet::new())), []);
    }
}
