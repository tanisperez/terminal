//! The terminal's colors (#30, #72). Each mode, dark and light, has a base scheme and the
//! user's changes on top of it. The base is a bundled theme picked by name (`color_theme`,
//! `color_theme_light`, see `state::themes`), or the default of the mode: the author's kitty
//! palette for dark, [`LIGHT`] for light. The changes are the `[colors]` (dark) and
//! `[colors_light]` (light) tables of `settings.toml`:
//!
//! ```toml
//! color_theme = "Catppuccin Mocha"
//!
//! [colors]
//! cursor = "#ff9e64"
//! selection = "invert"
//! ```
//!
//! Keys are `color0` to `color15`, `background`, `foreground`, `cursor`, `cursor_text`,
//! `selection` and `selection_text`; values are `#rrggbb`, and `invert` for `selection` (text and
//! background swap, kitty's `none`). A missing or invalid value keeps the base's. Picking another
//! theme clears the changes of its mode.

use std::collections::BTreeMap;

use tterm_term::{ColorScheme, Rgb, SelectionStyle};

/// The author's kitty palette: the default of the dark mode.
pub const KITTY: ColorScheme = ColorScheme {
    foreground: Rgb::hex(0xdddddd),
    background: Rgb::hex(0x000000),
    cursor: Rgb::hex(0xcccccc),
    cursor_text: None,
    ansi: [
        Rgb::hex(0x000000),
        Rgb::hex(0xcc0403),
        Rgb::hex(0x19cb00),
        Rgb::hex(0xcecb00),
        Rgb::hex(0x0d73cc),
        Rgb::hex(0xcb1ed1),
        Rgb::hex(0x0dcdcd),
        Rgb::hex(0xdddddd),
        Rgb::hex(0x767676),
        Rgb::hex(0xf2201f),
        Rgb::hex(0x23fd00),
        Rgb::hex(0xfffd00),
        Rgb::hex(0x1a8fff),
        Rgb::hex(0xfd28ff),
        Rgb::hex(0x14ffff),
        Rgb::hex(0xffffff),
    ],
    selection: SelectionStyle::Invert,
    selection_text: None,
};

/// The default of the light mode: the same hues, darker so they read on white.
pub const LIGHT: ColorScheme = ColorScheme {
    foreground: Rgb::hex(0x1f2029),
    background: Rgb::hex(0xffffff),
    cursor: Rgb::hex(0x4f57d8),
    cursor_text: None,
    ansi: [
        Rgb::hex(0x1f2029),
        Rgb::hex(0xc93636),
        Rgb::hex(0x1d8a5a),
        Rgb::hex(0x9a6a10),
        Rgb::hex(0x4f57d8),
        Rgb::hex(0x8e44c9),
        Rgb::hex(0x1b8798),
        Rgb::hex(0xd7d9df),
        Rgb::hex(0x6f7280),
        Rgb::hex(0xdc4c4c),
        Rgb::hex(0x24a26b),
        Rgb::hex(0xb27e16),
        Rgb::hex(0x6a71e8),
        Rgb::hex(0xa55ddb),
        Rgb::hex(0x2299ab),
        Rgb::hex(0xf3f4f6),
    ],
    selection: SelectionStyle::Color(Rgb::hex(0xd9dcff)),
    selection_text: None,
};

/// The two modes of the app, each with its own theme and changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mode {
    /// The dark mode.
    Dark,
    /// The light mode.
    Light,
}

impl Mode {
    /// The default scheme of the mode, when no theme is picked.
    pub fn default_scheme(self) -> ColorScheme {
        match self {
            Mode::Dark => KITTY,
            Mode::Light => LIGHT,
        }
    }
}

/// The value of `selection` that swaps text and background.
pub const INVERT: &str = "invert";

/// One color of the scheme, as a key of `[colors]`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ColorKey {
    /// `color0` to `color15`.
    Ansi(usize),
    /// `background`.
    Background,
    /// `foreground`.
    Foreground,
    /// `cursor`.
    Cursor,
    /// `cursor_text`.
    CursorText,
    /// `selection`.
    Selection,
    /// `selection_text`.
    SelectionText,
}

