//! The messages of a trainer that takes a gear ratio and does the gears itself, over the
//! same service as the Click. Zwift publishes none of this: it is what others have seen or
//! written (above all the articles on makinolo.com and the code of
//! github.com/cagnulein/qdomyos-zwift), and none of it has
//! been tried by us on a trainer. Nothing in a ride uses it: only the trial of
//! `coach gears-probe`.
//!
//! What can be written is narrow on purpose. A [`Ratio`] or an [`Incline`] outside the
//! trial's limits cannot be made, and there is no way to ask for a power.

use coach_core::codec::CodecError;
use uuid::Uuid;

use super::message::{HELLO, Value, all_fields, put_number};
use super::{ANSWERS, COMMANDS, EVENTS, NEW_SERVICE, SERVICE};
use crate::transport::{CharacteristicId, Service, WriteKind, uuid16};

/// The smallest and the largest ratio that is ever written, times 10 000.
///
/// The largest stays 3.5 although a large chainring is harder (50 on 14 is 3.57, 52 on 14
/// 3.71): nobody knows what a firmware makes of a ratio, and 3.5 already takes 200 W at
/// about 71 rpm on a level road. Such a bicycle is told 3.5 as its neutral gear, easier than
/// its own, and the trial tries no harder one.
const RATIOS: (u32, u32) = (7_500, 35_000);
/// The steepest slope that is ever written, up or down, in hundredths of a percent.
const INCLINE: i32 = 200;
/// The two bytes that some add to the hello.
const HELLO_TAIL: [u8; 2] = [0x02, 0x01];
/// What one project writes after the hello. Its meaning is unknown, perhaps how much the
/// trainer is to log.
const LOG_LEVEL: [u8; 3] = [0x41, 0x08, 0x05];

const REQUEST: u8 = 0x00;
const RIDING: u8 = 0x03;
const COMMAND: u8 = 0x04;
const LOG: u8 = 0x2A;
const INFO: u8 = 0x3C;
/// Seen by one project as the answer to a write: 0 taken, 4 not understood.
const WRITE_ANSWER: u8 = 0x3E;

/// Whether a write to this characteristic only asks for something. Of nothing else is it known
/// that it leaves the trainer's load alone.
#[must_use]
pub fn is_request(id: CharacteristicId, data: &[u8]) -> bool {
    id.characteristic == COMMANDS && matches!(Command::parse(data), Some(Command::Request(_)))
}

/// Where the service of a trainer is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct TrainerService {
    /// Notifies riding data and log lines.
    pub events: CharacteristicId,
    /// Takes the commands.
    pub commands: CharacteristicId,
    /// Indicates the answers to them.
    pub answers: CharacteristicId,
    /// How the commands are written.
    pub write_kind: WriteKind,
}

/// The service, if there is one with all three of its characteristics.
#[must_use]
pub fn find(services: &[Service]) -> Option<TrainerService> {
    services
        .iter()
        .filter(|service| [SERVICE, uuid16(NEW_SERVICE)].contains(&service.uuid))
        .find_map(|service| {
            let find = |wanted: Uuid| service.characteristics.iter().find(|c| c.uuid == wanted);
            let id = |characteristic| CharacteristicId {
                service: service.uuid,
                characteristic,
            };
            find(EVENTS)?;
            find(ANSWERS)?;
            let commands = find(COMMANDS)?;
            Some(TrainerService {
                events: id(EVENTS),
                commands: id(COMMANDS),
                answers: id(ANSWERS),
                write_kind: if commands.properties.write_without_response {
                    WriteKind::WithoutResponse
                } else {
                    WriteKind::WithResponse
                },
            })
        })
}

/// A gear ratio that may be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Ratio(u32);

impl Ratio {
    /// The smallest that may be written.
    pub const LEAST: Self = Self(RATIOS.0);
    /// The largest.
    pub const MOST: Self = Self(RATIOS.1);

    /// From ten-thousandths, as on the wire; none outside the limits.
    #[must_use]
    pub fn from_wire(value: u32) -> Option<Self> {
        (RATIOS.0..=RATIOS.1)
            .contains(&value)
            .then_some(Self(value))
    }

    /// The nearest to this ratio; none outside the limits or if it is no number.
    #[must_use]
    pub fn new(ratio: f64) -> Option<Self> {
        let value = (ratio * 10_000.0).round();
        (value.is_finite() && value >= 0.0 && value <= f64::from(u32::MAX))
            .then_some(value as u32)
            .and_then(Self::from_wire)
    }

