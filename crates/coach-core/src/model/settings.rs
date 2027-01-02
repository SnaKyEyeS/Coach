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
    /// What it does, in a sentence or two; empty if its label and values say enough.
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
            "strava" => "Strava",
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
                // The coach's agent offers more models than the settings screen names.
                let is_open = self.key == COACH_MODEL.spec.key;
                (
                    matches!(value, SettingValue::Text(text)
                        if values.contains(&text.as_str()) || (is_open && is_a_model(text))),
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

/// The settings that the coach may propose to change; the rider says yes to each.
///
/// Every setting stands here or in [`RIDER_ALONE`], which a test holds to: a new one has to
/// be put in one of the two. One that stands in neither is refused to the coach.
pub static COACH_MAY_PROPOSE: &[&str] = &[
    "ride.auto_pause",
    "ride.power_source",
    "ride.power_matching",
    "ride.gradient_felt",
    "ride.virtual_gears",
    "ride.shifting_mode",
    "ride.ftp_test",
    "ride.zone_bar",
    "route.smoothing",
    "worlds.quality",
    "maps.shown",
    "strava.publish",
    "interface.theme",
    "interface.zoom",
    "interface.coach_width",
];

/// The settings that nobody may even propose: who the coach is, what it costs and how far it
/// acts; addresses, folders and keys; what is sent to the rider's account.
pub static RIDER_ALONE: &[&str] = &[
    "coach.freedom",
    "coach.sees_live_ride",
    "coach.looks_at_rides",
    "coach.looks_with_keys",
    "coach.answer_wait",
    "coach.model",
    "coach.effort",
    "coach.provider",
    "maps.server",
    "routes.folder",
    "sync.rides",
    "sync.calendar",
];

/// Whether the coach may propose to change the setting stored under `key`.
#[must_use]
pub fn coach_may_propose(key: &str) -> bool {
    COACH_MAY_PROPOSE.contains(&key)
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
    "Deleting, your profile and your settings always ask.",
    "nothing",
    &[
        option("nothing", "Nothing: always ask"),
        option("sessions", "Add, change and move sessions still to do"),
        option("plan", "Also workouts, plans and the goal"),
    ],
);

/// Whether the coach is told of a ride while it is ridden (decision 103).
pub static COACH_SEES_LIVE_RIDE: Setting<bool> = Setting::toggle(
    "coach.sees_live_ride",
    "Let the coach follow the ride",
    "It sees your power, heart rate and step.",
    false,
);

/// Whether the coach looks at a ride by himself once it is saved. It costs an answer of
/// the rider's subscription for each ride.
pub static COACH_LOOKS_AT_RIDES: Setting<bool> = Setting::toggle(
    "coach.looks_at_rides",
    "After a ride, your coach looks at it",
    "Uses your Claude subscription.",
    true,
);

/// How long a tool of the coach waits for the rider's answer to a proposal
/// before it tells the coach that it is still pending.
pub static COACH_ANSWER_WAIT: Setting<i64> = Setting::integer(
    "coach.answer_wait",
    "How long the coach waits for your answer",
    "The proposal stays open either way.",
    5,
    (1, 55),
    "min",
);

/// Whether this can be the identifier of a model. It goes to the coach's program as an
/// argument, so it begins with a letter and holds nothing that could be taken for another.
fn is_a_model(text: &str) -> bool {
    text.len() <= 64
        && text.starts_with(|c: char| c.is_ascii_lowercase())
        && text.chars().any(|c| c == '-')
        && text
            .chars()
            .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || "-._[]".contains(c))
}

/// Which of Claude's models the coach in the app is. The values are the short names of
/// Claude's models, which stand for the latest model of the name, or a model's identifier
/// as the coach's agent offers it. The default is no choice: none is
/// asked for, so that the coach's program uses its own.
pub static COACH_MODEL: Setting<String> = Setting::choice(
    "coach.model",
    "The coach's model",
    "",
    "",
    &[
        option("", "Default"),
        option("haiku", "Haiku: quickest, uses the least"),
        option("sonnet", "Sonnet"),
        option("opus", "Opus: uses more"),
        option("fable", "Fable: the largest, uses the most"),
    ],
);

/// How much the coach thinks before it answers, in the words the coach's agent takes.
/// The owner's (2026-12-24), with the default.
pub static COACH_EFFORT: Setting<String> = Setting::choice(
    "coach.effort",
    "The coach's effort",
    "",
    "medium",
    &[
        option("low", "Low: quickest, uses the least"),
        option("medium", "Medium"),
        option("high", "High"),
        option("xhigh", "Very high"),
        option("max", "Highest: slowest, uses the most"),
    ],
);

/// Which coach the rider has chosen, by the app's name for the provider. It is chosen in
/// the coach's own cards, so the settings screen has no row for it.
pub static COACH_PROVIDER: Setting<String> =
    Setting::text("coach.provider", "The coach", "", "claude");

