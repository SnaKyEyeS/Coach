//! The gears of the bicycle, for rides with virtual shifting: which chainrings and which
//! cassette it has, common ones to choose from, and the gears that come of them.
//!
//! What is stored are the teeth, with the [`Bike`]. A name such as "50/34" or "11-speed" only
//! says which teeth are meant.

use std::sync::Arc;

use coach_core::gears::{Gear, Gears};
use coach_core::model::{Bike, Gearing};
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use crate::app::App;
use crate::command::Command;
use crate::error::{AppError, Result};
use crate::offer::{Action, Offer};
use crate::reply::{Reply, Watch};
use crate::rider::{assumed_bike, change_bike, default_bike};

/// The gears of the bicycle.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GearingState {
    /// All of it in words: "50/34 with 11-34, 11-speed".
    pub text: String,
    /// Whether it is only assumed: the rider has not said what he has.
    pub is_assumed: bool,
    /// The chainrings.
    pub chainrings: GearingPart,
    /// The cassette.
    pub cassette: GearingPart,
    /// The gears that are shifted through in synchro, the easiest first.
    pub gears: Arc<[GearLine]>,
    /// Those in a sentence or two: how many, from which to which, and where the chainring
    /// changes.
    pub gears_text: String,
    /// When a change counts, in a sentence.
    pub applies_text: String,
}

/// The chainrings, or the cassette.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct GearingPart {
    /// The teeth of each, the smallest first.
    pub teeth: Vec<u8>,
    /// It in words: "50/34", "11-34, 11-speed".
    pub text: String,
    /// Common ones, in groups. The one the bicycle has is chosen.
    pub presets: Arc<[GearingPresets]>,
    /// To have any others. The teeth are to be asked for. It is chosen if the bicycle has none
    /// of the presets.
    pub own: Option<Offer>,
    /// Fewest teeth one can have.
    pub teeth_min: u8,
    /// Most teeth.
    pub teeth_max: u8,
    /// How many there can be; one at least.
    pub count_max: usize,
    /// These limits in a sentence.
    pub limits_text: String,
}

/// Common chainrings or cassettes of one kind.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct GearingPresets {
    /// The kind: "2×", "11-speed".
    pub name: String,
    /// The presets, ready to be taken: "50/34", and beside it "Compact", or the teeth of a
    /// cassette.
    pub offers: Vec<Offer>,
}

/// One gear of the sequence.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct GearLine {
    /// Teeth of the chainring.
    pub front: u8,
    /// Teeth of the sprocket.
    pub rear: u8,
    /// Both: "50 × 17".
    pub text: String,
    /// Turns of the wheel for one of the cranks.
    pub ratio: f64,
    /// That: "2.94".
    pub ratio_text: String,
    /// How far a turn of the cranks takes the bicycle, in metres.
    pub development_m: f64,
    /// That: "6.3 m".
    pub development_text: String,
}

/// Presets in their groups, each with its name.
type Groups<Preset> = &'static [(&'static str, &'static [Preset])];

/// What they are called or used for, and their teeth.
const CHAINRINGS: Groups<(&str, &[u8])> = &[
    (
        "1×",
        &[
            ("Gravel", &[38]),
            ("Gravel", &[40]),
            ("Gravel", &[42]),
            ("Gravel", &[44]),
            ("Road", &[48]),
            ("Road", &[50]),
        ],
    ),
    (
        "2×",
        &[
            ("Gravel", &[30, 46]),
            ("Gravel", &[31, 48]),
            ("Wide-range road", &[35, 48]),
            ("Compact", &[34, 50]),
            ("Semi-compact", &[36, 52]),
            ("Standard", &[39, 53]),
            ("Racing", &[40, 54]),
        ],
    ),
    ("3×", &[("Road triple", &[30, 39, 50])]),
];