    /// The nearest that may be written; none of no number.
    #[must_use]
    pub fn clamped(ratio: f64) -> Option<Self> {
        let limits = (Self::LEAST.value(), Self::MOST.value());
        (!ratio.is_nan())
            .then(|| Self::new(ratio.clamp(limits.0, limits.1)))
            .flatten()
    }

    /// Turns of the wheel for one of the cranks.
    #[must_use]
    pub fn value(self) -> f64 {
        f64::from(self.0) / 10_000.0
    }

    /// As on the wire.
    #[must_use]
    pub fn wire(self) -> u32 {
        self.0
    }
}

/// A slope that may be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Incline(i32);

impl Incline {
    /// A level road.
    pub const LEVEL: Self = Self(0);

    /// The nearest to this many percent; none outside the limits or if it is no number.
    #[must_use]
    pub fn new(percent: f64) -> Option<Self> {
        let value = (percent * 100.0).round();
        let limit = f64::from(INCLINE);
        (-limit..=limit)
            .contains(&value)
            .then_some(Self(value as i32))
    }

    /// In percent.
    #[must_use]
    pub fn percent(self) -> f64 {
        f64::from(self.0) / 100.0
    }
}

/// A road: always without wind, with the air and rolling resistance that Zwift is said to
/// use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Road {
    /// Its slope.
    pub incline: Incline,
}

impl Road {
    /// The wind resistance told, times 10 000.
    const CWA: u32 = 5_100;
    /// The rolling resistance told, times 100 000.
    const CRR: u32 = 400;

    /// A level road.
    pub const LEVEL: Self = Self {
        incline: Incline::LEVEL,
    };
}

/// The masses the trainer is told.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Masses {
    /// In hundredths of a kilogram.
    bike: u32,
    /// In hundredths of a kilogram.
    rider: u32,
}

impl Masses {
    /// In kilograms; none for a mass that no bicycle or rider has.
    #[must_use]
    pub fn new(bike: f64, rider: f64) -> Option<Self> {
        let hundredths = |kg: f64, limits: std::ops::RangeInclusive<f64>| {
            limits.contains(&kg).then_some((kg * 100.0).round() as u32)
        };
        Some(Self {
            bike: hundredths(bike, 5.0..=25.0)?,
            rider: hundredths(rider, 30.0..=150.0)?,
        })
    }

    /// Of both together, in kilograms.
    #[must_use]
    pub fn total(self) -> f64 {
        f64::from(self.bike + self.rider) / 100.0
    }
}

/// What can be asked for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Info {
    /// What it is.
    General,
    /// All its settings.
    Settings,
    /// The stored gear ratio.
    Ratio,
}

impl Info {
    /// Its number on the wire.
    #[must_use]
    pub fn id(self) -> u64 {
        match self {
            Self::General => 0,
            Self::Settings => 512,
            Self::Ratio => 520,
        }
    }
}

/// Everything that can be written to the trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Command {
    /// Opens a session.
    Hello {
        /// With two more bytes, as some do.
        with_tail: bool,
    },
    /// What one project writes after the hello.
    LogLevel,
    /// Asks for something.
    Request(Info),
    /// The gear and the masses, or one of the two.
    Gear {
        /// The gear.
        ratio: Option<Ratio>,
        /// The masses.
        masses: Option<Masses>,
    },
    /// The road.
    Road(Road),
}

fn zigzag(value: i32) -> u64 {
    u64::from(((value << 1) ^ (value >> 31)).cast_unsigned())
}

fn unzigzag(value: u64) -> Option<i32> {
    let value = u32::try_from(value).ok()?;
    Some((value >> 1).cast_signed() ^ -(value & 1).cast_signed())
}

fn put_field(out: &mut Vec<u8>, field: u64, value: u64) {
    put_number(out, field << 3);
    put_number(out, value);
}

fn put_inner(out: &mut Vec<u8>, field: u64, inner: &[u8]) {
    put_number(out, (field << 3) | 2);
    put_number(out, inner.len() as u64);
    out.extend(inner);
}

