//! The terminal emulator: libghostty-vt's terminal, fed with what the shell writes, read back as
//! a [`Frame`], and the encoders that turn keys and pastes into what the shell reads.
//!
//! The handles of libghostty-vt are `!Send`: an [`Emulator`] lives on the thread that created it
//! (the window's), and the pseudo terminal's output reaches it through a channel.

use std::sync::Arc;

use ghostty_vt::render::{CellIterator, CursorVisualStyle, Dirty, RowIterator};
use ghostty_vt::screen::TrackedGridRef;
use ghostty_vt::screen::{CellSemanticContent, CellWide};
use ghostty_vt::selection::{FormatOptions, SelectLineOptions, SelectWordOptions, Selection};
use ghostty_vt::style::{Palette, RgbColor, Underline};
use ghostty_vt::terminal::{CursorStyle, Mode, Point, PointCoordinate, PointSpace, ScrollViewport};
use ghostty_vt::{RenderState, Terminal, TerminalOptions, key, mouse};

use crate::find::{FindState, Finder};
use crate::frame::{BgSpan, Cursor, CursorShape, Frame, Line, Rgb, Run, ScrollState};
use crate::images::Images;
use crate::key::{KeyInput, MouseAction, MouseButton, MouseInput, is_modifier, physical_key};

/// What went wrong in the emulator. libghostty-vt only fails on out of memory or a value it
/// does not know, so these are rare and the caller logs them.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// An error from libghostty-vt.
    #[error("libghostty-vt: {0}")]
    Vt(#[from] ghostty_vt::Error),
}

/// The size of the grid, in cells and in pixels per cell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GridSize {
    /// Columns, at least 1.
    pub cols: u16,
    /// Rows, at least 1.
    pub rows: u16,
    /// Width of one cell in physical pixels, for programs that ask (images, size reports).
    pub cell_width_px: u32,
    /// Height of one cell in physical pixels.
    pub cell_height_px: u32,
}

impl Default for GridSize {
    fn default() -> Self {
        Self {
            cols: 80,
            rows: 24,
            cell_width_px: 8,
            cell_height_px: 16,
        }
    }
}

/// The colors a terminal starts with. Programs can change them for a while (OSC 4, 10, 11, 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ColorScheme {
    /// Text.
    pub foreground: Rgb,
    /// Background.
    pub background: Rgb,
    /// The cursor.
    pub cursor: Rgb,
    /// The character under a block cursor; `None` draws it in the background color.
    pub cursor_text: Option<Rgb>,
    /// The 16 ANSI colors: black, red, green, yellow, blue, magenta, cyan, white, then the
    /// bright ones in the same order.
    pub ansi: [Rgb; 16],
    /// How selected cells look.
    pub selection: SelectionStyle,
    /// The text of selected cells under a selection color; `None` keeps each cell's own color.
    /// An inverted selection ignores it.
    pub selection_text: Option<Rgb>,
}

/// How selected cells look (#30).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionStyle {
    /// Text and background swap, as kitty's `selection_background none`.
    Invert,
    /// This background under the cell's own text.
    Color(Rgb),
}

/// The cursor shape a terminal starts with, until a program asks for another one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CursorStyleChoice {
    /// A block.
    #[default]
    Block,
    /// A vertical bar.
    Bar,
    /// An underline.
    Underline,
}

/// Something the terminal asks the app to do, from the program's output.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Effect {
    /// Bytes for the shell: answers to queries (cursor position, colors, device attributes).
    Write(Vec<u8>),
    /// The bell.
    Bell,
    /// The program set the title (OSC 0 or 2).
    Title(String),
    /// The shell reported its working directory (OSC 7), as it sent it.
    Pwd(String),
    /// The program wrote text to the clipboard (OSC 52).
    Clipboard(String),
    /// The program asked for a desktop notification (OSC 9, OSC 777).
    Notification {
        /// The title, empty when the protocol has none.
        title: String,
        /// The body.
        body: String,
    },
}

/// One terminal: the emulator state plus the reusable render and encoder handles.
#[derive(Debug)]
pub struct Emulator {
    terminal: Terminal,
    render: RenderState,
    rows: RowIterator,
    cells: CellIterator,
    keys: key::Encoder,
    key_event: key::Event,
    mouse: mouse::Encoder,
    mouse_event: mouse::Event,
    frame: Frame,
    size: GridSize,
    /// Where a mouse selection started, kept by libghostty-vt as the screen scrolls.
    anchor: Option<TrackedGridRef>,
    /// Whether the drag started on the left half of the anchor's cell.
    anchor_left: bool,
    /// How selected cells look.
    selection: SelectionStyle,
    /// The text of selected cells under a selection color, `None` for each cell's own.
    selection_text: Option<Rgb>,
    /// The character under a block cursor, `None` for the background color.
    cursor_text: Option<Rgb>,
    /// The images of the Kitty graphics protocol (#78).
    images: Images,
    /// The search of the find bar, while it is open with a text (#93).
    finder: Option<Finder>,
    /// The storage limit libghostty-vt starts with, given back when images are turned on.
    image_limit: u64,
}

/// The most bytes of images a terminal keeps when libghostty-vt reports no limit of its own.
const DEFAULT_IMAGE_LIMIT: u64 = 10 * 1024 * 1024;

thread_local! {
    /// Whether this thread has the PNG decoder: libghostty-vt keeps one per thread.
    static PNG_DECODER: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Installs the PNG decoder of the Kitty graphics protocol on this thread, once.
fn install_png_decoder() {
    if PNG_DECODER.get() {
        return;
    }
    let decoder = Box::new(ghostty_vt::kitty::graphics::RustPngDecoder::new());
    match ghostty_vt::kitty::graphics::set_png_decoder(Some(decoder)) {
        Ok(()) => PNG_DECODER.set(true),
        Err(error) => log::warn!("no PNG decoder for images: {error}"),
    }
}

/// The keys that erase a selection in the command at the shell prompt
/// ([`Emulator::prompt_edit`]): `left` presses of the left arrow, then `delete` of Backspace.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PromptEdit {
    pub left: usize,
    pub delete: usize,
}

/// How a selection grows from where the mouse was pressed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SelectionUnit {
    /// Cell by cell (a single click).
    Cell,
    /// Whole words (a double click).
    Word,
    /// Whole lines (a triple click).
    Line,
}

impl Emulator {
    /// A new terminal of `size`, with `colors` and the `cursor` shape, and `scrollback_bytes` of
    /// scrollback (Ghostty's default is 10 MB).
    pub fn new(
        size: GridSize,
        colors: &ColorScheme,
        cursor: CursorStyleChoice,
        scrollback_bytes: usize,
    ) -> Result<Self, Error> {
        let mut terminal = Terminal::new(TerminalOptions {
            cols: size.cols.max(1),
            rows: size.rows.max(1),
            max_scrollback: scrollback_bytes,
        })?;
        terminal.resize(
            size.cols.max(1),
            size.rows.max(1),
            size.cell_width_px,
            size.cell_height_px,
        )?;
        install_png_decoder();
        let image_limit = terminal
            .kitty_image_storage_limit()
            .ok()
            .filter(|limit| *limit > 0)
            .unwrap_or(DEFAULT_IMAGE_LIMIT);
        let mut emulator = Self {
            images: Images::default(),
            finder: None,
            image_limit,
            terminal,
            render: RenderState::new()?,
            rows: RowIterator::new()?,
            cells: CellIterator::new()?,
            keys: key::Encoder::new()?,
            key_event: key::Event::new()?,
            mouse: mouse::Encoder::new()?,
            mouse_event: mouse::Event::new()?,
            frame: Frame::default(),
            size,
            anchor: None,
            anchor_left: true,
            selection: colors.selection,
            selection_text: colors.selection_text,
            cursor_text: colors.cursor_text,
        };
        emulator.set_colors(colors)?;
        emulator.set_cursor_style(cursor)?;
        Ok(emulator)
    }

