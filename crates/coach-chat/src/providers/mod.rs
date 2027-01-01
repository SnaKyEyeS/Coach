//! The agents the app knows, as `agents.json` lists them: an entry is one of the agent
//! registry's own (<https://agentclientprotocol.com>), with what the app adds under `x-coach`.
//!
//! The app fetches no registry: the file is part of it, so a version is one that the app was
//! released with.
//!
//! A platform can be installed only with its archive's SHA-256 and size. Where one is missing
//! the app offers the link and nothing else. What an archive unpacks to was measured for
//! `linux-x86_64` only; for the others it is [estimated](Sizes::unpacked).

mod card;
mod desk;
mod reach;

use std::collections::BTreeMap;

use serde::Deserialize;
use serde_json::{Map, Value};

use crate::acp::{AgentError, CliSignIn, Profile, StartCheck};
use crate::backend::FailureKind;
use crate::claude_check;

pub use card::{CardStatus, PageWords, ProviderCard, ProviderCards};
pub use desk::Desk;
pub use reach::{Agent, ClaudeCode, Presence, Provider};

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
    /// Whose sign-in it uses, for him to read.
    #[serde(default)]
    sign_in_note: String,
    /// Where he gets it himself.
    pub(crate) install_link: String,
    /// Variables of the app's environment that the agent gets beside what every program does.
    #[serde(default)]
    pass_env: Vec<String>,
    /// Variables that are set for it.
    #[serde(default)]
    env: BTreeMap<String, String>,
    /// What goes into a session's `_meta`. `"${app_tools}"` stands for the names of the app's
    /// tools as Claude Code writes them.
    #[serde(default)]
    session_meta: Option<Map<String, Value>>,
    /// Where in a call's `_meta` the tool's name stands.
    #[serde(default)]
    tool_name: Option<String>,
    #[serde(default)]
    start_check: Option<StartCheck>,
    #[serde(default)]
    sign_in: Option<CliSignIn>,
    /// Whose errors its errors are; none for the protocol's alone.
    #[serde(default)]
    errors: Option<Errors>,
    /// The variable that says where it keeps its settings and sign-in.
    #[serde(default)]
    settings_variable: Option<String>,
    /// The model of a rider who has chosen none; without one, none is asked for.
    #[serde(default)]
    default_model: Option<String>,
    /// The effort of a rider who has chosen none.
    #[serde(default)]
    effort: String,
    /// The session mode in which what is not allowed is refused without a question.
    #[serde(default)]
    mode: Option<String>,
}

/// A vendor whose errors the app knows.
#[derive(Debug, Clone, Copy, Deserialize)]
#[serde(rename_all = "snake_case")]
enum Errors {
    Claude,
}

#[derive(Debug, Clone, Copy, Deserialize)]
pub(crate) struct Sizes {
    /// The archive's size.
    pub(crate) download: u64,
    /// What it unpacks to, only where that was measured.
    #[serde(default)]
    measured_unpacked: Option<u64>,
}

/// An archive that was not unpacked is taken to hold 2.1 times its size: the ratio measured
/// for Claude's `linux-x86_64` archive (491 to 244 MB), rounded up.
const ESTIMATED_TENTHS: u64 = 21;

impl Sizes {
    /// What the archive unpacks to: measured, or else an estimate.
    pub(crate) fn unpacked(self) -> u64 {
        self.measured_unpacked
            .unwrap_or_else(|| self.download.saturating_mul(ESTIMATED_TENTHS) / 10)
    }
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

    /// How the app runs it: what it needs to be told and how what it says is read.
    #[must_use]
    pub fn profile(&self) -> Profile {
        let coach = &self.coach;
        let names: Vec<&str> = coach.programs.iter().map(String::as_str).collect();
        let mut profile = Profile::new(self.name.clone(), &names);
        profile.passed_on.clone_from(&coach.pass_env);
        profile.environment = coach.env.clone().into_iter().collect();
        profile.session_meta = coach.session_meta.clone().map(|mut meta| {
            meta.values_mut().for_each(with_tools);
            meta
        });
        profile.tool_name.clone_from(&coach.tool_name);
        profile.start_check = coach.start_check;
        profile.cli.clone_from(&coach.sign_in);
        profile
            .settings_variable
            .clone_from(&coach.settings_variable);
        profile.default_model.clone_from(&coach.default_model);
        profile.usual_effort.clone_from(&coach.effort);
        profile.mode.clone_from(&coach.mode);
        if let Some(Errors::Claude) = coach.errors {
            profile.failure = claude_kind;
            profile.sentence = claude_sentence;
        }
        profile
    }

    /// The variable that says where it keeps its settings and sign-in.
    pub(crate) fn settings_variable(&self) -> Option<&str> {
        self.coach.settings_variable.as_deref()
    }

    /// Where the rider's data goes when this agent answers.
    #[must_use]
    pub fn data_note(&self) -> &str {
        &self.coach.data_note
    }

    /// What leads from its program to a second one that it needs, Claude Code beside Claude's
    /// adapter: none if there is no such program.
    pub(crate) fn second_program(&self) -> Option<&[String]> {
        let leading = &self.coach.sign_in.as_ref()?.leading;
        (!leading.is_empty()).then_some(leading.as_slice())
    }

    /// Whether it has a command line to sign in and out with.
    pub(crate) fn signs_in(&self) -> bool {
        self.coach.sign_in.is_some()
    }

    /// Whose sign-in it uses.
    #[must_use]
    pub fn sign_in_note(&self) -> &str {
        &self.coach.sign_in_note
    }

