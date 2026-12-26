//! The record of a trial: one JSON value a line, with a monotonic time. Devices are named by
//! their role only: no address, no name, no serial number.
//!
//! The rider's and the bicycle's masses are in the bytes that are written, each on its own,
//! and stay so: the trainer is told them apart, and the log is the record of what it was
//! told. Nothing else repeats them. A log is personal data and is kept private.

use std::fs::File;
use std::io::Write;

use coach_core::sample::SourceId;
use coach_devices::capture::to_hex;
use coach_devices::clock::SessionClock;
use coach_devices::device::{DeviceEvent, Direction, Reporter};
use coach_devices::zwift::is_traffic;
use coach_devices::zwift::trainer::Message;
use serde_json::{Value, json};
use tokio::sync::mpsc;

pub(super) const TRAINER: &str = "trainer";
pub(super) const POWER_METER: &str = "power-meter";

/// The version of the program that writes it.
const TOOL: &str = match option_env!("COACH_GIT_DESCRIBE") {
    Some(name) => name,
    None => env!("CARGO_PKG_VERSION"),
};

/// The opcodes of a trainer that carry text or numbers by which it could be known.
const ANSWER: u8 = 0x3C;
const LOG: u8 = 0x2A;

pub(super) struct Log {
    file: File,
    clock: SessionClock,
    /// What the connections report of the bytes that cross them.
    events: mpsc::UnboundedReceiver<DeviceEvent>,
    sender: mpsc::UnboundedSender<DeviceEvent>,
    /// A line could not be written.
    pub(super) has_failed: bool,
}

/// A run of figures that may be an address or a serial number is struck out.
fn scrubbed(data: &[u8]) -> Vec<u8> {
    let mut out = data.to_vec();
    let belongs = |byte: &u8| byte.is_ascii_alphanumeric() || *byte == b':' || *byte == b'-';
    let mut start = 0;
    while start < out.len() {
        let length = out[start..].iter().take_while(|b| belongs(b)).count();
        let run = &mut out[start..start + length];
        if length >= 8 && run.iter().filter(|b| b.is_ascii_digit()).count() >= 4 {
            run.fill(b'x');
        }
        start += length.max(1);
    }
    out
}

/// A Bluetooth address, also as a system writes it into an error, is struck out of a line.
pub(super) fn without_addresses(line: &str) -> String {
    let mut out = line.as_bytes().to_vec();
    // Six pairs of hexadecimal digits with a mark between each two.
    let is_address = |run: &[u8]| {
        run.iter().enumerate().all(|(i, byte)| match i % 3 {
            2 => matches!(byte, b':' | b'_'),
            _ => byte.is_ascii_hexdigit(),
        })
    };
    let mut start = 0;
    while start + 17 <= out.len() {
        if is_address(&out[start..start + 17]) {
            out[start..start + 17].fill(b'x');
        }
        start += 1;
    }
    // Only ASCII was replaced, by ASCII.
    String::from_utf8_lossy(&out).into_owned()
}

/// What of a trainer's payload is kept, and whether something was taken out.
pub(super) fn kept(data: &[u8]) -> (Vec<u8>, bool) {
    let out = match (data.first(), Message::parse(data)) {
        // Only the settings are known to hold nothing that names the trainer.
        (Some(&ANSWER), Ok(Message::Answer(answer))) if matches!(answer.id, 512 | 520) => {
            data.to_vec()
        }
        (Some(&ANSWER), _) => {
            let mut out = vec![0; data.len()];
            out[0] = ANSWER;
            out
        }
        (Some(&LOG), _) | (_, Ok(Message::Unknown(_))) => scrubbed(data),
        _ => data.to_vec(),
    };
    let is_changed = out != data;
    (out, is_changed)
}