/// Those of Shimano, SRAM and Campagnolo, as their makers and shops list them (looked up on
/// 2026-12-24).
const CASSETTES: Groups<&[u8]> = &[
    (
        "11-speed",
        &[
            &[11, 12, 13, 14, 15, 16, 17, 19, 21, 23, 25],
            &[11, 12, 13, 14, 15, 17, 19, 21, 23, 25, 28],
            &[11, 12, 13, 14, 15, 17, 19, 21, 24, 27, 30],
            &[11, 12, 13, 14, 16, 18, 20, 22, 25, 28, 32],
            &[11, 13, 15, 17, 19, 21, 23, 25, 27, 30, 34],
        ],
    ),
    (
        "12-speed",
        &[
            &[10, 11, 12, 13, 14, 15, 16, 17, 19, 21, 24, 28],
            &[10, 11, 12, 13, 14, 15, 17, 19, 21, 24, 28, 33],
            &[10, 11, 12, 13, 15, 17, 19, 21, 24, 28, 32, 36],
            &[10, 11, 13, 15, 17, 19, 21, 24, 28, 32, 38, 44],
            &[10, 12, 14, 16, 18, 21, 24, 28, 33, 39, 45, 51],
            &[11, 12, 13, 14, 15, 16, 17, 19, 21, 24, 27, 30],
            &[11, 12, 13, 14, 15, 17, 19, 21, 24, 27, 30, 34],
            &[11, 12, 13, 14, 15, 17, 19, 21, 24, 28, 32, 36],
        ],
    ),
    (
        "13-speed",
        &[
            &[9, 10, 11, 12, 13, 14, 16, 18, 21, 25, 30, 36, 42],
            &[10, 11, 12, 13, 15, 17, 19, 21, 24, 28, 32, 38, 46],
        ],
    ),
];

/// The largest first, as they are called: "50/34".
fn chainrings_text(teeth: &[u8]) -> String {
    let teeth: Vec<String> = teeth.iter().rev().map(u8::to_string).collect();
    teeth.join("/")
}

/// "11-34".
fn cassette_range(teeth: &[u8]) -> String {
    match teeth {
        [] => String::new(),
        [one] => one.to_string(),
        [smallest, .., largest] => format!("{smallest}-{largest}"),
    }
}

fn cassette_text(teeth: &[u8]) -> String {
    match teeth.len() {
        1 => format!("{}, single speed", cassette_range(teeth)),
        speeds => format!("{}, {speeds}-speed", cassette_range(teeth)),
    }
}

/// Which of the two parts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Part {
    Chainrings,
    Cassette,
}

impl Part {
    fn one(self) -> &'static str {
        match self {
            Self::Chainrings => "chainring",
            Self::Cassette => "sprocket",
        }
    }

    fn most(self) -> usize {
        match self {
            Self::Chainrings => Gearing::MOST_CHAINRINGS,
            Self::Cassette => Gearing::MOST_SPROCKETS,
        }
    }

    fn teeth(self) -> (u8, u8) {
        match self {
            Self::Chainrings => Gearing::CHAINRING_TEETH,
            Self::Cassette => Gearing::SPROCKET_TEETH,
        }
        .into_inner()
    }

    fn limits(self) -> String {
        let (one, most, (low, high)) = (self.one(), self.most(), self.teeth());
        format!("1 to {most} {one}s, each with {low} to {high} teeth.")
    }

    fn command(self, teeth: &[u8]) -> Command {
        let teeth = teeth.iter().copied().map(u16::from).collect();
        match self {
            Self::Chainrings => Command::SetChainrings { teeth },
            Self::Cassette => Command::SetCassette { teeth },
        }
    }

    /// The teeth as they are stored, the smallest first, in whatever order they are given:
    /// chainrings are mostly called by the largest. Or what is wrong with them, in a sentence.
    fn read(self, given: &[u16]) -> std::result::Result<Vec<u8>, String> {
        let (one, most, (low, high)) = (self.one(), self.most(), self.teeth());
        if given.is_empty() {
            return Err(format!("There has to be at least one {one}."));
        }
        if given.len() > most {
            return Err(format!(
                "There can be {most} {one}s at most, not {}.",
                given.len()
            ));
        }
        let mut teeth = Vec::new();
        for &count in given {
            let real = u8::try_from(count).ok();
            match real.filter(|count| (low..=high).contains(count)) {
                Some(count) => teeth.push(count),
                None => {
                    return Err(format!("A {one} has {low} to {high} teeth, not {count}."));
                }
            }
        }
        teeth.sort_unstable();
        match teeth.windows(2).find(|pair| pair[0] == pair[1]) {
            Some(twice) => Err(format!("Two {one}s have {} teeth.", twice[0])),
            None => Ok(teeth),
        }
    }

    fn state(self, teeth: &[u8]) -> GearingPart {
        let preset = |label: String, about: String, of: &[u8]| Offer {
            is_chosen: of == teeth,
            about_text: Some(about),
            ..Offer::new(Action::Choose, label, self.command(of))
        };
        let presets: Vec<GearingPresets> = match self {
            Self::Chainrings => CHAINRINGS
                .iter()
                .map(|(name, sets)| GearingPresets {
                    name: (*name).to_owned(),
                    offers: sets
                        .iter()
                        .map(|(about, of)| preset(chainrings_text(of), (*about).to_owned(), of))
                        .collect(),
                })
                .collect(),
            Self::Cassette => CASSETTES
                .iter()
                .map(|(name, cassettes)| GearingPresets {
                    name: (*name).to_owned(),
                    offers: cassettes
                        .iter()
                        .map(|of| {
                            let teeth: Vec<String> = of.iter().map(u8::to_string).collect();
                            preset(cassette_range(of), teeth.join("-"), of)
                        })
                        .collect(),
                })
                .collect(),
        };
        let is_preset = presets
            .iter()
            .any(|group| group.offers.iter().any(|offer| offer.is_chosen));
        let (teeth_min, teeth_max) = self.teeth();
        GearingPart {
            teeth: teeth.to_vec(),
            text: match self {
                Self::Chainrings => chainrings_text(teeth),
                Self::Cassette => cassette_text(teeth),
            },
            presets: presets.into(),
            own: Some(Offer {
                is_chosen: !is_preset,
                about_text: Some(self.limits()),
                ..Offer::to_ask(Action::SetTeeth, "Other teeth")
            }),
            teeth_min,
            teeth_max,
            count_max: self.most(),
            limits_text: self.limits(),
        }
    }
}

