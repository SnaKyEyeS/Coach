//! Every colour, font size, spacing and radius of the app.
//!
//! Views name tokens from here and hold no literal values. Sizes are in rems,
//! so the whole screen scales with the window (see [`rem_size`]).

use coach_session::{LinkState, Zone};
use gpui::{App, Global, Hsla, Pixels, Size, WindowAppearance, px, rgb};

use crate::view_model::Arrangement;

/// Family of the bundled font. Its digits all have the same width, so numbers
/// do not jitter.
pub const FONT: &str = "IBM Plex Sans";

/// Distance from the baseline to the bottom of a line set with a line height of
/// 1, as a share of the font size (IBM Plex Sans). Used to align a unit with its
/// number.
pub const BASELINE: f32 = 0.125;

/// Font sizes, in rems.
pub mod text {
    use gpui::{Rems, rems};

    /// The numbers read while suffering: power, heart rate, cadence.
    pub const HERO: Rems = rems(10.0);
    /// The countdown of the current step.
    pub const DISPLAY: Rems = rems(5.0);
    /// The target beside the power.
    pub const TARGET: Rems = rems(3.5);
    /// Secondary numbers.
    pub const VALUE: Rems = rems(2.25);
    /// Names and the target.
    pub const TITLE: Rems = rems(1.5);
    /// Running text.
    pub const BODY: Rems = rems(0.9375);
    /// Small uppercase labels.
    pub const LABEL: Rems = rems(0.8125);
}

/// Distances, in rems.
pub mod space {
    use gpui::{Rems, rems};

    /// Between a label and its value.
    pub const XS: Rems = rems(0.25);
    /// Between related items.
    pub const SM: Rems = rems(0.5);
    /// Between items.
    pub const MD: Rems = rems(1.0);
    /// Padding of a region.
    pub const LG: Rems = rems(1.5);
    /// Between groups.
    pub const XL: Rems = rems(2.5);
}

/// Fixed heights and widths, in rems.
pub mod extent {
    use gpui::{Rems, rems};

    /// Height of the top bar.
    pub const TOP_BAR: Rems = rems(3.0);
    /// Height of the status bar.
    pub const STATUS_BAR: Rems = rems(2.25);
    /// Height of the workout profile strip.
    pub const STRIP: Rems = rems(5.0);
    /// Least height of the chart region.
    pub const CHART_MIN: Rems = rems(11.0);
    /// Room for the axis labels on each side of the chart.
    pub const AXIS: Rems = rems(2.75);
    /// The zone bar, markers included.
    pub const ZONE_BAR: Rems = rems(2.0);
    /// Segment of the zone the rider is in.
    pub const ZONE_CURRENT: Rems = rems(1.5);
    /// The other segments.
    pub const ZONE_OTHER: Rems = rems(0.75);
    /// The labels under the zone bar.
    pub const ZONE_LABELS: Rems = rems(1.5);
    /// Width reserved for one label under the zone bar.
    pub const ZONE_LABEL: Rems = rems(3.0);
    /// Icon before a label.
    pub const ICON: Rems = rems(1.125);
    /// Device state dot.
    pub const DOT: Rems = rems(0.5);
    /// Width of the dialog.
    pub const DIALOG: Rems = rems(26.0);
}

/// Corner radii, in rems.
pub mod radius {
    use gpui::{Rems, rems};

    /// Chips.
    pub const SM: Rems = rems(0.25);
    /// Dialogs.
    pub const MD: Rems = rems(0.5);
}

/// Line widths and other canvas measures, in logical pixels before scaling.
pub mod stroke {
    /// Grid lines and axes.
    pub const HAIRLINE: f32 = 1.0;
    /// Data lines.
    pub const LINE: f32 = 1.5;
    /// The current-power needle of the zone bar.
    pub const NEEDLE: f32 = 4.0;
    /// Half the width of the target mark of the zone bar.
    pub const TARGET_MARK: f32 = 6.0;
    /// The "now" cursor of the workout strip.
    pub const CURSOR: f32 = 2.0;
    /// Gap between the blocks of the workout strip.
    pub const BLOCK_GAP: f32 = 2.0;
    /// Dash and gap of reference lines.
    pub const DASH: f32 = 4.0;
}

/// Opacity of the heart-rate axis labels, tinted like their curve.
pub const AXIS_TINT: f32 = 0.85;

/// Size of one rem for a window: everything scales with the tighter dimension,
/// relative to the size each arrangement is designed for.
#[must_use]
pub fn rem_size(viewport: Size<Pixels>, arrangement: Arrangement) -> Pixels {
    let (width, height) = match arrangement {
        Arrangement::Wide => (1440.0, 900.0),
        Arrangement::Tall => (960.0, 1200.0),
    };
    let scale = (f32::from(viewport.width) / width).min(f32::from(viewport.height) / height);
    px((16.0 * scale).clamp(9.0, 32.0))
}