    /// Where the rider gets it himself.
    #[must_use]
    pub fn install_link(&self) -> &str {
        &self.coach.install_link
    }
}

/// Puts the app's tools where the entry says so.
fn with_tools(value: &mut Value) {
    match value {
        Value::String(text) if text == "${app_tools}" => {
            *value = coach_mcp::tools()
                .iter()
                .map(|tool| claude_check::qualified(tool.name))
                .collect();
        }
        Value::Array(items) => items.iter_mut().for_each(with_tools),
        Value::Object(fields) => fields.values_mut().for_each(with_tools),
        _ => {}
    }
}

/// The category Claude's agent gives an error, as `data.errorKind`: not verified.
fn category(error: &AgentError) -> &str {
    error
        .data
        .as_ref()
        .and_then(|data| data["errorKind"].as_str())
        .unwrap_or_default()
}

fn claude_kind(error: &AgentError) -> Option<FailureKind> {
    let details = error.data.as_ref().and_then(|d| d["details"].as_str());
    let words = format!("{} {}", error.message, details.unwrap_or_default());
    // The adapter lives on when its Claude Code dies under an answer, and says so by these
    // (read in its source).
    if matches!(category(error), "no_result" | "worker_shutdown")
        || words.contains("process exited unexpectedly")
    {
        return Some(FailureKind::Stopped);
    }
    // The protocol tells no status of the service's answer: Claude Code's words hold it. Not
    // verified of the adapter.
    let status = claude_check::status_in(&words);
    claude_check::sort(category(error), status, &words).map(|(kind, _)| kind)
}

fn claude_sentence(kind: FailureKind, error: Option<&AgentError>) -> Option<&'static str> {
    // The code of the protocol's draft for a service at capacity.
    let is_busy = error.is_some_and(|error| {
        error.code == -32004 || matches!(category(error), "overloaded" | "server_error")
    });
    claude_check::sentence(kind, is_busy)
}

/// Claude's agent as the app knows it.
///
/// # Errors
///
/// Only if the built-in file is broken, or has no such entry, which a test rules out.
pub(crate) fn claude_profile() -> Result<Profile, serde_json::Error> {
    builtin_agents()?
        .iter()
        .find(|agent| agent.id == "claude")
        .map(AgentEntry::profile)
        .ok_or_else(|| serde::de::Error::custom("no entry for Claude"))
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
            let hash = release.sha256.as_deref().unwrap_or_default();
            assert!(hash.len() == 64 && hash.bytes().all(|b| b.is_ascii_hexdigit()));
            let sizes = claude.coach.sizes[platform];
            assert_eq!(
                sizes.measured_unpacked.is_some(),
                platform == "linux-x86_64"
            );
        }
        assert_eq!(claude.distribution.binary.len(), 4);
        let profile = claude_profile().unwrap_or_else(|error| unreachable!("{error}"));
        assert_eq!(profile.programs, ["claude-agent-acp"]);
        assert_eq!(profile.start_check, Some(StartCheck::Claude));
        assert_eq!(
            profile.cli.map(|cli| cli.leading),
            Some(vec!["--cli".to_owned()])
        );
        // The same for both ways to Claude Code.
        let direct = crate::claude::ClaudeConfig::new(
            "",
            coach_mcp::Endpoint {
                url: String::new(),
                secret: String::new(),
            },
        );
        assert_eq!((profile.default_model, direct.model), (None, String::new()));
        assert_eq!(
            profile.settings_variable.as_deref(),
            Some("CLAUDE_CONFIG_DIR")
        );
        assert_eq!(profile.usual_effort, "medium");
        // The mode in which the agent asks, whatever the account starts a session in.
        assert_eq!(profile.mode.as_deref(), Some("default"));
        // No file is put into a conversation for a path with "@".
        assert!(
            profile
                .environment
                .contains(&("CLAUDE_CODE_DISABLE_ATTACHMENTS".to_owned(), "1".to_owned()))
        );
        let meta = Value::Object(profile.session_meta.unwrap_or_default());
        let options = &meta["claudeCode"]["options"];
        assert_eq!(options["tools"], serde_json::json!([]));
        assert_eq!(options["settingSources"], serde_json::json!([]));
        assert_eq!(options["strictMcpConfig"], true);
        // Nothing that is sent is taken for typed: no command, no `@` file, no keyword.
        assert_eq!(options["verbatimPrompts"], true);
        // It would spend the rider's subscription with nobody asking.
        assert_eq!(options["settings"]["idleCompaction"], false);
        let allowed = options["allowedTools"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(allowed.len(), coach_mcp::tools().len());
        assert!(
            allowed
                .iter()
                .all(|tool| tool.as_str().is_some_and(|t| t.starts_with("mcp__coach__")))
        );
        assert_eq!(
            meta["claudeCode"]["emitRawSDKMessages"][0]["subtype"],
            "init"
        );
        // A proposal waits up to an hour for the rider.
        for key in ["MCP_TOOL_TIMEOUT", "CLAUDE_CODE_MCP_TOOL_IDLE_TIMEOUT"] {
            let set = profile.environment.iter().find(|(name, _)| name == key);
            assert_eq!(
                set.map(|(_, value)| value.as_str()),
                Some("3600000"),
                "{key}"
            );
        }
        let estimate = claude.coach.sizes["darwin-aarch64"].unpacked();
        assert_eq!(estimate, 474_639_087);
        assert!(claude.install_link().starts_with("https://"));
    }
}
