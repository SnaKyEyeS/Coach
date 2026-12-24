//! What every use of FIT files shares.

use std::io::Cursor;

use embedded_io_adapters::std::FromStd;
use rustyfit::profile::{mesgdef, typedef};
use rustyfit::proto::{FIT, FileHeader, Message, ProtocolVersion};
use rustyfit::{Decoder, Encoder, HeaderOption};

/// Why a file cannot be read as FIT.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum FitReadError {
    /// It is something else, or empty.
    #[error("is not a FIT file")]
    NotFit,
    /// It ends too early.
    #[error("is cut off: the end of the FIT file is missing")]
    CutOff,
    /// Its content does not match its checksum, or makes no sense.
    #[error("is damaged: {0}")]
    Damaged(String),
    /// It holds something else than what was asked for.
    #[error("is a FIT file of type {found}, not {wanted}")]
    OtherType {
        /// What it says it is.
        found: String,
        /// What was asked for.
        wanted: &'static str,
    },
}

/// The messages of the first part of the file that is of type `wanted`. A file
/// may be several joined together.
pub(crate) fn decode(
    mut bytes: &[u8],
    wanted: typedef::File,
    wanted_name: &'static str,
) -> Result<Vec<Message>, FitReadError> {
    let mut decoder = Decoder::new();
    let mut other = None;
    loop {
        let part = decoder.decode(&mut bytes).map_err(|error| match error {
            rustyfit::DecoderError::NotFITFile => FitReadError::NotFit,
            rustyfit::DecoderError::UnexpectedEof => FitReadError::CutOff,
            error => FitReadError::Damaged(error.to_string()),
        });
        // What follows a whole part and is no FIT is padding.
        let part = match (part, &other) {
            (Ok(Some(part)), _) => part,
            (Ok(None), None) => return Err(FitReadError::NotFit),
            (Err(error), None) => return Err(error),
            (_, Some(found)) => {
                return Err(FitReadError::OtherType {
                    found: String::clone(found),
                    wanted: wanted_name,
                });
            }
        };
        let kind = part
            .messages
            .iter()
            .find(|message| message.num == typedef::MesgNum::FILE_ID)
            .map(|message| mesgdef::FileId::from(message).r#type);
        match kind {
            Some(kind) if kind == wanted => return Ok(part.messages),
            Some(kind) => other = Some(kind.to_string()),
            None => other = Some("unknown".to_owned()),
        }
    }
}

pub(crate) fn encode(messages: Vec<Message>) -> Result<Vec<u8>, String> {
    let mut fit = FIT {
        file_header: FileHeader {
            protocol_version: ProtocolVersion::V2,
            ..FileHeader::default()
        },
        messages,
        ..FIT::default()
    };
    let mut file = FromStd::new(Cursor::new(Vec::new()));
    Encoder::builder()
        .header_option(HeaderOption::Normal(15))
        .build()
        .encode(&mut file, &mut fit)
        .map_err(|error| error.to_string())?;
    Ok(file.into_inner().into_inner())
}
