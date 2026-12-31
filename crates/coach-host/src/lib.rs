//! The host: the process that owns the [`App`](coach_app_core::App), and with it the
//! devices, the ride and its recording, and serves it to whoever shows it. The
//! interface is another process, so that a ride survives a crash of the interface.
//!
//! ```text
//!   interface (Godot) · command line · tests
//!        │ hello, subscribe, command      ▲ states, answer, failure
//!        ▼                                │
//!   ┌─ socket ── one connection each ──────────┐
//!   │ Host: lock, address file, idle exit      │
//!   │ App (coach-app-core)   Services beside it│
//!   └──────────────────────────────────────────┘
//! ```
//!
//! | Module | What for |
//! |---|---|
//! | [`protocol`] | The messages, and how they are framed. In words: `docs/protocol.md` |
//! | [`place`] | One host for each data directory, and where a client finds it |
//! | [`host`] | The host's life: start, serve, end the ride, go |
//! | [`service`] | What runs beside the app, and how to plug it in |
//! | [`coach`] | The first service: the coach's tools and the chat |
//! | [`start`] | Starting a host that outlives whoever starts it |
//! | [`client`] | A client for Rust programs |
//!
//! The host knows nothing about cycling: states, commands and answers pass through as
//! `coach-app-core` defines them.

pub mod client;
pub mod coach;
mod connection;
mod frame;
pub mod host;
mod log;
mod notes;
pub mod place;
pub mod protocol;
pub mod service;
mod shifters;
pub mod start;
mod watch;

pub use log::log;

/// Names this build of the host: programs made from the same sources have the same.
pub const BUILD: &str = env!("COACH_BUILD");
