//! The devices, their state and battery, and the key hints.

use std::sync::Arc;

use coach_session::{DeviceStatus, LinkState, RideSnapshot};
use gpui::{App, IntoElement, Window, div, prelude::*};

use crate::theme::{ActiveTheme, extent, space, text};

const HINTS: &str = "space pause   ↑↓ intensity   n skip   f full screen   t theme   q quit";

/// The bar at the bottom of the window.
#[derive(IntoElement)]
pub struct StatusBar {
    devices: Arc<[DeviceStatus]>,
    key_hints: bool,
}

impl StatusBar {
    /// A bar listing the ride's devices.
    pub fn new(snapshot: &RideSnapshot) -> Self {
        Self {
            devices: Arc::clone(&snapshot.devices),
            key_hints: true,
        }
    }

    /// Whether to list the keys, which needs a wide window.
    pub fn key_hints(mut self, shown: bool) -> Self {
        self.key_hints = shown;
        self
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let devices = self.devices.iter().map(|device| {
            let state = match device.link {
                LinkState::Connected => {
                    device.battery.map(|percent| format!("battery {percent} %"))
                }
                LinkState::Connecting => Some("connecting".to_owned()),
                LinkState::Silent => Some("no data".to_owned()),
                LinkState::Lost => Some("signal lost".to_owned()),
            };
            div()
                .flex()
                .items_center()
                .gap(space::SM)
                .whitespace_nowrap()
                .child(
                    div()
                        .size(extent::DOT)
                        .rounded_full()
                        .bg(theme.link(device.link)),
                )
                .child(device.name.to_string())
                .child(div().text_color(theme.faint).child(device.role.to_string()))
                .children(state.map(|state| div().text_color(theme.muted).child(state)))
        });
        div()
            .flex()
            .flex_none()
            .items_center()
            .justify_between()
            .gap(space::LG)
            .h(extent::STATUS_BAR)
            .px(space::LG)
            .bg(theme.panel)
            .border_t_1()
            .border_color(theme.border)
            .text_size(text::LABEL)
            .overflow_hidden()
            .child(div().flex().gap(space::XL).children(devices))
            .when(self.key_hints, |bar| {
                bar.child(
                    div()
                        .text_color(theme.faint)
                        .whitespace_nowrap()
                        .truncate()
                        .child(HINTS),
                )
            })
    }
}
