//! What a type is made of, as serde reads it: which fields, which of them may be null,
//! which words an enumeration has. Nothing has to be added to the type for it.
//!
//! [`trace`] has a value of the type read again and again, by a deserializer that makes
//! everything up and notes what it is asked for. An `Option` asks for something that may
//! be missing, an enumeration names its variants; with each reading it is given one that
//! was not looked into yet, until all are known.
//!
//! What it cannot see: a field that is left out when it is written
//! (`skip_serializing_if`), since that only concerns writing. The examples show those.

use std::cell::Cell;
use std::fmt;

use serde::de::value::{Error, StrDeserializer};
use serde::de::{
    Deserialize, DeserializeSeed, Deserializer, EnumAccess, Error as _, IntoDeserializer,
    MapAccess, SeqAccess, VariantAccess, Visitor,
};

/// What is known of a value.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shape {
    /// It may be null.
    pub is_optional: bool,
    pub kind: Kind,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub enum Kind {
    #[default]
    Unknown,
    /// Null, always.
    Nothing,
    Bool,
    Int,
    Float,
    Text,
    Id,
    /// "2026-12-25".
    Day,
    /// "2026-12-25T17:31:00", where the rider was.
    LocalTime,
    /// "2026-12-25T17:31:00Z".
    Moment,
    /// Whatever: a type that reads what it finds.
    Any,
    List(Box<Shape>),
    /// So many values, each of its own kind.
    Tuple(Vec<Shape>),
    /// Names that are not known beforehand.
    Map(Box<Shape>),
    Object {
        name: &'static str,
        fields: Vec<(&'static str, Shape)>,
    },
    Choice {
        name: &'static str,
        variants: Vec<Variant>,
    },
}

/// One of the values of an enumeration.
#[derive(Debug, Clone, PartialEq)]
pub struct Variant {
    pub word: &'static str,
    /// What comes with it: `{"word": ...}`. Without anything it is the word alone.
    pub content: Option<Shape>,
    is_seen: bool,
}

impl Shape {
    /// Whether every variant within has been looked into.
    fn is_complete(&self) -> bool {
        match &self.kind {
            Kind::Unknown => false,
            Kind::List(item) | Kind::Map(item) => item.is_complete(),
            Kind::Tuple(items) => items.iter().all(Self::is_complete),
            Kind::Object { fields, .. } => fields.iter().all(|(_, field)| field.is_complete()),
            Kind::Choice { variants, .. } => variants.iter().all(Variant::is_complete),
            _ => true,
        }
    }
}

impl Variant {
    fn is_complete(&self) -> bool {
        self.is_seen && self.content.as_ref().is_none_or(Shape::is_complete)
    }
}

/// What `T` is made of.
///
/// # Panics
/// If `T` cannot be made up, or contains itself.
pub fn trace<T: for<'de> Deserialize<'de>>() -> Shape {
    let mut shape = Shape::default();
    for _ in 0..10_000 {
        if let Err(error) = T::deserialize(Tracer(&mut shape)) {
            panic!("cannot be made up: {error}: {shape:#?}");
        }
        if shape.is_complete() {
            return shape;
        }
    }
    panic!("it has no end: {shape:#?}");
}

/// Makes up a value and notes in the shape what it was asked for.
struct Tracer<'a>(&'a mut Shape);

/// What a visitor waits for, in its own words.
struct Expected<'a, V>(&'a V);

impl<'de, V: Visitor<'de>> fmt::Display for Expected<'_, V> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.0.expecting(f)
    }
}

thread_local!(static LAST: Cell<f64> = const { Cell::new(0.0) });

/// Where the numbers begin again: what is checked for its range takes them below this.
const MOST: f64 = 900.0;

/// Each larger than the one before: bounds of zones have to ascend.
fn next_number() -> f64 {
    LAST.set(LAST.get() % MOST + 1.0);
    LAST.get()
}

/// Begins the numbers again now if `count` of them would not all ascend.
fn keep_ascending(count: usize) {
    if LAST.get() + count as f64 > MOST {
        LAST.set(0.0);
    }
}

macro_rules! simple {
    ($($method:ident => $kind:ident, $visit:ident, $value:expr;)+) => {
        $(fn $method<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
            self.0.kind = Kind::$kind;
            visitor.$visit($value)
        })+
    };
}

