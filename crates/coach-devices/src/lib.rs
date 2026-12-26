//! The devices of Coach.
//!
//! Layers, from the bottom:
//!
//! - [`transport`]: what a way of reaching devices must offer (Bluetooth
//!   through [`transport::BleTransport`], an in-memory simulation through
//!   [`transport::sim::SimTransport`], a recording through
//!   [`transport::replay::ReplayTransport`]). Nothing above it knows which is used.
//! - [`profile`]: turns the notifications of standard services into readings.
//! - [`control`]: commands a trainer.
//! - [`device`]: one connected device: its events, its trainer control, and
//!   the supervisor that reconnects it.
//! - [`shared`]: what the drivers of devices that work together have in common.
//! - [`zwift`]: a vendor's shifters, whose [`button`]s are those of any device.
//! - [`hub`]: all the devices of the app, for as long as it runs: remembered,
//!   kept connected, shown to anybody who listens; the trainer lent to one ride
//!   at a time.
//!
//! [`select`] finds devices by name or id, [`capture`] records raw
//! notifications for later replay.

mod battery;
pub mod button;
pub mod capture;
pub mod clock;
pub mod control;
pub mod device;
mod event;
pub mod gate;
pub mod hub;
pub mod profile;
pub mod record;
pub mod select;
pub mod shared;
mod staleness;
pub mod transport;
mod vendors;
pub mod zwift;
