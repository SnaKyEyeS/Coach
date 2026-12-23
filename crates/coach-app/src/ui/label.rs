//! The small uppercase label used all over the screen.

use gpui::{App, Div, FontWeight, div, prelude::*};

use crate::theme::{ActiveTheme, text};

/// A muted uppercase label.
pub fn label(content: &str, cx: &App) -> Div {
    div()
        .text_size(text::LABEL)
        .font_weight(FontWeight::MEDIUM)
        .text_color(cx.theme().muted)
        .whitespace_nowrap()
        .child(content.to_uppercase())
}
