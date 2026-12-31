//! The agents the app knows, as `agents.json` lists them: an entry is one of the agent
//! registry's own (<https://agentclientprotocol.com>), with what the app adds under `x-coach`.
//!
//! The app fetches no registry: the file is part of it, so a version is one that the app was
//! released with.
//!
//! A platform can be installed only with its archive's SHA-256 and sizes. Where one is
//! missing the app offers the link and nothing else. Today that is every platform but
//! `linux-x86_64`, the one whose release has been looked at.

use std::collections::BTreeMap;

use serde::Deserialize;

/// The entries that are part of the app.
const AGENTS: &str = include_str!("agents.json");

#[derive(Debug, Deserialize)]
struct Registry {
    agents: Vec<AgentEntry>,
}

/// An agent the app knows.
#[derive(Debug, Clone, Deserialize)]
pub struct AgentEntry {
    /// The app's name for it, and the name of its folder.
    pub id: String,
    /// What the rider knows it by.
    pub name: String,
    /// The version the app installs.
    pub version: String,
    pub(crate) distribution: Distribution,
    #[serde(rename = "x-coach")]
    pub(crate) coach: Additions,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Distribution {
    /// By platform: `linux-x86_64`, `darwin-aarch64`.
    pub(crate) binary: BTreeMap<String, Release>,
}

/// One platform's archive.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Release {
    pub(crate) archive: String,
    /// The program, from the archive's root.
    pub(crate) cmd: String,
    #[serde(default)]
    pub(crate) sha256: Option<String>,
}

/// What the app adds to the registry's entry.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Additions {
    /// What its program is called where programs are.
    pub(crate) programs: Vec<String>,
    /// By platform, in bytes.
    #[serde(default)]
    pub(crate) sizes: BTreeMap<String, Sizes>,
    /// Where the rider's data goes, for him to read.
    pub(crate) data_note: String,
    /// Where he gets it himself.
    pub(crate) install_link: String,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Sizes {
    pub(crate) download: u64,
    pub(crate) unpacked: u64,
}

impl AgentEntry {
    /// One entry from its JSON.
    ///
    /// # Errors
    ///
    /// If it is not an entry.
    pub fn from_json(json: &str) -> Result<Self, serde_json::Error> {
        serde_json::from_str(json)
    }

    /// Where the rider's data goes when this agent answers.
    #[must_use]
    pub fn data_note(&self) -> &str {
        &self.coach.data_note
    }

    /// Where the rider gets it himself.
    #[must_use]
    pub fn install_link(&self) -> &str {
        &self.coach.install_link
    }
}

/// The agents that are part of the app.
///
/// # Errors
///
/// Only if the file that is built in is broken, which a test rules out.
pub fn builtin_agents() -> Result<Vec<AgentEntry>, serde_json::Error> {
    serde_json::from_str::<Registry>(AGENTS).map(|registry| registry.agents)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_entries_that_are_built_in_are_whole() {
        let agents = builtin_agents().unwrap_or_default();
        assert_eq!(agents.len(), 1);
        let claude = &agents[0];
        assert_eq!(
            (claude.id.as_str(), claude.version.as_str()),
            ("claude", "0.120.1")
        );
        for (platform, release) in &claude.distribution.binary {
            assert!(release.archive.starts_with("https://"), "{platform}");
            assert!(release.archive.contains(&claude.version), "{platform}");
            let can_install = platform == "linux-x86_64";
            assert_eq!(release.sha256.is_some(), can_install, "{platform}");
            assert_eq!(claude.coach.sizes.contains_key(platform), can_install);
            if let Some(hash) = &release.sha256 {
                assert!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            }
        }
        assert!(claude.install_link().starts_with("https://"));
    }
}
