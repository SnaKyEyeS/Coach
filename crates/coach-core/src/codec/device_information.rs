//! The strings of the Device Information service.

/// Decodes a UTF-8 string characteristic, dropping the NUL padding some
/// devices add. Invalid sequences are replaced rather than rejected.
#[must_use]
pub fn parse_string(data: &[u8]) -> String {
    String::from_utf8_lossy(data)
        .trim_end_matches('\0')
        .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn padding_and_invalid_bytes() {
        assert_eq!(parse_string(b"KICKR CORE\0\0"), "KICKR CORE");
        assert_eq!(parse_string(&[b'a', 0xFF]), "a\u{FFFD}");
        assert_eq!(parse_string(&[]), "");
    }
}