    /// Changes the default colors, for a theme change. Colors a program set stay until it
    /// resets them.
    pub fn set_colors(&mut self, colors: &ColorScheme) -> Result<(), Error> {
        let mut palette = Palette::default();
        for (slot, color) in palette.0.iter_mut().zip(colors.ansi.iter()) {
            *slot = to_vt(*color);
        }
        self.terminal
            .set_default_fg_color(Some(to_vt(colors.foreground)))?
            .set_default_bg_color(Some(to_vt(colors.background)))?
            .set_default_cursor_color(Some(to_vt(colors.cursor)))?
            .set_default_color_palette(Some(palette))?;
        // The cursor is compared on every refresh, so a new text color shows at once.
        self.cursor_text = colors.cursor_text;
        if self.selection != colors.selection || self.selection_text != colors.selection_text {
            self.selection = colors.selection;
            self.selection_text = colors.selection_text;
            // Every selected cell changes color: the next frame rebuilds every line.
            self.frame.lines.clear();
        }
        Ok(())
    }

    /// Changes the default cursor shape.
    pub fn set_cursor_style(&mut self, cursor: CursorStyleChoice) -> Result<(), Error> {
        let style = match cursor {
            CursorStyleChoice::Block => CursorStyle::Block,
            CursorStyleChoice::Bar => CursorStyle::Bar,
            CursorStyleChoice::Underline => CursorStyle::Underline,
        };
        self.terminal.set_default_cursor_style(Some(style))?;
        Ok(())
    }

    /// Processes output of the program and returns what it asks the app to do. Malformed input
    /// never fails: it is untrusted, and libghostty-vt keeps the state consistent.
    pub fn feed(&mut self, bytes: &[u8]) -> Vec<Effect> {
        self.terminal.vt_write(bytes);
        self.terminal
            .events()
            .filter_map(|event| match event {
                ghostty_vt::Event::PtyWrite(bytes) => Some(Effect::Write(bytes)),
                ghostty_vt::Event::Bell => Some(Effect::Bell),
                ghostty_vt::Event::TitleChanged(title) => Some(Effect::Title(title)),
                ghostty_vt::Event::PwdChanged(pwd) => Some(Effect::Pwd(pwd)),
                ghostty_vt::Event::ClipboardWrite(write) => {
                    String::from_utf8(write.contents.first()?.data.clone())
                        .ok()
                        .map(Effect::Clipboard)
                }
                ghostty_vt::Event::DesktopNotification { title, body } => {
                    Some(Effect::Notification { title, body })
                }
                _ => None,
            })
            .collect()
    }

    /// The size of the grid.
    pub fn size(&self) -> GridSize {
        self.size
    }

    /// Changes the size of the grid. The primary screen reflows its lines.
    pub fn resize(&mut self, size: GridSize) -> Result<(), Error> {
        let size = GridSize {
            cols: size.cols.max(1),
            rows: size.rows.max(1),
            ..size
        };
        if size == self.size {
            return Ok(());
        }
        self.terminal.resize(
            size.cols,
            size.rows,
            size.cell_width_px,
            size.cell_height_px,
        )?;
        self.size = size;
        Ok(())
    }

    /// Scrolls the viewport by `rows` (negative is up, into the scrollback).
    pub fn scroll(&mut self, rows: isize) {
        if rows != 0 {
            self.terminal.scroll_viewport(ScrollViewport::Delta(rows));
        }
    }

    /// Scrolls the viewport back to the live screen.
    pub fn scroll_to_bottom(&mut self) {
        self.terminal.scroll_viewport(ScrollViewport::Bottom);
    }

    /// Scrolls the viewport so its first row is `row` of the scrollback.
    pub fn scroll_to_row(&mut self, row: usize) {
        self.terminal.scroll_viewport(ScrollViewport::Row(row));
    }

    /// The title the program set, empty when none.
    pub fn title(&self) -> String {
        self.terminal.title().unwrap_or_default().to_string()
    }

    /// Whether the program tracks the mouse (then the wheel and clicks go to it).
    pub fn mouse_tracking(&self) -> bool {
        self.terminal.is_mouse_tracking().unwrap_or(false)
    }

    /// Whether the program asked the Kitty keyboard protocol to report every key as an escape
    /// code, text keys included; otherwise text is sent as typed.
    pub fn reports_all_keys(&self) -> bool {
        self.terminal
            .kitty_keyboard_flags()
            .is_ok_and(|flags| flags.contains(key::KittyKeyFlags::REPORT_ALL))
    }

    /// Whether the alternate screen is on (a full screen program such as vim or less).
    pub fn alternate_screen(&self) -> bool {
        self.terminal.mode(Mode::ALT_SCREEN_SAVE).unwrap_or(false)
            || self.terminal.mode(Mode::ALT_SCREEN).unwrap_or(false)
    }

    /// The bytes of a key press for the program, empty for a key that sends nothing (a modifier
    /// alone). Follows the program's keyboard modes: cursor keys, keypad, Kitty protocol.
    pub fn encode_key(&mut self, input: &KeyInput) -> Vec<u8> {
        if is_modifier(&input.key) {
            return Vec::new();
        }
        // Ctrl+Backspace deletes a word at the prompt. The legacy encoding is ^H, which shells
        // bind to deleting one character, so it sends Alt+Backspace (ESC DEL) instead, bound to
        // backward-kill-word by zsh, bash and fish. A full screen program, or one that speaks
        // the Kitty protocol, still gets the key as it is.
        if input.key == "backspace"
            && input.mods
                == (crate::Modifiers {
                    ctrl: true,
                    ..crate::Modifiers::NONE
                })
            && !self.alternate_screen()
            && self
                .terminal
                .kitty_keyboard_flags()
                .is_ok_and(|flags| flags.is_empty())
        {
            return b"\x1b\x7f".to_vec();
        }
        let action = if input.repeat {
            key::Action::Repeat
        } else {
            key::Action::Press
        };
        // The text a key produced without Control: Ctrl+C has the text "c" and the encoder adds
        // the control. A named key (enter, tab) has no text of its own here.
        let text = input
            .text
            .clone()
            .filter(|text| !text.chars().any(char::is_control));
        self.key_event
            .set_action(action)
            .set_key(physical_key(&input.key))
            .set_mods(input.mods.to_ghostty())
            .set_consumed_mods(if input.mods.shift && text.is_some() {
                key::Mods::SHIFT
            } else {
                key::Mods::empty()
            })
            .set_utf8(text)
            .set_unshifted_codepoint(input.unshifted().unwrap_or('\0'));
        self.keys.set_options_from_terminal(&self.terminal);
        let mut out = Vec::new();
        if let Err(error) = self.keys.encode_to_vec(&self.key_event, &mut out) {
            log::debug!("key not encoded: {error}");
        }
        out
    }

    /// The bytes of a mouse event for a program that tracks the mouse (vim, htop, less), in the
    /// protocol it asked for; empty when it does not track it or this event.
    pub fn encode_mouse(&mut self, input: &MouseInput) -> Vec<u8> {
        if !self.mouse_tracking() {
            return Vec::new();
        }
        let size = self.size;
        let (cell_width, cell_height) = (size.cell_width_px.max(1), size.cell_height_px.max(1));
        self.mouse
            .set_options_from_terminal(&self.terminal)
            .set_size(mouse::EncoderSize {
                screen_width: u32::from(size.cols) * cell_width,
                screen_height: u32::from(size.rows) * cell_height,
                cell_width,
                cell_height,
                padding_top: 0,
                padding_bottom: 0,
                padding_right: 0,
                padding_left: 0,
            })
            .set_any_button_pressed(input.any_pressed)
            .set_track_last_cell(true);
        self.mouse_event
            .set_action(match input.action {
                MouseAction::Press => mouse::Action::Press,
                MouseAction::Release => mouse::Action::Release,
                MouseAction::Motion => mouse::Action::Motion,
            })
            .set_button(input.button.map(|button| match button {
                MouseButton::Left => mouse::Button::Left,
                MouseButton::Middle => mouse::Button::Middle,
                MouseButton::Right => mouse::Button::Right,
                MouseButton::WheelUp => mouse::Button::Four,
                MouseButton::WheelDown => mouse::Button::Five,
            }))
            .set_mods(input.mods.to_ghostty())
            // In the encoder's pixels, so it finds the same cell the app does.
            .set_position(mouse::Position {
                x: input.col * cell_width as f32,
                y: input.row * cell_height as f32,
            });
        let mut out = Vec::new();
        if let Err(error) = self.mouse.encode_to_vec(&self.mouse_event, &mut out) {
            log::debug!("mouse event not encoded: {error}");
        }
        out
    }

