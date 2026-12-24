//! The find bar of a terminal (#93, designs B1 and B2): a floating field over the top right corner
//! that searches the screen and its scrollback, from the newest match up. The search is
//! libghostty-vt's (`Emulator::find`), run in short steps on the window's thread, where the
//! emulator lives; nothing runs once it has caught up, nor while the bar is closed.

use std::time::Duration;

use gpui_kit::assets::IconName;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::{ActiveTheme as _, Icon, Sizable as _, h_flex};
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_ui::components::{
    CloseButton, IconButton, edit_menu_area, input_halo, input_line_height, no_input_menu,
};
use tterm_term::FindState;

use super::TerminalView;
use crate::actions::{CloseFind, FIND_CONTEXT};
use crate::theme::PaletteExt as _;
use crate::theme::metrics::{
    FIND_BAR_BUTTON_SIZE, FIND_BAR_FIELD_HEIGHT, FIND_BAR_PADDING, FIND_BAR_RIGHT, FIND_BAR_TOP,
    FIND_BAR_WIDTH, RADIUS_SM,
};

/// How long one step of the search holds the window's thread.
const STEP: Duration = Duration::from_millis(4);
/// The pause between two steps, for the window to paint and read keys.
const PAUSE: Duration = Duration::from_millis(1);
/// The first rows of the grid, which the bar covers: the current match is kept below them.
const COVERED_ROWS: u16 = 3;

/// The find bar of one terminal.
pub(super) struct FindBar {
    input: Entity<InputState>,
    open: bool,
    state: FindState,
    /// Whether the search still has to go to its first match: the text has just changed.
    jump: bool,
    /// Whether the steps are running.
    searching: bool,
    _search: Task<()>,
    _events: Subscription,
}

