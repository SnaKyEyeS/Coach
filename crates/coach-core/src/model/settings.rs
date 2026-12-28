//! Every setting of the app, described well enough for a screen to show it and
//! for the coach to explain it.
//!
//! A setting is a constant of this module. The constant says its type, so code
//! reads it without a cast; [`ALL`] lists the descriptions, so a settings screen
//! needs no code per setting. To add one: a constant and its line in [`ALL`].
//! Keys and the values of a choice are stored: never rename or reuse one.

use core::fmt;
use core::marker::PhantomData;
use std::path::Path;

use serde::{Deserialize, Serialize};

/// Longest value of a text, in characters: more than any path has.
const LONGEST_TEXT: usize = 4096;

/// A setting whose value is a `T`: `bool`, `i64`, `f64` or, for a choice, a text
/// or a folder, `String`.
#[derive(Debug)]
pub struct Setting<T> {
    /// Its description.
    pub spec: SettingSpec,
    value: PhantomData<fn() -> T>,
}

/// The description of a setting.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
pub struct SettingSpec {
    /// What it is stored under. The part before the dot is its group.
    pub key: &'static str,
    /// What it is called on the screen.
    pub label: &'static str,
    /// What it does, in a sentence or two.
    pub help: &'static str,
    /// What values it takes.
    pub kind: SettingKind,
}

/// What values a setting takes, and which it has until it is set.
#[derive(Debug, Clone, Copy, PartialEq, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum SettingKind {
    /// On or off.
    Toggle {
        /// The value until it is set.
        default: bool,
    },
    /// A whole number.
    Integer {
        /// The value until it is set.
        default: i64,
        /// Lowest value.
        min: i64,
        /// Highest value.
        max: i64,
        /// Its unit; empty if it has none.
        unit: &'static str,
    },
    /// Any number.
    Number {
        /// The value until it is set.
        default: f64,
        /// Lowest value.
        min: f64,
        /// Highest value.
        max: f64,
        /// Its unit; empty if it has none.
        unit: &'static str,
    },
    /// A line of text, such as an address.
    Text {
        /// The value until it is set.
        default: &'static str,
    },
    /// A folder on this computer, or none: its whole path, or empty. It is chosen with
    /// the computer's own dialog, never typed.
    Folder,
    /// One of several.
    Choice {
        /// The value until it is set.
        default: &'static str,
        /// The values.
        options: &'static [ChoiceOption],
    },
}

/// One value of a choice.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct ChoiceOption {
    /// What is stored.
    pub value: &'static str,
    /// What the screen shows.
    pub label: &'static str,
}

/// The value of any setting.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum SettingValue {
    /// Of a toggle.
    Bool(bool),
    /// Of an integer.
    Integer(i64),
    /// Of a number.
    Number(f64),
    /// Of a choice, a text or a folder.
    Text(String),
}

impl fmt::Display for SettingValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Bool(value) => value.fmt(f),
            Self::Integer(value) => value.fmt(f),
            Self::Number(value) => value.fmt(f),
            Self::Text(value) => write!(f, "\"{value}\""),
        }
    }
}

/// A type a setting can have.
pub trait SettingType: Sized {
    /// Takes the value out, if it is of this type.
    fn from_value(value: SettingValue) -> Option<Self>;
}

impl SettingType for bool {
    fn from_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::Bool(value) => Some(value),
            _ => None,
        }
    }
}

impl SettingType for i64 {
    fn from_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::Integer(value) => Some(value),
            _ => None,
        }
    }
}

impl SettingType for f64 {
    fn from_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::Integer(value) => Some(value as Self),
            SettingValue::Number(value) => Some(value),
            _ => None,
        }
    }
}

impl SettingType for String {
    fn from_value(value: SettingValue) -> Option<Self> {
        match value {
            SettingValue::Text(value) => Some(value),
            _ => None,
        }
    }
}

/// Why a setting does not take a value.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingError {
    /// There is no such setting.
    #[error("there is no setting \"{0}\"")]
    Unknown(String),
    /// It is not one of its values.
    #[error("{key} must be {expected}, not {found}")]
    Invalid {
        /// The setting.
        key: &'static str,
        /// What it takes.
        expected: String,
        /// What it was given.
        found: String,
    },
}

