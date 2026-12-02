//! The Colors page of Settings (#30, #72, design F6): the mode being edited, its theme (a
//! searchable list of the bundled themes of that mode), the 16 ANSI colors, the background, the
//! text, the cursor and the selection with their text colors, edited one at a time with
//! gpui-component's color picker, and a preview. Every change applies at once and is saved: the
//! theme in `color_theme` or `color_theme_light`, the colors in `[colors]` or `[colors_light]`.

use gpui_kit::component::color_picker::{ColorPicker, ColorPickerEvent, ColorPickerState};
use gpui_kit::component::switch::Switch;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{
    ColorPreview, LabeledRow, SearchableSelect, SecondaryButton, SegmentedControl, SegmentedItem,
    SelectHandle, SelectOption, on_pick, pick, select_state, set_options, switch_halo,
};
use tterm_term::{ColorScheme, Rgb, SelectionStyle};

use crate::state::colors::{ColorKey, Mode, set_color, to_hex};
use crate::state::themes;
use crate::theme::palette::rgb;
use crate::theme::{Palette, PaletteExt as _};

use super::root::AppView;

/// Height of a swatch of the grid.
const SWATCH_HEIGHT: f32 = 28.0;
/// The selection color offered when the inverted selection is turned off: a blue that reads
/// under any text color.
const SELECTION_COLOR: Rgb = Rgb::hex(0x264f78);
/// Width of the row labels of the grid.
const ROW_LABEL_WIDTH: f32 = 64.0;
/// Width of the theme select.
const THEME_SELECT_WIDTH: f32 = 250.0;
/// The value of the default theme in the theme select.
const DEFAULT_THEME: &str = "";

/// The color being edited, the picker that edits it, the mode being edited and its theme list.
pub struct ColorEditor {
    key: ColorKey,
    mode: Mode,
    picker: Entity<ColorPickerState>,
    themes: SelectHandle,
    _subscriptions: [Subscription; 2],
}

impl AppView {
    /// Creates the color picker and the theme list of the page, once per window, and edits the
    /// mode in use: called each time the dialog opens.
    pub(crate) fn ensure_color_editor(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let mode = if cx.palette().dark {
            Mode::Dark
        } else {
            Mode::Light
        };
        if self.color_editor.is_some() {
            self.edit_mode(mode, window, cx);
            return;
        }
        let key = ColorKey::Ansi(1);
        let scheme = self.settings.scheme(mode);
        let picker = cx.new(|cx| {
            let state = ColorPickerState::new(window, cx);
            match key.color(&scheme) {
                Some(color) => state.default_value(rgb(color)),
                None => state,
            }
        });
        let picker_subscription = cx.subscribe_in(
            &picker,
            window,
            |view, _, event: &ColorPickerEvent, window, cx| {
                let ColorPickerEvent::Change(Some(color)) = event else {
                    return;
                };
                let Some(editor) = view.color_editor.as_ref() else {
                    return;
                };
                let (key, mode) = (editor.key, editor.mode);
                let color = to_rgb(*color);
                let mut settings = view.settings.clone();
                let base = settings.base_scheme(mode);
                set_color(settings.colors_mut(mode), &base, key, Some(color));
                view.apply_settings(settings, window, cx);
            },
        );
        let themes = select_state(
            theme_options(mode),
            Some(self.settings.color_theme(mode)),
            true,
            window,
            cx,
        );
        let theme_subscription = on_pick(&themes, window, cx, |view, theme, window, cx| {
            view.pick_theme(theme, window, cx);
        });
        self.color_editor = Some(ColorEditor {
            key,
            mode,
            picker,
            themes,
            _subscriptions: [picker_subscription, theme_subscription],
        });
    }

    /// Edits the colors of `mode`: its themes in the list, its colors in the grid.
    fn edit_mode(&mut self, mode: Mode, window: &mut Window, cx: &mut Context<Self>) {
        let Some(editor) = self.color_editor.as_mut() else {
            return;
        };
        if editor.mode != mode {
            editor.mode = mode;
            set_options(&editor.themes, theme_options(mode), true, window, cx);
        }
        let themes = editor.themes.clone();
        pick(&themes, self.settings.color_theme(mode), window, cx);
        let key = editor.key;
        self.edit_color(key, window, cx);
    }

    /// Picks the theme of the mode being edited, which clears that mode's colors.
    fn pick_theme(&mut self, theme: &str, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.color_editor.as_ref().map(|editor| editor.mode) else {
            return;
        };
        if self.settings.color_theme(mode) == theme && self.settings.colors(mode).is_empty() {
            return;
        }
        let mut settings = self.settings.clone();
        settings.set_color_theme(mode, theme);
        self.apply_settings(settings, window, cx);
        let key = self
            .color_editor
            .as_ref()
            .map(|editor| editor.key)
            .unwrap_or(ColorKey::Ansi(1));
        self.edit_color(key, window, cx);
    }