/// Whether a provider is one that the rider's own API key pays, request by request. Such a
/// provider's name begins with "api-".
#[must_use]
pub fn is_key_provider(id: &str) -> bool {
    id.starts_with("api-")
}

/// The providers with a key under which the rider has turned on the look after a ride,
/// their names with spaces between. A card of the coach's writes it; no row of the
/// settings screen, and nobody may propose it.
pub static COACH_LOOKS_WITH_KEYS: Setting<String> = Setting::text(
    "coach.looks_with_keys",
    "After a ride, your coach looks at it, with your key",
    "",
    "",
);

/// What happens with a finished ride and Strava (decision 14). Without a link to Strava the
/// rider uploads the file himself, whatever "always" says.
pub static STRAVA_PUBLISH: Setting<String> = Setting::choice(
    "strava.publish",
    "Send rides to Strava",
    "Without a link, you upload the file yourself.",
    "ask",
    &[
        option("ask", "Ask after each ride"),
        option("always", "Always"),
        option("never", "Never"),
    ],
);

/// Whether the timer follows the legs.
pub static AUTO_PAUSE: Setting<bool> =
    Setting::toggle("ride.auto_pause", "Pause when you stop pedalling", "", true);

/// Whether the trainer is corrected to the power reference.
pub static POWER_MATCHING: Setting<bool> = Setting::toggle(
    "ride.power_matching",
    "Match the trainer to the power meter",
    "In ERG mode, makes your power meter read the target.",
    true,
);

/// Whose power counts unless another is chosen before the ride (decision 4).
pub static POWER_SOURCE: Setting<String> = Setting::choice(
    "ride.power_source",
    "Power measured by",
    "Can also be changed before each ride.",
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
    "Free rides only. Speed is not affected.",
    100,
    (0, 100),
    "%",
);

/// The folder that is watched for routes (the owner, 2026-12-24): what comes there is offered.
pub static ROUTES_FOLDER: Setting<String> = Setting::folder(
    "routes.folder",
    "Folder watched for routes",
    "New GPX files in it are offered to you.",
);

/// Whether the app makes the gears (decision 53). The gears themselves are those of the
/// bicycle: [`Bike::gearing`](super::Bike::gearing).
pub static VIRTUAL_GEARS: Setting<bool> = Setting::toggle(
    "ride.virtual_gears",
    "Virtual gears",
    "For a single-sprocket trainer. Off if you shift real gears.",
    true,
);

/// Who decides on the virtual gear when a ride begins (the owner, 2026-12-24).
pub static SHIFTING_MODE: Setting<String> = Setting::choice(
    "ride.shifting_mode",
    "Shifting",
    "",
    "synchro",
    &[
        option("synchro", "Synchro: the chainring follows"),
        option("manual", "Manual: you shift both yourself"),
    ],
);

/// Whether imported routes are shown over a map (the owner, 2026-12-24).
pub static MAPS_SHOWN: Setting<bool> = Setting::toggle(
    "maps.shown",
    "Show a map under your routes",
    "OpenStreetMap sees which area you open.",
    true,
);

/// Where the map comes from. A setting, because the rules of the tile server ask that it can
/// be changed without a new version of the app.
pub static MAPS_SERVER: Setting<String> = Setting::text(
    "maps.server",
    "Address of the map server",
    "Needs {z}, {x} and {y}.",
    "https://tile.openstreetmap.org/{z}/{x}/{y}.png",
);

/// How much of the machine the worlds may use. The values are tiers of the renderer
/// (`WorldView.prepare`). "high" is for a dedicated graphics card: which card the
/// interface runs on follows from this (`coach-app-core`, `graphics`). No help of its own:
/// the app says there what the card calls for.
pub static WORLDS_QUALITY: Setting<String> = Setting::choice(
    "worlds.quality",
    "Quality of the worlds",
    "",
    "medium",
    &[
        option("low", "Low"),
        option("medium", "Medium"),
        option("high", "High"),
    ],
);

/// Whether finished rides go to intervals.icu.
///
/// By themselves (decision 297), once he has said of an account whether his calendar goes
/// there, too: until then he is asked about each.
pub static UPLOAD_RIDES: Setting<String> = Setting::choice(
    "sync.rides",
    "Send rides to intervals.icu",
    "",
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
    "Sends your sessions there, and deletes there what you delete here.",
    false,
);

/// How much the altitudes of a route file are smoothed.
pub static ROUTE_SMOOTHING: Setting<i64> = Setting::integer(
    "route.smoothing",
    "Smoothing of routes",
    "Higher values soften short climbs.",
    75,
    (0, 300),
    "m",
);

/// What the bar of zones on the ride screen shows (decisions 112, 113).
pub static ZONE_BAR: Setting<String> = Setting::choice(
    "ride.zone_bar",
    "Zone bar",
    "",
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
    "The test ridden when your plan asks for one.",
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
    "",
    "system",
    &[
        option("system", "As the desktop"),
        option("dark", "Dark"),
        option("light", "Light"),
    ],
);