impl SettingSpec {
    /// The value until it is set.
    #[must_use]
    pub fn default_value(&self) -> SettingValue {
        match self.kind {
            SettingKind::Toggle { default } => SettingValue::Bool(default),
            SettingKind::Integer { default, .. } => SettingValue::Integer(default),
            SettingKind::Number { default, .. } => SettingValue::Number(default),
            SettingKind::Choice { default, .. } | SettingKind::Text { default } => {
                SettingValue::Text(default.to_owned())
            }
            SettingKind::Folder => SettingValue::Text(String::new()),
        }
    }

    /// The group it belongs to on the screen: the key up to the dot.
    #[must_use]
    pub fn group(&self) -> &'static str {
        self.key
            .split_once('.')
            .map_or(self.key, |(group, _)| group)
    }

    /// The heading it stands under on the settings screen, with those of other groups.
    #[must_use]
    pub fn section(&self) -> &'static str {
        match self.group() {
            "interface" => "Display",
            "sync" => "intervals.icu",
            "coach" => "Coach",
            "maps" | "routes" => "Routes and maps",
            _ => "Riding",
        }
    }

    /// Checks a value.
    ///
    /// # Errors
    /// [`SettingError::Invalid`].
    pub fn check(&self, value: &SettingValue) -> Result<(), SettingError> {
        let (is_right, expected) = match (self.kind, value) {
            (SettingKind::Toggle { .. }, value) => (
                matches!(value, SettingValue::Bool(_)),
                "true or false".to_owned(),
            ),
            (SettingKind::Integer { min, max, .. }, value) => (
                matches!(value, SettingValue::Integer(value) if (min..=max).contains(value)),
                format!("a whole number from {min} to {max}"),
            ),
            (SettingKind::Number { min, max, .. }, value) => (
                f64::from_value(value.clone()).is_some_and(|value| (min..=max).contains(&value)),
                format!("a number from {min} to {max}"),
            ),
            (SettingKind::Text { .. }, value) => (
                matches!(value, SettingValue::Text(text) if is_a_line(text)),
                format!("a line of at most {LONGEST_TEXT} characters"),
            ),
            (SettingKind::Folder, value) => (
                matches!(value, SettingValue::Text(path)
                    if path.is_empty() || (is_a_line(path) && Path::new(path).is_absolute())),
                "the whole path of a folder, or empty".to_owned(),
            ),
            (SettingKind::Choice { options, .. }, value) => {
                let values: Vec<&str> = options.iter().map(|option| option.value).collect();
                (
                    matches!(value, SettingValue::Text(text) if values.contains(&text.as_str())),
                    format!("one of {}", values.join(", ")),
                )
            }
        };
        if is_right {
            Ok(())
        } else {
            Err(SettingError::Invalid {
                key: self.key,
                expected,
                found: value.to_string(),
            })
        }
    }
}

/// Whether a text is one line, no longer than any.
fn is_a_line(text: &str) -> bool {
    text.chars().count() <= LONGEST_TEXT && !text.contains(['\n', '\0'])
}

/// The setting stored under `key`.
#[must_use]
pub fn find(key: &str) -> Option<&'static SettingSpec> {
    ALL.iter().copied().find(|spec| spec.key == key)
}

/// Checks a value for the setting stored under `key`.
///
/// # Errors
/// [`SettingError`].
pub fn check(key: &str, value: &SettingValue) -> Result<&'static SettingSpec, SettingError> {
    let spec = find(key).ok_or_else(|| SettingError::Unknown(key.to_owned()))?;
    spec.check(value)?;
    Ok(spec)
}

impl Setting<bool> {
    const fn toggle(
        key: &'static str,
        label: &'static str,
        help: &'static str,
        default: bool,
    ) -> Self {
        Self::new(key, label, help, SettingKind::Toggle { default })
    }
}

