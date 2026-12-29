//! A text that is never shown: a key, a token, the secret of an application.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A text that must not be shown: a key.
#[derive(Clone, PartialEq, Eq, Serialize)]
#[serde(transparent)]
pub struct Secret(String);

impl<'de> Deserialize<'de> for Secret {
    /// Says what is wrong without repeating it, as the usual message would: that
    /// message ends in logs.
    fn deserialize<D: serde::Deserializer<'de>>(
        deserializer: D,
    ) -> std::result::Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged)]
        enum Given {
            Text(String),
            Other(serde::de::IgnoredAny),
        }
        match Given::deserialize(deserializer)? {
            Given::Text(text) => Ok(Self(text)),
            Given::Other(_) => Err(serde::de::Error::custom("a secret is a text")),
        }
    }
}

impl Secret {
    /// Keeps a text from being shown.
    #[must_use]
    pub fn new(text: impl Into<String>) -> Self {
        Self(text.into())
    }

    /// The text itself, for the one server it is meant for and the file it is kept in.
    #[must_use]
    pub fn reveal(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for Secret {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Secret")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_secret_is_not_repeated() -> std::result::Result<(), serde_json::Error> {
        let secret: Secret = serde_json::from_str("\"12345\"")?;
        assert_eq!(secret, Secret::new("12345"));
        assert_eq!(format!("{secret:?}"), "Secret");
        for wrong in ["12345", "[\"12345\"]", "{\"key\": \"12345\"}", "null"] {
            let error = serde_json::from_str::<Secret>(wrong).map_err(|error| error.to_string());
            assert!(
                error.is_err_and(|error| !error.contains("12345")),
                "{wrong}"
            );
        }
        Ok(())
    }
}