    /// Shows `key` in the picker.
    fn edit_color(&mut self, key: ColorKey, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.color_editor.as_ref().map(|editor| editor.mode) else {
            return;
        };
        let scheme = self.settings.scheme(mode);
        let Some(editor) = self.color_editor.as_mut() else {
            return;
        };
        editor.key = key;
        let picker = editor.picker.clone();
        let color = key.color(&scheme).unwrap_or(scheme.foreground);
        picker.update(cx, |picker, cx| picker.set_value(rgb(color), window, cx));
        cx.notify();
    }

    /// Turns the inverted selection on, or back to a color.
    fn set_selection_inverted(
        &mut self,
        inverted: bool,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some(mode) = self.color_editor.as_ref().map(|editor| editor.mode) else {
            return;
        };
        let mut settings = self.settings.clone();
        let base = settings.base_scheme(mode);
        let color = match (inverted, base.selection) {
            (true, _) => None,
            (false, SelectionStyle::Color(color)) => Some(color),
            (false, SelectionStyle::Invert) => Some(SELECTION_COLOR),
        };
        set_color(settings.colors_mut(mode), &base, ColorKey::Selection, color);
        self.apply_settings(settings, window, cx);
        self.edit_color(ColorKey::Selection, window, cx);
    }

    /// Removes the changes of the mode being edited: its theme as it comes.
    fn reset_colors(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(mode) = self.color_editor.as_ref().map(|editor| editor.mode) else {
            return;
        };
        let mut settings = self.settings.clone();
        settings.colors_mut(mode).clear();
        self.apply_settings(settings, window, cx);
        let key = self
            .color_editor
            .as_ref()
            .map(|editor| editor.key)
            .unwrap_or(ColorKey::Ansi(1));
        self.edit_color(key, window, cx);
    }
}

/// The options of the theme list of `mode`: the default first, then the bundled themes of the
/// mode, each with its preview.
fn theme_options(mode: Mode) -> Vec<SelectOption> {
    let default_name = match mode {
        Mode::Dark => t!("colors.default_dark"),
        Mode::Light => t!("colors.default_light"),
    };
    let default = SelectOption::new(DEFAULT_THEME, default_name)
        .preview(color_preview(&mode.default_scheme()));
    std::iter::once(default)
        .chain(themes::of_mode(mode).map(|theme| {
            SelectOption::new(theme.name, theme.name).preview(color_preview(&theme.scheme))
        }))
        .collect()
}

/// The chip of a scheme in the theme list: its background, its text and five of its colors.
fn color_preview(scheme: &ColorScheme) -> ColorPreview {
    ColorPreview {
        background: rgb(scheme.background),
        foreground: rgb(scheme.foreground),
        colors: scheme.ansi[1..6].iter().map(|color| rgb(*color)).collect(),
    }
}

/// A gpui color as a terminal color.
fn to_rgb(color: Hsla) -> Rgb {
    let rgba = color.to_rgb();
    let byte = |value: f32| (value.clamp(0.0, 1.0) * 255.0).round() as u8;
    Rgb {
        r: byte(rgba.r),
        g: byte(rgba.g),
        b: byte(rgba.b),
    }
}

/// The name of an ANSI color, `0..8`.
fn color_name(index: usize) -> String {
    match index {
        0 => t!("colors.black"),
        1 => t!("colors.red"),
        2 => t!("colors.green"),
        3 => t!("colors.yellow"),
        4 => t!("colors.blue"),
        5 => t!("colors.magenta"),
        6 => t!("colors.cyan"),
        _ => t!("colors.white"),
    }
    .into_owned()
}

/// What the editor row calls a key.
fn key_label(key: ColorKey) -> String {
    match key {
        ColorKey::Ansi(index) if index < 8 => format!("{} (color{index})", color_name(index)),
        ColorKey::Ansi(index) => format!(
            "{} (color{index})",
            t!("colors.bright_name", name = color_name(index - 8))
        ),
        ColorKey::Background => t!("colors.background").into_owned(),
        ColorKey::Foreground => t!("colors.foreground").into_owned(),
        ColorKey::Cursor => t!("colors.cursor").into_owned(),
        ColorKey::CursorText => t!("colors.cursor_text").into_owned(),
        ColorKey::Selection => t!("colors.selection").into_owned(),
        ColorKey::SelectionText => t!("colors.selection_text").into_owned(),
    }
}

