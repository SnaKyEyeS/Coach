//! The settings, by their typed schema ([`coach_core::model::settings`]).

use std::sync::Arc;

use coach_core::model::Source;
use coach_core::model::settings::{
    ChoiceOption, MIRROR_CALENDAR, Setting, SettingKind, SettingSpec, SettingType, SettingValue,
    WORLDS_DIRECTORY, ZOOM,
};
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core};
use crate::command::Command;
use crate::error::Result;
use crate::offer::{Action, Offer};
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
    /// What values it takes, in a word: which of the fields below matter.
    pub form_kind: FormKind,
    /// The values of a choice, each to be pressed; empty for any other.
    pub options: Vec<Offer>,
    /// The lowest value of a number.
    pub min: Option<f64>,
    /// The highest value of a number.
    pub max: Option<f64>,
    /// The unit of a number; empty if it has none.
    pub unit: String,
    /// Its value in words: "Sonnet", "5 min", "On".
    pub value_text: String,
    /// Why it has no effect yet; none if it has.
    pub unavailable_text: Option<String>,
    /// What to ask before it is turned on.
    pub confirm_text: Option<String>,
    /// What holds while it is empty.
    pub in_use_text: Option<String>,
    /// What is wrong with the value as it stands, in words: a folder with no worlds in it.
    pub problem_text: Option<String>,
    /// Why it has no effect yet, in words; none if it has.
    pub unavailable: Option<String>,
    /// What to ask before it is turned on: how many sessions go to intervals.icu at once.
    pub confirm: Option<String>,
    /// What holds while it is empty, in words: the folder of the worlds that is used.
    pub in_use: Option<String>,
}

/// What values a setting takes, in a word.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FormKind {
    /// On or off.
    Toggle,
    /// A whole number, from `min` to `max`.
    Integer,
    /// Any number, from `min` to `max`.
    Number,
    /// One of `options`.
    Choice,
    /// A line of text, such as an address.
    Text,
    /// A folder: its whole path, or empty. It is chosen with a dialog, not typed.
    Folder,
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
    /// A line of text, such as an address.
    Text,
    /// A folder, chosen with a dialog.
    Folder,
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
            SettingKind::Folder => Self::Folder,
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

/// The value of a setting in words.
fn value_text(kind: SettingKind, value: &SettingValue) -> String {
    let with_unit = |number: String, unit: &str| format!("{number} {unit}").trim_end().to_owned();
    match (kind, value) {
        (_, SettingValue::Bool(true)) => "On".to_owned(),
        (_, SettingValue::Bool(false)) => "Off".to_owned(),
        (SettingKind::Integer { unit, .. }, SettingValue::Integer(number)) => {
            with_unit(number.to_string(), unit)
        }
        (SettingKind::Number { unit, .. }, SettingValue::Number(number)) => {
            with_unit(number.to_string(), unit)
        }
        (SettingKind::Choice { options, .. }, SettingValue::Text(text)) => {
            let option = options.iter().find(|option| option.value == text);
            option.map_or_else(|| text.clone(), |option| option.label.to_owned())
        }
        (SettingKind::Folder, SettingValue::Text(path)) if path.is_empty() => "None".to_owned(),
        (_, SettingValue::Text(text)) => text.clone(),
        (_, SettingValue::Integer(number)) => number.to_string(),
        (_, SettingValue::Number(number)) => number.to_string(),
    }
}

/// The values of a choice, each to be pressed.
pub(crate) fn options(spec: &SettingSpec, chosen: &SettingValue) -> Vec<Offer> {
    let SettingKind::Choice { options, .. } = spec.kind else {
        return Vec::new();
    };
    let option = |option: &ChoiceOption| {
        let value = SettingValue::Text(option.value.to_owned());
        let is_chosen = value == *chosen;
        let key = spec.key.to_owned();
        let set = Command::SetSetting { key, value };
        Offer {
            is_chosen,
            ..Offer::new(Action::Choose, option.label, set)
        }
    };
    options.iter().map(option).collect()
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

pub(crate) fn load(core: &Core, reader: &Reader<'_>) -> Result<SettingsState> {
    let in_use = worlds::in_use(core, reader)?;
    let no_worlds = worlds::none_found(core, reader)?;
    let confirm = sync::confirm_mirror(core, reader)?;
    let items = reader
        .settings()?
        .into_iter()
        .map(|state| {
            let key = state.spec.key;
            let (value, is_set) = sync::wish(core, key).unwrap_or((state.value, state.is_set));
            let kind = state.spec.kind;
            let (form_kind, min, max, unit) = match kind {
                SettingKind::Toggle { .. } => (FormKind::Toggle, None, None, ""),
                SettingKind::Integer { min, max, unit, .. } => {
                    (FormKind::Integer, Some(min as f64), Some(max as f64), unit)
                }
                SettingKind::Number { min, max, unit, .. } => {
                    (FormKind::Number, Some(min), Some(max), unit)
                }
                SettingKind::Choice { .. } => (FormKind::Choice, None, None, ""),
                SettingKind::Text { .. } => (FormKind::Text, None, None, ""),
                SettingKind::Folder => (FormKind::Folder, None, None, ""),
            };
            let confirm = confirm.clone().filter(|_| key == MIRROR_CALENDAR.spec.key);
            let in_use = in_use.clone().filter(|_| key == WORLDS_DIRECTORY.spec.key);
            let problem = no_worlds.filter(|_| key == WORLDS_DIRECTORY.spec.key);
            SettingItem {
                problem_text: problem.map(str::to_owned),
                form_kind,
                options: options(state.spec, &value),
                min,
                max,
                unit: unit.to_owned(),
                value_text: value_text(kind, &value),
                unavailable_text: sync::wish_unavailable(core, key).map(str::to_owned),
                confirm_text: confirm.clone(),
                in_use_text: in_use.clone(),
                key: key.to_owned(),
                group: state.spec.group().to_owned(),
                section: state.spec.section().to_owned(),
                label: state.spec.label.to_owned(),
                help: state.spec.help.to_owned(),
                form: state.spec.kind.into(),
                default: state.spec.default_value(),
                value,
                is_set,
                unavailable: sync::wish_unavailable(core, key).map(str::to_owned),
                confirm,
                in_use,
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
