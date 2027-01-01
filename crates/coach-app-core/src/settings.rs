//! The settings, by their typed schema ([`coach_core::model::settings`]).

use std::sync::Arc;

use coach_core::model::settings::{
    COACH_LOOKS_AT_RIDES, COACH_LOOKS_WITH_KEYS, COACH_PROVIDER, ChoiceOption, MIRROR_CALENDAR,
    STRAVA_PUBLISH, Setting, SettingKind, SettingType, SettingValue, WORLDS_QUALITY, ZOOM,
};
use coach_core::model::{Conversation, Id, Source};
use coach_store::Reader;
use serde::{Deserialize, Serialize};

use crate::app::{App, Core, lock};
use crate::command::Command;
use crate::error::Result;
use crate::graphics;
use crate::look;
use crate::offer::{Action, Offer};
use crate::reply::{Reply, Watch};
use crate::sync;

/// How much one press of Ctrl + changes the zoom, in percent points.
const ZOOM_STEP: i64 = 10;

/// What can be chosen of rides and Strava without a link.
const WITHOUT_LINK: [ChoiceOption; 2] = [
    ChoiceOption {
        value: "ask",
        label: "Ask after each ride",
    },
    ChoiceOption {
        value: "never",
        label: "Never",
    },
];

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
    /// What it does, in a sentence or two; empty if there is nothing to add to its label.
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
    /// Why it has no effect yet, in words; none if it has.
    pub unavailable: Option<String>,
    /// What to ask before it is turned on: how many sessions go to intervals.icu at once.
    pub confirm: Option<String>,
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
fn options(key: &str, kind: SettingKind, chosen: &SettingValue) -> Vec<Offer> {
    let SettingKind::Choice { options, .. } = kind else {
        return Vec::new();
    };
    let option = |option: &ChoiceOption| {
        let value = SettingValue::Text(option.value.to_owned());
        let is_chosen = value == *chosen;
        let key = key.to_owned();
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
    let confirm = sync::confirm_mirror(core, reader)?;
    let is_linked = core.strava.is_linked();
    let items = reader
        .settings()?
        .into_iter()
        // Chosen in the coach's cards, which the chat tells: no row of this screen.
        .filter(|state| {
            let hidden = [COACH_PROVIDER.spec.key, COACH_LOOKS_WITH_KEYS.spec.key];
            !hidden.contains(&state.spec.key)
        })
        .map(|state| {
            let key = state.spec.key;
            let (value, is_set) = sync::wish(core, key).unwrap_or((state.value, state.is_set));
            let mut kind = state.spec.kind;
            let is_publish = key == STRAVA_PUBLISH.spec.key;
            let value = match &value {
                // Without a link nothing is sent by itself: "always" asks, as "ask" does.
                SettingValue::Text(rule) if is_publish && !is_linked && rule == "always" => {
                    SettingValue::Text("ask".to_owned())
                }
                _ => value,
            };
            let billing = lock(&core.billing).clone();
            let help = if key == COACH_LOOKS_AT_RIDES.spec.key
                && let Some(billing) = &billing
            {
                billing
            } else if key == WORLDS_QUALITY.spec.key {
                let chosen = String::from_value(value.clone()).unwrap_or_default();
                graphics::note(core, &chosen)
            } else if is_publish && is_linked {
                ""
            } else {
                state.spec.help
            };
            if let SettingKind::Choice { options, .. } = &mut kind
                && is_publish
                && !is_linked
            {
                *options = &WITHOUT_LINK;
            }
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
            SettingItem {
                form_kind,
                options: options(state.spec.key, kind, &value),
                min,
                max,
                unit: unit.to_owned(),
                value_text: value_text(kind, &value),
                unavailable_text: sync::wish_unavailable(core, key).map(str::to_owned),
                confirm_text: confirm.clone(),
                key: key.to_owned(),
                group: state.spec.group().to_owned(),
                section: state.spec.section().to_owned(),
                label: state.spec.label.to_owned(),
                help: help.to_owned(),
                form: kind.into(),
                default: state.spec.default_value(),
                value,
                is_set,
                unavailable: sync::wish_unavailable(core, key).map(str::to_owned),
                confirm,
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

    /// Which coach the rider has chosen.
    pub fn coach_provider(&self) -> Reply<String> {
        self.submit(|core| {
            let chosen = core.store.read(|reader| reader.setting(&COACH_PROVIDER))?;
            Ok(chosen)
        })
    }

    /// Notes which coach the rider has chosen. Where rides are not looked at with him, the
    /// looks that wait are taken off their rides: their conversations are said.
    pub fn choose_coach_provider(&self, id: impl Into<String>) -> Reply<Vec<Id<Conversation>>> {
        let id = SettingValue::Text(id.into());
        self.submit(move |core| {
            Ok(core.store.write(|writer| {
                writer.set_setting(Source::User, COACH_PROVIDER.spec.key, &id)?;
                look::drop_unless_looking(writer)
            })?)
        })
    }

    /// Notes who pays for the chosen coach, where that is not what the setting of the look
    /// says by itself. For the service that runs the chat.
    pub fn set_coach_billing(&self, text: Option<String>) -> Reply<()> {
        self.submit(move |core| {
            *lock(&core.billing) = text;
            core.show_settings();
            Ok(())
        })
    }

    /// Whether the coach looks at a ride by itself once it is saved.
    pub fn coach_looks_by_itself(&self) -> Reply<bool> {
        self.submit(|core| Ok(core.store.read(look::looks_by_itself)?))
    }

    /// Notes whether the rider wants rides looked at with a provider that his key pays.
    pub fn set_coach_looks_with_key(&self, provider: impl Into<String>, on: bool) -> Reply<()> {
        let provider = provider.into();
        self.submit(move |core| {
            Ok(core.store.write(|writer| {
                let chosen = writer.setting(&COACH_LOOKS_WITH_KEYS)?;
                let mut providers: Vec<&str> = chosen
                    .split_whitespace()
                    .filter(|one| *one != provider)
                    .collect();
                if on {
                    providers.push(&provider);
                }
                let value = SettingValue::Text(providers.join(" "));
                writer.set_setting(Source::User, COACH_LOOKS_WITH_KEYS.spec.key, &value)
            })?)
        })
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