impl Setting<i64> {
    const fn integer(
        key: &'static str,
        label: &'static str,
        help: &'static str,
        default: i64,
        (min, max): (i64, i64),
        unit: &'static str,
    ) -> Self {
        let kind = SettingKind::Integer {
            default,
            min,
            max,
            unit,
        };
        Self::new(key, label, help, kind)
    }
}

impl Setting<String> {
    const fn choice(
        key: &'static str,
        label: &'static str,
        help: &'static str,
        default: &'static str,
        options: &'static [ChoiceOption],
    ) -> Self {
        Self::new(key, label, help, SettingKind::Choice { default, options })
    }
}

impl Setting<String> {
    const fn text(
        key: &'static str,
        label: &'static str,
        help: &'static str,
        default: &'static str,
    ) -> Self {
        Self::new(key, label, help, SettingKind::Text { default })
    }
}

impl Setting<String> {
    const fn folder(key: &'static str, label: &'static str, help: &'static str) -> Self {
        Self::new(key, label, help, SettingKind::Folder)
    }
}

impl<T> Setting<T> {
    const fn new(
        key: &'static str,
        label: &'static str,
        help: &'static str,
        kind: SettingKind,
    ) -> Self {
        Self {
            spec: SettingSpec {
                key,
                label,
                help,
                kind,
            },
            value: PhantomData,
        }
    }
}

const fn option(value: &'static str, label: &'static str) -> ChoiceOption {
    ChoiceOption { value, label }
}

/// How much the coach may change without asking.
///
/// Three steps, none of which includes deleting (decisions 81 and 299).
pub static COACH_FREEDOM: Setting<String> = Setting::choice(
    "coach.freedom",
    "What the coach may change without asking",
    "Deleting always asks you: a session, a workout, a plan or its goal. So do the rider \
     profile and the settings. Whatever is not covered here comes as a proposal that you \
     accept or decline.",
    "nothing",
    &[
        option("nothing", "Nothing: always ask"),
        option(
            "sessions",
            "Sessions still to do, in the whole calendar: add, change and move them",
        ),
        option(
            "plan",
            "Also workouts, plans and the goal: add and change them",
        ),
    ],
);

/// Whether the coach is told of a ride while it is ridden (decision 103).
pub static COACH_SEES_LIVE_RIDE: Setting<bool> = Setting::toggle(
    "coach.sees_live_ride",
    "Let the coach follow the ride",
    "The coach can read power, heart rate and the step of the workout while you ride.",
    false,
);

/// How long a tool of the coach waits for the rider's answer to a proposal
/// before it tells the coach that it is still pending.
pub static COACH_ANSWER_WAIT: Setting<i64> = Setting::integer(
    "coach.answer_wait",
    "How long the coach waits for your answer",
    "After this time the coach goes on and finds your answer later. The proposal \
     stays open either way.",
    5,
    (1, 55),
    "min",
);

/// Which of Claude's models the coach in the app is. The values are the short names
/// that Claude Code takes, and it takes each to the latest model of the name. The default
/// is the owner's.
pub static COACH_MODEL: Setting<String> = Setting::choice(
    "coach.model",
    "The coach's model",
    "A larger model thinks more about your training and uses more of your Claude \
     subscription.",
    "sonnet",
    &[
        option("haiku", "Haiku: quickest, uses the least"),
        option("sonnet", "Sonnet"),
        option("opus", "Opus: uses more"),
        option("fable", "Fable: the largest, uses the most"),
    ],
);

/// How much the coach thinks before it answers, in the words of Claude Code's `--effort`.
/// The owner's (2026-12-24), with the default.
pub static COACH_EFFORT: Setting<String> = Setting::choice(
    "coach.effort",
    "The coach's effort",
    "Higher effort: slower answers and more of your subscription's usage, for more careful \
     planning. A change counts from your next message, and the conversation goes on.",
    "medium",
    &[
        option("low", "Low: quickest, uses the least"),
        option("medium", "Medium"),
        option("high", "High"),
        option("xhigh", "Very high"),
        option("max", "Highest: slowest, uses the most"),
    ],
);

