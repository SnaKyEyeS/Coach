//! The chat with the coach inside the app.
//!
//! ```text
//!   interface ── ChatCommand ──▶ service ──▶ ChatBackend ──▶ claude -p ──▶ Anthropic
//!             ◀── ChatEvent ──       │                            │
//!                                    ▼                            ▼
//!                              coach-app-core ◀── tools ──── coach-mcp
//! ```
//!
//! - [`start`] runs the service: it takes [`ChatCommand`]s and yields
//!   [`ChatEvent`]s, both plain serde data that a host process can carry to the
//!   interface. It keeps the conversations in the app's store.
//! - [`ChatBackend`] is what answers. [`ClaudeCodeBackend`] drives the installed,
//!   logged-in Claude Code and stores no account of its own; [`AcpBackend`] drives any
//!   agent that speaks the Agent Client Protocol (nothing in the app uses it yet);
//!   [`ScriptedBackend`] plays prepared events, for work on the interface and for tests.

mod acp;
mod backend;
mod claude;
mod context;
mod digest;
mod program;
mod scripted;
mod service;

pub use acp::{
    AcpBackend, AcpConfig, AgentError, DecidePermission, Permission, PermissionAsked, Profile,
};
pub use backend::{
    ChatBackend, Failure, FailureKind, Quota, Remedy, Said, SignIn, SignInStep, Start, Status,
    Turn, TurnEvent, Usage,
};
pub use claude::{ClaudeCodeBackend, ClaudeConfig};
pub use digest::digest;
pub use scripted::{ScriptStep, ScriptedBackend, Sent};
pub use service::{
    CallState, Chat, ChatCommand, ChatEvent, Suggestion, TurnOutcome, Working, start,
};
