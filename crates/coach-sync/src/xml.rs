//! Reading XML with the place of everything in it.

use coach_core::problem::{Problems, Report};
use roxmltree::{Document, Node, ParsingOptions};

/// More elements than any real file has: what comes from elsewhere must not
/// fill the memory.
const MOST_NODES: u32 = 20_000_000;

pub(crate) fn parse(text: &str) -> Result<Document<'_>, Problems> {
    let options = ParsingOptions {
        // No entity tricks: neither format needs a document type.
        allow_dtd: false,
        nodes_limit: MOST_NODES,
        ..ParsingOptions::default()
    };
    Document::parse_with_options(text, options).map_err(|error| {
        let at = error.pos();
        Problems::one(
            format!("line {}, column {}", at.row, at.col),
            format!("is not XML: {error}"),
        )
    })
}

/// "line 7, <SteadyState>".
pub(crate) fn place(node: Node<'_, '_>) -> String {
    let at = node.document().text_pos_at(node.range().start);
    format!("line {}, <{}>", at.row, node.tag_name().name())
}

/// The number in an attribute; what is there and no number is a problem.
pub(crate) fn number(node: Node<'_, '_>, name: &str, report: &mut Report) -> Option<f64> {
    let text = node.attribute(name)?;
    let value = text.trim().parse::<f64>().ok().filter(|v| v.is_finite());
    if value.is_none() {
        report.field(name, |report| {
            report.problem(format!("must be a number, not \"{text}\""));
        });
    }
    value
}

/// The text of the first child element of this name, without the space around it.
pub(crate) fn child_text<'a>(node: Node<'a, '_>, name: &str) -> Option<&'a str> {
    let child = node
        .children()
        .find(|child| child.tag_name().name() == name)?;
    child.text().map(str::trim).filter(|text| !text.is_empty())
}

/// Escapes text for an element or an attribute. Characters XML cannot hold at
/// all are left out.
pub(crate) fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\n' | '\t' | '\r' => out.push_str(&format!("&#{};", u32::from(c))),
            c if c.is_control() || matches!(c, '\u{fffe}' | '\u{ffff}') => {}
            c => out.push(c),
        }
    }
    out
}