/// What happens with a finished ride and Strava (decision 14). "Always" comes back with a
/// client that can upload: by hand, nothing is published without the rider.
pub static STRAVA_PUBLISH: Setting<String> = Setting::choice(
    "strava.publish",
    "Publish rides to Strava",
    "What happens when a ride has been saved. The app prepares the file and the words; you \
     upload it yourself.",
    "ask",
    &[
        option("ask", "Ask after each ride"),
        option("never", "Never ask"),
    ],
);

/// Whether the timer follows the legs.
pub static AUTO_PAUSE: Setting<bool> = Setting::toggle(
    "ride.auto_pause",
    "Pause when you stop pedalling",
    "The timer stops when the legs do and goes on with them.",
    true,
);

/// Whether the trainer is corrected to the power reference.
pub static POWER_MATCHING: Setting<bool> = Setting::toggle(
    "ride.power_matching",
    "Match the trainer to the power meter",
    "In ERG mode the trainer is corrected until the power meter reads the target.",
    true,
);

/// Whose power counts unless another is chosen before the ride (decision 4).
pub static POWER_SOURCE: Setting<String> = Setting::choice(
    "ride.power_source",
    "Power measured by",
    "Whose power is shown, recorded and held to the target. It can be changed before each ride.",
    "power_meter",
    &[
        option("power_meter", "Pedals"),
        option("trainer", "Trainer"),
    ],
);

/// How much of a gradient is felt.
pub static GRADIENT_FELT: Setting<i64> = Setting::integer(
    "ride.gradient_felt",
    "Gradient felt",
    "How much of a course's or a world's gradient the trainer makes you feel in a free ride. \
     Speed always follows the whole gradient, and a workout keeps its targets.",
    100,
    (0, 100),
    "%",
);

/// The folder that is watched for routes (the owner, 2026-12-24): what comes there is offered.
pub static ROUTES_FOLDER: Setting<String> = Setting::folder(
    "routes.folder",
    "Folder watched for routes",
    "New GPX files there, such as the ones you download from Komoot, are offered to you while \
     the app runs. Nothing is taken in without your word, and nothing else in the folder is \
     looked at. Empty: no folder is watched.",
);

/// Whether the app makes the gears (decision 53). The gears themselves are those of the
/// bicycle: [`Bike::gearing`](super::Bike::gearing).
pub static VIRTUAL_GEARS: Setting<bool> = Setting::toggle(
    "ride.virtual_gears",
    "Virtual gears",
    "The trainer makes you feel the gears of your bicycle on a road: for a trainer with a \
     single sprocket. Turn it off if you shift real gears on the trainer. Workouts keep their \
     targets either way.",
    true,
);

/// Who decides on the virtual gear when a ride begins (the owner, 2026-12-24).
pub static SHIFTING_MODE: Setting<String> = Setting::choice(
    "ride.shifting_mode",
    "Shifting",
    "How the virtual gears are shifted. It can be changed during the ride.",
    "synchro",
    &[
        option(
            "synchro",
            "Synchro: you shift up or down, the chainring follows",
        ),
        option(
            "manual",
            "Manual: you shift chainrings and sprockets separately",
        ),
    ],
);

/// Whether imported routes are shown over a map (the owner, 2026-12-24).
pub static MAPS_SHOWN: Setting<bool> = Setting::toggle(
    "maps.shown",
    "Show a map under your routes",
    "The map comes from OpenStreetMap, only when you open a route large. Its server then sees \
     which area you look at, and nothing else about you.",
    true,
);

/// Where the map comes from. A setting, because the rules of the tile server ask that it can
/// be changed without a new version of the app.
pub static MAPS_SERVER: Setting<String> = Setting::text(
    "maps.server",
    "Address of the map server",
    "With {z}, {x} and {y} where the zoom, the column and the row of a tile go.",
    "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
);

/// Where the worlds are.
pub static WORLDS_DIRECTORY: Setting<String> = Setting::text(
    "worlds.directory",
    "Folder of the worlds",
    "Where the virtual worlds are kept. Empty: where the app has put them.",
    "",
);

