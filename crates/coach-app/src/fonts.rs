//! The bundled font (IBM Plex Sans, SIL Open Font License, see `assets/fonts`).

use std::borrow::Cow;

use gpui::App;

macro_rules! font {
    ($file:literal) => {
        Cow::Borrowed(include_bytes!(concat!("../assets/fonts/", $file)).as_slice())
    };
}

/// Makes the bundled weights available to the text system.
pub fn load(cx: &App) -> gpui::Result<()> {
    cx.text_system().add_fonts(vec![
        font!("IBMPlexSans-Light.ttf"),
        font!("IBMPlexSans-Regular.ttf"),
        font!("IBMPlexSans-Medium.ttf"),
        font!("IBMPlexSans-SemiBold.ttf"),
    ])
}
