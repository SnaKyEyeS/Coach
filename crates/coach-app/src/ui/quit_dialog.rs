//! "Really quit?", shown over the ride screen.

use gpui::{App, FontWeight, IntoElement, Window, div, prelude::*};

use crate::theme::{ActiveTheme, extent, radius, space, text};

/// The dialog and the dimmed background behind it.
#[derive(IntoElement)]
pub struct QuitDialog;

impl RenderOnce for QuitDialog {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        div()
            .absolute()
            .inset_0()
            .occlude()
            .flex()
            .items_center()
            .justify_center()
            .bg(theme.scrim)
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(space::MD)
                    .w(extent::DIALOG)
                    .p(space::LG)
                    .bg(theme.modal)
                    .border_1()
                    .border_color(theme.modal_border)
                    .rounded(radius::MD)
                    .child(
                        div()
                            .text_size(text::TITLE)
                            .font_weight(FontWeight::SEMIBOLD)
                            .child("End the ride and quit?"),
                    )
                    .child(
                        div()
                            .text_size(text::BODY)
                            .text_color(theme.muted)
                            .child("The ride is still in progress."),
                    )
                    .child(
                        div()
                            .text_size(text::BODY)
                            .flex()
                            .gap(space::XL)
                            .child(div().text_color(theme.accent).child("esc  keep riding"))
                            .child("enter or q  quit"),
                    ),
            )
    }
}