/// How much of the machine the worlds may use. The values are the tiers of the renderer
/// (`WorldView.prepare`).
pub static WORLDS_QUALITY: Setting<String> = Setting::choice(
    "worlds.quality",
    "Quality of the worlds",
    "The lighter one draws less dense and less far. Choose it if the picture stutters. It \
     counts from the next ride on.",
    "full",
    &[
        option("full", "Full"),
        option("igpu", "Lighter, for a laptop's own graphics"),
    ],
);

/// Whether finished rides go to intervals.icu.
///
/// By themselves (decision 297), once he has said of an account whether his calendar goes
/// there, too: until then he is asked about each.
pub static UPLOAD_RIDES: Setting<String> = Setting::choice(
    "sync.rides",
    "Send rides to intervals.icu",
    "What happens when a ride has been saved. It counts for the account that is connected, \
     and a ride that waits is only sent if it still holds then.",
    "always",
    &[
        option("ask", "Ask after each ride"),
        option("always", "Always"),
        option("never", "Never"),
    ],
);

/// Whether the calendar is mirrored at intervals.icu.
///
/// The rider is asked when he connects an account (decision 297): connecting must not by
/// itself write dozens of sessions into it.
pub static MIRROR_CALENDAR: Setting<bool> = Setting::toggle(
    "sync.calendar",
    "Mirror the calendar at intervals.icu",
    "Turned on, every planned session from today on is sent to the calendar there at once, \
     and again whenever it changes. One that you delete here is deleted there, too, unless \
     it was changed there. Turned off, nothing more is sent and what is there stays. You \
     are asked about it for every account you connect.",
    false,
);

/// How much the altitudes of a route file are smoothed.
pub static ROUTE_SMOOTHING: Setting<i64> = Setting::integer(
    "route.smoothing",
    "Smoothing of routes",
    "Over how many metres to either side the altitudes of a route are evened out. \
     Low values keep every ramp and the errors of the recording, high values make \
     short climbs gentler.",
    75,
    (0, 300),
    "m",
);

/// What the bar of zones on the ride screen shows (decisions 112, 113).
pub static ZONE_BAR: Setting<String> = Setting::choice(
    "ride.zone_bar",
    "Zone bar",
    "Where your power is among the zones, or how long you have been in each.",
    "power",
    &[
        option("power", "Power scale"),
        option("time", "Time in each zone"),
    ],
);

/// Which FTP test the sessions of a plan mean that ask for one (decision 316).
pub static FTP_TEST: Setting<String> = Setting::choice(
    "ride.ftp_test",
    "FTP test",
    "Which test is ridden when your plan asks for one. It also decides how long that session \
     counts in the calendar.",
    "ramp",
    &[
        option("ramp", "Ramp test"),
        option("twenty_minutes", "20-minute test"),
    ],
);

/// The colours of the interface.
pub static THEME: Setting<String> = Setting::choice(
    "interface.theme",
    "Theme",
    "The colours of the app.",
    "system",
    &[
        option("system", "As the desktop"),
        option("dark", "Dark"),
        option("light", "Light"),
    ],
);

/// The size of the interface (decision 84).
pub static ZOOM: Setting<i64> = Setting::integer(
    "interface.zoom",
    "Zoom",
    "The size of everything on the screen.",
    100,
    (50, 300),
    "%",
);