/// How a key's value reads: its hex, or what `None` means for it.
fn value_label(key: ColorKey, scheme: &ColorScheme) -> String {
    match key.color(scheme) {
        Some(color) => to_hex(color),
        None if key == ColorKey::SelectionText && scheme.selection != SelectionStyle::Invert => {
            t!("colors.cell_text").into_owned()
        }
        None => t!("colors.invert").into_owned(),
    }
}

/// The whole page.
pub fn colors_section(weak: WeakEntity<AppView>, cx: &App) -> AnyElement {
    let Some(view) = weak.upgrade() else {
        return div().into_any_element();
    };
    let view = view.read(cx);
    let Some(editor) = view.color_editor.as_ref() else {
        return div().into_any_element();
    };
    let palette = cx.palette();
    let mono = cx.theme().mono_font_family.clone();
    let mode = editor.mode;
    let scheme = view.settings.scheme(mode);
    let base = view.settings.base_scheme(mode);
    let changed = view.settings.colors(mode);
    let is_changed = |key: ColorKey| changed.contains_key(&key.name());
    let selected = editor.key;

    let mut modes = SegmentedControl::new("colors-mode");
    for (item_mode, label) in [
        (Mode::Dark, t!("colors.mode_dark")),
        (Mode::Light, t!("colors.mode_light")),
    ] {
        let weak = weak.clone();
        modes = modes.item(
            SegmentedItem::new(label)
                .selected(item_mode == mode)
                .on_click(move |window, cx| {
                    let _ = weak.update(cx, |view, cx| view.edit_mode(item_mode, window, cx));
                }),
        );
    }
    let in_use = if palette.dark {
        t!("colors.mode_dark")
    } else {
        t!("colors.mode_light")
    };
    let mode_row = LabeledRow::new(t!("colors.mode"), modes)
        .description(t!("colors.mode_description", mode = in_use.to_lowercase()));

    let reset = weak.clone();
    let count = changed.len();
    let theme_control = h_flex()
        .gap(px(8.0))
        .items_center()
        .when(count > 0, |row| {
            let label = if count == 1 {
                t!("colors.reset_one")
            } else {
                t!("colors.reset_many", count = count)
            };
            row.child(
                SecondaryButton::new("colors-reset", label).on_click(move |_, window, cx| {
                    let _ = reset.update(cx, |view, cx| view.reset_colors(window, cx));
                }),
            )
        })
        .child(SearchableSelect::new("colors-theme", &editor.themes).width(THEME_SELECT_WIDTH));
    let theme_count = themes::of_mode(mode).count();
    let theme_description = match mode {
        Mode::Dark => t!("colors.theme_description_dark", count = theme_count),
        Mode::Light => t!("colors.theme_description_light", count = theme_count),
    };
    let theme_row =
        LabeledRow::new(t!("colors.theme"), theme_control).description(theme_description);

    let mut names = h_flex()
        .gap(px(6.0))
        .child(div().w(px(ROW_LABEL_WIDTH)).flex_none());
    for index in 0..8 {
        names = names.child(
            div()
                .flex_1()
                .text_center()
                .text_size(px(11.0))
                .text_color(palette.fg_subtle)
                .child(color_name(index)),
        );
    }
    let swatch_row = |label: String, start: usize| {
        let mut row = h_flex().gap(px(6.0)).items_center().child(
            div()
                .w(px(ROW_LABEL_WIDTH))
                .flex_none()
                .text_size(px(12.0))
                .text_color(palette.fg_muted)
                .child(label),
        );
        for (index, color) in scheme.ansi.iter().enumerate().skip(start).take(8) {
            let key = ColorKey::Ansi(index);
            row = row.child(swatch(
                weak.clone(),
                key,
                *color,
                key == selected,
                is_changed(key),
                &palette,
            ));
        }
        row
    };
    let grid = v_flex()
        .gap(px(8.0))
        .p(px(12.0))
        .rounded(px(8.0))
        .border_1()
        .border_color(palette.border)
        .bg(palette.surface)
        .child(names)
        .child(swatch_row(t!("colors.normal").into_owned(), 0))
        .child(swatch_row(t!("colors.bright").into_owned(), 8))
        .child(editor_row(
            weak.clone(),
            editor,
            &scheme,
            &base,
            is_changed(selected),
            &palette,
            &mono,
        ));

    let column = |keys: [ColorKey; 3]| {
        let mut column = v_flex().flex_1().min_w_0().gap(px(2.0));
        for key in keys {
            column = column.child(special_row(
                weak.clone(),
                key,
                &scheme,
                key == selected,
                is_changed(key),
                &palette,
                &mono,
            ));
        }
        column
    };
    let specials = h_flex()
        .gap(px(24.0))
        .items_start()
        .child(column([
            ColorKey::Background,
            ColorKey::Cursor,
            ColorKey::Selection,
        ]))
        .child(column([
            ColorKey::Foreground,
            ColorKey::CursorText,
            ColorKey::SelectionText,
        ]));

    v_flex()
        .gap(px(14.0))
        .child(mode_row)
        .child(theme_row)
        .child(grid)
        .child(specials)
        .child(preview(&scheme, &palette, &mono))
        .into_any_element()
}

