//! The terminal's own colors on top of telaio's palette: the tab bar, and the scheme of the
//! shell in each mode, the user's theme and colors (#30, #72, `state::colors`). Read through
//! [`TerminalColors`], an extension trait on `telaio_ui::Palette`, as Postino's `PostinoColors`.

use std::rc::Rc;

use gpui_kit::{App, Global, Hsla, Rgba};
use telaio_ui::{Palette, PaletteExt as _};
use tterm_term::{ColorScheme, Rgb};

/// The dark mode's terminal colors, from the settings (#30, #72): kept as a global so every view
/// reads the same scheme.
pub struct DarkScheme(pub ColorScheme);

impl Global for DarkScheme {}

/// The light mode's terminal colors, from the settings (#72).
pub struct LightScheme(pub ColorScheme);

impl Global for LightScheme {}

/// The terminal's colors for the mode of the palette.
pub fn scheme(cx: &App) -> ColorScheme {
    if cx.palette().dark {
        cx.try_global::<DarkScheme>()
            .map(|scheme| scheme.0)
            .unwrap_or(crate::state::colors::KITTY)
    } else {
        cx.try_global::<LightScheme>()
            .map(|scheme| scheme.0)
            .unwrap_or(crate::state::colors::LIGHT)
    }
}

/// The opacity of the terminal's background (#31), from the settings.
pub struct BackgroundOpacity(pub f32);

impl Global for BackgroundOpacity {}

/// The opacity of the terminal's background, 1.0 without a setting.
pub fn background_opacity(cx: &App) -> f32 {
    cx.try_global::<BackgroundOpacity>()
        .map(|opacity| opacity.0)
        .unwrap_or(1.0)
}

/// Whether the window is opaque, the default.
pub fn opaque(cx: &App) -> bool {
    background_opacity(cx) >= 1.0
}

/// The terminal's background, with the opacity: the ground of the terminals (#63).
pub fn terminal_bg(cx: &App) -> Hsla {
    terminal_bg_opaque(cx).opacity(background_opacity(cx))
}

/// The background of the terminal's color scheme, without the opacity. A program may have changed
/// the one of its terminal: see `TerminalView::background`.
pub fn terminal_bg_opaque(cx: &App) -> Hsla {
    rgb(scheme(cx).background)
}

/// The ground of a screen of the interface that takes the place of the terminals, without the
/// opacity: the terminal's background, or the interface's own when the color theme is of the other
/// mode, since the text over it is the interface's (#95).
pub fn screen_bg_opaque(cx: &App) -> Hsla {
    screen_ground(scheme(cx).background, &cx.palette())
}

fn screen_ground(terminal: Rgb, palette: &Palette) -> Hsla {
    if crate::state::themes::is_light(terminal) == palette.dark {
        palette.bg
    } else {
        rgb(terminal)
    }
}

/// [`screen_bg_opaque`] with the opacity (#63).
pub fn screen_bg(cx: &App) -> Hsla {
    screen_bg_opaque(cx).opacity(background_opacity(cx))
}

/// The interface palette that reads over `background`, a terminal's own: the light one over a
/// light background, whatever the mode of the interface (#92, design A11).
pub fn palette_over(background: Rgb, cx: &App) -> Rc<Palette> {
    let palettes = cx.palettes();
    if crate::state::themes::is_light(background) {
        palettes.light
    } else {
        palettes.dark
    }
}

/// The tab bar's colors, from the interface theme (#86, design A10).
pub trait TerminalColors {
    /// The tab bar behind the inactive tabs. In light mode it is darker than the theme's
    /// `surface`, so the active tab stands out over a white terminal.
    fn tab_bar_bg(&self) -> Hsla;
    /// The line under the tab bar and around the active tab.
    fn tab_bar_border(&self) -> Hsla;
}

impl TerminalColors for Palette {
    fn tab_bar_bg(&self) -> Hsla {
        if self.dark {
            self.surface
        } else {
            self.surface.blend(self.border.opacity(0.5))
        }
    }

    fn tab_bar_border(&self) -> Hsla {
        if self.dark {
            self.border
        } else {
            self.border_strong
        }
    }
}

/// A match of the find bar: its background and its text, the same in both modes (#93, design B1).
pub const MATCH: (Rgb, Rgb) = (Rgb::hex(0x6b5200), Rgb::hex(0xffffff));
/// The current match of the find bar.
pub const CURRENT_MATCH: (Rgb, Rgb) = (Rgb::hex(0xffb224), Rgb::hex(0x000000));

/// The indigo of the profiles that have that color (text, fill and swatch), the same with every
/// interface theme.
pub fn profile_indigo(palette: &Palette) -> (Hsla, Hsla, Hsla) {
    let (text, fill, swatch) = if palette.dark {
        (0xa3a9ff, 0x272b4d, 0x5b63e6)
    } else {
        (0x3f47c4, 0xe8e9fd, 0x4f57d8)
    };
    (
        rgb(Rgb::hex(text)),
        rgb(Rgb::hex(fill)),
        rgb(Rgb::hex(swatch)),
    )
}

/// A terminal color as a gpui color.
pub fn rgb(color: Rgb) -> Hsla {
    Rgba {
        r: f32::from(color.r) / 255.0,
        g: f32::from(color.g) / 255.0,
        b: f32::from(color.b) / 255.0,
        a: 1.0,
    }
    .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_light_bar_is_darker_than_the_surface_in_every_theme() {
        for theme in telaio_ui::ColorTheme::ALL {
            let light = Palette::new(&theme.tokens(false), false);
            assert!(light.tab_bar_bg().l < light.surface.l, "{}", theme.name());
            let dark = Palette::new(&theme.tokens(true), true);
            assert_eq!(dark.tab_bar_bg(), dark.surface);
        }
    }

    #[test]
    fn a_screen_keeps_the_terminal_ground_only_in_its_mode() {
        let (white, black) = (Rgb::hex(0xffffff), Rgb::hex(0x000000));
        for theme in telaio_ui::ColorTheme::ALL {
            let light = Palette::new(&theme.tokens(false), false);
            assert_eq!(screen_ground(white, &light), rgb(white));
            assert_eq!(screen_ground(black, &light), light.bg);
            let dark = Palette::new(&theme.tokens(true), true);
            assert_eq!(screen_ground(black, &dark), rgb(black));
            assert_eq!(screen_ground(white, &dark), dark.bg);
        }
    }

    #[test]
    fn the_light_scheme_has_a_white_ground() {
        use crate::state::colors::LIGHT;
        assert_eq!(LIGHT.background, Rgb::hex(0xffffff));
        assert_ne!(LIGHT.background, crate::state::colors::KITTY.background);
    }
}
