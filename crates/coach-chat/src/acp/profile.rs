//! What is one agent's own. The rest of [`acp`](super) knows the protocol and no vendor.

use std::path::PathBuf;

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
        }
    }

    pub(super) fn find(&self) -> Option<PathBuf> {
        program::find(&self.programs)
    }
}