/// The value of a field that is a number.
fn number_of(fields: &[(u64, Value<'_>)], wanted: u64) -> Option<u64> {
    fields.iter().find_map(|&(field, value)| match value {
        Value::Number(number) if field == wanted => Some(number),
        _ => None,
    })
}

/// The content of a field that holds bytes.
fn bytes_of<'a>(fields: &[(u64, Value<'a>)], wanted: u64) -> Option<&'a [u8]> {
    fields.iter().find_map(|&(field, value)| match value {
        Value::Bytes(bytes) if field == wanted => Some(bytes),
        _ => None,
    })
}

impl Command {
    /// The bytes to write.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        match *self {
            Self::Hello { with_tail } => {
                let tail: &[u8] = if with_tail { &HELLO_TAIL } else { &[] };
                [HELLO, tail].concat()
            }
            Self::LogLevel => LOG_LEVEL.to_vec(),
            Self::Request(info) => {
                let mut out = vec![REQUEST];
                put_field(&mut out, 1, info.id());
                out
            }
            Self::Gear { ratio, masses } => {
                let mut inner = Vec::new();
                if let Some(ratio) = ratio {
                    put_field(&mut inner, 2, ratio.wire().into());
                }
                if let Some(masses) = masses {
                    put_field(&mut inner, 4, masses.bike.into());
                    put_field(&mut inner, 5, masses.rider.into());
                }
                let mut out = vec![COMMAND];
                put_inner(&mut out, 5, &inner);
                out
            }
            Self::Road(road) => {
                let mut inner = Vec::new();
                put_field(&mut inner, 1, zigzag(0));
                put_field(&mut inner, 2, zigzag(road.incline.0));
                put_field(&mut inner, 3, Road::CWA.into());
                put_field(&mut inner, 4, Road::CRR.into());
                let mut out = vec![COMMAND];
                put_inner(&mut out, 4, &inner);
                out
            }
        }
    }

    /// Reads bytes as one of these commands: none for anything else, a power target or a
    /// ratio outside the limits among it.
    #[must_use]
    pub fn parse(data: &[u8]) -> Option<Self> {
        let command = if let Some(tail) = data.strip_prefix(HELLO) {
            Self::Hello {
                with_tail: !tail.is_empty(),
            }
        } else {
            match data.split_first()? {
                (&REQUEST, body) => {
                    let id = number_of(&all_fields(body).ok()?, 1)?;
                    let all = [Info::General, Info::Settings, Info::Ratio];
                    Self::Request(all.into_iter().find(|info| info.id() == id)?)
                }
                (&COMMAND, body) => Self::parse_command(&all_fields(body).ok()?)?,
                _ if data == LOG_LEVEL => Self::LogLevel,
                _ => return None,
            }
        };
        // Only what would be written exactly so.
        (command.encode() == data).then_some(command)
    }

    fn parse_command(fields: &[(u64, Value<'_>)]) -> Option<Self> {
        if let Some(inner) = bytes_of(fields, 4) {
            let inner = all_fields(inner).ok()?;
            let incline = unzigzag(number_of(&inner, 2)?)?;
            return Some(Self::Road(Road {
                incline: Incline::new(f64::from(incline) / 100.0)?,
            }));
        }
        let inner = all_fields(bytes_of(fields, 5)?).ok()?;
        let small = |field| number_of(&inner, field).and_then(|v| u32::try_from(v).ok());
        let ratio = match small(2) {
            Some(value) => Some(Ratio::from_wire(value)?),
            None => None,
        };
        let masses = match (small(4), small(5)) {
            (Some(bike), Some(rider)) => Some(Masses { bike, rider }),
            (None, None) => None,
            _ => return None,
        };
        Some(Self::Gear { ratio, masses })
    }

    /// What it is, in words for the person who is about to have it written.
    #[must_use]
    pub fn describe(&self) -> String {
        let masses = |masses: Masses| {
            format!(
                "bicycle {:.2} kg and rider {:.2} kg",
                f64::from(masses.bike) / 100.0,
                f64::from(masses.rider) / 100.0
            )
        };
        match *self {
            Self::Hello { with_tail: false } => "the hello that opens a session".to_owned(),
            Self::Hello { with_tail: true } => "the hello with two more bytes".to_owned(),
            Self::LogLevel => "a message whose meaning is unknown (perhaps the log level)".into(),
            Self::Request(info) => match info {
                Info::General => "a request for its general information".to_owned(),
                Info::Settings => "a request for its settings".to_owned(),
                Info::Ratio => "a request for the stored gear ratio".to_owned(),
            },
            Self::Gear {
                ratio: Some(ratio),
                masses: None,
            } => format!("the gear ratio {:.3}", ratio.value()),
            Self::Gear {
                ratio: Some(ratio),
                masses: Some(both),
            } => format!("the gear ratio {:.3}, {}", ratio.value(), masses(both)),
            Self::Gear {
                ratio: None,
                masses: Some(both),
            } => masses(both),
            Self::Gear {
                ratio: None,
                masses: None,
            } => "nothing about the gear".to_owned(),
            Self::Road(road) => format!(
                "a road of {:+.2} % without wind (wind resistance 0.51, rolling 0.004)",
                road.incline.percent()
            ),
        }
    }
}

/// What a trainer's riding data says. Its units, but for power and cadence, are not
/// settled: they are kept as numbers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Riding {
    /// In watts.
    pub power: Option<u64>,
    /// In rpm.
    pub cadence: Option<u64>,
    /// Hundredths of a unit of speed, km/h or m/s.
    pub speed: Option<u64>,
    /// Relayed from a strap.
    pub heart_rate: Option<u64>,
    /// Every other field, by its number: 5 seems to grow with the flywheel's speed, 6 may
    /// be the real gear times 10 000.
    pub other: Vec<(u64, u64)>,
}

