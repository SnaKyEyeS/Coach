//! Recognising content.

use serde_json::Value;
use sha2::{Digest, Sha256};

/// A mark of some content, the same for the same content whenever it is made, and
/// another for other content: to tell whether an answer is about what is there now. A
/// seeded hash, or that of the standard library, would not hold across restarts.
///
/// It is stored, and compared with what a later version of the app makes: the mark of a
/// content never changes.
#[must_use]
pub fn content_mark(content: &Value) -> String {
    let mut content = content.clone();
    // An object keeps the order it was made in, which a change of a type can alter.
    content.sort_all_objects();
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

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn a_mark_is_of_the_content_and_not_of_the_order_of_its_names() {
        let one = json!([{"b": 1, "a": [{"d": null, "c": 2.5}]}, "text"]);
        let other = json!([{"a": [{"c": 2.5, "d": null}], "b": 1}, "text"]);
        assert_ne!(one.to_string(), other.to_string());
        assert_eq!(content_mark(&one), content_mark(&other));
        let sorted = br#"[{"a":[{"c":2.5,"d":null}],"b":1},"text"]"#;
        assert_eq!(content_mark(&one), hex_hash(sorted));
        assert_ne!(content_mark(&one), content_mark(&json!(["text"])));
    }
}
