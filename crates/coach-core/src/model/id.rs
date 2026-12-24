//! Identifiers.

use core::cmp::Ordering;
use core::fmt;
use core::hash::{Hash, Hasher};
use core::marker::PhantomData;
use core::str::FromStr;

use jiff::Timestamp;
use serde::{Deserialize, Deserializer, Serialize, Serializer};
use uuid::Uuid;

/// The identifier of a stored `T`: a UUID of version 7, which sorts by the time
/// it was made. Written as text, `0194…-…`.
pub struct Id<T> {
    uuid: Uuid,
    of: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    /// Makes an identifier from an instant and random bytes. The core has no
    /// source of either.
    #[must_use]
    pub fn from_parts(at: Timestamp, random: [u8; 10]) -> Self {
        let millis = u64::try_from(at.as_millisecond()).unwrap_or_default();
        Self::new(uuid::Builder::from_unix_timestamp_millis(millis, &random).into_uuid())
    }

    /// Makes the identifier of something known by a name and an instant. The
    /// same name and instant always give the same identifier, so that what is
    /// rebuilt from its source keeps the one it had.
    #[must_use]
    pub fn derived(at: Timestamp, name: &str) -> Self {
        let mut random = [0; 10];
        let (first, second) = (fnv1a(0, name), fnv1a(1, name));
        random[..8].copy_from_slice(&first.to_be_bytes());
        random[8..].copy_from_slice(&second.to_be_bytes()[..2]);
        Self::from_parts(at, random)
    }

    /// The identifier that is this UUID.
    #[must_use]
    pub fn new(uuid: Uuid) -> Self {
        Self {
            uuid,
            of: PhantomData,
        }
    }

    /// The bare UUID.
    #[must_use]
    pub fn uuid(self) -> Uuid {
        self.uuid
    }
}

/// The FNV-1a hash: small, and the same for ever, which the standard library
/// does not promise of its own.
fn fnv1a(seed: u8, text: &str) -> u64 {
    core::iter::once(seed)
        .chain(text.bytes())
        .fold(0xcbf2_9ce4_8422_2325, |hash, byte| {
            (hash ^ u64::from(byte)).wrapping_mul(0x0000_0100_0000_01b3)
        })
}

// Written out because a derive would ask the same of `T`.

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for Id<T> {}

impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.uuid == other.uuid
    }
}

impl<T> Eq for Id<T> {}

impl<T> PartialOrd for Id<T> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<T> Ord for Id<T> {
    fn cmp(&self, other: &Self) -> Ordering {
        self.uuid.cmp(&other.uuid)
    }
}

impl<T> Hash for Id<T> {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.uuid.hash(state);
    }
}

impl<T> fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({})", self.uuid)
    }
}

impl<T> fmt::Display for Id<T> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        self.uuid.fmt(f)
    }
}

impl<T> FromStr for Id<T> {
    type Err = uuid::Error;

    fn from_str(text: &str) -> Result<Self, uuid::Error> {
        text.parse().map(Self::new)
    }
}

impl<T> Serialize for Id<T> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        self.uuid.serialize(serializer)
    }
}

impl<'de, T> Deserialize<'de> for Id<T> {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        Uuid::deserialize(deserializer).map(Self::new)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_derived_id_is_stable_and_sorts_by_time() -> Result<(), jiff::Error> {
        let at = |text: &str| text.parse::<Timestamp>();
        let first = Id::<u8>::derived(at("2026-12-22T17:00:00Z")?, "2026-12-22T17-00-00Z");
        // Written down: a change would orphan what refers to a ride.
        assert_eq!(first.to_string(), "01a29eb2-1280-7330-9b90-73ad0a66c1f8");
        let twin = Id::derived(at("2026-12-22T17:00:00Z")?, "2026-12-22T17-00-00Z-2");
        let later = Id::derived(at("2026-12-22T17:00:01Z")?, "2026-12-22T17-00-00Z");
        assert_ne!(first, twin);
        assert!(first < later && twin < later);
        assert_eq!(first.to_string().parse(), Ok(first));
        assert_eq!(first.uuid().get_version_num(), 7);
        Ok(())
    }
}
