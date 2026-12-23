//! Parsers and encoders for the standard Bluetooth GATT characteristics.
//!
//! One submodule per characteristic (or family). `parse` functions return the
//! fields as transmitted, so nothing is lost; conversions to physical units
//! and to [`Reading`](crate::sample::Reading) values are methods on the parsed
//! structs. Parsing never panics, whatever the bytes. Bytes after the last
//! known field are ignored, so that later additions to a standard do not break
//! older builds.

mod reader;

pub mod battery;
pub mod cadence;
pub mod cycling_power;
pub mod device_information;
pub mod environmental;
pub mod ftms;
pub mod heart_rate;

#[cfg(test)]
mod proptests;
#[cfg(test)]
mod spec_vectors;

use reader::Reader;

/// Why a payload could not be decoded.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CodecError {
    /// The payload ends before a field announced by its flags or format.
    #[error("payload too short: {len} bytes, at least {needed} needed")]
    Truncated {
        /// Smallest length that would have allowed decoding to continue.
        needed: usize,
        /// Length received.
        len: usize,
    },
    /// A field holds a value the standard does not allow.
    #[error("invalid {field}: {value}")]
    Invalid {
        /// The field.
        field: &'static str,
        /// The value received.
        value: u32,
    },
}