    /// The bytes of a paste: control characters made harmless and, when the program asked for
    /// it, wrapped in bracketed paste markers so a shell does not run each line.
    pub fn encode_paste(&self, text: &str) -> Vec<u8> {
        let bracketed = self.terminal.mode(Mode::BRACKETED_PASTE).unwrap_or(false);
        let mut data = text.as_bytes().to_vec();
        let mut out = vec![0u8; data.len() + 16];
        match ghostty_vt::paste::encode(&mut data, bracketed, &mut out) {
            Ok(written) => {
                out.truncate(written);
                out
            }
            Err(error) => {
                log::debug!("paste not encoded: {error}");
                Vec::new()
            }
        }
    }

    /// The focus report for the program, when it asked for one (mode 1004).
    pub fn encode_focus(&self, focused: bool) -> Vec<u8> {
        if !self.terminal.mode(Mode::FOCUS_EVENT).unwrap_or(false) {
            return Vec::new();
        }
        if focused {
            b"\x1b[I".to_vec()
        } else {
            b"\x1b[O".to_vec()
        }
    }

    /// Starts a selection at a visible cell: a single click remembers where it started (and on
    /// which half of the cell, `left`) and clears the old selection, a double click selects the
    /// word and a triple click the line.
    pub fn select_start(
        &mut self,
        col: u16,
        row: u16,
        left: bool,
        unit: SelectionUnit,
    ) -> Result<(), Error> {
        let point = viewport_point(col, row);
        self.anchor = None;
        match unit {
            SelectionUnit::Cell => {
                self.terminal.set_selection(None)?;
                self.anchor = Some(self.terminal.track_grid_ref(point)?);
                self.anchor_left = left;
            }
            SelectionUnit::Word => {
                let at = self.terminal.grid_ref(point)?;
                let word = self.terminal.select_word(SelectWordOptions::new(at))?;
                self.terminal.set_selection(word.as_ref())?;
            }
            SelectionUnit::Line => {
                let at = self.terminal.grid_ref(point)?;
                let line = self.terminal.select_line(SelectLineOptions::new(at))?;
                self.terminal.set_selection(line.as_ref())?;
            }
        }
        Ok(())
    }

    /// Extends a cell selection to a visible cell as the mouse drags, `left` when the mouse is
    /// on the left half of it. A cell is selected only once the drag passes its middle, as in
    /// Ghostty and kitty (see [`drag_cells`]).
    pub fn select_to(&mut self, col: u16, row: u16, left: bool) -> Result<(), Error> {
        let Some(anchor) = self.anchor.as_ref() else {
            return Ok(());
        };
        let Some(from) = anchor.point(PointSpace::Screen)? else {
            return Ok(());
        };
        let here = self.terminal.grid_ref(viewport_point(col, row))?;
        let Some(to) = self
            .terminal
            .point_from_grid_ref(&here, PointSpace::Screen)?
        else {
            return Ok(());
        };
        let cells = drag_cells(
            DragPoint::new(from.x, from.y, self.anchor_left),
            DragPoint::new(to.x, to.y, left),
            self.size.cols,
        );
        let Some((start, end)) = cells else {
            self.terminal.set_selection(None)?;
            return Ok(());
        };
        let start = self.terminal.grid_ref(screen_point(start))?;
        let end = self.terminal.grid_ref(screen_point(end))?;
        let selection = Selection::new(start, end, false);
        self.terminal.set_selection(Some(&selection))?;
        Ok(())
    }

    /// Clears the selection.
    pub fn clear_selection(&mut self) -> Result<(), Error> {
        self.anchor = None;
        self.terminal.set_selection(None)?;
        Ok(())
    }

    /// How to replace the selection when it lies in the command being typed at the shell
    /// prompt, as a text field does: the cursor moves left to the end of the selection and
    /// erases it with Backspace. `None` when that is not safe: no selection, no prompt marks
    /// (OSC 133), a full screen program, a selection outside the command (the prompt, output,
    /// another line) or one that does not end before the cursor. Only left moves are used: a
    /// right move at the end of the command would accept an autosuggestion (zsh, fish), whose
    /// gray text is drawn after the cursor like typed text.
    pub fn prompt_edit(&self) -> Option<PromptEdit> {
        let cursor = self.prompt_cursor()?;
        let selection = self.terminal.selection().ok()??;
        if selection.is_rectangle() {
            return None;
        }
        let (a, b) = (
            self.active_index(&selection.start())?,
            self.active_index(&selection.end())?,
        );
        let (start, end) = (a.min(b), a.max(b));
        if end >= cursor || !self.one_line(start, cursor) {
            return None;
        }
        let delete = self.command_chars(start, end + 1)?;
        let left = self.command_chars(end + 1, cursor)?;
        Some(PromptEdit { left, delete })
    }

    /// The arrow presses that take the cursor of the command being typed at the shell prompt to
    /// a clicked visible cell, as a text field does (as Ghostty's click to move, with the
    /// shell integration's `cl=line`): negative to the left, positive to the right, before the
    /// cell or after it when `left` is false. A click past the end of the command goes to its
    /// end. `None` outside the command, on another line, or where the prompt is not marked. A
    /// click on an autosuggestion accepts it, as the right arrow does.
    pub fn prompt_move(&self, col: u16, row: u16, left: bool) -> Option<isize> {
        let cursor = self.prompt_cursor()?;
        let at = self.terminal.grid_ref(viewport_point(col, row)).ok()?;
        let mut target = self.active_index(&at)?;
        let cell = at.cell().ok()?;
        if !left && cell.codepoint().ok()? != 0 {
            target += if cell.wide().ok()? == CellWide::Wide {
                2
            } else {
                1
            };
        }
        if !self.one_line(target.min(cursor), target.max(cursor)) {
            return None;
        }
        match target.cmp(&cursor) {
            std::cmp::Ordering::Less => {
                let chars = self.command_chars(target, cursor)?;
                Some(-(chars as isize))
            }
            std::cmp::Ordering::Greater => {
                // Up to the end of the command: the cells after it are empty.
                let end = (cursor..target)
                    .find(|&index| {
                        self.cell_at_index(index)
                            .and_then(|cell| cell.codepoint().ok())
                            .is_none_or(|codepoint| codepoint == 0)
                    })
                    .unwrap_or(target);
                let chars = self.command_chars(cursor, end)?;
                (chars > 0).then_some(chars as isize)
            }
            std::cmp::Ordering::Equal => None,
        }
    }

    /// The cursor as an index into the active area (`row * cols + col`), when it is in the
    /// command being typed at a shell prompt marked by the shell integration (OSC 133), outside
    /// full screen programs.
    fn prompt_cursor(&self) -> Option<u32> {
        if self.alternate_screen() || !self.terminal.is_cursor_at_prompt().ok()? {
            return None;
        }
        let cols = u32::from(self.size.cols);
        Some(
            u32::from(self.terminal.cursor_y().ok()?) * cols
                + u32::from(self.terminal.cursor_x().ok()?),
        )
    }

    /// A cell as an index into the active area, `None` in the scrollback.
    fn active_index(&self, at: &ghostty_vt::screen::GridRef<'_>) -> Option<u32> {
        let point = self
            .terminal
            .point_from_grid_ref(at, PointSpace::Active)
            .ok()
            .flatten()?;
        Some(point.y * u32::from(self.size.cols) + u32::from(point.x))
    }

    fn cell_at_index(&self, index: u32) -> Option<ghostty_vt::screen::Cell> {
        let cols = u32::from(self.size.cols);
        self.terminal
            .grid_ref(Point::Active(PointCoordinate {
                x: (index % cols) as u16,
                y: index / cols,
            }))
            .ok()?
            .cell()
            .ok()
    }

    /// Whether the cells from `start` to `end` are on one line, the rows between them wrapped
    /// by the shell and not ended with a newline.
    fn one_line(&self, start: u32, end: u32) -> bool {
        let cols = u32::from(self.size.cols);
        (start / cols + 1..=end / cols).all(|row| {
            self.terminal
                .grid_ref(Point::Active(PointCoordinate { x: 0, y: row - 1 }))
                .and_then(|at| at.row())
                .and_then(|row| row.is_wrapped())
                .unwrap_or(false)
        })
    }

