//! What a stand-in of an agent notes in files, read while it may still be writing.

use std::path::Path;

/// The whole lines of such a file: those that have their end. A stand-in adds to its notes a
/// line at a time, and one who reads meanwhile can find the last one cut short. Nothing if
/// there is no file yet.
pub fn whole_lines(path: &Path) -> String {
    let mut bytes = std::fs::read(path).unwrap_or_default();
    // Before they are taken as text: the cut can be inside a character.
    let end = bytes.iter().rposition(|byte| *byte == b'\n');
    bytes.truncate(end.map_or(0, |end| end + 1));
    String::from_utf8(bytes).unwrap_or_default()
}
