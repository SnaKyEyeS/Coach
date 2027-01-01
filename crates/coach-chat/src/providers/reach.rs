//! How the app reaches a provider: where its program is, whether it can be fetched, and what
//! answers when it is chosen.
//!
//! Two ways are built in. [`ClaudeCode`] is the installed Claude Code, driven directly: the
//! app cannot fetch it. [`Agent`] is an agent of the list the app knows, which it can install
//! and drive over the Agent Client Protocol.

use std::path::{Path, PathBuf};

use coach_core::model::settings::{COACH_EFFORT, COACH_MODEL, Setting};
use coach_mcp::Endpoint;

use super::AgentEntry;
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
    /// The app's copy is there and does not run.
    Broken {
        /// Where.
        program: PathBuf,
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

    /// Whether the app keeps its sign-in, and so can sign out of it.
    fn keeps_sign_in(&self) -> bool {
        false
    }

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

    // The rider's own program, in his own settings: its sign-in is his.
    fn sign_in_note(&self) -> &str {
        "Your Claude Code sign-in; no account is stored here."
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
}

impl Agent {
    /// `folder` is the coach's folder, `installer` one for the same.
    #[must_use]
    pub fn new(entry: AgentEntry, installer: Installer, folder: impl Into<PathBuf>) -> Self {
        Self {
            entry,
            installer,
            folder: folder.into(),
        }
    }

    fn config(&self, server: Endpoint, program: Option<&Path>) -> AcpConfig {
        let profile = self.entry.profile();
        let mut config = AcpConfig::of_agent(profile, &self.folder, &self.entry.id, server);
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

    fn keeps_sign_in(&self) -> bool {
        self.entry.signs_in()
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
            Found::Broken { program, .. } => Presence::Broken { program },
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

    #[test]
    fn an_agent_keeps_to_the_app_s_own_folders() {
        let entry = builtin_agents().unwrap_or_default().remove(0);
        let server = Endpoint {
            url: "http://127.0.0.1:1/mcp".to_owned(),
            secret: "secret".to_owned(),
        };
        let direct = ClaudeCode::new(entry.clone(), "/coach");
        let installer = Installer::new("/coach");
        let agent = Agent::new(entry, installer, "/coach");
        // Each says whose sign-in is true of it.
        assert!(
            direct
                .sign_in_note()
                .starts_with("Your Claude Code sign-in")
        );
        assert!(
            agent
                .sign_in_note()
                .starts_with("Signed in with your Claude account")
        );
        let config = agent.config(server, None);
        let set: Vec<_> = config
            .profile
            .environment
            .iter()
            .filter(|(name, _)| name == "CLAUDE_CONFIG_DIR")
            .map(|(_, value)| value.as_str())
            .collect();
        assert_eq!(set, ["/coach/agents/claude/settings"]);
        // The rider's own does not go on to it.
        assert!(config.profile.passed_on.is_empty());
        assert_eq!(config.workspace, Path::new("/coach/agents/claude/work"));
        assert_eq!(config.program.as_deref(), Some(Path::new("")));
    }
}
