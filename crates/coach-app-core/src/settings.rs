//! The settings, by their typed schema ([`coach_core::model::settings`]).

use std::sync::Arc;

use coach_core::model::Source;
use coach_core::model::settings::{
    MIRROR_CALENDAR, STRAVA_PUBLISH, Setting, SettingKind, SettingType, SettingValue,
    WORLDS_DIRECTORY, ZOOM,
};
use coach_store::Reader;
use coach_sync::strava;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::error::Result;
use crate::reply::{Reply, Watch};
use crate::{sync, worlds};

/// How much one press of Ctrl + changes the zoom, in percent points.
const ZOOM_STEP: i64 = 10;

/// Every setting with its value.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct SettingsState {
    /// In the order of the settings screen.
    pub items: Arc<[SettingItem]>,
}

/// A setting as the screen shows it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SettingItem {
    /// What commands name it by.
    pub key: String,
    /// The group it stands in on the screen.
    pub group: String,
    /// The heading it stands under: "Riding". Several groups may share one.
    pub section: String,
    /// Its name on the screen.
    pub label: String,
    /// What it does, in a sentence or two.
    pub help: String,
    /// What values it takes.
    pub form: SettingForm,
    /// The value until it is set.
    pub default: SettingValue,
    /// Its value.
    pub value: SettingValue,
    /// Whether that was chosen, or is only the default.
    pub is_set: bool,
    /// Why it has no effect yet, in words; none if it has.
    pub unavailable: Option<String>,
    /// What to ask before it is turned on: how many sessions go to intervals.icu at once.
    pub confirm: Option<String>,
    /// What holds while it is empty, in words: the folder of the worlds that is used.
    pub in_use: Option<String>,
}

/// What values a setting takes.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettingForm {
    /// On or off.
    Toggle,
    /// A whole number.
    Integer {
        /// Lowest value.
        min: i64,
        /// Highest value.
        max: i64,
        /// Its unit; empty if it has none.
        unit: String,
    },
    /// Any number.
    Number {
        /// Lowest value.
        min: f64,
        /// Highest value.
        max: f64,
        /// Its unit; empty if it has none.
        unit: String,
    },
    /// One of these.
    Choice(Vec<ChoiceItem>),
    /// A line of text, such as a path.
    Text,
}

/// One value of a choice.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ChoiceItem {
    /// What is set.
    pub value: String,
    /// What is shown.
    pub label: String,
}

impl From<SettingKind> for SettingForm {
    fn from(kind: SettingKind) -> Self {
        match kind {
            SettingKind::Toggle { .. } => Self::Toggle,
            SettingKind::Integer { min, max, unit, .. } => Self::Integer {
                min,
                max,
                unit: unit.to_owned(),
            },
            SettingKind::Number { min, max, unit, .. } => Self::Number {
                min,
                max,
                unit: unit.to_owned(),
            },
            SettingKind::Text { .. } => Self::Text,
            SettingKind::Choice { options, .. } => Self::Choice(
                options
                    .iter()
                    .map(|option| ChoiceItem {
                        value: option.value.to_owned(),
                        label: option.label.to_owned(),
                    })
                    .collect(),
            ),
        }
    }
}

impl SettingsState {
    /// The value of a setting.
    #[must_use]
    pub fn get<T: SettingType>(&self, setting: &Setting<T>) -> Option<T> {
        let item = self.items.iter().find(|i| i.key == setting.spec.key);
        let value = item.map(|item| item.value.clone());
        T::from_value(value.unwrap_or_else(|| setting.spec.default_value()))
    }
}

/// Why a setting has no effect yet.
fn unavailable(core: &Core, key: &str) -> Option<String> {
    let why = if key == STRAVA_PUBLISH.spec.key {
        strava::unavailable()
    } else {
        sync::wish_unavailable(core, key)
    };
    why.map(str::to_owned)
}

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<SettingsState> {
    let in_use = worlds::in_use(core, reader)?;
    let confirm = sync::confirm_mirror(core, reader)?;
    let items = reader
        .settings()?
        .into_iter()
        .map(|state| {
            let key = state.spec.key;
            let (value, is_set) = sync::wish(core, key).unwrap_or((state.value, state.is_set));
            SettingItem {
                key: key.to_owned(),
                group: state.spec.group().to_owned(),
                section: state.spec.section().to_owned(),
                label: state.spec.label.to_owned(),
                help: state.spec.help.to_owned(),
                form: state.spec.kind.into(),
                default: state.spec.default_value(),
                value,
                is_set,
                unavailable: unavailable(core, key),
                confirm: confirm.clone().filter(|_| key == MIRROR_CALENDAR.spec.key),
                in_use: in_use.clone().filter(|_| key == WORLDS_DIRECTORY.spec.key),
            }
        })
        .collect();
    Ok(SettingsState { items })
}

/// A step of the interface's size.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zoom {
    /// Larger.
    In,
    /// Smaller.
    Out,
    /// As it was at first.
    Reset,
}

impl App {
    /// The settings.
    #[must_use]
    pub fn settings(&self) -> Watch<SettingsState> {
        self.core().states.settings.watch()
    }

    /// Gives a setting a value. One it does not take is refused.
    pub fn set_setting(&self, key: impl Into<String>, value: SettingValue) -> Reply<()> {
        let key = key.into();
        self.submit(move |core| {
            if sync::is_of_account(&key) {
                return sync::set_wish(core, &key, Some(value));
            }
            Ok(core
                .store
                .write(|writer| writer.set_setting(Source::User, &key, &value))?)
        })
    }

    /// Gives a setting its default value again.
    pub fn reset_setting(&self, key: impl Into<String>) -> Reply<()> {
        let key = key.into();
        self.submit(move |core| {
            if sync::is_of_account(&key) {
                return sync::set_wish(core, &key, None);
            }
            Ok(core.store.write(|writer| writer.reset_setting(&key))?)
        })
    }

    /// Makes the interface larger or smaller, within its limits.
    pub fn zoom(&self, zoom: Zoom) -> Reply<()> {
        self.submit(move |core| {
            let SettingKind::Integer { min, max, .. } = ZOOM.spec.kind else {
                return Ok(());
            };
            Ok(core.store.write(|writer| {
                let step = match zoom {
                    Zoom::In => ZOOM_STEP,
                    Zoom::Out => -ZOOM_STEP,
                    Zoom::Reset => return writer.reset_setting(ZOOM.spec.key),
                };
                let size = (writer.setting(&ZOOM)? + step).clamp(min, max);
                writer.set_setting(Source::User, ZOOM.spec.key, &SettingValue::Integer(size))
            })?)
        })
    }
}
