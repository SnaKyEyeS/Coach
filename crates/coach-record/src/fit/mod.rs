//! The FIT activity file of a ride.
//!
//! Message order: `file_id`, developer data id and field description (when
//! there is a second power stream), `device_info`, then as they happened the
//! timer events, records, `hrv` messages and laps, the last lap after the final
//! stop, then `session` and `activity`.
//!
//! The same ride always gives the same bytes.

pub mod ids;
mod messages;
mod scale;

use embedded_io_adapters::std::FromStd;
use rustyfit::proto::{FIT, FileHeader, Message, ProtocolVersion};
use rustyfit::{Encoder, HeaderOption};
use std::io::Cursor;

use crate::replay::Ride;

/// Most beat-to-beat intervals in one `hrv` message, as head units write them.
const RR_PER_MESSAGE: usize = 5;

/// The encoder refused a message: a bug.
#[derive(Debug, thiserror::Error)]
#[error("could not encode the FIT file: {0}")]
pub struct FitError(String);

/// The FIT file of a ride.
///
/// # Errors
/// [`FitError`].
pub fn encode(ride: &Ride) -> Result<Vec<u8>, FitError> {
    let mut fit = FIT {
        file_header: FileHeader {
            // Developer fields need version 2.
            protocol_version: ProtocolVersion::V2,
            ..FileHeader::default()
        },
        messages: messages::build(ride),
        ..FIT::default()
    };
    let mut file = FromStd::new(Cursor::new(Vec::new()));
    // Sixteen local message types: records, beats and events alternate without
    // being defined anew each time.
    Encoder::builder()
        .header_option(HeaderOption::Normal(15))
        .build()
        .encode(&mut file, &mut fit)
        .map_err(|error| FitError(error.to_string()))?;
    Ok(file.into_inner().into_inner())
}

fn push(messages: &mut Vec<Message>, message: impl Into<Message>) {
    messages.push(message.into());
}
