//! Recognising content.

use sha2::{Digest, Sha256};

/// The first 128 bits of the SHA-256 of `bytes`, in hexadecimal: enough to tell
/// files apart, and short enough for a file name.
pub(crate) fn hex_hash(bytes: &[u8]) -> String {
    Sha256::digest(bytes)
        .iter()
        .take(16)
        .map(|byte| format!("{byte:02x}"))
        .collect()
}