/// Dark or light.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// Murphy-viz's "Nord Wave".
    Dark,
    /// Murphy-viz's "Nord Snow Storm".
    Light,
}

impl Mode {
    /// The mode that follows a window appearance of the system.
    #[must_use]
    pub fn of_appearance(appearance: WindowAppearance) -> Self {
        match appearance {
            WindowAppearance::Dark | WindowAppearance::VibrantDark => Self::Dark,
            WindowAppearance::Light | WindowAppearance::VibrantLight => Self::Light,
        }
    }

    /// The other one.
    #[must_use]
    pub fn toggled(self) -> Self {
        match self {
            Self::Dark => Self::Light,
            Self::Light => Self::Dark,
        }
    }
}

/// The colours and opacities.
///
/// Surfaces, borders, text and accent are those of murphy-viz
/// (`client/nord.hpp`, the Nord palette), so that the two look like siblings.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Which of the two this is.
    pub mode: Mode,
    /// Window background.
    pub background: Hsla,
    /// Bars. Murphy-viz has one surface colour, so it matches the background.
    pub panel: Hsla,
    /// Hairline borders and grid lines.
    pub border: Hsla,
    /// Dialog background.
    pub modal: Hsla,
    /// Dialog border.
    pub modal_border: Hsla,
    /// Dimming behind a dialog, opacity included.
    pub scrim: Hsla,
    /// Numbers and main text.
    pub text: Hsla,
    /// Labels and units.
    pub muted: Hsla,
    /// Hints and axis labels.
    pub faint: Hsla,
    /// The one accent: paused state and keyboard focus.
    pub accent: Hsla,
    /// Target power line.
    pub target: Hsla,
    /// Heart rate line.
    pub heart_rate: Hsla,
    /// Power icon: aurora yellow.
    pub icon_power: Hsla,
    /// Heart-rate icon: the colour of the heart-rate line.
    pub icon_heart_rate: Hsla,
    /// Cadence icon: frost blue.
    pub icon_cadence: Hsla,
    /// Device states and target indicator: good.
    pub good: Hsla,
    /// Device states and target indicator: attention.
    pub warning: Hsla,
    /// Device states: lost.
    pub bad: Hsla,
    /// Opacity of the area under the power curve.
    pub area_alpha: f32,
    /// Opacity of workout steps already ridden.
    pub done_alpha: f32,
    /// Opacity of workout steps still to come.
    pub ahead_alpha: f32,
    /// Opacity of the zones of the zone bar the rider is not in.
    pub zone_dim_alpha: f32,
    /// Opacity of the highlight behind the current step.
    pub highlight_alpha: f32,
    zone_fills: [Hsla; 7],
    zone_inks: [Hsla; 7],
}

fn colour(hex: u32) -> Hsla {
    Hsla::from(rgb(hex))
}

impl Theme {
    /// The theme of a mode.
    #[must_use]
    pub fn of(mode: Mode) -> Self {
        match mode {
            Mode::Dark => Self::dark(),
            Mode::Light => Self::light(),
        }
    }

    /// Nord Wave.
    #[must_use]
    pub fn dark() -> Self {
        // The Nord aurora and frost colours read well on the dark surface as
        // they are, for fills and for lines alike.
        let zones = [
            0x8b_919b, 0x81_a1c1, 0xa3_be8c, 0xeb_cb8b, 0xd0_8770, 0xbf_616a, 0xb4_8ead,
        ]
        .map(colour);
        Self {
            mode: Mode::Dark,
            background: colour(0x21_2121),
            panel: colour(0x21_2121),
            border: colour(0x2e_3440),
            modal: colour(0x26_2626),
            modal_border: colour(0x3b_4252),
            scrim: colour(0x00_0000).opacity(0.65),
            text: colour(0xec_eff4),
            muted: colour(0x9a_a1ad),
            faint: colour(0x8b_919b),
            accent: colour(0x88_c0d0),
            target: colour(0xc3_cad6),
            heart_rate: colour(0xe0_899a),
            icon_power: colour(0xeb_cb8b),
            icon_heart_rate: colour(0xe0_899a),
            icon_cadence: colour(0x88_c0d0),
            good: colour(0xa3_be8c),
            warning: colour(0xeb_cb8b),
            bad: colour(0xbf_616a),
            area_alpha: 0.22,
            done_alpha: 0.28,
            ahead_alpha: 0.65,
            zone_dim_alpha: 0.42,
            highlight_alpha: 0.07,
            zone_fills: zones,
            zone_inks: zones,
        }
    }