impl Riding {
    /// The field with this number among the unnamed ones.
    #[must_use]
    pub fn field(&self, number: u64) -> Option<u64> {
        self.other.iter().find(|(n, _)| *n == number).map(|f| f.1)
    }

    /// As a trainer sends it.
    #[must_use]
    pub fn encode(&self) -> Vec<u8> {
        let mut out = vec![RIDING];
        let named = [self.power, self.cadence, self.speed, self.heart_rate];
        for (field, value) in (1..).zip(named) {
            if let Some(value) = value {
                put_field(&mut out, field, value);
            }
        }
        for &(field, value) in &self.other {
            put_field(&mut out, field, value);
        }
        out
    }
}

/// An answer to a request.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Answer {
    /// Which request.
    pub id: u64,
    /// The stored gear ratio times 10 000, if the answer holds one.
    pub ratio: Option<u64>,
}

impl Answer {
    /// As a trainer sends one about its gear ratio.
    #[must_use]
    pub fn encode_ratio(id: u64, ratio: u64) -> Vec<u8> {
        let mut settings = Vec::new();
        put_field(&mut settings, 8, ratio);
        let mut content = Vec::new();
        put_inner(&mut content, 1, &settings);
        let mut out = vec![INFO];
        put_field(&mut out, 1, id);
        put_inner(&mut out, 2, &content);
        out
    }
}

/// What a trainer says.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Message {
    /// The answer to the hello, with what follows the word.
    Hello(Vec<u8>),
    /// The riding data.
    Riding(Riding),
    /// The answer to a request.
    Answer(Answer),
    /// A line of the firmware's log: what in it can be read as text.
    Log(String),
    /// What may be the answer to a write: its bytes after the opcode.
    WriteAnswer(Vec<u8>),
    /// Anything else, whole.
    Unknown(Vec<u8>),
}

/// The runs of text in a message whose form is not known.
fn text(data: &[u8]) -> String {
    let runs = data.split(|byte| !(b' '..=b'~').contains(byte));
    let runs = runs.filter(|run| run.len() > 2);
    let runs: Vec<_> = runs.map(String::from_utf8_lossy).collect();
    runs.join(" ")
}