/// "15 gears, from 34 × 34 to 50 × 11. The chainring changes between 34 × 17 and 50 × 23."
fn gears_text(gears: &[Gear]) -> String {
    let (first, last) = match gears {
        [] => return String::new(),
        [one] => return format!("One gear, {one}."),
        [first, .., last] => (first, last),
    };
    let changes: Vec<String> = gears
        .windows(2)
        .filter(|pair| pair[0].front != pair[1].front)
        .map(|pair| format!("between {} and {}", pair[0], pair[1]))
        .collect();
    let all = format!("{} gears, from {first} to {last}.", gears.len());
    if changes.is_empty() {
        all
    } else {
        format!("{all} The chainring changes {}.", changes.join(", and "))
    }
}

pub(crate) fn load(reader: &Reader<'_>) -> Result<GearingState> {
    let bike = default_bike(reader)?.map_or_else(assumed_bike, |bike| bike.data);
    Ok(of(&bike))
}

fn of(bike: &Bike) -> GearingState {
    let gearing = bike.gearing.clone().unwrap_or_else(Gearing::compact_road);
    let gears = Gears::new(&gearing);
    let circumference = f64::from(bike.wheel_circumference_mm) / 1000.0;
    let (chainrings, cassette) = (
        Part::Chainrings.state(&gearing.chainrings),
        Part::Cassette.state(&gearing.sprockets),
    );
    GearingState {
        text: format!("{} with {}", chainrings.text, cassette.text),
        is_assumed: bike.gearing.is_none(),
        chainrings,
        cassette,
        gears: gears
            .all()
            .iter()
            .map(|gear| {
                let development = gear.ratio() * circumference;
                GearLine {
                    front: gear.front,
                    rear: gear.rear,
                    text: gear.to_string(),
                    ratio: gear.ratio(),
                    ratio_text: format!("{:.2}", gear.ratio()),
                    development_m: development,
                    development_text: format!("{development:.1} m"),
                }
            })
            .collect(),
        gears_text: gears_text(gears.all()),
        applies_text: "A ride takes the gears when it starts: a change counts from the next one."
            .to_owned(),
    }
}

impl App {
    /// The gears of the bicycle.
    #[must_use]
    pub fn gearing(&self) -> Watch<GearingState> {
        self.core().states.gearing.watch()
    }

    /// Gives the bicycle chainrings with so many teeth, in any order. The cassette stays. A
    /// ride that is on keeps the gears it has.
    pub fn set_chainrings(&self, teeth: Vec<u16>) -> Reply<()> {
        self.set_part(Part::Chainrings, teeth)
    }

    /// The same for its cassette.
    pub fn set_cassette(&self, teeth: Vec<u16>) -> Reply<()> {
        self.set_part(Part::Cassette, teeth)
    }

    fn set_part(&self, part: Part, teeth: Vec<u16>) -> Reply<()> {
        self.submit(move |core| {
            let teeth = part.read(&teeth).map_err(AppError::Invalid)?;
            change_bike(core, |bike| {
                let gearing = bike.gearing.get_or_insert_with(Gearing::compact_road);
                match part {
                    Part::Chainrings => gearing.chainrings = teeth,
                    Part::Cassette => gearing.sprockets = teeth,
                }
            })
        })
    }
}

