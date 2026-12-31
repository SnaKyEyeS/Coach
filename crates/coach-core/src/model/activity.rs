//! Rides, as the calendar and the analysis need them.

use jiff::Timestamp;
use jiff::civil::Date;
use serde::{Deserialize, Serialize};

use super::{Conversation, CourseInfo, Id, LINE, NOTE};
use crate::metrics::ZONE_COUNT;
use crate::problem::{Report, Validate};

/// How a ride came here.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RideOrigin {
    /// Recorded by the app.
    App,
    /// Imported from a file of another recorder.
    Import,
}

/// Size and date of a journal, to see whether it has changed since it was read.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct JournalStamp {
    /// Its size.
    pub bytes: u64,
    /// When it was last written.
    pub modified: Timestamp,
}

/// A stretch of a ride: one bar of the small picture of it.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RideBar {
    /// Its length in seconds.
    pub seconds: u32,
    /// Its average power in watts; none if nothing measured it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub watts: Option<f64>,
}

/// The best average power of a ride over some time.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BestPower {
    /// Over how many seconds.
    pub seconds: u32,
    /// In watts.
    pub watts: f64,
}

/// What a race came to, for the person on the trainer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RaceFacts {
    /// His place, from 1; when he ended the ride, if he did not come to the finish.
    pub rank: u32,
    /// How many took part, with him.
    pub riders: u32,
    /// Whether he came to the finish.
    pub is_finished: bool,
}

/// The numbers of a ride, all derived from its journal and replaceable by
/// reading that again.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RideFacts {
    /// When it started.
    pub started_at: Timestamp,
    /// The day it started, where the rider was.
    pub date: Date,
    /// Name of the workout ridden, if one was.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub workout: Option<String>,
    /// Seconds from start to end.
    pub elapsed_s: u32,
    /// Seconds ridden, pauses left out.
    pub timer_s: u32,
    /// Distance in metres.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub distance_m: Option<f64>,
    /// Metres climbed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub ascent_m: Option<f64>,
    /// Mechanical work in kJ.
    pub work_kj: f64,
    /// Average power in watts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average_power_w: Option<f64>,
    /// Normalized power in watts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub normalized_power_w: Option<f64>,
    /// Highest power of one second, in watts.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_power_w: Option<f64>,
    /// Average heart rate in bpm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average_heart_rate: Option<f64>,
    /// Highest heart rate in bpm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_heart_rate: Option<f64>,
    /// Average cadence while pedalling, in rpm.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub average_cadence: Option<f64>,
    /// Normalized power over FTP.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub intensity: Option<f64>,
    /// Training load as defined in [`crate::metrics::Summary::load`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub load: Option<f64>,
    /// Seconds in each power zone, zone 1 first.
    pub zone_seconds: [u32; ZONE_COUNT],
    /// What it looked like: its laps, or stretches of equal length.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub shape: Vec<RideBar>,
    /// Its best powers over the times of
    /// [`CURVE_SECONDS`](crate::metrics::CURVE_SECONDS), as far as it is long
    /// enough.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub best_powers: Vec<BestPower>,
    /// The FTP that intensity, load and zones are based on, in watts. Zero if there was
    /// none: then there is no intensity, no load and no time in zones.
    pub ftp_w: i16,
    /// The rider's mass that speed and distance are based on, in kg.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub weight_kg: Option<f64>,
    /// What came of the race, if it was one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub race: Option<RaceFacts>,
}

/// How a ride felt, in the words of intervals.icu, from 1 on: the best comes first.
pub const FEELS: [&str; 5] = ["Strong", "Good", "Normal", "Poor", "Weak"];

/// The word for how a ride felt; none for a number that is not on the scale.
#[must_use]
pub fn feel_word(feel: u8) -> Option<&'static str> {
    let index = usize::from(feel).checked_sub(1)?;
    FEELS.get(index).copied()
}

/// What the rider adds to a ride. Kept when its numbers are made again.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RideAnnotations {
    /// A name of its own, in place of the workout's.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    /// Perceived exertion, 1 (nothing at all) to 10 (everything).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rpe: Option<u8>,
    /// How it felt, 1 (the best) to 5 (the worst): the scale of intervals.icu and its
    /// direction. In words: [`feel_word`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub feel: Option<u8>,
    /// Whatever there is to say about it.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
    /// The course ridden.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub course: Option<Id<CourseInfo>>,
    /// The virtual world ridden in, by its name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub world: Option<String>,
}

impl Validate for RideAnnotations {
    fn check(&self, report: &mut Report) {
        for (name, text) in [("title", &self.title), ("world", &self.world)] {
            if let Some(text) = text {
                report.title(name, text, LINE);
            }
        }
        for (name, value, most) in [("rpe", self.rpe, 10_u8), ("feel", self.feel, 5)] {
            if let Some(value) = value {
                report.within(name, value.into(), 1.0, most.into());
            }
        }
        report.text("note", &self.note, NOTE);
    }
}

/// A ride in the index. The ride itself is the journal in its directory.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ride {
    /// Its directory, by its name among the rides.
    pub directory: String,
    /// How it came here.
    pub origin: RideOrigin,
    /// The journal its numbers were made from.
    pub journal: JournalStamp,
    /// Its numbers.
    pub facts: RideFacts,
    /// What the rider added.
    #[serde(default)]
    pub annotations: RideAnnotations,
    /// What the coach made of it by itself after it was saved; none if it was not asked to.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub look: Option<RideLook>,
    /// The rider has said that it was not a planned session: he is not asked again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub link_refused: bool,
}

/// The coach's look at a ride that he takes by himself once it is saved.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RideLook {
    /// Where it stands.
    pub state: LookState,
    /// What he said of the ride, in one plain paragraph; empty until it is ready.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub text: String,
    /// When it came to this state.
    pub at: Timestamp,
    /// The conversation in which it was made, to ask on in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub conversation: Option<Id<Conversation>>,
    /// It has been tried again, or the rider has asked for it: the app does not try it
    /// again by itself once it fails.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub retried: bool,
}

/// Where a [`RideLook`] stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LookState {
    /// It is to be made, or is being made.
    Pending,
    /// It is made: see the text.
    Ready,
    /// It could not be made.
    Failed,
    /// The rider stopped it: it is not tried again by itself.
    Stopped,
}

impl Ride {
    /// What to call it: the rider's name for it, or the workout's.
    #[must_use]
    pub fn title(&self) -> &str {
        self.annotations
            .title
            .as_deref()
            .or(self.facts.workout.as_deref())
            .unwrap_or(match self.facts.race {
                Some(_) => "Race",
                None => "Free ride",
            })
    }
}

impl Validate for Ride {
    fn check(&self, report: &mut Report) {
        report.title("directory", &self.directory, LINE);
        // JSON has no way to write a number that is none, so it could not be read
        // again. The other figures are optional and would only be lost.
        report.field("facts", |report| {
            report.within("work_kj", self.facts.work_kj, 0.0, 1e6);
        });
        report.field("annotations", |report| self.annotations.check(report));
        if let Some(look) = &self.look {
            report.field("look", |report| report.text("text", &look.text, NOTE));
        }
    }
}