impl<'de> Deserializer<'de> for Tracer<'_> {
    type Error = Error;

    simple! {
        deserialize_any => Any, visit_str, "word";
        deserialize_bool => Bool, visit_bool, true;
        deserialize_i8 => Int, visit_i64, 1;
        deserialize_i16 => Int, visit_i64, 1;
        deserialize_i32 => Int, visit_i64, 1;
        deserialize_i64 => Int, visit_i64, 1;
        deserialize_u8 => Int, visit_u64, 1;
        deserialize_u16 => Int, visit_u64, 1;
        deserialize_u32 => Int, visit_u64, 1;
        deserialize_u64 => Int, visit_u64, 1;
        deserialize_f32 => Float, visit_f64, next_number();
        deserialize_f64 => Float, visit_f64, next_number();
        deserialize_char => Text, visit_str, "w";
    }

    fn deserialize_str<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        // Times and identifiers are texts, too; only their visitors tell them apart.
        let expected = Expected(&visitor).to_string().to_lowercase();
        let has = |word: &str| expected.contains(word);
        let (kind, example) = if has("timestamp") {
            (Kind::Moment, "2026-12-25T17:31:00Z")
        } else if has("datetime") {
            (Kind::LocalTime, "2026-12-25T17:31:00")
        } else if has("date") {
            (Kind::Day, "2026-12-25")
        } else if has("uuid") {
            (Kind::Id, "01a29eb2-1280-7330-9b90-73ad0a66c1f8")
        } else {
            (Kind::Text, "word")
        };
        self.0.kind = kind;
        visitor.visit_str(example)
    }

    fn deserialize_string<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    fn deserialize_bytes<V: Visitor<'de>>(self, _: V) -> Result<V::Value, Error> {
        Err(Error::custom("bytes have no place in JSON"))
    }

    fn deserialize_byte_buf<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_bytes(visitor)
    }

    fn deserialize_option<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.0.is_optional = true;
        visitor.visit_some(self)
    }

    fn deserialize_unit<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.0.kind = Kind::Nothing;
        visitor.visit_unit()
    }

    fn deserialize_unit_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_unit(visitor)
    }

    fn deserialize_newtype_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        visitor: V,
    ) -> Result<V::Value, Error> {
        visitor.visit_newtype_struct(self)
    }

    fn deserialize_seq<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if !matches!(self.0.kind, Kind::List(_)) {
            self.0.kind = Kind::List(Box::default());
        }
        let Kind::List(item) = &mut self.0.kind else {
            unreachable!()
        };
        visitor.visit_seq(Items(std::slice::from_mut(&mut **item).iter_mut()))
    }

    fn deserialize_tuple<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        if !matches!(self.0.kind, Kind::Tuple(_)) {
            self.0.kind = Kind::Tuple(vec![Shape::default(); len]);
        }
        let Kind::Tuple(items) = &mut self.0.kind else {
            unreachable!()
        };
        keep_ascending(len);
        visitor.visit_seq(Items(items.iter_mut()))
    }

    fn deserialize_tuple_struct<V: Visitor<'de>>(
        self,
        _: &'static str,
        len: usize,
        visitor: V,
    ) -> Result<V::Value, Error> {
        self.deserialize_tuple(len, visitor)
    }

    fn deserialize_map<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        if !matches!(self.0.kind, Kind::Map(_)) {
            self.0.kind = Kind::Map(Box::default());
        }
        let Kind::Map(item) = &mut self.0.kind else {
            unreachable!()
        };
        visitor.visit_map(Fields {
            left: std::iter::once(("word", &mut **item)),
            value: None,
        })
    }

    fn deserialize_struct<V: Visitor<'de>>(
        self,
        name: &'static str,
        names: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if !matches!(self.0.kind, Kind::Object { .. }) {
            let fields = names.iter().map(|name| (*name, Shape::default()));
            self.0.kind = Kind::Object {
                name,
                fields: fields.collect(),
            };
        }
        let Kind::Object { fields, .. } = &mut self.0.kind else {
            unreachable!()
        };
        visitor.visit_map(Fields {
            left: fields.iter_mut().map(|(name, shape)| (*name, shape)),
            value: None,
        })
    }

    fn deserialize_enum<V: Visitor<'de>>(
        self,
        name: &'static str,
        words: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        if !matches!(self.0.kind, Kind::Choice { .. }) {
            let variants = words.iter().map(|word| Variant {
                word,
                content: None,
                is_seen: false,
            });
            self.0.kind = Kind::Choice {
                name,
                variants: variants.collect(),
            };
        }
        let Kind::Choice { variants, .. } = &mut self.0.kind else {
            unreachable!()
        };
        // One that is not known yet, or the first again.
        let at = variants.iter().position(|variant| !variant.is_complete());
        let variant = &mut variants[at.unwrap_or(0)];
        variant.is_seen = true;
        visitor.visit_enum(Chosen(variant, name))
    }

    fn deserialize_identifier<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_str(visitor)
    }

    fn deserialize_ignored_any<V: Visitor<'de>>(self, visitor: V) -> Result<V::Value, Error> {
        self.deserialize_any(visitor)
    }
}

/// Each of these once.
struct Items<'a>(std::slice::IterMut<'a, Shape>);

impl<'de> SeqAccess<'de> for Items<'_> {
    type Error = Error;

    fn next_element_seed<T: DeserializeSeed<'de>>(
        &mut self,
        seed: T,
    ) -> Result<Option<T::Value>, Error> {
        let Some(shape) = self.0.next() else {
            return Ok(None);
        };
        seed.deserialize(Tracer(shape)).map(Some)
    }
}

struct Fields<'a, I> {
    left: I,
    value: Option<&'a mut Shape>,
}