/// The dot that marks a color the user changed from the theme.
fn changed_dot(palette: &Palette) -> Div {
    div()
        .flex_none()
        .size(px(6.0))
        .rounded_full()
        .bg(palette.accent_text)
}

fn swatch(
    weak: WeakEntity<AppView>,
    key: ColorKey,
    color: Rgb,
    selected: bool,
    changed: bool,
    palette: &Palette,
) -> impl IntoElement {
    let ring = palette.accent_text;
    let dot_ring = palette.raised;
    div()
        .id(SharedString::from(format!("swatch-{}", key.name())))
        .relative()
        .flex_1()
        .h(px(SWATCH_HEIGHT))
        .rounded(px(6.0))
        .bg(rgb(color))
        .border_1()
        .border_color(palette.border_strong)
        .cursor_pointer()
        .when(selected, |swatch| swatch.border_2().border_color(ring))
        .when(changed, |swatch| {
            swatch.child(
                div()
                    .absolute()
                    .top(px(3.0))
                    .right(px(3.0))
                    .size(px(7.0))
                    .rounded_full()
                    .border_1()
                    .border_color(dot_ring)
                    .bg(gpui_kit::white()),
            )
        })
        .tooltip(move |window, cx| {
            gpui_kit::component::tooltip::Tooltip::new(SharedString::from(key_label(key)))
                .build(window, cx)
        })
        .on_click(move |_, window, cx| {
            let _ = weak.update(cx, |view, cx| view.edit_color(key, window, cx));
        })
}

/// The color being edited: its name, whether it was changed from the theme, its hex value and
/// the picker.
fn editor_row(
    weak: WeakEntity<AppView>,
    editor: &ColorEditor,
    scheme: &ColorScheme,
    base: &ColorScheme,
    changed: bool,
    palette: &Palette,
    mono: &SharedString,
) -> impl IntoElement {
    let key = editor.key;
    let inverted = scheme.selection == SelectionStyle::Invert;
    // Under an inverted selection the selection text has no color of its own.
    let fixed = match key {
        ColorKey::Selection => inverted,
        ColorKey::SelectionText => inverted,
        _ => false,
    };
    let hex = value_label(key, scheme);
    let invert_weak = weak.clone();
    h_flex()
        .gap(px(10.0))
        .pt(px(8.0))
        .border_t_1()
        .border_color(palette.border)
        .items_center()
        .child(div().text_size(px(12.5)).child(key_label(key)))
        .when(changed, |row| {
            row.child(
                div()
                    .text_size(px(11.5))
                    .text_color(palette.accent_text)
                    .child(t!("colors.changed", value = value_label(key, base)).into_owned()),
            )
        })
        .child(div().flex_1())
        .when(key == ColorKey::Selection, |row| {
            row.child(
                h_flex()
                    .gap(px(8.0))
                    .items_center()
                    .text_size(px(12.0))
                    .text_color(palette.fg_muted)
                    .child(t!("colors.invert"))
                    .child(switch_halo(
                        "colors-invert-halo",
                        Switch::new("colors-invert").checked(inverted).on_click(
                            move |checked, window, cx| {
                                let checked = *checked;
                                let _ = invert_weak.update(cx, |view, cx| {
                                    view.set_selection_inverted(checked, window, cx)
                                });
                            },
                        ),
                        palette,
                    )),
            )
        })
        .when(key == ColorKey::SelectionText && inverted, |row| {
            row.child(
                div()
                    .text_size(px(12.0))
                    .text_color(palette.fg_muted)
                    .child(t!("colors.selection_text_inverted")),
            )
        })
        .when(!fixed, |row| {
            row.child(
                div()
                    .font_family(mono.clone())
                    .text_size(px(12.5))
                    .text_color(palette.fg_muted)
                    .child(hex),
            )
            .child(ColorPicker::new(&editor.picker).anchor(Anchor::BottomRight))
        })
}

