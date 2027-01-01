//! The tools as anything in the app calls them: the MCP server for an agent, and the
//! chat's own loop for a model reached with a key.
//!
//! There is one way through: what the coach writes has its e-mail addresses taken out,
//! the tool is found and run, a proposal waits for the rider, and the call is recorded.

use std::panic::AssertUnwindSafe;
use std::sync::Arc;

use coach_app_core::App;
use futures::FutureExt as _;
use serde_json::{Map, Value};
use tokio_util::sync::CancellationToken;

use crate::brief::{self, Resource, ResourceError};
use crate::tools::{self, Call};
use crate::{ServeOptions, redact};

/// Longest record of what a tool was given, in characters.
const ARGUMENTS_KEPT: usize = 300;

/// A tool as a model is told of it.
#[derive(Debug, Clone, PartialEq)]
pub struct ToolSpec {
    /// Its name.
    pub name: &'static str,
    /// What the rider reads while it runs.
    pub label: &'static str,
    /// What the model is told of it.
    pub description: &'static str,
    /// Whether it can change anything.
    pub writes: bool,
    /// The JSON schema of its arguments: an object.
    pub schema: Map<String, Value>,
}

/// What a call answers.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ToolOutcome {
    /// The answer, as the model reads it: JSON, or what went wrong.
    pub text: String,
    /// Whether the tool did not do it.
    pub is_error: bool,
}

/// The app's tools, ready to be called.
#[derive(Clone)]
pub struct Toolbox {
    app: App,
    options: Arc<ServeOptions>,
    /// Cancelled when whoever offers the tools stops: a wait for the rider ends.
    stopped: CancellationToken,
}

impl Toolbox {
    /// The tools of `app`. A call that waits for the rider ends when `stopped` is cancelled.
    #[must_use]
    pub fn new(app: App, options: ServeOptions, stopped: CancellationToken) -> Self {
        Self {
            app,
            options: Arc::new(options),
            stopped,
        }
    }

    /// Every tool there is, reading first; the same each time.
    #[must_use]
    pub fn list(&self) -> Vec<ToolSpec> {
        tools::all()
            .iter()
            .map(|tool| ToolSpec {
                name: tool.name,
                label: tool.label,
                description: tool.description,
                writes: tool.writes,
                schema: match (tool.schema)() {
                    Value::Object(schema) => schema,
                    _ => Map::new(),
                },
            })
            .collect()
    }

    /// Runs one tool and records that it was called. `cancelled` ends a wait for the rider;
    /// what was made stays. Whatever goes wrong is an answer, never a panic.
    pub async fn call(
        &self,
        name: &str,
        mut arguments: Value,
        cancelled: CancellationToken,
    ) -> ToolOutcome {
        // What the coach writes is kept, and may be sent to the rider's other
        // services. Claude Code tells it the account's address: none goes in.
        redact::addresses(&mut arguments);
        let brief = short(&arguments.to_string(), ARGUMENTS_KEPT);
        let (result, outcome) = match tools::find(name) {
            Some(tool) => {
                let call = Call {
                    app: self.app.clone(),
                    options: Arc::clone(&self.options),
                    cancelled,
                    stopped: self.stopped.clone(),
                    arguments,
                };
                // One that dies is answered too: the coach would wait for it for good.
                match AssertUnwindSafe((tool.run)(call)).catch_unwind().await {
                    Ok(Ok(done)) => (
                        ToolOutcome {
                            text: done.result.to_string(),
                            is_error: false,
                        },
                        done.outcome,
                    ),
                    Ok(Err(error)) => failure(&error.0),
                    Err(_) => failure("the app has a defect in this tool: it gave no answer"),
                }
            }
            None => failure(&format!("there is no tool \"{}\"", short(name, 60))),
        };
        // The call stands even if it cannot be noted: the rider's data is not at
        // stake, and the app tells him of a failing disk in other places.
        let _ = self.app.record_coach_call(name, brief, outcome).await;
        result
    }

    /// What can be read beside the tools, for a client that offers resources.
    #[must_use]
    pub fn resources(&self) -> Vec<Resource> {
        brief::resources()
    }

    /// One of them, by its address.
    ///
    /// # Errors
    /// If there is no such resource, or the data cannot be read.
    pub async fn read_resource(&self, uri: &str) -> Result<(String, &'static str), ResourceError> {
        brief::read_resource(&self.app, uri).await
    }
}

fn failure(message: &str) -> (ToolOutcome, String) {
    (
        ToolOutcome {
            text: message.to_owned(),
            is_error: true,
        },
        short(&format!("error: {message}"), ARGUMENTS_KEPT),
    )
}

fn short(text: &str, longest: usize) -> String {
    match text.char_indices().nth(longest) {
        Some((end, _)) => format!("{}…", &text[..end]),
        None => text.to_owned(),
    }
}