impl ColorKey {
    /// The key in `settings.toml`.
    pub fn name(self) -> String {
        match self {
            ColorKey::Ansi(index) => format!("color{index}"),
            ColorKey::Background => "background".to_string(),
            ColorKey::Foreground => "foreground".to_string(),
            ColorKey::Cursor => "cursor".to_string(),
            ColorKey::CursorText => "cursor_text".to_string(),
            ColorKey::Selection => "selection".to_string(),
            ColorKey::SelectionText => "selection_text".to_string(),
        }
    }

    /// The key of a name, `None` when unknown.
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "background" => Some(ColorKey::Background),
            "foreground" => Some(ColorKey::Foreground),
            "cursor" => Some(ColorKey::Cursor),
            "cursor_text" => Some(ColorKey::CursorText),
            "selection" => Some(ColorKey::Selection),
            "selection_text" => Some(ColorKey::SelectionText),
            _ => name
                .strip_prefix("color")
                .and_then(|index| index.parse::<usize>().ok())
                .filter(|index| *index < 16)
                .map(ColorKey::Ansi),
        }
    }

    /// The color of this key in `scheme`; `None` for an inverted selection, and for a selection
    /// text that keeps each cell's own color.
    pub fn color(self, scheme: &ColorScheme) -> Option<Rgb> {
        match self {
            ColorKey::Ansi(index) => scheme.ansi.get(index).copied(),
            ColorKey::Background => Some(scheme.background),
            ColorKey::Foreground => Some(scheme.foreground),
            ColorKey::Cursor => Some(scheme.cursor),
            ColorKey::CursorText => Some(scheme.cursor_text.unwrap_or(scheme.background)),
            ColorKey::Selection => match scheme.selection {
                SelectionStyle::Invert => None,
                SelectionStyle::Color(color) => Some(color),
            },
            ColorKey::SelectionText => scheme.selection_text,
        }
    }
}

/// Parses `#rrggbb`.
pub fn parse_hex(text: &str) -> Option<Rgb> {
    let digits = text.trim().strip_prefix('#')?;
    if digits.len() != 6 {
        return None;
    }
    u32::from_str_radix(digits, 16).ok().map(Rgb::hex)
}

/// `color` as `#rrggbb`.
pub fn to_hex(color: Rgb) -> String {
    format!("#{:02x}{:02x}{:02x}", color.r, color.g, color.b)
}

/// Whether `value` is valid for `key`.
pub fn is_valid(key: ColorKey, value: &str) -> bool {
    parse_hex(value).is_some() || (key == ColorKey::Selection && value.trim() == INVERT)
}

/// The base scheme of `mode`: the bundled theme called `theme`, or the mode's default when the
/// name is empty or unknown.
pub fn base_scheme(mode: Mode, theme: &str) -> ColorScheme {
    if theme.is_empty() {
        return mode.default_scheme();
    }
    match super::themes::find(theme) {
        Some(theme) => theme.scheme,
        None => mode.default_scheme(),
    }
}

/// `scheme` with the user's colors.
pub fn with_colors(mut scheme: ColorScheme, colors: &BTreeMap<String, String>) -> ColorScheme {
    for (name, value) in colors {
        let Some(key) = ColorKey::parse(name) else {
            continue;
        };
        if key == ColorKey::Selection && value.trim() == INVERT {
            scheme.selection = SelectionStyle::Invert;
            continue;
        }
        let Some(color) = parse_hex(value) else {
            continue;
        };
        match key {
            ColorKey::Ansi(index) => scheme.ansi[index] = color,
            ColorKey::Background => scheme.background = color,
            ColorKey::Foreground => scheme.foreground = color,
            ColorKey::Cursor => scheme.cursor = color,
            ColorKey::CursorText => scheme.cursor_text = Some(color),
            ColorKey::Selection => scheme.selection = SelectionStyle::Color(color),
            ColorKey::SelectionText => scheme.selection_text = Some(color),
        }
    }
    scheme
}

