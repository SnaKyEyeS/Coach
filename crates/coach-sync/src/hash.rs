//! Recognising content.

use sha2::{Digest, Sha256};

/// A mark of some content, the same for the same content whenever it is made, and
/// another for other content: to tell whether an answer is about what is there now. A
/// seeded hash, or that of the standard library, would not hold across restarts.
///
/// The caller gives the content in a fixed order, as arrays.
#[must_use]
pub fn content_mark(content: &serde_json::Value) -> String {
    hex_hash(content.to_string().as_bytes())
}

/// The first 128 bits of the SHA-256 of `bytes`, in hexadecimal: enough to tell
/// files apart, and short enough for a file name.
pub(crate) fn hex_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