impl Message {
    /// Decodes what a trainer sent. An opcode that is not known is no error: it comes back
    /// as [`Unknown`](Self::Unknown).
    ///
    /// # Errors
    ///
    /// If a message of a known kind is malformed.
    pub fn parse(data: &[u8]) -> Result<Self, CodecError> {
        if let Some(tail) = data.strip_prefix(HELLO) {
            return Ok(Self::Hello(tail.to_vec()));
        }
        let Some((&opcode, body)) = data.split_first() else {
            return Err(CodecError::Truncated { needed: 1, len: 0 });
        };
        Ok(match opcode {
            RIDING => {
                let mut riding = Riding::default();
                for (field, value) in all_fields(body)? {
                    let Value::Number(value) = value else {
                        return Err(CodecError::Invalid {
                            field: "riding data",
                            value: u32::try_from(field).unwrap_or(u32::MAX),
                        });
                    };
                    match field {
                        1 => riding.power = Some(value),
                        2 => riding.cadence = Some(value),
                        3 => riding.speed = Some(value),
                        4 => riding.heart_rate = Some(value),
                        _ => riding.other.push((field, value)),
                    }
                }
                Self::Riding(riding)
            }
            INFO => {
                let fields = all_fields(body)?;
                let Some(id) = number_of(&fields, 1) else {
                    return Err(CodecError::Invalid {
                        field: "answer without a number",
                        value: 0,
                    });
                };
                let mut ratio = None;
                // The settings lie two messages deep; only theirs are read.
                if (id == Info::Settings.id() || id == Info::Ratio.id())
                    && let Some(content) = bytes_of(&fields, 2)
                    && let Some(settings) = bytes_of(&all_fields(content)?, 1)
                {
                    ratio = number_of(&all_fields(settings)?, 8);
                }
                Self::Answer(Answer { id, ratio })
            }
            LOG => Self::Log(text(body)),
            WRITE_ANSWER => Self::WriteAnswer(body.to_vec()),
            _ => Self::Unknown(data.to_vec()),
        })
    }
}

/// Wheel circumference that the estimate assumes, in metres.
const CIRCUMFERENCE: f64 = 2.105;

/// The speed of the bicycle that this app would reckon with, in m/s.
#[must_use]
pub fn estimated_speed(ratio: f64, cadence: f64) -> f64 {
    cadence / 60.0 * ratio * CIRCUMFERENCE
}