/// Sets `key` to `color` (`None`: an inverted selection) in the user's colors, removing the
/// key when it equals the `base` scheme's so `settings.toml` keeps only real changes.
pub fn set_color(
    colors: &mut BTreeMap<String, String>,
    base: &ColorScheme,
    key: ColorKey,
    color: Option<Rgb>,
) {
    let name = key.name();
    if key.color(base) == color {
        colors.remove(&name);
        return;
    }
    let value = match color {
        Some(color) => to_hex(color),
        None => INVERT.to_string(),
    };
    colors.insert(name, value);
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn keys_and_hex_values_round_trip() {
        for index in 0..16 {
            let key = ColorKey::Ansi(index);
            assert_eq!(ColorKey::parse(&key.name()), Some(key));
        }
        assert_eq!(ColorKey::parse("color16"), None);
        assert_eq!(ColorKey::parse("selection"), Some(ColorKey::Selection));
        assert_eq!(parse_hex("#1a8fff"), Some(Rgb::hex(0x1a8fff)));
        assert_eq!(parse_hex("1a8fff"), None);
        assert_eq!(parse_hex("#1a8ff"), None);
        assert_eq!(to_hex(Rgb::hex(0x0d73cc)), "#0d73cc");
        assert!(is_valid(ColorKey::Selection, "invert"));
        assert!(!is_valid(ColorKey::Cursor, "invert"));
    }

    #[test]
    fn the_user_colors_change_the_kitty_palette() {
        let mut colors = BTreeMap::new();
        colors.insert("color1".to_string(), "#ff0000".to_string());
        colors.insert("background".to_string(), "#101010".to_string());
        colors.insert("selection".to_string(), "#264f78".to_string());
        colors.insert("cursor".to_string(), "nope".to_string());
        colors.insert("unknown".to_string(), "#ffffff".to_string());
        let scheme = with_colors(base_scheme(Mode::Dark, ""), &colors);
        assert_eq!(scheme.ansi[1], Rgb::hex(0xff0000));
        assert_eq!(scheme.ansi[2], KITTY.ansi[2]);
        assert_eq!(scheme.background, Rgb::hex(0x101010));
        assert_eq!(scheme.cursor, KITTY.cursor);
        assert_eq!(scheme.selection, SelectionStyle::Color(Rgb::hex(0x264f78)));
    }

    #[test]
    fn setting_a_default_color_removes_its_key() {
        let mut colors = BTreeMap::new();
        set_color(
            &mut colors,
            &KITTY,
            ColorKey::Ansi(4),
            Some(Rgb::hex(0x3355ff)),
        );
        set_color(
            &mut colors,
            &KITTY,
            ColorKey::Selection,
            Some(Rgb::hex(0x264f78)),
        );
        assert_eq!(colors.get("color4").map(String::as_str), Some("#3355ff"));
        set_color(&mut colors, &KITTY, ColorKey::Ansi(4), Some(KITTY.ansi[4]));
        set_color(&mut colors, &KITTY, ColorKey::Selection, None);
        assert!(colors.is_empty());
    }

    #[test]
    fn a_theme_is_the_base_of_its_mode_and_the_user_colors_go_on_top() {
        let mocha = base_scheme(Mode::Dark, "Catppuccin Mocha");
        assert_eq!(mocha.background, Rgb::hex(0x1e1e2e));
        assert_eq!(base_scheme(Mode::Dark, ""), KITTY);
        assert_eq!(base_scheme(Mode::Light, ""), LIGHT);
        assert_eq!(base_scheme(Mode::Light, "Nope"), LIGHT);
        let mut colors = BTreeMap::new();
        colors.insert("cursor_text".to_string(), "#010203".to_string());
        colors.insert("selection_text".to_string(), "#040506".to_string());
        let scheme = with_colors(mocha, &colors);
        assert_eq!(scheme.cursor_text, Some(Rgb::hex(0x010203)));
        assert_eq!(scheme.selection_text, Some(Rgb::hex(0x040506)));
        assert_eq!(scheme.ansi, mocha.ansi);
    }

    #[test]
    fn a_change_equal_to_the_theme_is_not_kept() {
        let mocha = base_scheme(Mode::Dark, "Catppuccin Mocha");
        let mut colors = BTreeMap::new();
        set_color(
            &mut colors,
            &mocha,
            ColorKey::Background,
            Some(KITTY.background),
        );
        assert_eq!(colors.len(), 1);
        set_color(
            &mut colors,
            &mocha,
            ColorKey::Background,
            Some(mocha.background),
        );
        set_color(&mut colors, &mocha, ColorKey::CursorText, mocha.cursor_text);
        assert!(colors.is_empty());
        // Without a cursor text, the key reads the background.
        assert_eq!(ColorKey::CursorText.color(&KITTY), Some(KITTY.background));
    }
}