impl<'a, 'de, I: Iterator<Item = (&'static str, &'a mut Shape)>> MapAccess<'de> for Fields<'a, I> {
    type Error = Error;

    fn next_key_seed<K: DeserializeSeed<'de>>(
        &mut self,
        seed: K,
    ) -> Result<Option<K::Value>, Error> {
        let Some((name, shape)) = self.left.next() else {
            return Ok(None);
        };
        self.value = Some(shape);
        let name: StrDeserializer<'static, Error> = name.into_deserializer();
        seed.deserialize(name).map(Some)
    }

    fn next_value_seed<V: DeserializeSeed<'de>>(&mut self, seed: V) -> Result<V::Value, Error> {
        let shape = self.value.take().ok_or_else(|| Error::custom("no key"))?;
        seed.deserialize(Tracer(shape))
            .map_err(|error| Error::custom(format!("{error} in {shape:?}")))
    }
}

/// A variant, and the name of its enumeration: what a variant holds has none of its own.
struct Chosen<'a>(&'a mut Variant, &'static str);

impl<'a, 'de> EnumAccess<'de> for Chosen<'a> {
    type Error = Error;
    type Variant = Content<'a>;

    fn variant_seed<V: DeserializeSeed<'de>>(
        self,
        seed: V,
    ) -> Result<(V::Value, Content<'a>), Error> {
        let word: StrDeserializer<'static, Error> = self.0.word.into_deserializer();
        Ok((
            seed.deserialize(word)?,
            Content(&mut self.0.content, self.1),
        ))
    }
}

struct Content<'a>(&'a mut Option<Shape>, &'static str);

impl<'de> VariantAccess<'de> for Content<'_> {
    type Error = Error;

    fn unit_variant(self) -> Result<(), Error> {
        Ok(())
    }

    fn newtype_variant_seed<T: DeserializeSeed<'de>>(self, seed: T) -> Result<T::Value, Error> {
        seed.deserialize(Tracer(self.0.get_or_insert_default()))
    }

    fn tuple_variant<V: Visitor<'de>>(self, len: usize, visitor: V) -> Result<V::Value, Error> {
        Tracer(self.0.get_or_insert_default()).deserialize_tuple(len, visitor)
    }

    fn struct_variant<V: Visitor<'de>>(
        self,
        fields: &'static [&'static str],
        visitor: V,
    ) -> Result<V::Value, Error> {
        Tracer(self.0.get_or_insert_default()).deserialize_struct(self.1, fields, visitor)
    }
}

mod tests {
    use coach_core::model::Id;
    use jiff::Timestamp;
    use jiff::civil::{Date, DateTime};
    use serde::Deserialize;

    use super::{Kind, Shape, trace};

    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    #[expect(dead_code, reason = "it is only looked at")]
    enum Stage {
        Idle,
        VeryBusy,
        Over {
            why: Option<String>,
            next: Box<Stage2>,
        },
    }

    #[derive(Deserialize)]
    #[serde(rename_all = "snake_case")]
    #[expect(dead_code, reason = "it is only looked at")]
    enum Stage2 {
        A,
        B(u8),
    }

    #[derive(Deserialize)]
    #[expect(dead_code, reason = "it is only looked at")]
    struct Thing {
        id: Id<u8>,
        day: Date,
        at: Option<DateTime>,
        made: Timestamp,
        count: u16,
        shares: Vec<(f32, Option<f64>)>,
        stage: Stage,
    }

    #[test]
    fn everything_a_type_has_is_found() {
        let shape = trace::<Thing>();
        let Kind::Object { name, fields } = &shape.kind else {
            panic!("{shape:?}");
        };
        assert_eq!((*name, fields.len()), ("Thing", 7));
        let field = |name: &str| -> &Shape {
            let found = fields.iter().find(|(known, _)| *known == name);
            &found.unwrap().1
        };
        assert_eq!(field("id").kind, Kind::Id);
        assert_eq!(field("day").kind, Kind::Day);
        assert_eq!(
            (&field("at").kind, field("at").is_optional),
            (&Kind::LocalTime, true)
        );
        assert_eq!(
            (&field("made").kind, field("made").is_optional),
            (&Kind::Moment, false)
        );
        assert_eq!(field("count").kind, Kind::Int);
        let Kind::List(item) = &field("shares").kind else {
            panic!("no list");
        };
        assert!(
            matches!(&item.kind, Kind::Tuple(two) if !two[0].is_optional && two[1].is_optional)
        );
        let Kind::Choice { variants, .. } = &field("stage").kind else {
            panic!("no choice");
        };
        let words: Vec<_> = variants
            .iter()
            .map(|v| (v.word, v.content.is_some()))
            .collect();
        assert_eq!(
            words,
            [("idle", false), ("very_busy", false), ("over", true)]
        );
        let over = variants[2].content.as_ref().unwrap();
        let Kind::Object { fields, .. } = &over.kind else {
            panic!("{over:?}");
        };
        assert!(fields[0].1.is_optional);
        let within = &fields[1].1.kind;
        assert!(matches!(within, Kind::Choice { variants, .. } if variants[1].content.is_some()));
    }
}