/// What this app's model of a bicycle takes to ride this road in this gear at this cadence,
/// in watts. An **approximation**: what the firmware computes is not known.
#[must_use]
pub fn estimated_power(ratio: f64, cadence: f64, mass: f64, incline: f64) -> f64 {
    let speed = estimated_speed(ratio, cadence);
    let slope = incline / 100.0 + f64::from(Road::CRR) / 100_000.0;
    let air = 0.5 * f64::from(Road::CWA) / 10_000.0;
    ((mass * 9.806_65 * slope + air * speed * speed) * speed).max(0.0)
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests {
    use super::*;
    use crate::capture::from_hex;

    fn hex(text: &str) -> Vec<u8> {
        from_hex(&text.replace(' ', "")).unwrap()
    }

    fn gear(ratio: f64, masses: Option<Masses>) -> Command {
        Command::Gear {
            ratio: Ratio::new(ratio),
            masses,
        }
    }

    fn road(percent: f64) -> Command {
        Command::Road(Road {
            incline: Incline::new(percent).unwrap(),
        })
    }

    #[test]
    fn the_commands_of_the_note_are_written_and_read_byte_for_byte() {
        let masses = Masses::new(8.31, 85.0);
        for (bytes, command) in [
            ("52 69 64 65 4f 6e", Command::Hello { with_tail: false }),
            (
                "52 69 64 65 4f 6e 02 01",
                Command::Hello { with_tail: true },
            ),
            ("41 08 05", Command::LogLevel),
            ("00 08 00", Command::Request(Info::General)),
            ("00 08 80 04", Command::Request(Info::Settings)),
            ("00 08 88 04", Command::Request(Info::Ratio)),
            ("04 2a 03 10 8c 60", gear(1.23, None)),
            ("04 2a 04 10 88 ea 01", gear(2.996, None)),
            ("04 2a 04 10 c0 bb 01", gear(2.4, None)),
            ("04 2a 0a 10 c0 bb 01 20 bf 06 28 b4 42", gear(2.4, masses)),
            ("04 22 0a 08 00 10 00 18 ec 27 20 90 03", road(0.0)),
            ("04 22 0b 08 00 10 90 03 18 ec 27 20 90 03", road(2.0)),
            ("04 22 0b 08 00 10 c7 01 18 ec 27 20 90 03", road(-1.0)),
        ] {
            assert_eq!(command.encode(), hex(bytes), "{bytes}");
            assert_eq!(Command::parse(&hex(bytes)), Some(command), "{bytes}");
        }
    }

    #[test]
    fn a_power_target_is_no_command_of_ours() {
        // 150 W, from the note: never written, and not read as anything.
        assert_eq!(Command::parse(&hex("04 18 96 01")), None);
    }

    #[test]
    fn a_ratio_or_a_slope_outside_the_limits_cannot_be_made() {
        for ratio in [0.0, 0.7499, 3.5001, 5.49, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(Ratio::new(ratio), None, "{ratio}");
        }
        assert_eq!(Ratio::new(0.75), Some(Ratio::LEAST));
        assert_eq!(Ratio::new(3.5), Some(Ratio::MOST));
        assert_eq!(Ratio::clamped(9.0), Some(Ratio::MOST));
        assert_eq!(Ratio::clamped(f64::NAN), None);
        for percent in [-2.01, 2.01, 16.0, f64::NAN] {
            assert_eq!(Incline::new(percent), None, "{percent}");
        }
        // 5.49, the hardest of Zwift's.
        let mut hard = vec![0x04, 0x2a, 0x04, 0x10];
        put_number(&mut hard, 54_900);
        assert_eq!(Command::parse(&hard), None);
        assert_eq!(Masses::new(8.0, 400.0), None);
    }

    #[test]
    fn the_riding_data_of_the_note_keeps_every_field() {
        let bytes = hex("03 08 3d 10 35 18 f0 01 20 00 28 93 7f 30 88 ea 01");
        let Message::Riding(riding) = Message::parse(&bytes).unwrap() else {
            panic!("not riding data");
        };
        assert_eq!((riding.power, riding.cadence), (Some(61), Some(53)));
        assert_eq!((riding.speed, riding.heart_rate), (Some(240), Some(0)));
        assert_eq!(riding.other, [(5, 16_275), (6, 29_960)]);
        assert_eq!(riding.encode(), bytes);
    }

    #[test]
    fn the_answer_about_the_ratio_is_read() {
        let bytes = hex("3c 08 88 04 12 05 0a 03 40 8c 60");
        let answer = Answer {
            id: 520,
            ratio: Some(12_300),
        };
        assert_eq!(Message::parse(&bytes), Ok(Message::Answer(answer)));
        assert_eq!(Answer::encode_ratio(520, 12_300), bytes);
    }

    #[test]
    fn what_is_not_known_is_kept_whole() {
        for bytes in [&[0x19, 0x10, 0x50][..], &[0x15], &[0xff, 0x05, 0x00]] {
            assert_eq!(Message::parse(bytes), Ok(Message::Unknown(bytes.to_vec())));
        }
        let log = [&[LOG, 0x12, 0x0a][..], b"RIDE_ON(0)"].concat();
        assert_eq!(Message::parse(&log), Ok(Message::Log("RIDE_ON(0)".into())));
        assert_eq!(
            Message::parse(&hex("3e 08 04")),
            Ok(Message::WriteAnswer(vec![8, 4]))
        );
        assert_eq!(
            Message::parse(b"RideOn\x02\x02"),
            Ok(Message::Hello(vec![2, 2]))
        );
    }

    #[test]
    fn what_is_cut_off_is_an_error_and_never_a_panic() {
        for whole in [
            "03 08 3d 10 35 18 f0 01 20 00 28 93 7f 30 88 ea 01",
            "3c 08 88 04 12 05 0a 03 40 8c 60",
            "04 2a 0a 10 c0 bb 01 20 bf 06 28 b4 42",
            "04 22 0b 08 00 10 90 03 18 ec 27 20 90 03",
        ] {
            let whole = hex(whole);
            for end in 0..whole.len() {
                let _ = Message::parse(&whole[..end]);
                let _ = Command::parse(&whole[..end]);
            }
        }
        assert!(Message::parse(&hex("03 08")).is_err());
        assert!(Message::parse(&hex("3c 08 88 04 12 05 0a")).is_err());
        assert!(Message::parse(&hex("3c")).is_err());
        assert!(Message::parse(&[]).is_err());
    }

    #[test]
    fn the_service_needs_all_three_characteristics() {
        let service = |uuid, characteristics: &[Uuid]| Service {
            uuid,
            characteristics: characteristics
                .iter()
                .map(|&uuid| crate::transport::Characteristic {
                    uuid,
                    properties: crate::transport::Properties::default(),
                })
                .collect(),
        };
        let all = [EVENTS, COMMANDS, ANSWERS];
        assert!(find(&[service(uuid16(NEW_SERVICE), &all)]).is_some());
        assert!(find(&[service(SERVICE, &all)]).is_some());
        assert!(find(&[service(SERVICE, &all[..2])]).is_none());
        assert!(find(&[service(uuid16(0x1826), &all)]).is_none());
    }
}