/// The size of the interface (decision 84).
pub static ZOOM: Setting<i64> = Setting::integer("interface.zoom", "Zoom", "", 100, (50, 300), "%");

/// How wide the rider dragged the coach's drawer, in the units the interface is laid out
/// in, which its zoom scales: the same share of its words shows at every size.
///
/// 0 until he drags it: how wide the drawer is by itself is the interface's own, as every
/// other size of its layout is. It also holds the width to the window it is in. It is set
/// by dragging, so the settings screen has no row for it.
pub static COACH_WIDTH: Setting<i64> = Setting::integer(
    "interface.coach_width",
    "Width of the coach's drawer",
    "0 until you drag it.",
    0,
    (0, 8000),
    "",
);

/// Every setting, in the order of the settings screen.
pub static ALL: &[&SettingSpec] = &[
    &COACH_FREEDOM.spec,
    &COACH_SEES_LIVE_RIDE.spec,
    &COACH_LOOKS_AT_RIDES.spec,
    &AUTO_PAUSE.spec,
    &POWER_SOURCE.spec,
    &POWER_MATCHING.spec,
    &GRADIENT_FELT.spec,
    &VIRTUAL_GEARS.spec,
    &SHIFTING_MODE.spec,
    &FTP_TEST.spec,
    &ROUTE_SMOOTHING.spec,
    &WORLDS_QUALITY.spec,
    &ROUTES_FOLDER.spec,
    &MAPS_SHOWN.spec,
    &MAPS_SERVER.spec,
    &ZONE_BAR.spec,
    &UPLOAD_RIDES.spec,
    &MIRROR_CALENDAR.spec,
    &STRAVA_PUBLISH.spec,
    &THEME.spec,
    &ZOOM.spec,
    &COACH_WIDTH.spec,
    &COACH_ANSWER_WAIT.spec,
    &COACH_MODEL.spec,
    &COACH_EFFORT.spec,
    &COACH_PROVIDER.spec,
    &COACH_LOOKS_WITH_KEYS.spec,
];

#[cfg(test)]
mod tests {
    #[test]
    fn a_model_of_the_coach_may_be_one_the_screen_does_not_name() {
        let check = |text: &str| {
            let value = super::SettingValue::Text(text.to_owned());
            super::COACH_MODEL.spec.check(&value).is_ok()
        };
        for model in ["", "opus", "claude-fable-5-2", "claude-sonnet-5-5[1m]"] {
            assert!(check(model), "{model}");
        }
        for not_one in [
            "nonsense",
            "-x",
            "--model",
            "claude opus",
            "claude-opus;ls",
            "Claude-5",
        ] {
            assert!(!check(not_one), "{not_one}");
        }
    }

    use super::*;

    #[test]
    fn every_setting_is_the_coach_s_to_propose_or_the_rider_s_alone() {
        for spec in ALL {
            let lists = [COACH_MAY_PROPOSE, RIDER_ALONE];
            let stands = lists.iter().filter(|list| list.contains(&spec.key)).count();
            assert_eq!(
                stands, 1,
                "{}: put it in COACH_MAY_PROPOSE or in RIDER_ALONE",
                spec.key
            );
        }
        for key in COACH_MAY_PROPOSE.iter().chain(RIDER_ALONE) {
            assert!(find(key).is_some(), "{key} is no setting");
        }
        // Whatever is named for the coach is the rider's.
        assert!(
            !COACH_MAY_PROPOSE
                .iter()
                .any(|key| key.starts_with("coach."))
        );
    }

    #[test]
    fn every_setting_is_described_and_its_default_valid() {
        for (index, spec) in ALL.iter().enumerate() {
            assert_eq!(spec.check(&spec.default_value()), Ok(()), "{}", spec.key);
            assert!(!spec.label.is_empty(), "{}", spec.key);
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
            Err("strava.publish must be one of ask, always, never, not \"maybe\"".to_owned())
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
    fn the_drawer_s_width_is_none_until_dragged_and_within_limits() {
        assert_eq!(COACH_WIDTH.spec.default_value(), SettingValue::Integer(0));
        assert_eq!(COACH_WIDTH.spec.group(), "interface");
        let check = |width| check("interface.coach_width", &SettingValue::Integer(width));
        assert!(check(0).is_ok() && check(940).is_ok() && check(8000).is_ok());
        assert!(check(-1).is_err() && check(8001).is_err());
        assert!(
            COACH_WIDTH
                .spec
                .check(&SettingValue::Number(500.5))
                .is_err()
        );
    }

    #[test]
    fn a_text_is_one_line() {
        let text = |text: &str| SettingValue::Text(text.to_owned());
        let check = |value: &SettingValue| check("maps.server", value);
        assert!(
            check(&text("")).is_ok()
                && check(&text("https://tile.example/{z}/{x}/{y}.png")).is_ok()
        );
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
        assert!(ROUTES_FOLDER.spec.check(&SettingValue::Bool(true)).is_err());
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
