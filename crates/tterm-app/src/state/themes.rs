//! The bundled color themes (#72): the Ghostty themes of iTerm2-Color-Schemes (MIT), converted
//! by `assets/themes/update.py` into `assets/themes/themes.txt` and embedded. Each theme belongs
//! to the dark or the light mode by the luminance of its background.

use std::sync::OnceLock;

use tterm_term::{ColorScheme, Rgb, SelectionStyle};

use super::colors::Mode;

/// The converted themes, one per line.
const THEMES: &str = include_str!("../../assets/themes/themes.txt");

/// The relative luminance over which a background is light.
const LIGHT_LUMINANCE: f32 = 0.18;

/// One bundled theme.
#[derive(Debug, Clone, PartialEq)]
pub struct Theme {
    /// Its name, as `color_theme` stores it.
    pub name: &'static str,
    /// Its colors.
    pub scheme: ColorScheme,
}

impl Theme {
    /// The mode the theme is made for, by its background.
    pub fn mode(&self) -> Mode {
        if is_light(self.scheme.background) {
            Mode::Light
        } else {
            Mode::Dark
        }
    }
}

/// Every bundled theme, sorted by name, parsed once.
pub fn all() -> &'static [Theme] {
    static ALL: OnceLock<Vec<Theme>> = OnceLock::new();
    ALL.get_or_init(|| THEMES.lines().filter_map(parse_line).collect())
}

/// The themes of `mode`.
pub fn of_mode(mode: Mode) -> impl Iterator<Item = &'static Theme> {
    all().iter().filter(move |theme| theme.mode() == mode)
}

/// The theme called `name`.
pub fn find(name: &str) -> Option<&'static Theme> {
    all().iter().find(|theme| theme.name == name)
}

/// One line of `themes.txt`: the name, `|`, then 22 colors (background, foreground, cursor,
/// cursor text, selection, selection text, the 16 ANSI colors).
fn parse_line(line: &'static str) -> Option<Theme> {
    if line.starts_with('#') {
        return None;
    }
    let (name, colors) = line.split_once('|')?;
    let colors: Vec<Rgb> = colors
        .split_whitespace()
        .map(|hex| u32::from_str_radix(hex, 16).ok().map(Rgb::hex))
        .collect::<Option<_>>()?;
    let [
        background,
        foreground,
        cursor,
        cursor_text,
        selection,
        selection_text,
        ansi @ ..,
    ] = colors.as_slice()
    else {
        return None;
    };
    let ansi: [Rgb; 16] = ansi.try_into().ok()?;
    Some(Theme {
        name,
        scheme: ColorScheme {
            foreground: *foreground,
            background: *background,
            cursor: *cursor,
            cursor_text: Some(*cursor_text),
            ansi,
            selection: SelectionStyle::Color(*selection),
            selection_text: Some(*selection_text),
        },
    })
}

/// Whether `background` is light: dark text reads better over it.
pub fn is_light(background: Rgb) -> bool {
    luminance(background) > LIGHT_LUMINANCE
}

/// The relative luminance of `color`, 0 (black) to 1 (white), as WCAG defines it.
fn luminance(color: Rgb) -> f32 {
    let channel = |value: u8| {
        let value = f32::from(value) / 255.0;
        if value <= 0.04045 {
            value / 12.92
        } else {
            ((value + 0.055) / 1.055).powf(2.4)
        }
    };
    0.2126 * channel(color.r) + 0.7152 * channel(color.g) + 0.0722 * channel(color.b)
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn every_line_of_the_table_is_a_theme() {
        let lines = THEMES.lines().filter(|line| !line.starts_with('#')).count();
        assert!(lines > 900);
        assert_eq!(all().len(), lines);
    }

    #[test]
    fn a_theme_keeps_its_colors_and_its_mode() {
        let mocha = find("Catppuccin Mocha").unwrap();
        assert_eq!(mocha.scheme.background, Rgb::hex(0x1e1e2e));
        assert_eq!(mocha.scheme.ansi[1], Rgb::hex(0xf38ba8));
        assert_eq!(
            mocha.scheme.selection,
            SelectionStyle::Color(Rgb::hex(0xf5e0dc))
        );
        assert_eq!(mocha.scheme.selection_text, Some(Rgb::hex(0x1e1e2e)));
        assert_eq!(mocha.mode(), Mode::Dark);
        assert_eq!(find("Catppuccin Latte").unwrap().mode(), Mode::Light);
        assert!(find("Nope").is_none());
    }

    #[test]
    fn both_modes_have_themes() {
        assert!(of_mode(Mode::Dark).count() > 600);
        assert!(of_mode(Mode::Light).count() > 150);
    }
}
