//! Pure domain logic of Coach.
//!
//! Nothing in this crate performs I/O, reads a clock or needs an async runtime:
//! bytes or events go in, values or commands come out, and time is always an
//! argument. That is what makes every part of it testable without a device.

pub mod codec;
pub mod control;
pub mod course;
pub mod engine;
pub mod flywheel;
pub mod ftp_test;
pub mod gatt;
pub mod gears;
pub mod metrics;
pub mod model;
pub mod physics;
pub mod problem;
pub mod race;
pub mod rise;
pub mod road_load;
pub mod sample;
pub mod trainer;
pub mod units;
pub mod workout;
