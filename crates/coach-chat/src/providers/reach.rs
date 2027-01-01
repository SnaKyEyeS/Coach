//! How the app reaches a provider: where its program is, whether it can be fetched, and what
//! answers when it is chosen.
//!
//! Two ways are built in. [`ClaudeCode`] is the installed Claude Code, driven directly: the
//! app cannot fetch it. [`Agent`] is an agent of the list the app knows, which it can install
//! and drive over the Agent Client Protocol.

use std::path::{Path, PathBuf};

use coach_core::model::settings::{COACH_EFFORT, COACH_MODEL, Setting};
use coach_mcp::Endpoint;

use super::{AGENT_SETTINGS, AgentEntry, AgentSettings};
use crate::acp::{AcpBackend, AcpConfig};
use crate::backend::ChatBackend;
use crate::claude::{ClaudeCodeBackend, ClaudeConfig, is_missing};
use crate::install::{Found, Install, Installer};

/// Where Claude Code is explained to whoever installs it by hand. Not verified.
const CLAUDE_CODE_LINK: &str = "https://code.claude.com/docs/en/setup";
const CLAUDE: &str = "claude";

/// Whether a provider's program is there.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Presence {
    /// It is not.
    Missing,
    /// It is.
    Present {
        /// Where, if whatever answers has to be told.
        program: Option<PathBuf>,
        /// The version it said, if it was asked.
        version: Option<String>,
    },
}

/// A coach the rider can choose, as the app reaches it.
pub trait Provider: Send + Sync + 'static {
    /// The app's name for it.
    fn id(&self) -> &str;
    /// What the rider knows it by.
    fn name(&self) -> &str;
    /// Where the rider's data goes when it answers.
    fn note(&self) -> &str;
    /// Whose sign-in it uses, for him to read.
    fn sign_in_note(&self) -> &str {
        ""
    }
    /// Where he gets it himself.
    fn link(&self) -> &str;

    /// Looks for its program. Blocks.
    fn look(&self) -> Presence;

    /// The size of what the app would download; none if it cannot install it here.
    fn download(&self) -> Option<u64> {
        None
    }

    /// Installs it, if [`download`](Self::download) says it can.
    fn install(&self) -> Option<Install> {
        None
    }

    /// Removes what a stopped installation left. Blocks.
    fn tidy(&self) {}

    /// Ends whatever program it is running to look or to install. Blocks until none is left.
    fn stop(&self) {}

    /// The settings of its model and of its effort, if the rider has those to choose.
    fn choices(&self) -> Option<[&'static Setting<String>; 2]> {
        None
    }

    /// What answers when it is chosen, with the app's tools at `server` and `program` as
    /// [`look`](Self::look) found it.
    fn backend(&self, server: Endpoint, program: Option<&Path>) -> Box<dyn ChatBackend>;
}

/// The installed Claude Code, driven directly.
pub struct ClaudeCode {
    entry: AgentEntry,
    folder: PathBuf,
    program: Option<PathBuf>,
    secret_directory: Option<PathBuf>,
}

impl ClaudeCode {
    /// `folder` is the coach's folder; `entry` has its name and what is said of the data.
    #[must_use]
    pub fn new(entry: AgentEntry, folder: impl Into<PathBuf>) -> Self {
        Self {
            entry,
            folder: folder.into(),
            program: None,
            secret_directory: None,
        }
    }

    /// Runs `program` instead of the `claude` of the search path.
    #[must_use]
    pub fn with_program(mut self, program: impl Into<PathBuf>) -> Self {
        self.program = Some(program.into());
        self
    }

    /// Where the secret of the app's tools is handed to it from.
    #[must_use]
    pub fn with_secret_directory(mut self, directory: impl Into<PathBuf>) -> Self {
        self.secret_directory = Some(directory.into());
        self
    }

    fn config(&self, server: Endpoint) -> ClaudeConfig {
        let mut config = ClaudeConfig {
            program: self.program.clone(),
            secret_directory: self.secret_directory.clone(),
            ..ClaudeConfig::new(self.folder.clone(), server)
        };
        if let Some(model) = &self.entry.coach.default_model {
            config.model.clone_from(model);
        }
        config
    }
}

impl Provider for ClaudeCode {
    fn id(&self) -> &str {
        &self.entry.id
    }

    fn name(&self) -> &str {
        &self.entry.name
    }

    fn note(&self) -> &str {
        self.entry.data_note()
    }

    fn sign_in_note(&self) -> &str {
        self.entry.sign_in_note()
    }

    fn link(&self) -> &str {
        CLAUDE_CODE_LINK
    }

    fn look(&self) -> Presence {
        // Where the program is does not depend on the server.
        let nowhere = Endpoint {
            url: String::new(),
            secret: String::new(),
        };
        if is_missing(&self.config(nowhere)) {
            Presence::Missing
        } else {
            Presence::Present {
                program: None,
                version: None,
            }
        }
    }

    // The app installs nothing for it, yet what an agent's installation left is removed.
    fn tidy(&self) {
        Installer::new(&self.folder).tidy();
    }

