//! Capture files: the traffic and link events of GATT devices, one JSON object
//! per line, to replay real devices in tests.
//!
//! Format, version 2. A file is one or more sessions (captures append). Each
//! session is a header line followed by record lines:
//!
//! ```text
//! {"format":"coach-capture","version":2,"devices":[{"id":"AA:..","name":"KICKR"}]}
//! {"t_ms":1040,"device":"AA:..","kind":"connected"}
//! {"t_ms":1042,"device":"AA:..","kind":"notification","service":"00001818-0000-1000-8000-00805f9b34fb","characteristic":"00002a63-0000-1000-8000-00805f9b34fb","data":"2300fa00"}
//! ```
//!
//! `t_ms` is monotonic milliseconds since the session started. `kind` is
//! `notification`, `indication`, `read` or `write` (with `service`,
//! `characteristic` and `data`, the payload in lowercase hexadecimal; a write
//! is recorded when attempted), or `connected`, `lost`, `reconnected`. The
//! traffic of setting a connection up may precede its `connected` record.

use std::fs::{File, OpenOptions};
use std::io::{self, BufRead, Read, Seek, SeekFrom, Write};
use std::path::Path;

use coach_core::units::Instant;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::event::{DeviceEvent, Direction, Notice};
use crate::transport::CharacteristicId;

/// Value of the header's `format` field.
pub const FORMAT: &str = "coach-capture";
/// Version written by this build.
pub const VERSION: u32 = 2;

/// A device named in a session header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CapturedDevice {
    /// Its id.
    pub id: String,
    /// Its name, possibly empty.
    pub name: String,
}

/// The header of a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Header {
    /// Always [`FORMAT`].
    pub format: String,
    /// Format version.
    pub version: u32,
    /// Devices of the session.
    pub devices: Vec<CapturedDevice>,
}

/// What a record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Kind {
    /// Notified by the device.
    Notification,
    /// Indicated by the device.
    Indication,
    /// Read from the device.
    Read,
    /// Written to the device.
    Write,
    /// The device became ready.
    Connected,
    /// The link was lost.
    Lost,
    /// The device became ready again.
    Reconnected,
}

/// One line after the header.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Record {
    /// Milliseconds on the session clock.
    pub t_ms: u64,
    /// Device id.
    pub device: String,
    /// What happened.
    pub kind: Kind,
    /// Service UUID, for traffic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub service: Option<Uuid>,
    /// Characteristic UUID, for traffic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub characteristic: Option<Uuid>,
    /// Payload in hexadecimal, for traffic.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub data: Option<String>,
}

impl Record {
    /// The payload bytes, if there are any.
    #[must_use]
    pub fn payload(&self) -> Option<Vec<u8>> {
        from_hex(self.data.as_deref()?)
    }
}

/// Lowercase hexadecimal.
#[must_use]
pub fn to_hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

/// Inverse of [`to_hex`].
#[must_use]
pub fn from_hex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) || !text.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(text.get(i..i + 2)?, 16).ok())
        .collect()
}

/// Writes one session.
pub struct CaptureWriter<W: Write> {
    out: W,
}

/// Opens a capture file for appending, ending first a line left unfinished by
/// a crash.
///
/// # Errors
///
/// If the file cannot be opened, read or written.
pub fn open_for_append(path: &Path) -> io::Result<File> {
    let mut file = OpenOptions::new()
        .create(true)
        .read(true)
        .append(true)
        .open(path)?;
    if file.seek(SeekFrom::End(0))? > 0 {
        file.seek(SeekFrom::End(-1))?;
        let mut last = [0];
        file.read_exact(&mut last)?;
        if last != *b"\n" {
            file.write_all(b"\n")?;
        }
    }
    Ok(file)
}

impl<W: Write> CaptureWriter<W> {
    /// Writes the header.
    ///
    /// # Errors
    ///
    /// If writing fails.
    pub fn new(out: W, devices: Vec<CapturedDevice>) -> io::Result<Self> {
        let mut writer = Self { out };
        writer.line(&Header {
            format: FORMAT.to_owned(),
            version: VERSION,
            devices,
        })?;
        Ok(writer)
    }

    fn traffic(
        &mut self,
        at: Instant,
        device: &str,
        kind: Kind,
        id: CharacteristicId,
        payload: &[u8],
    ) -> io::Result<()> {
        self.line(&Record {
            t_ms: at.0,
            device: device.to_owned(),
            kind,
            service: Some(id.service),
            characteristic: Some(id.characteristic),
            data: Some(to_hex(payload)),
        })
    }

    fn link(&mut self, at: Instant, device: &str, kind: Kind) -> io::Result<()> {
        self.line(&Record {
            t_ms: at.0,
            device: device.to_owned(),
            kind,
            service: None,
            characteristic: None,
            data: None,
        })
    }