impl Log {
    pub(super) fn new(file: File, is_simulated: bool) -> Self {
        let (sender, events) = mpsc::unbounded_channel();
        let mut log = Self {
            file,
            clock: SessionClock::start(),
            events,
            sender,
            has_failed: false,
        };
        // The date and the time, to lay the log beside another record.
        let now = jiff::Timestamp::now();
        log.entry(
            "start",
            json!({"format": "coach-gears-probe", "version": 1, "tool": TOOL,
                   "simulated": is_simulated, "unix_s": now.as_second(),
                   "utc": now.to_string()}),
        );
        log
    }

    /// For the connection of the device in this role.
    pub(super) fn reporter(&self, role: &str) -> Reporter {
        let source = SourceId(u32::from(role == POWER_METER));
        Reporter::new(source, self.clock.clone(), self.sender.clone())
    }

    fn line(&mut self, t_ms: u64, kind: &str, mut value: Value) {
        if let Value::Object(object) = &mut value {
            object.insert("t_ms".into(), t_ms.into());
            object.insert("kind".into(), kind.into());
        }
        // Unbuffered: what was written before a crash is there.
        let line = without_addresses(&value.to_string());
        if writeln!(self.file, "{line}").is_err() {
            self.has_failed = true;
        }
    }

    /// Writes down the bytes that have crossed the links since the last time.
    pub(super) fn drain(&mut self) {
        while let Ok(event) = self.events.try_recv() {
            let role = if event.source() == SourceId(0) {
                TRAINER
            } else {
                POWER_METER
            };
            match event {
                DeviceEvent::Raw {
                    at,
                    direction,
                    characteristic,
                    payload,
                    ..
                } => {
                    // What is written is ours and holds nothing to keep back.
                    let is_heard = direction != Direction::Write;
                    let (payload, is_redacted) = if is_heard && is_traffic(characteristic) {
                        kept(&payload)
                    } else {
                        (payload, false)
                    };
                    let direction = format!("{direction:?}").to_lowercase();
                    self.line(
                        at.0,
                        "bytes",
                        json!({"device": role, "direction": direction,
                               "service": characteristic.service.to_string(),
                               "characteristic": characteristic.characteristic.to_string(),
                               "data": to_hex(&payload), "redacted": is_redacted}),
                    );
                }
                DeviceEvent::Notice { at, notice, .. } => self.line(
                    at.0,
                    "notice",
                    json!({"device": role, "notice": format!("{notice:?}")}),
                ),
                DeviceEvent::Sample(_)
                | DeviceEvent::Battery { .. }
                | DeviceEvent::Button { .. } => {}
            }
        }
    }

    /// Writes an entry, after the bytes that came before it.
    pub(super) fn entry(&mut self, kind: &str, value: Value) {
        self.drain();
        self.line(self.clock.now().0, kind, value);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_could_name_a_trainer_is_not_kept() {
        let general = [&[0x3C, 0x08, 0x00, 0x12, 0x08][..], b"SN123456"].concat();
        let (out, is_redacted) = kept(&general);
        assert!(is_redacted && out.len() == general.len());
        assert!(out[1..].iter().all(|&b| b == 0));
        let line = [&[0x2A, 0x12, 0x11][..], b"AA:BB:CC:11:22:33"].concat();
        assert!(!kept(&line).0.windows(2).any(|w| w == b"AA"));
        let line = [&[0x2A, 0x12, 0x0A][..], b"RIDE_ON(0)"].concat();
        assert_eq!(kept(&line), (line.clone(), false));
        let ratio = [
            0x3C, 0x08, 0x88, 0x04, 0x12, 0x05, 0x0A, 0x03, 0x40, 0x8C, 0x60,
        ];
        assert_eq!(kept(&ratio), (ratio.to_vec(), false));
        assert_eq!(
            without_addresses("no /org/bluez/dev_AA_BB_CC_11_22_33: aa:bb:cc:11:22:33 é"),
            "no /org/bluez/dev_xxxxxxxxxxxxxxxxx: xxxxxxxxxxxxxxxxx é"
        );
    }
}