#[cfg(test)]
mod tests {
    use coach_core::problem::Validate as _;

    use super::*;

    #[test]
    fn every_preset_is_taken_as_it_is_and_named_after_its_teeth() {
        for (_, sets) in CHAINRINGS {
            for (_, teeth) in *sets {
                let bike = Bike {
                    gearing: Some(Gearing {
                        chainrings: teeth.to_vec(),
                        ..Gearing::compact_road()
                    }),
                    ..assumed_bike()
                };
                assert_eq!(bike.validate(), Ok(()));
            }
        }
        for (name, cassettes) in CASSETTES {
            for teeth in *cassettes {
                let bike = Bike {
                    gearing: Some(Gearing {
                        sprockets: teeth.to_vec(),
                        ..Gearing::compact_road()
                    }),
                    ..assumed_bike()
                };
                assert_eq!(bike.validate(), Ok(()));
                assert_eq!(*name, format!("{}-speed", teeth.len()));
                let state = Part::Cassette.state(teeth);
                let offers = state.presets.iter().flat_map(|group| &group.offers);
                assert_eq!(offers.filter(|offer| offer.is_chosen).count(), 1);
                assert!(state.own.is_some_and(|own| !own.is_chosen));
            }
        }
        assert!(!Part::Chainrings.state(&[34, 50]).text.is_empty());
    }

    #[test]
    fn what_cannot_be_is_said_in_words() {
        let rings = |teeth: &[u16]| Part::Chainrings.read(teeth);
        let cassette = |teeth: &[u16]| Part::Cassette.read(teeth);
        assert_eq!(rings(&[50, 34]), Ok(vec![34, 50]));
        let wrong = |sentence: &str| Err(sentence.to_owned());
        assert_eq!(rings(&[]), wrong("There has to be at least one chainring."));
        assert_eq!(
            rings(&[24, 34, 44, 54]),
            wrong("There can be 3 chainrings at most, not 4.")
        );
        assert_eq!(
            rings(&[34, 500]),
            wrong("A chainring has 20 to 70 teeth, not 500.")
        );
        assert_eq!(rings(&[34, 34]), wrong("Two chainrings have 34 teeth."));
        assert_eq!(
            cassette(&[8, 11]),
            wrong("A sprocket has 9 to 60 teeth, not 8.")
        );
        assert_eq!(
            cassette(&[11; 14]),
            wrong("There can be 13 sprockets at most, not 14.")
        );
        // What the limits say is what the bicycle itself takes.
        for part in [Part::Chainrings, Part::Cassette] {
            let (low, high) = part.teeth();
            for (count, is_right) in [
                (low - 1, false),
                (low, true),
                (high, true),
                (high + 1, false),
            ] {
                assert_eq!(part.read(&[count.into()]).is_ok(), is_right, "{count}");
                let mut gearing = Gearing::compact_road();
                match part {
                    Part::Chainrings => gearing.chainrings = vec![count],
                    Part::Cassette => gearing.sprockets = vec![count],
                }
                let bike = Bike {
                    gearing: Some(gearing),
                    ..assumed_bike()
                };
                assert_eq!(bike.validate().is_ok(), is_right, "{count}");
            }
        }
    }

    #[test]
    fn the_gears_in_words() {
        let words = |chainrings: &[u8], sprockets: &[u8]| {
            let gearing = Gearing {
                chainrings: chainrings.to_vec(),
                sprockets: sprockets.to_vec(),
            };
            let state = of(&Bike {
                gearing: Some(gearing),
                ..assumed_bike()
            });
            (state.text, state.gears_text)
        };
        let words = |chainrings: &[u8], sprockets: &[u8]| {
            let (text, gears) = words(chainrings, sprockets);
            format!("{text}: {gears}")
        };
        assert_eq!(
            words(&[46], &[16]),
            "46 with 16, single speed: One gear, 46 × 16."
        );
        assert_eq!(
            words(&[40], &[11, 13, 15]),
            "40 with 11-15, 3-speed: 3 gears, from 40 × 15 to 40 × 11."
        );
        assert_eq!(
            words(&[30, 39, 50], CASSETTES[0].1[1]),
            "50/39/30 with 11-28, 11-speed: 17 gears, from 30 × 28 to 50 × 11. The chainring \
             changes between 30 × 19 and 39 × 23, and between 39 × 13 and 50 × 15."
        );
    }
}
