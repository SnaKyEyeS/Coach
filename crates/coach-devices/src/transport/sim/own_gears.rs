//! The vendor side of a simulated trainer that does the gears itself.
//!
//! **A guess, not a model of any firmware.** It answers as others have described, and what it
//! brakes is this app's own estimate of a bicycle in that gear. What a real trainer does with
//! a ratio is not known; above all, this one forgets nothing and ramps nothing.

use uuid::Uuid;

use super::rider::Rider;
use crate::transport::{Characteristic, CharacteristicId, Properties, Service, uuid16};
use crate::zwift::trainer::{Answer, Command, Info, Riding, estimated_power, estimated_speed};
use crate::zwift::{ANSWERS, COMMANDS, EVENTS, NEW_SERVICE};

/// How such a trainer behaves.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OwnGears {
    /// The resistance follows the ratio and the road, and it reads the ratio back.
    Obeys,
    /// It reads the ratio back and the resistance does not change.
    Ignores,
    /// It answers the hello and then says nothing more.
    FallsSilent,
    /// It drops the link when a ratio arrives.
    Drops,
    /// It reads every ratio back, and the resistance follows only from the second one on.
    ObeysFromTheSecond,
    /// It takes a smaller ratio for a harder gear: right in its real gear, and wrong by as much
    /// on the other side of it everywhere else.
    Inverts,
}

/// The real gear of the simulated trainer times 10 000, 42 on 14.
const REAL_GEAR: u32 = 30_000;
/// Until it is told the masses.
const MASS: f64 = 83.0;
/// Its brake follows a gear at once, as is said: only the legs take this time.
const LAG_SECONDS: f64 = 1.0;

/// The road that its brake follows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct OwnRoad {
    /// Turns of the wheel for one of the cranks that the brake reckons with.
    ratio: f64,
    incline: f64,
    mass: f64,
    gain: f64,
    /// How soon the brake follows, as a time constant in seconds.
    pub(super) lag: f64,
}

impl OwnRoad {
    pub(super) fn power(&self, cadence: f64) -> f64 {
        self.gain * estimated_power(self.ratio, cadence, self.mass, self.incline)
    }
}

/// What a command sets off.
#[derive(Default)]
pub(super) struct Reaction {
    pub(super) events: Vec<Vec<u8>>,
    pub(super) answer: Option<Vec<u8>>,
    pub(super) drops: bool,
}

pub(super) struct Vendor {
    behaviour: OwnGears,
    greeted: bool,
    /// The ratio it was told, times 10 000; 0 for none.
    stored: u32,
    incline: f64,
    mass: f64,
    pub(super) real_gear: u32,
    pub(super) harder_gain: f64,
    /// It reckons with a gear so many times as hard as the one it is told.
    pub(super) factor: f64,
    /// It brakes for a slope so many times as steep as the one it is told.
    pub(super) slope_factor: f64,
    /// How soon its brake follows, as a time constant in seconds.
    pub(super) lag: f64,
    /// It sends this every second beside its riding data.
    pub(super) chatter: Option<Vec<u8>>,
    /// So many of the next writes never arrive. Nobody is told: they need no response.
    pub(super) lost_writes: u32,
    /// How many ratios it has been told.
    ratios: u32,
    /// Every write it has had.
    pub(super) writes: Vec<Vec<u8>>,
}

fn id(characteristic: Uuid) -> CharacteristicId {
    CharacteristicId {
        service: uuid16(NEW_SERVICE),
        characteristic,
    }
}

impl Vendor {
    pub(super) fn new(behaviour: OwnGears) -> Self {
        Self {
            behaviour,
            greeted: false,
            stored: 0,
            incline: 0.0,
            mass: MASS,
            real_gear: REAL_GEAR,
            harder_gain: 1.0,
            factor: 1.0,
            slope_factor: 1.0,
            lag: LAG_SECONDS,
            chatter: None,
            lost_writes: 0,
            ratios: 0,
            writes: Vec::new(),
        }
    }

    pub(super) fn service() -> Service {
        let offers = |uuid, properties| Characteristic { uuid, properties };
        let none = Properties::default();
        Service {
            uuid: uuid16(NEW_SERVICE),
            characteristics: vec![
                offers(
                    EVENTS,
                    Properties {
                        notify: true,
                        ..none
                    },
                ),
                offers(
                    COMMANDS,
                    Properties {
                        write_without_response: true,
                        ..none
                    },
                ),
                offers(
                    ANSWERS,
                    Properties {
                        indicate: true,
                        ..none
                    },
                ),
            ],
        }
    }