/// Every setting, in the order of the settings screen.
pub static ALL: &[&SettingSpec] = &[
    &COACH_FREEDOM.spec,
    &COACH_SEES_LIVE_RIDE.spec,
    &AUTO_PAUSE.spec,
    &POWER_SOURCE.spec,
    &POWER_MATCHING.spec,
    &GRADIENT_FELT.spec,
    &VIRTUAL_GEARS.spec,
    &SHIFTING_MODE.spec,
    &FTP_TEST.spec,
    &ROUTE_SMOOTHING.spec,
    &WORLDS_QUALITY.spec,
    &WORLDS_DIRECTORY.spec,
    &ROUTES_FOLDER.spec,
    &MAPS_SHOWN.spec,
    &MAPS_SERVER.spec,
    &ZONE_BAR.spec,
    &UPLOAD_RIDES.spec,
    &MIRROR_CALENDAR.spec,
    &STRAVA_PUBLISH.spec,
    &THEME.spec,
    &ZOOM.spec,
    &COACH_ANSWER_WAIT.spec,
    &COACH_MODEL.spec,
    &COACH_EFFORT.spec,
];

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_setting_is_described_and_its_default_valid() {
        for (index, spec) in ALL.iter().enumerate() {
            assert_eq!(spec.check(&spec.default_value()), Ok(()), "{}", spec.key);
            assert!(!spec.label.is_empty() && !spec.help.is_empty());
            assert!(spec.key.split('.').count() == 2, "{}", spec.key);
            assert!(ALL[..index].iter().all(|other| other.key != spec.key));
        }
        assert_eq!(ZOOM.spec.group(), "interface");
    }

    #[test]
    fn only_its_values_are_taken() {
        let text = |text: &str| SettingValue::Text(text.to_owned());
        assert!(check("strava.publish", &text("never")).is_ok());
        assert_eq!(
            check("strava.publish", &text("maybe")).map_err(|error| error.to_string()),
            Err("strava.publish must be one of ask, never, not \"maybe\"".to_owned())
        );
        assert_eq!(
            check("coach.effort", &text("heroic")).map_err(|error| error.to_string()),
            Err(
                "coach.effort must be one of low, medium, high, xhigh, max, not \"heroic\""
                    .to_owned()
            )
        );
        assert!(check("interface.zoom", &SettingValue::Integer(301)).is_err());
        assert!(check("interface.zoom", &SettingValue::Number(100.0)).is_err());
        assert!(check("ride.auto_pause", &SettingValue::Integer(1)).is_err());
        assert_eq!(
            check("nope", &text("")),
            Err(SettingError::Unknown("nope".to_owned()))
        );
        let number = SettingSpec {
            key: "a.b",
            label: "",
            help: "",
            kind: SettingKind::Number {
                default: 1.0,
                min: 0.5,
                max: 2.0,
                unit: "",
            },
        };
        assert!(number.check(&SettingValue::Integer(2)).is_ok());
        assert!(number.check(&SettingValue::Number(f64::NAN)).is_err());
    }

    #[test]
    fn a_text_is_one_line() {
        let text = |text: &str| SettingValue::Text(text.to_owned());
        let check = |value: &SettingValue| check("worlds.directory", value);
        assert!(check(&text("")).is_ok() && check(&text("/usr/share/worlds")).is_ok());
        assert!(check(&text("a\nb")).is_err() && check(&SettingValue::Integer(1)).is_err());
        assert!(check(&text(&"x".repeat(5000))).is_err());
    }

    #[test]
    fn a_folder_is_a_whole_path_or_none() {
        let is_taken = |path: &str| {
            let value = SettingValue::Text(path.to_owned());
            ROUTES_FOLDER.spec.check(&value).is_ok()
        };
        assert!(is_taken("") && is_taken("/home/rider/Downloads"));
        assert!(!is_taken("Downloads") && !is_taken("~/Downloads") && !is_taken("  "));
        assert!(!is_taken("/a\nb") && !is_taken(&format!("/{}", "x".repeat(5000))));
        assert!(
            ROUTES_FOLDER
                .spec
                .check(&SettingValue::Bool(true))
                .is_err()
        );
    }

    #[test]
    fn the_schema_can_be_shown_to_others() -> Result<(), serde_json::Error> {
        assert_eq!(
            serde_json::to_string(&ZOOM.spec.kind)?,
            r#"{"type":"integer","default":100,"min":50,"max":300,"unit":"%"}"#
        );
        for (json, value) in [
            ("true", SettingValue::Bool(true)),
            ("3", SettingValue::Integer(3)),
            ("3.5", SettingValue::Number(3.5)),
            ("\"x\"", SettingValue::Text("x".to_owned())),
        ] {
            assert_eq!(serde_json::from_str::<SettingValue>(json)?, value);
            assert_eq!(serde_json::to_string(&value)?, json);
        }
        Ok(())
    }
}