    /// Records an event of the device `device`, if it is one that captures
    /// keep. Returns whether something was written.
    ///
    /// # Errors
    ///
    /// If writing fails.
    pub fn event(&mut self, device: &str, event: &DeviceEvent) -> io::Result<bool> {
        match event {
            DeviceEvent::Raw {
                at,
                direction,
                characteristic,
                payload,
                ..
            } => {
                let kind = match direction {
                    Direction::Notification => Kind::Notification,
                    Direction::Indication => Kind::Indication,
                    Direction::Read => Kind::Read,
                    Direction::Write => Kind::Write,
                };
                self.traffic(*at, device, kind, *characteristic, payload)?;
            }
            DeviceEvent::Notice { at, notice, .. } => {
                let kind = match notice {
                    Notice::Connected => Kind::Connected,
                    Notice::Lost => Kind::Lost,
                    Notice::Reconnected => Kind::Reconnected,
                    _ => return Ok(false),
                };
                self.link(*at, device, kind)?;
            }
            DeviceEvent::Sample(_) | DeviceEvent::Battery { .. } | DeviceEvent::Button { .. } => {
                return Ok(false);
            }
        }
        Ok(true)
    }

    /// One whole line per write, so that a crash loses at most the last one.
    fn line(&mut self, value: &impl Serialize) -> io::Result<()> {
        let mut line = serde_json::to_vec(value)?;
        line.push(b'\n');
        self.out.write_all(&line)?;
        self.out.flush()
    }
}

/// A session read back.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CaptureSession {
    /// Its header.
    pub header: Header,
    /// Its records, in order.
    pub records: Vec<Record>,
}

/// A capture file read back.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Capture {
    /// Its sessions.
    pub sessions: Vec<CaptureSession>,
    /// What was skipped.
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
#[serde(untagged)]
enum Line {
    Record(Record),
    Header(Header),
}

/// Reads a capture file. A torn line (cut short by a crash) is skipped with a
/// warning.
///
/// # Errors
///
/// If reading fails, a whole line is not understood, or the version is not the
/// current one.
pub fn read(input: impl BufRead) -> io::Result<Capture> {
    let invalid = |message: String| io::Error::new(io::ErrorKind::InvalidData, message);
    let mut capture = Capture::default();
    for (number, line) in input.split(b'\n').enumerate() {
        let number = number + 1;
        match serde_json::from_slice(&line?) {
            Ok(Line::Header(header)) => {
                if header.format != FORMAT || header.version != VERSION {
                    return Err(invalid(format!(
                        "unsupported capture {} version {}",
                        header.format, header.version
                    )));
                }
                capture.sessions.push(CaptureSession {
                    header,
                    records: Vec::new(),
                });
            }
            Ok(Line::Record(record)) => capture
                .sessions
                .last_mut()
                .ok_or_else(|| invalid("record before the header".into()))?
                .records
                .push(record),
            Err(error) if error.is_syntax() || error.is_eof() => capture
                .warnings
                .push(format!("line {number} skipped, it is incomplete: {error}")),
            Err(error) => return Err(invalid(format!("line {number}: {error}"))),
        }
    }
    Ok(capture)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_session_appended_after_a_torn_line_is_read() {
        let path = std::env::temp_dir().join(format!("coach-torn-{}.jsonl", std::process::id()));
        let _ = std::fs::remove_file(&path);
        let device = CapturedDevice {
            id: "AA".into(),
            name: "x".into(),
        };
        let id = CharacteristicId::standard(0x1818, 0x2A63);
        for session in 0..2 {
            let file = open_for_append(&path).unwrap();
            let mut writer = CaptureWriter::new(file, vec![device.clone()]).unwrap();
            writer
                .traffic(Instant(5), "AA", Kind::Notification, id, &[0, 255])
                .unwrap();
            writer.link(Instant(6), "AA", Kind::Lost).unwrap();
            if session == 0 {
                // The crash.
                let mut file = OpenOptions::new().append(true).open(&path).unwrap();
                file.write_all(b"{\"t_ms\":7,\"dev").unwrap();
            }
        }
        let text = std::fs::read(&path).unwrap();
        std::fs::remove_file(&path).unwrap();
        let capture = read(text.as_slice()).unwrap();
        assert_eq!(capture.warnings.len(), 1, "{:?}", capture.warnings);
        assert_eq!(capture.sessions.len(), 2);
        for session in &capture.sessions {
            assert_eq!(session.records.len(), 2);
            assert_eq!(session.records[0].payload(), Some(vec![0, 255]));
            assert_eq!(session.records[0].service, Some(id.service));
            assert_eq!(session.records[1].kind, Kind::Lost);
        }
    }

    #[test]
    fn other_versions_are_refused() {
        let old = br#"{"format":"coach-capture","version":1,"devices":[]}"#;
        assert!(read(old.as_slice()).is_err());
    }

    #[test]
    fn hex() {
        assert_eq!(to_hex(&[0x0a, 0xf0]), "0af0");
        assert_eq!(from_hex("0AF0"), Some(vec![0x0a, 0xf0]));
        assert_eq!(from_hex("a"), None);
        assert_eq!(from_hex("zz"), None);
        assert_eq!(from_hex("+1"), None);
    }
}
