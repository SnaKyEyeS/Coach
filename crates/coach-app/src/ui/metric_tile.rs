//! A number with its label and unit.

use gpui::{
    AnyElement, App, FontWeight, IntoElement, SharedString, Window, div, prelude::*, relative, rems,
};

use super::icons::{Icon, icon};
use super::label::label;
use crate::theme::{ActiveTheme, BASELINE, extent, space, text};

/// How prominent a tile is.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Prominence {
    /// Readable from across the room.
    Hero,
    /// Glanced at now and then.
    Compact,
}

/// A metric: label above, big value, unit beside it, optional extras below.
#[derive(IntoElement)]
pub struct MetricTile {
    label: SharedString,
    icon: Option<Icon>,
    value: SharedString,
    unit: SharedString,
    prominence: Prominence,
    aside: Option<AnyElement>,
}

impl MetricTile {
    /// A tile showing `value` in `unit`.
    pub fn new(
        label: impl Into<SharedString>,
        value: impl Into<SharedString>,
        unit: impl Into<SharedString>,
        prominence: Prominence,
    ) -> Self {
        Self {
            label: label.into(),
            icon: None,
            value: value.into(),
            unit: unit.into(),
            prominence,
            aside: None,
        }
    }

    /// Puts an icon before the label.
    pub fn icon(mut self, icon: Icon) -> Self {
        self.icon = Some(icon);
        self
    }

    /// Adds a column to the right of the value.
    pub fn aside(mut self, aside: impl IntoElement) -> Self {
        self.aside = Some(aside.into_any_element());
        self
    }
}

impl RenderOnce for MetricTile {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme().clone();
        let (size, weight) = match self.prominence {
            Prominence::Hero => (text::HERO, FontWeight::MEDIUM),
            Prominence::Compact => (text::VALUE, FontWeight::NORMAL),
        };
        let unit_size = match self.prominence {
            Prominence::Hero => text::TITLE,
            Prominence::Compact => text::BODY,
        };
        let value = div()
            .flex()
            .items_end()
            .gap(space::SM)
            .child(
                div()
                    .text_size(size)
                    .font_weight(weight)
                    .line_height(relative(1.0))
                    .text_color(theme.text)
                    .whitespace_nowrap()
                    .child(self.value),
            )
            .child(
                div()
                    .text_size(unit_size)
                    .line_height(relative(1.0))
                    // Sit the unit on the number's baseline.
                    .pb(rems(BASELINE * (size.0 - unit_size.0)))
                    .text_color(theme.muted)
                    .child(self.unit),
            );
        div()
            .flex()
            .flex_col()
            .gap(space::XS)
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::SM)
                    .children(
                        self.icon
                            .map(|which| icon(which, extent::ICON, which.colour(&theme))),
                    )
                    .child(label(&self.label, cx)),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(space::XL)
                    .child(value)
                    .children(self.aside),
            )
    }
}
