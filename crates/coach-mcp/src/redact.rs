//! Takes e-mail addresses out of what the coach writes.

use serde_json::Value;

/// What stands in place of one.
const IN_PLACE: &str = "[address]";

/// Replaces every e-mail address in every text of `value`.
pub(crate) fn addresses(value: &mut Value) {
    match value {
        Value::String(text) => {
            if text.contains('@') {
                *text = without_addresses(text);
            }
        }
        Value::Array(items) => items.iter_mut().for_each(addresses),
        Value::Object(fields) => fields.values_mut().for_each(addresses),
        Value::Null | Value::Bool(_) | Value::Number(_) => {}
    }
}

fn is_local(c: char) -> bool {
    c.is_alphanumeric() || "._%+-".contains(c)
}

fn is_domain(c: char) -> bool {
    c.is_alphanumeric() || ".-".contains(c)
}

/// `text` with every e-mail address replaced.
pub fn without_addresses(text: &str) -> String {
    let mut out = String::new();
    let mut rest = text;
    while let Some(at) = rest.find('@') {
        let (before, after) = (&rest[..at], &rest[at + 1..]);
        let start = before.trim_end_matches(is_local).len();
        let taken = after.len() - after.trim_start_matches(is_domain).len();
        // A full stop that ends the sentence is not part of it.
        let domain = after[..taken].trim_end_matches(['.', '-']);
        if start < before.len() && domain.contains('.') {
            out.push_str(&before[..start]);
            out.push_str(IN_PLACE);
            rest = &after[domain.len()..];
        } else {
            out.push_str(&rest[..=at]);
            rest = after;
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn addresses_are_taken_out_and_nothing_else() {
        let mut value =
            json!({"text": "Ask a.b+c@uni.example.be.", "steps": ["3 @ 90 %", "é@é.fr", 1]});
        addresses(&mut value);
        assert_eq!(
            value,
            json!({"text": "Ask [address].", "steps": ["3 @ 90 %", "[address]", 1]})
        );
        for plain in ["@", "a@b", "90@.", "threshold @250 W", "x@@y.z"] {
            assert_eq!(without_addresses(plain), plain);
        }
    }
}