    /// The characters of the command in the cells from `start` up to `end` (excluded): a wide
    /// one counts once. `None` if one of the cells is not typed text (the prompt, output,
    /// empty).
    fn command_chars(&self, start: u32, end: u32) -> Option<usize> {
        let mut chars = 0;
        for index in start..end {
            let cell = self.cell_at_index(index)?;
            if matches!(
                cell.wide().ok()?,
                CellWide::SpacerTail | CellWide::SpacerHead
            ) {
                continue;
            }
            if cell.semantic_content().ok()? != CellSemanticContent::Input
                || cell.codepoint().ok()? == 0
            {
                return None;
            }
            chars += 1;
        }
        Some(chars)
    }

    /// The selected text, lines joined as the program wrote them and trailing spaces trimmed,
    /// `None` without a selection.
    pub fn selection_text(&self) -> Result<Option<String>, Error> {
        let options = FormatOptions::new().with_unwrap(true).with_trim(true);
        Ok(self
            .terminal
            .format_selection_alloc(options)?
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .filter(|text| !text.is_empty()))
    }

    /// The current frame. Rebuilds only the rows that changed since the last call, so calling
    /// it when nothing changed costs one query.
    pub fn frame(&mut self) -> Result<&Frame, Error> {
        let changed = self.refresh()?;
        if let Some(images) = self.images.read(&self.terminal, changed)
            && images != self.frame.images
        {
            self.frame.images = images;
            if !changed {
                self.frame.generation += 1;
            }
        }
        let matches = match self.finder.as_mut() {
            Some(finder) => finder.visible(&self.terminal, self.frame.scroll, self.frame.cols)?,
            None => Vec::new(),
        };
        if matches != self.frame.matches {
            self.frame.matches = matches;
            self.frame.generation += 1;
        }
        Ok(&self.frame)
    }

    /// Searches the screen and its scrollback for `text` (#93), or stops searching without one.
    /// It only sets the search up: [`Emulator::find_step`] does the work.
    pub fn find(&mut self, text: Option<&str>) -> Result<(), Error> {
        match (text.filter(|text| !text.is_empty()), self.finder.as_mut()) {
            (Some(text), Some(finder)) => finder.set_text(&self.terminal, text)?,
            (Some(text), None) => self.finder = Some(Finder::new(&self.terminal, text)?),
            (None, _) => self.finder = None,
        }
        Ok(())
    }

    /// Searches for about `budget`, so a long scrollback does not hold the window. Returns whether
    /// there is more to do. Output that arrives later needs new steps.
    pub fn find_step(&mut self, budget: std::time::Duration) -> Result<bool, Error> {
        match self.finder.as_mut() {
            Some(finder) => Ok(finder.step(&self.terminal, budget)?),
            None => Ok(false),
        }
    }

    /// Goes to the next match, `older` (up) or newer, wrapping around, and scrolls to it when it
    /// is not visible. Returns whether there is one.
    pub fn find_select(&mut self, older: bool) -> Result<bool, Error> {
        match self.finder.as_mut() {
            Some(finder) => Ok(finder.select(&self.terminal, older)?),
            None => Ok(false),
        }
    }

    /// How many matches the search has found and which one is the current.
    pub fn find_state(&self) -> Result<FindState, Error> {
        match self.finder.as_ref() {
            Some(finder) => Ok(finder.state()?),
            None => Ok(FindState::default()),
        }
    }

    /// Turns the images of the Kitty graphics protocol on or off. Off, the terminal keeps none
    /// and tells programs that ask that it has no images.
    pub fn set_images(&mut self, on: bool) -> Result<(), Error> {
        let limit = if on { self.image_limit } else { 0 };
        self.terminal.set_kitty_image_storage_limit(limit)?;
        Ok(())
    }

    /// Reads the screen into the frame. Returns whether the frame changed.
    fn refresh(&mut self) -> Result<bool, Error> {
        let scrollbar = self.terminal.scrollbar()?;
        let Self {
            terminal,
            render,
            rows,
            cells,
            frame,
            selection: selection_style,
            selection_text,
            cursor_text,
            ..
        } = self;
        let snapshot = render.update(terminal)?;
        let dirty = snapshot.dirty()?;
        let scroll = ScrollState {
            total: scrollbar.total,
            offset: scrollbar.offset,
            len: scrollbar.len,
        };
        let colors = snapshot.colors()?;
        let background = from_vt(colors.background);
        let foreground = from_vt(colors.foreground);
        // Read every time: moving the cursor alone marks no row dirty, as a program that moves
        // it over a typed space at the end of a line does (#45).
        let cursor = snapshot.cursor()?;
        let cursor_color = colors.cursor.map(from_vt).unwrap_or(foreground);
        let cursor = cursor.viewport.filter(|_| cursor.visible).map(|at| Cursor {
            col: at.x,
            row: at.y,
            shape: match cursor.visual_style {
                CursorVisualStyle::Bar => CursorShape::Bar,
                CursorVisualStyle::Underline => CursorShape::Underline,
                CursorVisualStyle::BlockHollow => CursorShape::HollowBlock,
                _ => CursorShape::Block,
            },
            color: cursor_color,
            text: cursor_text.unwrap_or(background),
            blinking: cursor.blinking,
            wide: at.at_wide_tail,
        });
        if dirty == Dirty::Clean && scroll == frame.scroll && cursor == frame.cursor {
            return Ok(false);
        }
        let grid_rows = usize::from(snapshot.rows()?);
        let full = dirty == Dirty::Full
            || frame.lines.len() != grid_rows
            || frame.background != background
            || frame.foreground != foreground;
        let mut lines = if full {
            (0..grid_rows).map(|_| Arc::new(Line::default())).collect()
        } else {
            frame.lines.clone()
        };
        {
            let mut row_iter = rows.update(&snapshot)?;
            let mut y = 0usize;
            while let Some(row) = row_iter.next() {
                if y < lines.len() && (full || row.dirty()?) {
                    let line = {
                        let selected = row.selection()?.map(|range| (range.start_x, range.end_x));
                        let mut cell_iter = cells.update(row)?;
                        let mut builder =
                            LineBuilder::new(foreground, background, *selection_style, selected)
                                .selection_text(*selection_text);
                        while let Some(cell) = cell_iter.next() {
                            let wide = cell.raw_cell()?.wide()?;
                            if matches!(wide, CellWide::SpacerTail | CellWide::SpacerHead) {
                                builder.skip();
                                continue;
                            }
                            let style = cell.style()?;
                            let mut text = String::new();
                            cell.graphemes_utf8(&mut text)?;
                            builder.push(CellData {
                                text,
                                wide: wide == CellWide::Wide,
                                fg: cell.fg_color()?.map(from_vt),
                                bg: cell.bg_color()?.map(from_vt),
                                bold: style.bold,
                                italic: style.italic,
                                faint: style.faint,
                                underline: style.underline != Underline::None,
                                strikethrough: style.strikethrough,
                                inverse: style.inverse,
                                invisible: style.invisible,
                            });
                        }
                        let mut line = builder.finish();
                        line.selection = selected;
                        line
                    };
                    lines[y] = Arc::new(line);
                }
                y += 1;
            }
        }
        frame.cursor = cursor;
        frame.cols = snapshot.cols()?;
        frame.rows = grid_rows as u16;
        frame.background = background;
        frame.foreground = foreground;
        frame.lines = lines;
        frame.scroll = scroll;
        frame.generation += 1;
        snapshot.clean()?;
        Ok(true)
    }
}

/// One cell as read from the render state.
struct CellData {
    text: String,
    wide: bool,
    fg: Option<Rgb>,
    bg: Option<Rgb>,
    bold: bool,
    italic: bool,
    faint: bool,
    underline: bool,
    strikethrough: bool,
    inverse: bool,
    invisible: bool,
}

/// Groups the cells of one line into runs and background spans.
struct LineBuilder {
    foreground: Rgb,
    background: Rgb,
    selection: SelectionStyle,
    /// The text of selected cells under a selection color.
    selection_text: Option<Rgb>,
    /// The selected columns of the line, inclusive.
    selected: Option<(u16, u16)>,
    col: u16,
    line: Line,
    /// Whether the last run may take the next cell (it is not a wide character).
    open: bool,
}

impl LineBuilder {
    fn new(
        foreground: Rgb,
        background: Rgb,
        selection: SelectionStyle,
        selected: Option<(u16, u16)>,
    ) -> Self {
        Self {
            foreground,
            background,
            selection,
            selection_text: None,
            selected,
            col: 0,
            line: Line::default(),
            open: false,
        }
    }