    pub(super) fn events() -> CharacteristicId {
        id(EVENTS)
    }

    pub(super) fn commands() -> CharacteristicId {
        id(COMMANDS)
    }

    pub(super) fn answers() -> CharacteristicId {
        id(ANSWERS)
    }

    fn is_silent(&self) -> bool {
        self.behaviour == OwnGears::FallsSilent
    }

    pub(super) fn command(&mut self, data: &[u8], rider: &mut Rider) -> Reaction {
        let mut reaction = Reaction::default();
        if self.lost_writes > 0 {
            self.lost_writes -= 1;
            return reaction;
        }
        self.writes.push(data.to_vec());
        let Some(command) = Command::parse(data) else {
            return reaction;
        };
        if let Command::Hello { .. } = command {
            self.greeted = true;
            reaction.answer = Some([b"RideOn".as_slice(), &[2, 2]].concat());
            if !self.is_silent() {
                let line = b"RIDE_ON(0)";
                reaction
                    .events
                    .push([&[0x2A, 0x12, line.len() as u8][..], line].concat());
            }
            return reaction;
        }
        if !self.greeted || self.is_silent() {
            return reaction;
        }
        match command {
            Command::Hello { .. } | Command::LogLevel => {}
            Command::Request(info) => {
                reaction.answer = Some(match info {
                    // A serial number, as a real one may give: nothing of it is to be kept.
                    Info::General => [
                        &[0x3C, 0x08, 0x00, 0x12, 0x12, 0x0A, 0x10][..],
                        b"SIM-SERIAL-12345",
                    ]
                    .concat(),
                    Info::Settings | Info::Ratio => {
                        Answer::encode_ratio(info.id(), self.stored.into())
                    }
                });
            }
            Command::Gear { ratio, masses } => {
                if let Some(masses) = masses {
                    self.mass = masses.total();
                }
                if let Some(ratio) = ratio {
                    if self.behaviour == OwnGears::Drops {
                        reaction.drops = true;
                        return reaction;
                    }
                    self.stored = ratio.wire();
                    self.ratios += 1;
                }
                self.brake(rider);
            }
            Command::Road(road) => {
                self.incline = road.incline.percent();
                self.brake(rider);
            }
        }
        reaction
    }

    fn brake(&self, rider: &mut Rider) {
        let applies = self.stored > 0
            && match self.behaviour {
                OwnGears::Obeys | OwnGears::Inverts => true,
                OwnGears::ObeysFromTheSecond => self.ratios > 1,
                OwnGears::Ignores | OwnGears::FallsSilent | OwnGears::Drops => false,
            };
        let (gear, factor) = if applies && self.behaviour == OwnGears::Inverts {
            let inverted = f64::from(self.real_gear).powi(2) / f64::from(self.stored);
            (inverted.round() as u32, self.factor)
        } else if applies {
            (self.stored, self.factor)
        } else {
            (self.real_gear, 1.0)
        };
        rider.own = Some(OwnRoad {
            ratio: f64::from(gear) / 10_000.0 * factor,
            incline: self.incline * self.slope_factor,
            mass: self.mass,
            lag: self.lag,
            gain: if gear > self.real_gear {
                self.harder_gain
            } else {
                1.0
            },
        });
    }

    /// The riding data of this second, if it sends any, with the cadence or without.
    pub(super) fn riding(&self, rider: &Rider, has_cadence: bool) -> Option<Vec<u8>> {
        if !self.greeted || self.is_silent() {
            return None;
        }
        let gear = rider
            .own
            .map_or(f64::from(self.real_gear) / 10_000.0, |o| o.ratio);
        let speed = estimated_speed(gear, rider.cadence) * 3.6;
        Some(
            Riding {
                power: Some(rider.power.max(0.0).round() as u64),
                cadence: has_cadence.then(|| rider.cadence.round() as u64),
                speed: Some((speed * 100.0).round() as u64),
                heart_rate: Some(0),
                other: vec![
                    (5, (rider.cadence * 305.0).round() as u64),
                    (6, self.real_gear.into()),
                ],
            }
            .encode(),
        )
    }
}