/// A row of the background, text, cursor and selection colors.
fn special_row(
    weak: WeakEntity<AppView>,
    key: ColorKey,
    scheme: &ColorScheme,
    selected: bool,
    changed: bool,
    palette: &Palette,
    mono: &SharedString,
) -> impl IntoElement {
    let (hover, pressed) = (palette.hover, palette.pressed);
    let half = |left: Rgb, right: Rgb| {
        h_flex()
            .size_full()
            .rounded(px(4.0))
            .overflow_hidden()
            .child(div().flex_1().h_full().bg(rgb(left)))
            .child(div().flex_1().h_full().bg(rgb(right)))
    };
    let chip = div()
        .flex_none()
        .size(px(20.0))
        .rounded(px(5.0))
        .border_1()
        .border_color(palette.border_strong)
        .map(|chip| match key.color(scheme) {
            Some(color) => chip.bg(rgb(color)),
            // An inverted selection: half text color, half background.
            None if scheme.selection == SelectionStyle::Invert => {
                chip.child(half(scheme.foreground, scheme.background))
            }
            // A selection text that keeps each cell's color: the text over the selection.
            None => match scheme.selection {
                SelectionStyle::Color(color) => chip.child(half(scheme.foreground, color)),
                SelectionStyle::Invert => chip,
            },
        });
    h_flex()
        .id(SharedString::from(format!("special-{}", key.name())))
        .h(px(32.0))
        .px(px(8.0))
        .gap(px(10.0))
        .items_center()
        .rounded(px(6.0))
        .cursor_pointer()
        .map(|row| {
            if selected {
                row.bg(palette.accent_subtle)
            } else {
                row.hover(move |style| style.bg(hover))
                    .active(move |style| style.bg(pressed))
            }
        })
        .on_click(move |_, window, cx| {
            let _ = weak.update(cx, |view, cx| view.edit_color(key, window, cx));
        })
        .child(
            h_flex()
                .flex_1()
                .min_w_0()
                .gap(px(6.0))
                .items_center()
                .child(key_label(key))
                .when(changed, |label| label.child(changed_dot(palette))),
        )
        .child(
            div()
                .font_family(mono.clone())
                .text_size(px(12.0))
                .text_color(palette.fg_muted)
                .child(value_label(key, scheme)),
        )
        .child(chip)
}

/// A few lines of a terminal in the scheme, as `ls` and `git diff` would color them, with a
/// selected file name and the cursor.
fn preview(scheme: &ColorScheme, palette: &Palette, mono: &SharedString) -> impl IntoElement {
    let c = |index: usize| rgb(scheme.ansi[index]);
    let fg = rgb(scheme.foreground);
    let span = |text: &str, color: Hsla| div().text_color(color).child(text.to_string());
    let line = || h_flex().gap(px(0.0)).whitespace_nowrap();
    let (selection_bg, selection_fg) = match scheme.selection {
        SelectionStyle::Invert => (fg, rgb(scheme.background)),
        SelectionStyle::Color(color) => (rgb(color), scheme.selection_text.map_or(c(10), rgb)),
    };
    let cursor_text = rgb(scheme.cursor_text.unwrap_or(scheme.background));
    v_flex()
        .gap(px(6.0))
        .child(
            div()
                .text_size(px(12.0))
                .text_color(palette.fg_muted)
                .child(t!("colors.preview")),
        )
        .child(
            v_flex()
                .p(px(12.0))
                .rounded(px(8.0))
                .border_1()
                .border_color(palette.border)
                .bg(rgb(scheme.background))
                .font_family(mono.clone())
                .text_size(px(12.5))
                .line_height(px(19.0))
                .text_color(fg)
                .child(
                    line()
                        .child(span("~/dev/terminal ", c(4)))
                        .child(span("main ", c(2)))
                        .child(span("±2", c(3))),
                )
                .child(line().child(span("❯ ", c(10))).child(span("ls", fg)))
                .child(
                    line()
                        .child(span("crates  docs  ", c(12)))
                        .child(
                            div()
                                .bg(selection_bg)
                                .text_color(selection_fg)
                                .child("install.sh"),
                        )
                        .child(span("  Makefile  ", fg))
                        .child(span("icon.png  ", c(13)))
                        .child(span("latest", c(14))),
                )
                .child(
                    line()
                        .child(span("- old  ", c(1)))
                        .child(span("+ new  ", c(2)))
                        .child(span("// comment  ", c(8)))
                        .child(span("error  ", c(9)))
                        .child(span("warning", c(11))),
                )
                .child(
                    line()
                        .child(span("❯ ", c(10)))
                        .child(
                            div()
                                .bg(rgb(scheme.cursor))
                                .text_color(cursor_text)
                                .child("e"),
                        )
                        .child(span("cho hello", fg)),
                ),
        )
}