    /// The text of selected cells under a selection color, `None` for each cell's own.
    fn selection_text(mut self, color: Option<Rgb>) -> Self {
        self.selection_text = color;
        self
    }

    /// A spacer cell, the second half of a wide character: nothing to draw.
    fn skip(&mut self) {
        self.col += 1;
        self.open = false;
    }

    fn push(&mut self, cell: CellData) {
        let mut fg = cell.fg.unwrap_or(self.foreground);
        let mut bg = cell.bg;
        if cell.inverse {
            let old_fg = fg;
            fg = bg.unwrap_or(self.background);
            bg = Some(old_fg);
        }
        if cell.invisible {
            fg = bg.unwrap_or(self.background);
        }
        let selected = self
            .selected
            .is_some_and(|(start, end)| (start..=end).contains(&self.col));
        if selected {
            match self.selection {
                SelectionStyle::Invert => {
                    let old_fg = fg;
                    fg = bg.unwrap_or(self.background);
                    bg = Some(old_fg);
                }
                SelectionStyle::Color(color) => {
                    bg = Some(color);
                    if let Some(text) = self.selection_text {
                        fg = text;
                    }
                }
            }
        }
        let cells = if cell.wide { 2 } else { 1 };
        if let Some(color) = bg.filter(|color| *color != self.background) {
            match self.line.backgrounds.last_mut() {
                Some(span) if span.color == color && span.col + span.cells == self.col => {
                    span.cells += cells;
                }
                _ => self.line.backgrounds.push(BgSpan {
                    col: self.col,
                    cells,
                    color,
                }),
            }
        }
        let text = if cell.text.is_empty() {
            " ".to_string()
        } else {
            cell.text
        };
        let blank = text == " " && !cell.underline && !cell.strikethrough;
        let joins = self.open
            && !cell.wide
            && self.line.runs.last().is_some_and(|run| {
                // A plain space only pads a run that draws nothing across it: joined to an
                // underlined or struck through one, it would get the line too.
                run.col + run.cells == self.col
                    && ((blank && !run.underline && !run.strikethrough)
                        || (run.fg == fg
                            && run.bold == cell.bold
                            && run.italic == cell.italic
                            && run.faint == cell.faint
                            && run.underline == cell.underline
                            && run.strikethrough == cell.strikethrough))
            });
        if joins {
            if let Some(run) = self.line.runs.last_mut() {
                run.text.push_str(&text);
                run.cells += 1;
            }
        } else if !blank {
            self.trim_last();
            self.line.runs.push(Run {
                col: self.col,
                cells,
                text,
                fg,
                bold: cell.bold,
                italic: cell.italic,
                faint: cell.faint,
                underline: cell.underline,
                strikethrough: cell.strikethrough,
            });
        }
        self.open = !cell.wide && (joins || !blank);
        // A wide character's second cell is a spacer of its own, which `skip` counts.
        self.col += 1;
    }

    /// Drops the trailing spaces of the last run, which only pad it.
    fn trim_last(&mut self) {
        if let Some(run) = self.line.runs.last_mut()
            && !run.underline
            && !run.strikethrough
        {
            let trimmed = run.text.trim_end_matches(' ').len();
            let removed = (run.text.len() - trimmed) as u16;
            run.text.truncate(trimmed);
            run.cells -= removed;
            if run.text.is_empty() {
                self.line.runs.pop();
            }
        }
    }

    fn finish(mut self) -> Line {
        self.trim_last();
        self.line
    }
}

/// A place of a drag on the whole screen (scrollback included): the cell, and whether the mouse
/// is on its left half.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct DragPoint {
    col: u16,
    row: u32,
    left: bool,
}

impl DragPoint {
    fn new(col: u16, row: u32, left: bool) -> Self {
        Self { col, row, left }
    }

    fn cell(self) -> (u16, u32) {
        (self.col, self.row)
    }
}

/// The first and last cells (inclusive, in reading order) a drag from `anchor` to `here`
/// selects, `None` when it selects nothing. A cell counts once the drag passes its middle: the
/// anchor's cell when the drag leaves it through the far side, the cell under the mouse when the
/// mouse is past its middle. A press and release on one half of a cell selects nothing.
fn drag_cells(anchor: DragPoint, here: DragPoint, cols: u16) -> Option<((u16, u32), (u16, u32))> {
    let next = |(col, row): (u16, u32)| {
        if col + 1 < cols {
            (col + 1, row)
        } else {
            (0, row + 1)
        }
    };
    let previous = |(col, row): (u16, u32)| -> Option<(u16, u32)> {
        if col > 0 {
            Some((col - 1, row))
        } else if row > 0 {
            Some((cols.saturating_sub(1), row - 1))
        } else {
            None
        }
    };
    let order = |cell: (u16, u32)| (cell.1, cell.0);
    let (start, end) = if anchor.cell() == here.cell() {
        if anchor.left == here.left {
            return None;
        }
        (anchor.cell(), anchor.cell())
    } else if order(here.cell()) > order(anchor.cell()) {
        let start = if anchor.left {
            anchor.cell()
        } else {
            next(anchor.cell())
        };
        let end = if here.left {
            previous(here.cell())?
        } else {
            here.cell()
        };
        (start, end)
    } else {
        let start = if here.left {
            here.cell()
        } else {
            next(here.cell())
        };
        let end = if anchor.left {
            previous(anchor.cell())?
        } else {
            anchor.cell()
        };
        (start, end)
    };
    (order(start) <= order(end)).then_some((start, end))
}

fn screen_point((col, row): (u16, u32)) -> Point {
    Point::Screen(PointCoordinate { x: col, y: row })
}

fn viewport_point(col: u16, row: u16) -> Point {
    Point::Viewport(PointCoordinate {
        x: col,
        y: u32::from(row),
    })
}

fn from_vt(color: RgbColor) -> Rgb {
    Rgb::new(color.r, color.g, color.b)
}

fn to_vt(color: Rgb) -> RgbColor {
    RgbColor {
        r: color.r,
        g: color.g,
        b: color.b,
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used)]
mod tests {
    use super::*;
    use crate::key::Modifiers;
    use pretty_assertions::assert_eq;

    const SCHEME: ColorScheme = ColorScheme {
        foreground: Rgb::hex(0xe9eaee),
        background: Rgb::hex(0x0b0b0f),
        cursor: Rgb::hex(0x5b63e6),
        cursor_text: None,
        ansi: [
            Rgb::hex(0x000000),
            Rgb::hex(0xf27171),
            Rgb::hex(0x4fc88f),
            Rgb::hex(0xe8b75a),
            Rgb::hex(0x7a80eb),
            Rgb::hex(0xc58af9),
            Rgb::hex(0x5fc8d6),
            Rgb::hex(0xe9eaee),
            Rgb::hex(0x6f7280),
            Rgb::hex(0xf58f8f),
            Rgb::hex(0x6fd6a4),
            Rgb::hex(0xf0c97a),
            Rgb::hex(0xa3a9ff),
            Rgb::hex(0xd6a8fb),
            Rgb::hex(0x86d9e3),
            Rgb::hex(0xffffff),
        ],
        selection: SelectionStyle::Invert,
        selection_text: None,
    };

    /// An emulator whose cells are 10 by 20 pixels, as images need.
    fn emulator_with_pixels(cols: u16, rows: u16) -> Emulator {
        Emulator::new(
            GridSize {
                cols,
                rows,
                cell_width_px: 10,
                cell_height_px: 20,
            },
            &SCHEME,
            CursorStyleChoice::Block,
            1_000_000,
        )
        .expect("a terminal")
    }

    #[test]
    fn an_rgb_image_is_placed_at_the_cursor() {
        let mut emulator = emulator_with_pixels(20, 5);
        emulator.feed(b"ab");
        // Two pixels, red and green, sent and shown at once (a=T).
        emulator.feed(b"\x1b_Ga=T,f=24,s=2,v=1;/wAAAP8A\x1b\\");
        let frame = emulator.frame().expect("a frame");
        assert_eq!(frame.images.len(), 1);
        let image = &frame.images[0];
        assert_eq!((image.col, image.row), (2, 0));
        assert_eq!((image.picture.width, image.picture.height), (2, 1));
        assert_eq!(image.picture.rgba, vec![255, 0, 0, 255, 0, 255, 0, 255]);
        assert_eq!(image.source, [0, 0, 2, 1]);
        assert_eq!(image.layer, crate::ImageLayer::AboveText);
    }