    /// Nord Snow Storm.
    #[must_use]
    pub fn light() -> Self {
        Self {
            mode: Mode::Light,
            background: colour(0xec_eff4),
            panel: colour(0xec_eff4),
            border: colour(0xcc_d3de),
            modal: colour(0xf4_f6f9),
            modal_border: colour(0xcb_d3df),
            scrim: colour(0x2e_3440).opacity(0.45),
            text: colour(0x2e_3440),
            muted: colour(0x4c_566a),
            faint: colour(0x5a_6579),
            accent: colour(0x4b_6a91),
            target: colour(0x43_4c5e),
            heart_rate: colour(0xb0_3a66),
            icon_power: colour(0x86_6117),
            icon_heart_rate: colour(0xb0_3a66),
            icon_cadence: colour(0x4b_6a91),
            good: colour(0x55_6f3f),
            warning: colour(0x86_6117),
            bad: colour(0xae_4750),
            area_alpha: 0.30,
            done_alpha: 0.35,
            ahead_alpha: 0.80,
            zone_dim_alpha: 0.5,
            highlight_alpha: 0.08,
            // Fills stay mid-toned; lines and text use murphy-viz's darkened
            // aurora, which keeps them legible on the light surface.
            zone_fills: [
                0x8b_94a7, 0x6a_8cb8, 0x82_a366, 0xd0_a03e, 0xc8_7052, 0xbf_616a, 0x9f_7399,
            ]
            .map(colour),
            zone_inks: [
                0x5a_6579, 0x4b_6a91, 0x55_6f3f, 0x86_6117, 0xa4_5036, 0xae_4750, 0x87_5a7f,
            ]
            .map(colour),
        }
    }

    /// Colour of a power zone where it fills an area.
    #[must_use]
    pub fn zone_fill(&self, zone: Zone) -> Hsla {
        self.zone_fills[zone.index()]
    }

    /// Colour of a power zone for lines and text.
    #[must_use]
    pub fn zone_ink(&self, zone: Zone) -> Hsla {
        self.zone_inks[zone.index()]
    }

    /// Colour of a device's state dot.
    #[must_use]
    pub fn link(&self, link: LinkState) -> Hsla {
        match link {
            LinkState::Connected => self.good,
            LinkState::Connecting | LinkState::Silent => self.warning,
            LinkState::Lost => self.bad,
        }
    }
}

impl Global for Theme {}

/// Access to the theme in use.
pub trait ActiveTheme {
    /// The theme in use.
    fn theme(&self) -> &Theme;
}

impl ActiveTheme for App {
    fn theme(&self) -> &Theme {
        self.global::<Theme>()
    }
}

#[cfg(test)]
mod tests {
    use gpui::Rgba;

    use super::*;

    /// Contrast ratio of two opaque colours, as defined by WCAG.
    fn contrast(a: Hsla, b: Hsla) -> f32 {
        let luminance = |colour: Hsla| {
            let Rgba { r, g, b, .. } = colour.into();
            let linear = |c: f32| {
                if c <= 0.040_45 {
                    c / 12.92
                } else {
                    ((c + 0.055) / 1.055).powf(2.4)
                }
            };
            0.2126 * linear(r) + 0.7152 * linear(g) + 0.0722 * linear(b)
        };
        let (a, b) = (luminance(a), luminance(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn both_themes_are_legible() {
        for theme in [Theme::dark(), Theme::light()] {
            let on = |colour| contrast(colour, theme.background);
            let mode = theme.mode;
            assert!(on(theme.text) >= 7.0, "{mode:?} text");
            for colour in [theme.muted, theme.faint] {
                assert!(on(colour) >= 4.5, "{mode:?} label: {}", on(colour));
            }
            let marks = [theme.accent, theme.target, theme.heart_rate];
            let states = [theme.good, theme.warning, theme.bad];
            let icons = [theme.icon_power, theme.icon_heart_rate, theme.icon_cadence];
            assert_eq!(theme.icon_heart_rate, theme.heart_rate, "{mode:?} heart");
            for colour in marks
                .into_iter()
                .chain(states)
                .chain(icons)
                .chain(theme.zone_inks)
            {
                assert!(on(colour) >= 3.0, "{mode:?} mark: {}", on(colour));
            }
            for colour in theme.zone_fills {
                assert!(on(colour) >= 2.0, "{mode:?} fill: {}", on(colour));
            }
        }
    }

    #[test]
    fn modes_follow_the_system_and_toggle() {
        assert_eq!(
            Mode::of_appearance(WindowAppearance::VibrantDark),
            Mode::Dark
        );
        assert_eq!(Mode::of_appearance(WindowAppearance::Light), Mode::Light);
        assert_eq!(Mode::Dark.toggled().toggled(), Mode::Dark);
        assert_eq!(Theme::of(Mode::Light).mode, Mode::Light);
    }
}
