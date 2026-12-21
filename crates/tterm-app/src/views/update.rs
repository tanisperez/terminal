//! The in-app updater's glue, as ted's: telaio-app's `Updater`, one for every window, the update
//! button of the bar (design R) and the restart confirmation, which says how many tabs close.
//! The checks run a few seconds after startup and once a day while tterm stays open.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_app::update::Updater;
use telaio_ui::components::{ConfirmDialog, open_confirm_dialog};
use telaio_update::flow::ManualUpdate;

use crate::state::update::SETUP;
use crate::theme::Palette;
use crate::theme::metrics::{BAR_BUTTON_SIZE, RADIUS_SM};

use super::root::AppView;

/// The updater every window shares, so several windows never check or download twice.
struct SharedUpdater(Entity<Updater>);

impl Global for SharedUpdater {}

/// Creates the updater and starts its automatic checks when `check` (the `check_updates`
/// setting) is on. Call once, before opening any window.
pub fn install(check: bool, cx: &mut App) {
    let updater = cx.new(|cx| Updater::new(&SETUP, check, cx));
    cx.set_global(SharedUpdater(updater));
}

/// The updater every window shares.
pub fn updater(cx: &App) -> Entity<Updater> {
    cx.global::<SharedUpdater>().0.clone()
}

impl AppView {
    /// The update button of the bar (design R), before the agent usage button: "ready,
    /// restart" for a downloaded update, "available" for a copy that downloads nothing or a
    /// download that failed. `None` without an update. Built from the stored update, no work
    /// beyond a few small clones.
    pub(crate) fn render_update_button(
        &self,
        palette: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let updater = updater(cx);
        let read = updater.read(cx);
        let ready = read.ready()?;
        let version = ready.version.as_str();
        let manual = ready.is_manual_download().then(|| read.manual_update());
        let (label, tooltip) = match manual {
            None => (
                t!("update.bar.ready", version = version),
                t!("update.bar.ready_tooltip"),
            ),
            Some(ManualUpdate::InstallScript) => (
                t!("update.bar.available", version = version),
                t!("update.bar.script_tooltip"),
            ),
            Some(_) => (
                t!("update.bar.available", version = version),
                t!("update.bar.download_tooltip"),
            ),
        };
        let notes_url = ready.notes_url.clone();
        let (subtle, text, fg) = (palette.accent_subtle, palette.accent_text, palette.fg);
        let tooltip = SharedString::from(tooltip.into_owned());
        Some(
            h_flex()
                .id("update")
                .flex_none()
                .h(px(BAR_BUTTON_SIZE))
                .pl(px(8.0))
                .pr(px(10.0))
                .gap(px(6.0))
                .items_center()
                .rounded(px(RADIUS_SM))
                .bg(subtle)
                .text_color(text)
                .text_size(px(12.0))
                .font_weight(FontWeight::MEDIUM)
                .cursor_pointer()
                .hover(move |style| style.text_color(fg))
                .child(Icon::new(IconName::RefreshCw).with_size(px(14.0)))
                .child(label.into_owned())
                .tooltip(move |window, cx| Tooltip::new(tooltip.clone()).build(window, cx))
                .on_click(cx.listener(move |view, _, window, cx| match manual {
                    None => view.request_update_restart(window, cx),
                    Some(ManualUpdate::InstallScript) => updater.update(cx, |updater, cx| {
                        updater.copy_install_command(window, cx);
                    }),
                    Some(_) => cx.open_url(&notes_url),
                }))
                .into_any_element(),
        )
    }

    /// The bar's "restart" click: always confirms first, since restarting closes every tab and
    /// the programs running in them, then installs. Nothing installs without this click.
    fn request_update_restart(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let updater = updater(cx);
        let Some(version) = updater.read(cx).ready().map(|ready| ready.version.clone()) else {
            return;
        };
        open_confirm_dialog(
            window,
            cx,
            ConfirmDialog {
                title: t!("update.confirm.title", version = version.as_str()).into(),
                text: match self.tab_count() {
                    1 => t!("update.confirm.text_one"),
                    count => t!("update.confirm.text", count = count),
                }
                .into(),
                confirm_label: t!("update.confirm.restart").into(),
                destructive: false,
                icon: None,
                show_cancel: true,
                on_confirm: Rc::new(move |window, cx| {
                    // Confirmed here, with the tabs that close: telaio's own question is about
                    // unsaved changes, which a terminal does not have.
                    updater.update(cx, |updater, cx| updater.request_restart(false, window, cx));
                }),
            },
        );
    }
}