    #[test]
    fn a_png_image_is_decoded() {
        let mut emulator = emulator_with_pixels(20, 5);
        emulator.feed(
            b"\x1b_Ga=T,f=100;iVBORw0KGgoAAAANSUhEUgAAAAIAAAABCAIAAAB7QOjdAAAAD0lEQVR4nGNgYPjPJSIHAARnATyXal5/AAAAAElFTkSuQmCC\x1b\\",
        );
        let frame = emulator.frame().expect("a frame");
        assert_eq!(frame.images.len(), 1);
        assert_eq!(
            frame.images[0].picture.rgba,
            vec![0, 0, 255, 255, 10, 20, 30, 255]
        );
    }

    #[test]
    fn images_turned_off_are_not_kept() {
        let mut emulator = emulator_with_pixels(20, 5);
        emulator.set_images(false).expect("the limit");
        emulator.feed(b"\x1b_Ga=T,f=24,s=2,v=1;/wAAAP8A\x1b\\");
        assert!(emulator.frame().expect("a frame").images.is_empty());
    }

    #[test]
    fn a_deleted_image_leaves_the_frame() {
        let mut emulator = emulator_with_pixels(20, 5);
        emulator.feed(b"\x1b_Ga=T,i=7,f=24,s=2,v=1;/wAAAP8A\x1b\\");
        assert_eq!(emulator.frame().expect("a frame").images.len(), 1);
        let generation = emulator.frame().expect("a frame").generation;
        emulator.feed(b"\x1b_Ga=d,d=I,i=7\x1b\\");
        let frame = emulator.frame().expect("a frame");
        assert!(frame.images.is_empty());
        assert!(frame.generation > generation);
    }

    fn emulator(cols: u16, rows: u16) -> Emulator {
        Emulator::new(
            GridSize {
                cols,
                rows,
                ..GridSize::default()
            },
            &SCHEME,
            CursorStyleChoice::Block,
            1_000_000,
        )
        .expect("a terminal")
    }

    #[test]
    fn text_written_by_the_program_shows_in_the_frame() {
        let mut term = emulator(20, 4);
        term.feed(b"hello\r\nworld");
        let frame = term.frame().unwrap();
        assert_eq!(frame.text(), vec!["hello", "world", "", ""]);
        assert_eq!((frame.cols, frame.rows), (20, 4));
        let cursor = frame.cursor.unwrap();
        assert_eq!((cursor.col, cursor.row), (5, 1));
    }

    #[test]
    fn an_underline_stops_where_the_underlined_text_does() {
        // As Claude Code writes a link: underlined, then plain, then the rest of the line erased.
        for seq in [
            &b"see \x1b[4mhttp://x.y\x1b[24m\x1b[K"[..],
            &b"see \x1b[4mhttp://x.y\x1b[24m   \r\n"[..],
            &b"see \x1b[4mhttp://x.y\x1b[K\x1b[24m end"[..],
        ] {
            let mut term = emulator(30, 2);
            term.feed(seq);
            let line = term.frame().unwrap().lines[0].clone();
            let link = line.runs.iter().find(|run| run.underline).unwrap();
            assert_eq!(
                (link.col, link.cells, link.text.as_str()),
                (4, 10, "http://x.y")
            );
        }
        // Underlined spaces keep their line.
        let mut term = emulator(30, 2);
        term.feed(b"\x1b[4ma  b\x1b[24m");
        let line = term.frame().unwrap().lines[0].clone();
        assert_eq!(line.runs[0].text, "a  b");
        assert!(line.runs[0].underline);
    }

    #[test]
    fn colors_split_runs_and_use_the_scheme() {
        let mut term = emulator(20, 2);
        term.feed(b"a \x1b[31mred\x1b[0m b");
        let line = term.frame().unwrap().lines[0].clone();
        assert_eq!(line.text(), "a red b");
        let red = line.runs.iter().find(|run| run.text == "red").unwrap();
        assert_eq!(red.fg, SCHEME.ansi[1]);
        assert_eq!(red.col, 2);
    }

    #[test]
    fn inverse_text_gets_a_background_span() {
        let mut term = emulator(20, 2);
        term.feed(b"\x1b[7mhi\x1b[0m");
        let line = term.frame().unwrap().lines[0].clone();
        assert_eq!(
            line.backgrounds,
            vec![BgSpan {
                col: 0,
                cells: 2,
                color: SCHEME.foreground
            }]
        );
        assert_eq!(line.runs[0].fg, SCHEME.background);
    }

    #[test]
    fn a_wide_character_covers_two_cells() {
        let mut term = emulator(20, 2);
        term.feed("a漢b".as_bytes());
        let line = term.frame().unwrap().lines[0].clone();
        let wide = line.runs.iter().find(|run| run.text == "漢").unwrap();
        assert_eq!((wide.col, wide.cells), (1, 2));
        let after = line.runs.iter().find(|run| run.text == "b").unwrap();
        assert_eq!(after.col, 3);
    }

    #[test]
    fn a_cursor_that_only_moves_is_in_the_next_frame() {
        let mut term = emulator(10, 2);
        term.feed(b"ab");
        assert_eq!(term.frame().unwrap().cursor.map(|c| c.col), Some(2));
        // A typed space at the end of a line: the program moves the cursor and writes nothing.
        term.feed(b"\x1b[1C");
        assert_eq!(term.frame().unwrap().cursor.map(|c| c.col), Some(3));
    }

    #[test]
    fn an_unchanged_terminal_keeps_its_frame_generation() {
        let mut term = emulator(10, 2);
        term.feed(b"x");
        let first = term.frame().unwrap().generation;
        let second = term.frame().unwrap().generation;
        assert_eq!(first, second);
        term.feed(b"y");
        assert!(term.frame().unwrap().generation > first);
    }

    #[test]
    fn the_title_and_queries_become_effects() {
        let mut term = emulator(10, 2);
        let effects = term.feed(b"\x1b]2;my title\x07\x1b[6n");
        assert!(effects.contains(&Effect::Title("my title".to_string())));
        assert!(effects.contains(&Effect::Write(b"\x1b[1;1R".to_vec())));
        assert_eq!(term.title(), "my title");
    }

    #[test]
    fn scrolled_out_lines_go_to_the_scrollback() {
        let mut term = emulator(10, 2);
        term.feed(b"1\r\n2\r\n3\r\n4");
        assert_eq!(term.frame().unwrap().text(), vec!["3", "4"]);
        assert!(term.frame().unwrap().scroll.at_bottom());
        term.scroll(-2);
        let frame = term.frame().unwrap();
        assert_eq!(frame.text(), vec!["1", "2"]);
        assert!(!frame.scroll.at_bottom());
        term.scroll_to_bottom();
        assert_eq!(term.frame().unwrap().text(), vec!["3", "4"]);
    }

    #[test]
    fn resize_changes_the_grid() {
        let mut term = emulator(10, 2);
        term.resize(GridSize {
            cols: 30,
            rows: 5,
            ..GridSize::default()
        })
        .unwrap();
        let frame = term.frame().unwrap();
        assert_eq!((frame.cols, frame.rows, frame.lines.len()), (30, 5, 5));
    }

    fn ctrl() -> Modifiers {
        Modifiers {
            ctrl: true,
            ..Modifiers::NONE
        }
    }

    #[test]
    fn keys_encode_to_what_a_shell_expects() {
        let mut term = emulator(10, 2);
        assert_eq!(
            term.encode_key(&KeyInput::text("a", "a", Modifiers::NONE)),
            b"a"
        );
        assert_eq!(
            term.encode_key(&KeyInput::text("ñ", "ñ", Modifiers::NONE)),
            "ñ".as_bytes()
        );
        assert_eq!(
            term.encode_key(&KeyInput::named("enter", Modifiers::NONE)),
            b"\r"
        );
        assert_eq!(
            term.encode_key(&KeyInput::named("backspace", Modifiers::NONE)),
            b"\x7f"
        );
        assert_eq!(term.encode_key(&KeyInput::text("c", "c", ctrl())), b"\x03");
        assert_eq!(term.encode_key(&KeyInput::named("c", ctrl())), b"\x03");
        assert_eq!(
            term.encode_key(&KeyInput::named("up", Modifiers::NONE)),
            b"\x1b[A"
        );
        assert_eq!(
            term.encode_key(&KeyInput::named("shift", Modifiers::NONE)),
            b""
        );
    }

