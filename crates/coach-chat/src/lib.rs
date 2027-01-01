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
//!   [`ApiBackend`] asks a model's API with the rider's key and runs the tools itself
//!   (nothing in the app uses it yet);
//!   [`ScriptedBackend`] plays prepared events, for work on the interface and for tests.
//! - [`start_with`] takes a [`Desk`] of [`Provider`]s instead of one backend: the chat then
//!   tells a card for each, installs, signs in and switches between them.
//! - [`Installer`] finds an agent's program, and fetches the release that [`builtin_agents`]
//!   names into the app's own folder (nothing in the app uses it yet).

mod acp;
mod api;
mod backend;
mod claude;
mod claude_check;
mod context;
mod digest;
mod install;
mod program;
mod providers;
mod scripted;
mod service;

pub use acp::{
    AcpBackend, AcpConfig, AgentError, CliSignIn, DecidePermission, Permission, PermissionAsked,
    Profile, StartCheck,
};
pub use api::{ApiBackend, ApiConfig, ApiDialect, ApiKey, Limits};
pub use backend::{
    ChatBackend, Choosable, Failure, FailureKind, Offers, Quota, Remedy, Said, SignIn, SignInStep,
    Start, Status, Turn, TurnEvent, Usage,
};
pub use claude::{ClaudeCodeBackend, ClaudeConfig};
pub use digest::digest;
pub use install::{
    AgentFolders, Found, Install, InstallError, InstallErrorKind, InstallEvent, Installer,
    coach_folder,
};
pub use providers::{
    Agent, AgentEntry, CardStatus, ClaudeCode, Desk, Presence, Provider, ProviderCard,
    ProviderCards, builtin_agents,
};
pub use scripted::{ScriptStep, ScriptedBackend, Sent};
pub use service::{
    CallState, Chat, ChatCommand, ChatEvent, Suggestion, TurnOutcome, Working, start, start_with,
};
