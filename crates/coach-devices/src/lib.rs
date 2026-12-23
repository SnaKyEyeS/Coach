//! The devices of Coach.
//!
//! Layers, from the bottom:
//!
//! - [`transport`]: what a way of reaching devices must offer (Bluetooth
//!   through [`transport::BleTransport`], an in-memory simulation through
//!   [`transport::sim::SimTransport`]). Nothing above it knows which is used.
//! - [`profile`]: turns the notifications of standard services into readings.
//! - [`control`]: commands a trainer.
//! - [`device`]: one connected device: its events, its trainer control, and
//!   the supervisor that reconnects it.
//!
//! [`select`] finds devices by name or id, [`capture`] records raw
//! notifications for later replay.

mod battery;
pub mod capture;
pub mod clock;
pub mod control;
pub mod device;
mod event;
pub mod profile;
pub mod record;
pub mod select;
mod staleness;
pub mod transport;