    #[test]
    fn ctrl_backspace_deletes_a_word_at_the_prompt() {
        let mut term = emulator(10, 2);
        let ctrl_backspace = KeyInput::named("backspace", ctrl());
        assert_eq!(term.encode_key(&ctrl_backspace), b"\x1b\x7f");
        // A full screen program gets the legacy ^H.
        term.feed(b"\x1b[?1049h");
        assert_eq!(term.encode_key(&ctrl_backspace), b"\x08");
        term.feed(b"\x1b[?1049l");
        // A program on the Kitty protocol gets the key with its modifiers.
        term.feed(b"\x1b[>1u");
        assert_eq!(term.encode_key(&ctrl_backspace), b"\x1b[127;5u");
    }

    /// A prompt as the shell integration marks it (OSC 133 A, then B where the command starts),
    /// followed by what the user typed.
    fn at_prompt(term: &mut Emulator, typed: &str) {
        term.feed(b"\x1b]133;A\x07$ \x1b]133;B\x07");
        term.feed(typed.as_bytes());
    }

    #[test]
    fn a_selection_in_the_command_is_erased_from_its_end() {
        let mut term = emulator(40, 3);
        at_prompt(&mut term, "echo hello world");
        // Double click on "hello", which starts at column 7.
        term.select_start(8, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.prompt_edit(), Some(PromptEdit { left: 6, delete: 5 }));
        // Right before the cursor: nothing to move over.
        term.select_start(13, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.prompt_edit(), Some(PromptEdit { left: 0, delete: 5 }));
    }

    #[test]
    fn a_selection_after_the_cursor_is_left_alone() {
        let mut term = emulator(40, 3);
        at_prompt(&mut term, "echo hello world");
        // The shell moved the cursor back to "world": right moves could accept a suggestion.
        term.feed(b"\x1b[5D");
        term.select_start(13, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.prompt_edit(), None);
    }

    #[test]
    fn only_the_command_is_edited() {
        let mut term = emulator(40, 3);
        at_prompt(&mut term, "echo hi");
        // The prompt itself.
        term.select_start(0, 0, true, SelectionUnit::Cell).unwrap();
        term.select_to(3, 0, false).unwrap();
        assert_eq!(term.prompt_edit(), None);
        // The output of the last command, on the line above.
        let mut term = emulator(40, 3);
        term.feed(b"output\r\n");
        at_prompt(&mut term, "echo hi");
        term.select_start(2, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.prompt_edit(), None);
        // Without the shell integration's marks.
        let mut term = emulator(40, 3);
        term.feed(b"$ echo hi");
        term.select_start(3, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.prompt_edit(), None);
        // In a full screen program.
        let mut term = emulator(40, 3);
        at_prompt(&mut term, "echo hi");
        term.feed(b"\x1b[?1049hecho hi");
        term.select_start(1, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.prompt_edit(), None);
    }

    #[test]
    fn a_click_in_the_command_moves_the_cursor() {
        let mut term = emulator(40, 3);
        at_prompt(&mut term, "echo hello world");
        // On the left half of the "h" of "hello" (column 7): before it, 11 characters back.
        assert_eq!(term.prompt_move(7, 0, true), Some(-11));
        // On its right half: after it.
        assert_eq!(term.prompt_move(7, 0, false), Some(-10));
        // On the cursor itself, nothing to do.
        assert_eq!(term.prompt_move(18, 0, true), None);
        // On the prompt or on another row, nothing either.
        assert_eq!(term.prompt_move(0, 0, true), None);
        assert_eq!(term.prompt_move(7, 1, true), None);
        // Back at the start, a click past the end goes to the end.
        term.feed(b"\x1b[11D");
        assert_eq!(term.prompt_move(30, 0, true), Some(11));
        // Without the shell integration's marks, nothing.
        let mut term = emulator(40, 3);
        term.feed(b"$ echo hello world");
        assert_eq!(term.prompt_move(7, 0, true), None);
    }

    #[test]
    fn a_wide_character_counts_once() {
        let mut term = emulator(40, 3);
        at_prompt(&mut term, "echo \u{65e5}\u{672c} x");
        // The two wide characters take columns 7 to 10.
        term.select_start(7, 0, true, SelectionUnit::Cell).unwrap();
        term.select_to(10, 0, false).unwrap();
        assert_eq!(term.prompt_edit(), Some(PromptEdit { left: 2, delete: 2 }));
    }

    #[test]
    fn a_command_the_shell_wrapped_is_one_line() {
        let mut term = emulator(10, 3);
        // "$ " and 12 characters: "echo abcdef" ends on the second row.
        at_prompt(&mut term, "echo abcdef gh");
        term.select_start(8, 0, true, SelectionUnit::Cell).unwrap();
        term.select_to(9, 0, false).unwrap();
        assert_eq!(term.prompt_edit(), Some(PromptEdit { left: 6, delete: 2 }));
    }

    #[test]
    fn the_kitty_protocol_can_ask_for_every_key() {
        let mut term = emulator(10, 2);
        assert!(!term.reports_all_keys());
        // CSI > 8 u: push the "report all keys as escape codes" flag.
        term.feed(b"\x1b[>8u");
        assert!(term.reports_all_keys());
    }

    fn click(action: MouseAction, button: Option<MouseButton>, col: f32, row: f32) -> MouseInput {
        // Aim at the middle of the cell.
        MouseInput {
            action,
            button,
            col: col + 0.5,
            row: row + 0.5,
            mods: Modifiers::NONE,
            any_pressed: false,
        }
    }

    #[test]
    fn mouse_events_go_only_to_programs_that_track_the_mouse() {
        let mut term = emulator(20, 5);
        let press = click(MouseAction::Press, Some(MouseButton::Left), 2.0, 1.0);
        assert_eq!(term.encode_mouse(&press), b"");
        // Normal tracking (1000) in the SGR format (1006), as vim and htop ask.
        term.feed(b"\x1b[?1000h\x1b[?1006h");
        assert_eq!(term.encode_mouse(&press), b"\x1b[<0;3;2M");
        let release = click(MouseAction::Release, Some(MouseButton::Left), 2.0, 1.0);
        assert_eq!(term.encode_mouse(&release), b"\x1b[<0;3;2m");
        let wheel = click(MouseAction::Press, Some(MouseButton::WheelDown), 0.0, 0.0);
        assert_eq!(term.encode_mouse(&wheel), b"\x1b[<65;1;1M");
    }

    #[test]
    fn mouse_reports_name_the_cell_under_the_mouse_far_to_the_right() {
        // CaskaydiaCove at 12 pt is 9.375 px wide, reported as 9 px: a click on the middle of
        // column 100 (937.5 px into the grid) must still report column 100, not 104 (#44).
        let mut term = Emulator::new(
            GridSize {
                cols: 120,
                rows: 30,
                cell_width_px: 9,
                cell_height_px: 20,
            },
            &SCHEME,
            CursorStyleChoice::Block,
            1_000_000,
        )
        .expect("a terminal");
        term.feed(b"\x1b[?1000h\x1b[?1006h");
        let press = click(MouseAction::Press, Some(MouseButton::Left), 100.0, 25.0);
        assert_eq!(term.encode_mouse(&press), b"\x1b[<0;101;26M");
    }

    #[test]
    fn cursor_keys_follow_the_application_mode() {
        let mut term = emulator(10, 2);
        term.feed(b"\x1b[?1h");
        assert_eq!(
            term.encode_key(&KeyInput::named("up", Modifiers::NONE)),
            b"\x1bOA"
        );
    }

    #[test]
    fn a_dragged_selection_is_shown_and_copied() {
        let mut term = emulator(20, 3);
        term.feed(b"hello world\r\nsecond line");
        term.frame().unwrap();
        term.select_start(6, 0, true, SelectionUnit::Cell).unwrap();
        term.select_to(5, 1, false).unwrap();
        let frame = term.frame().unwrap();
        assert_eq!(frame.lines[0].selection, Some((6, 19)));
        assert_eq!(frame.lines[1].selection, Some((0, 5)));
        assert_eq!(frame.lines[2].selection, None);
        assert_eq!(
            term.selection_text().unwrap().as_deref(),
            Some("world\nsecond")
        );
        term.clear_selection().unwrap();
        assert_eq!(term.frame().unwrap().lines[0].selection, None);
        assert_eq!(term.selection_text().unwrap(), None);
    }