impl TerminalView {
    /// Opens the find bar, or goes back to its field: with the selected text, when it is on one
    /// line, or else the last text searched.
    pub fn open_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let selected = self
            .emulator
            .selection_text()
            .ok()
            .flatten()
            .filter(|text| !text.contains('\n'));
        if self.find.is_none() {
            let input =
                cx.new(|cx| InputState::new(window, cx).placeholder(t!("find.placeholder")));
            let events =
                cx.subscribe_in(
                    &input,
                    window,
                    |view, _, event: &InputEvent, _, cx| match event {
                        InputEvent::Change => view.search(cx),
                        InputEvent::PressEnter { shift, .. } => view.find_step(!shift, cx),
                        _ => {}
                    },
                );
            self.find = Some(FindBar {
                input,
                open: false,
                state: FindState::default(),
                jump: false,
                searching: false,
                _search: Task::ready(()),
                _events: events,
            });
        }
        let Some(bar) = self.find.as_mut() else {
            return;
        };
        let changed = !bar.open || selected.is_some();
        bar.open = true;
        bar.input.clone().update(cx, |input, cx| {
            if let Some(text) = selected {
                input.set_value(text, window, cx);
            }
            input.focus(window, cx);
            input.select_all(window, cx);
        });
        if changed {
            self.search(cx);
        }
        cx.notify();
    }

    fn close_find(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(bar) = self.find.as_mut() {
            bar.open = false;
            bar.searching = false;
            bar._search = Task::ready(());
        }
        self.find_text(None);
        self.focus.focus(window, cx);
        cx.notify();
    }

    /// Forgets the find bar, for a terminal that moves to another window.
    pub(super) fn drop_find(&mut self) {
        if self.find.take().is_some() {
            self.find_text(None);
        }
    }

    fn find_text(&mut self, text: Option<&str>) {
        if let Err(error) = self.emulator.find(text) {
            log::warn!("search not started: {error}");
        }
        self.refresh_frame();
    }

    /// Searches the text of the field from the start.
    fn search(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self.find.as_mut().filter(|bar| bar.open) else {
            return;
        };
        bar.jump = true;
        bar.state = FindState::default();
        let text = bar.input.read(cx).value().to_string();
        self.find_text(Some(&text));
        self.continue_find(cx);
        cx.notify();
    }

    /// Runs the search until it has caught up with the terminal, after a new text or new output.
    pub(super) fn continue_find(&mut self, cx: &mut Context<Self>) {
        let Some(bar) = self
            .find
            .as_mut()
            .filter(|bar| bar.open && !bar.searching && !bar.input.read(cx).value().is_empty())
        else {
            return;
        };
        bar.searching = true;
        bar._search = cx.spawn(async move |view, cx| {
            while view
                .update(cx, |view, cx| view.search_more(cx))
                .unwrap_or(false)
            {
                cx.background_executor().timer(PAUSE).await;
            }
        });
    }

    /// One step of the search. Returns whether there is more to do.
    fn search_more(&mut self, cx: &mut Context<Self>) -> bool {
        let more = self.emulator.find_step(STEP).unwrap_or_else(|error| {
            log::warn!("search stopped: {error}");
            false
        });
        let found = self
            .emulator
            .find_state()
            .is_ok_and(|state| state.total > 0);
        let jump = self
            .find
            .as_mut()
            .is_some_and(|bar| found && std::mem::take(&mut bar.jump));
        if jump {
            self.select_match(true);
        }
        self.refresh_frame();
        let state = self.emulator.find_state().unwrap_or_default();
        if let Some(bar) = self.find.as_mut() {
            bar.searching = more;
            if bar.state != state || !more {
                bar.state = state;
                cx.notify();
            }
        }
        more
    }

    /// Goes to the next match: `older` is up, as a search from the prompt wants.
    fn find_step(&mut self, older: bool, cx: &mut Context<Self>) {
        self.select_match(older);
        let state = self.emulator.find_state().unwrap_or_default();
        if let Some(bar) = self.find.as_mut() {
            bar.state = state;
        }
        self.continue_find(cx);
        cx.notify();
    }

    /// Selects the next match and brings it out from under the bar.
    fn select_match(&mut self, older: bool) {
        if let Err(error) = self.emulator.find_select(older) {
            log::warn!("match not selected: {error}");
        }
        self.refresh_frame();
        let row = self
            .frame
            .matches
            .iter()
            .find(|found| found.current)
            .map(|found| found.row);
        if let Some(row) = row.filter(|row| *row < COVERED_ROWS)
            && self.frame.scroll.offset > 0
        {
            self.emulator
                .scroll(-(COVERED_ROWS - row).cast_signed() as isize);
            self.refresh_frame();
        }
    }

    pub(super) fn render_find_bar(
        &self,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> Option<impl IntoElement + use<>> {
        let bar = self.find.as_ref().filter(|bar| bar.open)?;
        let palette = cx.palette();
        let input = bar.input.read(cx);
        let focused = input.focus_handle(cx).is_focused(window);
        let empty = input.value().is_empty();
        let nothing = bar.state.total == 0;
        let no_results = nothing && !empty && !bar.searching;
        let count = count_label(bar.state, no_results);
        let field = h_flex()
            .flex_1()
            .min_w_0()
            .h(px(FIND_BAR_FIELD_HEIGHT))
            .items_center()
            .gap(px(8.0))
            .px(px(8.0))
            .rounded(px(RADIUS_SM))
            .bg(palette.raised)
            .border_1()
            .map(|field| {
                if no_results {
                    field
                        .border_color(palette.danger)
                        .shadow(input_halo(palette.error_halo))
                } else if focused {
                    field
                        .border_color(palette.accent)
                        .shadow(input_halo(palette.focus_halo))
                } else {
                    field.border_color(palette.border_strong)
                }
            })
            .child(
                Icon::new(IconName::Search)
                    .with_size(px(13.0))
                    .flex_none()
                    .text_color(palette.fg_subtle),
            )
            .child(
                edit_menu_area(&bar.input).flex_1().min_w_0().child(
                    Input::new(&bar.input)
                        .appearance(false)
                        .context_menu(no_input_menu())
                        .px_0()
                        .py_0()
                        .font_family(cx.theme().font_family.clone())
                        .text_size(px(12.5))
                        .line_height(px(input_line_height(20.0, window.scale_factor()))),
                ),
            )
            .children(count.map(|count| {
                div()
                    .flex_none()
                    .whitespace_nowrap()
                    .text_size(px(12.0))
                    .text_color(if no_results {
                        palette.danger
                    } else {
                        palette.fg_muted
                    })
                    .child(count)
            }));
        let button = |id: &'static str, icon, tooltip, older| {
            IconButton::new(id, icon)
                .box_size(FIND_BAR_BUTTON_SIZE)
                .disabled(nothing)
                .tooltip(tooltip)
                .on_click(cx.listener(move |view, _, _, cx| view.find_step(older, cx)))
        };
        let controls = h_flex()
            .id("find-bar")
            .key_context(FIND_CONTEXT)
            // The mouse over the bar is not the terminal's, and a click keeps the focus.
            .occlude()
            .on_mouse_down(MouseButton::Left, |_, window, _| window.prevent_default())
            .on_action(cx.listener(|view, _: &CloseFind, window, cx| view.close_find(window, cx)))
            .cursor_default()
            .w(px(FIND_BAR_WIDTH))
            .min_w_0()
            .items_center()
            .gap(px(4.0))
            .p(px(FIND_BAR_PADDING))
            .rounded(px(10.0))
            .bg(palette.overlay)
            .border_1()
            .border_color(palette.border_strong)
            .shadow(palette.shadow.clone())
            .text_color(palette.fg)
            .text_size(px(12.5))
            .child(field)
            .child(button(
                "find-older",
                IconName::ArrowUp,
                t!("find.older"),
                true,
            ))
            .child(button(
                "find-newer",
                IconName::ArrowDown,
                t!("find.newer"),
                false,
            ))
            .child(
                CloseButton::new("find-close")
                    .tooltip(t!("find.close"))
                    .on_click(cx.listener(|view, _, window, cx| view.close_find(window, cx))),
            );
        Some(
            h_flex()
                .absolute()
                .top(px(FIND_BAR_TOP))
                .left(px(FIND_BAR_TOP))
                .right(px(FIND_BAR_RIGHT))
                .justify_end()
                .child(controls),
        )
    }
}

/// What the field says about the search: "2 of 5", only the count when the current match is gone
/// (the program cleared it), "No results", or nothing yet.
fn count_label(state: FindState, no_results: bool) -> Option<String> {
    if no_results {
        return Some(t!("find.no_results").into_owned());
    }
    match (state.total, state.current) {
        (0, _) => None,
        (total, Some(current)) => {
            Some(t!("find.count", current = current + 1, total = total).into_owned())
        }
        (total, None) => Some(total.to_string()),
    }
}

#[cfg(test)]
mod tests {
    // Not `super::*`: it brings gpui's own `test` attribute.
    use super::{FindState, count_label};

    #[test]
    fn the_count_starts_at_one_and_says_when_there_is_nothing() {
        let state = |total, current| FindState { total, current };
        assert_eq!(
            count_label(state(5, Some(1)), false).as_deref(),
            Some("2 of 5")
        );
        assert_eq!(count_label(state(5, None), false).as_deref(), Some("5"));
        assert_eq!(
            count_label(state(0, None), true).as_deref(),
            Some("No results")
        );
        assert_eq!(count_label(state(0, None), false), None);
    }
}
