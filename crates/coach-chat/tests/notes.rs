//! That the notes of a stand-in are read a whole line at a time.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/notes.rs"]
mod notes;

#[test]
fn a_line_without_its_end_is_not_read() {
    let folder = tempfile::tempdir().unwrap();
    let path = folder.path().join("received.jsonl");
    assert_eq!(notes::whole_lines(&path), "");
    for (written, read) in [
        ("", ""),
        ("{\"me", ""),
        ("one\n", "one\n"),
        ("one\n{\"me", "one\n"),
        ("one\ntwo\n", "one\ntwo\n"),
    ] {
        std::fs::write(&path, written).unwrap();
        assert_eq!(notes::whole_lines(&path), read, "{written:?}");
    }
    // Cut inside a character of more than one byte.
    std::fs::write(&path, b"one\ncaf\xc3").unwrap();
    assert_eq!(notes::whole_lines(&path), "one\n");
}