    #[test]
    fn a_dragged_cell_is_selected_once_the_drag_passes_its_middle() {
        let at = DragPoint::new;
        // From the left half of `w` (col 6) to the right half of `d` (col 10): "world".
        assert_eq!(
            drag_cells(at(6, 0, true), at(10, 0, false), 20),
            Some(((6, 0), (10, 0)))
        );
        // From the right half of the space before it to the left half of the space after it:
        // the same word, neither space.
        assert_eq!(
            drag_cells(at(5, 0, false), at(11, 0, true), 20),
            Some(((6, 0), (10, 0)))
        );
        // Backwards, from the right half of `d` to the left half of `w`.
        assert_eq!(
            drag_cells(at(10, 0, false), at(6, 0, true), 20),
            Some(((6, 0), (10, 0)))
        );
        // Within one cell: only when the drag crosses its middle.
        assert_eq!(drag_cells(at(3, 0, true), at(3, 0, true), 20), None);
        assert_eq!(
            drag_cells(at(3, 0, true), at(3, 0, false), 20),
            Some(((3, 0), (3, 0)))
        );
        // From the right half of a cell to the left half of the next one: nothing.
        assert_eq!(drag_cells(at(3, 0, false), at(4, 0, true), 20), None);
        // Across lines, wrapping at the last column.
        assert_eq!(
            drag_cells(at(19, 0, false), at(0, 1, false), 20),
            Some(((0, 1), (0, 1)))
        );
        assert_eq!(
            drag_cells(at(2, 1, true), at(0, 0, true), 20),
            Some(((0, 0), (1, 1)))
        );
    }

    #[test]
    fn selected_cells_swap_text_and_background_or_take_the_selection_color() {
        let mut term = emulator(20, 2);
        term.feed(b"ab cd");
        term.frame().unwrap();
        term.select_start(0, 0, true, SelectionUnit::Cell).unwrap();
        term.select_to(2, 0, false).unwrap();
        let line = term.frame().unwrap().lines[0].clone();
        // "ab " inverted: the text in the background color on a foreground span.
        assert_eq!(line.runs[0].text, "ab");
        assert_eq!(line.runs[0].fg, SCHEME.background);
        assert_eq!(
            line.backgrounds,
            vec![BgSpan {
                col: 0,
                cells: 3,
                color: SCHEME.foreground
            }]
        );
        assert_eq!(line.runs[1].fg, SCHEME.foreground);
        // A selection color keeps the text and paints the background.
        let blue = Rgb::hex(0x264f78);
        term.set_colors(&ColorScheme {
            selection: SelectionStyle::Color(blue),
            ..SCHEME
        })
        .unwrap();
        let line = term.frame().unwrap().lines[0].clone();
        assert_eq!(line.runs[0].fg, SCHEME.foreground);
        assert_eq!(line.backgrounds[0].color, blue);
        assert_eq!(line.backgrounds[0].cells, 3);
        // A selection text color replaces the text of the selected cells only.
        let dark = Rgb::hex(0x1e1e2e);
        term.set_colors(&ColorScheme {
            selection: SelectionStyle::Color(blue),
            selection_text: Some(dark),
            ..SCHEME
        })
        .unwrap();
        let line = term.frame().unwrap().lines[0].clone();
        assert_eq!(line.runs[0].fg, dark);
        assert_eq!(line.runs.last().unwrap().fg, SCHEME.foreground);
    }

    #[test]
    fn the_cursor_text_is_the_background_unless_the_scheme_sets_it() {
        let mut term = emulator(10, 2);
        term.feed(b"ab");
        assert_eq!(
            term.frame().unwrap().cursor.unwrap().text,
            SCHEME.background
        );
        let text = Rgb::hex(0x123456);
        term.set_colors(&ColorScheme {
            cursor_text: Some(text),
            ..SCHEME
        })
        .unwrap();
        assert_eq!(term.frame().unwrap().cursor.unwrap().text, text);
    }

    #[test]
    fn a_double_click_selects_a_word_and_a_triple_click_the_line() {
        let mut term = emulator(30, 2);
        term.feed(b"cargo build --release");
        term.frame().unwrap();
        term.select_start(8, 0, true, SelectionUnit::Word).unwrap();
        assert_eq!(term.selection_text().unwrap().as_deref(), Some("build"));
        assert_eq!(term.frame().unwrap().lines[0].selection, Some((6, 10)));
        term.select_start(8, 0, true, SelectionUnit::Line).unwrap();
        assert_eq!(
            term.selection_text().unwrap().as_deref(),
            Some("cargo build --release")
        );
    }

    #[test]
    fn a_paste_is_bracketed_when_the_program_asks() {
        let mut term = emulator(10, 2);
        assert_eq!(term.encode_paste("ls\nfoo"), b"ls\rfoo");
        term.feed(b"\x1b[?2004h");
        assert_eq!(term.encode_paste("ls"), b"\x1b[200~ls\x1b[201~");
    }

    /// Runs the search of `term` until it has seen everything.
    fn find_all(term: &mut Emulator, text: &str) -> FindState {
        term.find(Some(text)).unwrap();
        while term.find_step(std::time::Duration::from_millis(5)).unwrap() {}
        term.find_state().unwrap()
    }

    /// The visible matches as (row, start, end, current).
    fn matches(term: &mut Emulator) -> Vec<(u16, u16, u16, bool)> {
        let frame = term.frame().unwrap();
        frame
            .matches
            .iter()
            .map(|at| (at.row, at.start, at.end, at.current))
            .collect()
    }

    #[test]
    fn find_counts_the_scrollback_and_goes_from_the_newest_match_to_the_oldest() {
        let mut term = emulator(20, 3);
        term.feed(b"an Error here\r\n");
        for line in 0..200 {
            term.feed(format!("line {line}\r\n").as_bytes());
        }
        term.feed(b"error error");
        assert_eq!(find_all(&mut term, "error").total, 3);
        assert_eq!(matches(&mut term), [(2, 0, 4, false), (2, 6, 10, false)]);
        assert!(term.find_select(true).unwrap());
        assert_eq!(term.find_state().unwrap().current, Some(0));
        assert_eq!(matches(&mut term), [(2, 0, 4, false), (2, 6, 10, true)]);
        term.find_select(true).unwrap();
        term.find_select(true).unwrap();
        assert_eq!(term.find_state().unwrap().current, Some(2));
        let shown = matches(&mut term);
        assert_eq!(shown.len(), 1);
        assert_eq!((shown[0].1, shown[0].2, shown[0].3), (3, 7, true));
        assert!(!term.frame().unwrap().scroll.at_bottom());
        // Past the oldest one it wraps around to the newest.
        term.find_select(true).unwrap();
        assert_eq!(term.find_state().unwrap().current, Some(0));
        term.find_select(false).unwrap();
        assert_eq!(term.find_state().unwrap().current, Some(2));
    }

    #[test]
    fn find_marks_both_rows_of_a_match_that_wraps() {
        let mut term = emulator(10, 3);
        term.feed(b"1234567needle");
        assert_eq!(find_all(&mut term, "needle").total, 1);
        assert_eq!(matches(&mut term), [(0, 7, 9, false), (1, 0, 2, false)]);
    }

    #[test]
    fn find_sees_new_output_and_leaves_nothing_when_it_stops() {
        let mut term = emulator(20, 3);
        term.feed(b"one\r\n");
        assert_eq!(find_all(&mut term, "two").total, 0);
        assert!(!term.find_select(true).unwrap());
        term.feed(b"two\r\n");
        term.frame().unwrap();
        while term.find_step(std::time::Duration::from_millis(5)).unwrap() {}
        assert_eq!(term.find_state().unwrap().total, 1);
        assert_eq!(matches(&mut term).len(), 1);
        term.find(None).unwrap();
        assert!(matches(&mut term).is_empty());
        assert_eq!(term.find_state().unwrap(), FindState::default());
    }
}