    fn choices(&self) -> Option<[&'static Setting<String>; 2]> {
        Some([&COACH_MODEL, &COACH_EFFORT])
    }

    fn backend(&self, server: Endpoint, _program: Option<&Path>) -> Box<dyn ChatBackend> {
        Box::new(ClaudeCodeBackend::new(self.config(server)))
    }
}

/// An agent of the app's list, installed by the app or by the rider.
pub struct Agent {
    entry: AgentEntry,
    installer: Installer,
    folder: PathBuf,
    settings: AgentSettings,
}

impl Agent {
    /// `folder` is the coach's folder, `installer` one for the same.
    #[must_use]
    pub fn new(entry: AgentEntry, installer: Installer, folder: impl Into<PathBuf>) -> Self {
        Self {
            entry,
            installer,
            folder: folder.into(),
            settings: AGENT_SETTINGS,
        }
    }

    /// Keeps its settings and sign-in there instead of where [`AGENT_SETTINGS`] says.
    #[must_use]
    pub fn keeping_settings(mut self, settings: AgentSettings) -> Self {
        self.settings = settings;
        self
    }

    /// Where it is run from. Claude's is where the direct adapter works, so that its
    /// conversations can be taken up.
    fn workspace(&self) -> PathBuf {
        if self.entry.id == CLAUDE {
            self.folder.join("workspace")
        } else {
            self.folder
                .join("agents")
                .join(&self.entry.id)
                .join("workspace")
        }
    }

    fn config(&self, server: Endpoint, program: Option<&Path>) -> AcpConfig {
        let mut profile = self.entry.profile();
        let own = self
            .folder
            .join("agents")
            .join(&self.entry.id)
            .join("settings");
        if let AgentSettings::Apps = self.settings {
            self.entry.keep_settings_in(&mut profile, &own);
        }
        let mut config = AcpConfig::new(profile, self.workspace(), server);
        // Without one none is to be run: not whatever the search path holds, which may be
        // what was found not to run.
        config.program = Some(program.map_or_else(PathBuf::new, Path::to_owned));
        config
    }
}

impl Provider for Agent {
    fn id(&self) -> &str {
        &self.entry.id
    }

    fn name(&self) -> &str {
        &self.entry.name
    }

    fn note(&self) -> &str {
        self.entry.data_note()
    }

    fn sign_in_note(&self) -> &str {
        self.entry.sign_in_note()
    }

    fn link(&self) -> &str {
        self.entry.install_link()
    }

    fn look(&self) -> Presence {
        match self.installer.find(&self.entry) {
            Found::OnPath { program, version } => Presence::Present {
                program: Some(program),
                version,
            },
            Found::Installed { program, version } => Presence::Present {
                program: Some(program),
                version: Some(version),
            },
            Found::Missing => Presence::Missing,
        }
    }

    fn download(&self) -> Option<u64> {
        self.installer.download_size(&self.entry)
    }

    fn install(&self) -> Option<Install> {
        Some(self.installer.install(&self.entry))
    }

    fn tidy(&self) {
        self.installer.tidy();
    }

    fn stop(&self) {
        self.installer.stop();
    }

    fn choices(&self) -> Option<[&'static Setting<String>; 2]> {
        (self.entry.id == CLAUDE).then_some([&COACH_MODEL, &COACH_EFFORT])
    }

    fn backend(&self, server: Endpoint, program: Option<&Path>) -> Box<dyn ChatBackend> {
        Box::new(AcpBackend::new(self.config(server, program)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::providers::builtin_agents;

    fn value<'a>(config: &'a AcpConfig, name: &str) -> Option<&'a str> {
        let set = config
            .profile
            .environment
            .iter()
            .find(|(key, _)| key == name);
        set.map(|(_, value)| value.as_str())
    }

    #[test]
    fn where_an_agent_keeps_its_settings_is_one_value() {
        let entry = builtin_agents().unwrap_or_default().remove(0);
        let server = || Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: "secret".to_owned(),
        };
        let agent = |settings| {
            let installer = Installer::new("/coach");
            Agent::new(entry.clone(), installer, "/coach").keeping_settings(settings)
        };
        // The rider's own home: nothing is set, and his own variable goes on.
        let riders = agent(AgentSettings::Riders).config(server(), None);
        assert_eq!(value(&riders, "CLAUDE_CONFIG_DIR"), None);
        assert_eq!(riders.profile.passed_on, ["CLAUDE_CONFIG_DIR"]);
        // The app's folder: set for the agent and its commands, and his is not passed on.
        let apps = agent(AgentSettings::Apps).config(server(), None);
        assert_eq!(
            value(&apps, "CLAUDE_CONFIG_DIR"),
            Some("/coach/agents/claude/settings")
        );
        assert!(apps.profile.passed_on.is_empty());
        assert_eq!(AGENT_SETTINGS, AgentSettings::Riders);
        assert_eq!(riders.workspace, Path::new("/coach/workspace"));
        assert_eq!(riders.program.as_deref(), Some(Path::new("")));
    }
}
