//! The app's own MCP server: what the coach, a Claude model, can see and do.
//!
//! Tools, resources and prompts are thin functions over [`coach_app_core`]: no
//! SQL, no device, nothing of an interface. Reading is free and bounded. Changes
//! go through proposals that the rider decides on, unless he has given the coach
//! the freedom for that kind of change; profile figures and settings always ask.
//! Every call is recorded ([`coach_app_core::App::coach_calls`]).
//!
//! [`Toolbox`] is the one way to a tool: the server uses it, and so does a loop in the
//! program that talks to a model itself.
//!
//! Two ways to serve the same definitions:
//!
//! - [`serve`]: Streamable HTTP on 127.0.0.1, a port chosen by the system and a
//!   bearer secret for this run. This is what the in-app chat connects to.
//! - [`serve_stream`]: any byte stream, such as an in-memory pipe in a test or
//!   standard input and output.
//!
//! To add a tool: a function in one of the modules of `tools` and its entry in
//! the list there.

mod brief;
mod changes;
mod formats;
mod http;
mod redact;
mod server;
mod toolbox;
mod tools;

use std::time::Duration;

pub use brief::{Resource, ResourceError, brief};
pub use http::{Endpoint, Handle, serve};
pub use redact::without_addresses;
pub use server::serve_stream;
pub use toolbox::{ToolOutcome, ToolSpec, Toolbox};
pub use tools::{Standing, ToolInfo, ToolState, tool_label, tool_seen, tools};

/// The name the server goes by: Claude Code calls its tools
/// `mcp__coach__<tool>`.
pub const SERVER_NAME: &str = "coach";

/// How the server behaves, beyond the rider's settings.
#[derive(Debug, Clone, Default)]
pub struct ServeOptions {
    /// How long `propose` waits for the rider before it answers `pending`;
    /// without it, the rider's setting.
    pub answer_wait: Option<Duration>,
}
