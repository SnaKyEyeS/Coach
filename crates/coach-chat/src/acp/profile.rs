//! What is one agent's own. The rest of [`acp`](super) knows the protocol and no vendor.

use std::path::{Path, PathBuf};

use serde_json::{Map, Value};

use crate::backend::FailureKind;
use crate::program;

/// An agent as the client has to know it. [`Profile::new`] is one that keeps to the protocol
/// and needs nothing of its own.
#[derive(Debug, Clone)]
pub struct Profile {
    /// What the rider knows it by. It stands in the sentences he reads.
    pub name: String,
    /// What its program is called, to be looked for where programs are.
    pub programs: Vec<String>,
    /// What the program is started with.
    pub arguments: Vec<String>,
    /// Variables of the app's environment that it gets beside what every program does.
    pub passed_on: Vec<String>,
    /// Variables that are set for it.
    pub environment: Vec<(String, String)>,
    /// What goes into the `_meta` of a session that is begun or taken up.
    pub session_meta: Option<Map<String, Value>>,
    /// Where in a tool call's `_meta` the tool's name stands, as a JSON pointer.
    pub tool_name: Option<String>,
    /// Whether it gives its tools no name, so that only the title of a call says which it is.
    /// The title then counts as a name does, and leave is given only for what is said to read,
    /// search or think.
    pub names_by_title: bool,
    /// What it means by an error, where the protocol's own codes do not say it. None leaves
    /// it to them.
    pub failure: fn(&AgentError) -> Option<FailureKind>,
    /// A sentence of its own for a failure, and the error it answers if there is one. None
    /// leaves the usual one.
    pub sentence: fn(FailureKind, Option<&AgentError>) -> Option<&'static str>,
    /// What it has to show of itself before anything it says is taken.
    pub start_check: Option<StartCheck>,
    /// How the rider signs in to it through its own program. None if it cannot be done here.
    pub cli: Option<CliSignIn>,
    /// The variable that says where it keeps its settings and sign-in, as its vendor names it.
    pub settings_variable: Option<String>,
    /// The model for a rider who has chosen none, by the agent's own identifier or name; none
    /// leaves the agent's.
    pub default_model: Option<String>,
    /// The effort for a rider who has chosen none; empty leaves its own.
    pub usual_effort: String,
    /// The session mode that is asked for, where the agent offers it: one in which what is not
    /// allowed is refused without a question.
    pub mode: Option<String>,
}

/// A check of what an agent says of itself as it starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StartCheck {
    /// Claude Code's start message, which the agent passes on as `_claude/sdkMessage`: it can
    /// call the app's tools and nothing else.
    Claude,
}

/// Signing in by commands of the agent's own program.
#[derive(Debug, Clone, PartialEq, Eq, serde::Deserialize)]
pub struct CliSignIn {
    /// What comes before every command, which leads to a program that speaks Claude Code's
    /// command line.
    pub leading: Vec<String>,
}

/// An error that an agent answered with. Its words are for sorting it, never for the rider:
/// they may name files of his.
#[derive(Debug, Clone, PartialEq)]
pub struct AgentError {
    /// The code: the protocol's, or its own.
    pub code: i32,
    /// What it says.
    pub message: String,
    /// What it adds.
    pub data: Option<Value>,
}

impl Profile {
    /// An agent of this name that keeps to the protocol, whose program has one of these names.
    #[must_use]
    pub fn new(name: impl Into<String>, programs: &[&str]) -> Self {
        Self {
            name: name.into(),
            programs: programs.iter().map(|&name| name.to_owned()).collect(),
            arguments: Vec::new(),
            passed_on: Vec::new(),
            environment: Vec::new(),
            session_meta: None,
            tool_name: None,
            names_by_title: false,
            failure: |_| None,
            sentence: |_, _| None,
            start_check: None,
            cli: None,
            settings_variable: None,
            default_model: None,
            usual_effort: String::new(),
            mode: None,
        }
    }

    /// Has the agent and its commands keep their settings and sign-in in `folder`, whatever
    /// the rider's environment says.
    pub(super) fn keep_settings_in(&mut self, folder: &Path) {
        let Some(variable) = &self.settings_variable else {
            return;
        };
        self.passed_on.retain(|passed| passed != variable);
        self.environment.retain(|(name, _)| name != variable);
        let set = (variable.clone(), folder.display().to_string());
        self.environment.push(set);
    }

    pub(super) fn find(&self) -> Option<PathBuf> {
        program::find(&self.programs)
    }
}
