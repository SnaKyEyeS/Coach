//! How what is stored is read again.
//!
//! The types of `coach_core::model` refuse fields they do not know, because people,
//! files and the coach write them too and have to learn of a mistake. What the app
//! itself has stored is no mistake: here a field that a type does not have is passed
//! over. (Workouts are the exception: they are kept in the format of workout files,
//! which has checks of its own.)
//!
//! A row that still cannot be read is [set aside](SetAside): it stays in the database,
//! the others are read, and the rider is told which one it is.

use core::fmt;

use serde::de::value::{MapDeserializer, SeqDeserializer, StringDeserializer};
use serde::de::{
    DeserializeOwned, DeserializeSeed, Deserializer, EnumAccess, Error as _, IntoDeserializer,
    Unexpected, VariantAccess, Visitor,
};
use serde_json::{Error, Map, Value};

#[cfg(test)]
mod samples;
#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic)]
mod tests;

/// A row that cannot be read. It is left where it is.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SetAside {
    /// The table it is in.
    pub table: &'static str,
    /// What kind of thing it is: "planned session".
    pub what: &'static str,
    /// Its identifier.
    pub id: String,
    /// Which one it is, in a sentence for the rider.
    pub sentence: String,
    /// Why it cannot be read.
    pub reason: String,
}

impl fmt::Display for SetAside {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} ({})", self.sentence, self.reason)
    }
}

impl SetAside {
    /// What to tell the rider of several: each by itself, or of many of a kind how many
    /// they are.
    #[must_use]
    pub fn tell(rows: &[Self]) -> Vec<String> {
        /// More of a kind than this are told as one.
        const FEW: usize = 3;
        let mut sentences = Vec::new();
        let mut kinds: Vec<&str> = rows.iter().map(|row| row.what).collect();
        kinds.sort_unstable();
        kinds.dedup();
        for kind in kinds {
            let rows: Vec<_> = rows.iter().filter(|row| row.what == kind).collect();
            match rows[..] {
                [first, ..] if rows.len() > FEW => sentences.push(format!(
                    "{} things of the kind \"{kind}\" cannot be read and are left out. They are \
                     still in the data. The first: {first}",
                    rows.len()
                )),
                _ => sentences.extend(rows.iter().map(ToString::to_string)),
            }
        }
        sentences
    }
}

/// What to call a row whose content cannot be read as its type: what the rider would
/// know it by, as far as that is there.
pub(crate) fn describe(what: &str, key: Option<&str>, data: &str) -> String {
    /// Longest name, in characters.
    const LONGEST: usize = 60;
    let data: Value = serde_json::from_str(data).unwrap_or_default();
    let text = |paths: &[&str]| {
        let found = paths.iter().find_map(|path| data.pointer(path)?.as_str());
        found.map(str::to_owned)
    };
    let name = text(&[
        "/title",
        "/name",
        "/annotations/title",
        "/facts/workout",
        "/workout/name",
        "/draft/reason",
        "/text",
    ]);
    let name = name.or_else(|| key.map(str::to_owned)).map(|name| {
        let short: String = name.chars().take(LONGEST).collect();
        let dots = if short.len() < name.len() { "…" } else { "" };
        format!(" \"{short}{dots}\"")
    });
    let day = text(&["/date", "/facts/date"]).map(|day| format!(" of {day}"));
    format!(
        "The {what}{}{} cannot be read and is left out. It is still in the data.",
        name.unwrap_or_default(),
        day.unwrap_or_default()
    )
}

/// Reads what was stored.
pub(crate) fn read<T: DeserializeOwned>(json: &str) -> Result<T, Error> {
    read_value(serde_json::from_str(json)?)
}

/// As [`read`], from JSON that has been parsed.
pub(crate) fn read_value<T: DeserializeOwned>(json: Value) -> Result<T, Error> {
    T::deserialize(Stored(json))
}

/// JSON that hands a type only the fields it has.
struct Stored(Value);

impl IntoDeserializer<'_, Error> for Stored {
    type Deserializer = Self;

    fn into_deserializer(self) -> Self {
        self
    }
}

fn visit_object<'de, V: Visitor<'de>>(
    object: Map<String, Value>,
    is_known: impl Fn(&str) -> bool,
    visitor: V,
) -> Result<V::Value, Error> {
    let known = object
        .into_iter()
        .filter(|(name, _)| is_known(name))
        .map(|(name, value)| (name, Stored(value)));
    visitor.visit_map(MapDeserializer::new(known))
}

impl<'de> Deserializer<'de> for Stored {
    type Error = Error;

    fn deserialize_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Value::Array(items) => {
                visitor.visit_seq(SeqDeserializer::new(items.into_iter().map(Stored)))
            }
            Value::Object(object) => visit_object(object, |_| true, visitor),
            simple => simple.deserialize_any(visitor),
        }
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        match self.0 {
            Value::Object(object) => visit_object(object, |name| fields.contains(&name), visitor),
            other => Self(other).deserialize_any(visitor),
        }
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        match self.0 {
            Value::Null => visitor.visit_none(),
            _ => visitor.visit_some(self),
        }
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _name: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        _name: &'static str,
        _variants: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        let mut object = match self.0 {
            Value::String(kind) => {
                return visitor.visit_enum(Choice {
                    kind,
                    content: None,
                });
            }
            Value::Object(object) if object.len() == 1 => object.into_iter(),
            _ => return Err(Error::custom("must be a kind, or an object with one field")),
        };
        let Some((kind, content)) = object.next() else {
            return Err(Error::custom("must have a kind"));
        };
        visitor.visit_enum(Choice {
            kind,
            content: Some(content),
        })
    }

    serde::forward_to_deserialize_any! {
        bool i8 i16 i32 i64 i128 u8 u16 u32 u64 u128 f32 f64 char str string bytes
        byte_buf unit unit_struct seq tuple tuple_struct map identifier ignored_any
    }
}

/// One of several kinds, with what belongs to it.
struct Choice {
    kind: String,
    content: Option<Value>,
}

impl<'de> EnumAccess<'de> for Choice {
    type Error = Error;
    type Variant = Content;

    fn variant_seed<V: DeserializeSeed<'de>>(self, seed: V) -> Result<(V::Value, Content), Error> {
        let kind: StringDeserializer<Error> = self.kind.into_deserializer();
        Ok((seed.deserialize(kind)?, Content(self.content)))
    }
}

struct Content(Option<Value>);

impl Content {
    fn get(self) -> Result<Stored, Error> {
        let content = self.0.map(Stored);
        content.ok_or_else(|| Error::invalid_type(Unexpected::UnitVariant, &"a kind with content"))
    }
}

impl<'de> VariantAccess<'de> for Content {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        match self.0 {
            None | Some(Value::Null) => Ok(()),
            Some(_) => Err(Error::custom("must be a kind without content")),
        }
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(self.get()?)
    }

    fn tuple_variant<V: Visitor<'de>>(self, _: usize, visitor: V) -> Result<V::Value, Error> {
        self.get()?.deserialize_any(visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.get()?.deserialize_struct("", fields, visitor)
    }
}
