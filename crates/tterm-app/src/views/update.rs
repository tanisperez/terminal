//! The in-app updater's glue, as ted's: telaio-app's `Updater`, one for every window, the update
//! button of the bar (design R2) and the restart confirmation, which says how many tabs close.
//! The checks run a few seconds after startup and once a day while tterm stays open.

use std::rc::Rc;

use gpui_kit::assets::IconName;
use gpui_kit::component::menu::PopupMenuItem;
use gpui_kit::component::*;
use gpui_kit::prelude::*;
use gpui_kit::*;
use rust_i18n::t;
use telaio_app::update::Updater;
use telaio_ui::components::{ConfirmDialog, NoticeButton, open_confirm_dialog, rich_menu_width};
use telaio_update::flow::ManualUpdate;

use crate::state::update::SETUP;
use crate::theme::PaletteExt as _;

use super::root::AppView;

/// Width of the button's menu.
const MENU_WIDTH: f32 = 290.0;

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
    /// The pending update as an accent button of the bar (#83, design R2), before the agent
    /// usage button, which pulses three times when it appears: "Update to X" opens a menu with
    /// Restart now and Release notes, and "Version X" opens the download or copies the install
    /// command, for a copy that downloads nothing or a download that failed. `None` without an
    /// update.
    ///
    /// telaio's `title_bar_button` asks before restarting only about unsaved changes, so tterm
    /// builds its own on the same `NoticeButton`, with the tabs a restart closes.
    pub(crate) fn render_update_button(&self, cx: &mut Context<Self>) -> Option<NoticeButton> {
        let updater = updater(cx);
        let read = updater.read(cx);
        let ready = read.ready()?;
        let version = ready.version.as_str();
        let id = format!("update-{version}");
        let notes_url = ready.notes_url.clone();
        if ready.is_manual_download() {
            let script = read.manual_update() == ManualUpdate::InstallScript;
            let tooltip = if script {
                t!("update.bar.script_tooltip")
            } else {
                t!("update.bar.download_tooltip")
            };
            return Some(
                NoticeButton::new(id, t!("update.bar.available", version = version))
                    .icon(IconName::Download)
                    .tooltip(tooltip)
                    .on_click(move |window, cx| {
                        if script {
                            updater
                                .update(cx, |updater, cx| updater.copy_install_command(window, cx));
                        } else {
                            cx.open_url(&notes_url);
                        }
                    }),
            );
        }
        let title = SharedString::from(t!("update.menu.title", version = version));
        let detail = SharedString::from(match self.tab_count() {
            1 => t!("update.menu.detail_one"),
            count => t!("update.menu.detail", count = count),
        });
        let weak = cx.weak_entity();
        Some(
            NoticeButton::new(id, t!("update.bar.ready", version = version))
                .icon(IconName::RefreshCw)
                .menu(move |menu, _, _| {
                    let (weak, notes_url) = (weak.clone(), notes_url.clone());
                    let (title, detail) = (title.clone(), detail.clone());
                    rich_menu_width(menu, MENU_WIDTH)
                        .item(
                            PopupMenuItem::element(move |_, cx| {
                                let palette = cx.palette();
                                v_flex()
                                    .py(px(4.0))
                                    .gap(px(2.0))
                                    .child(
                                        div()
                                            .font_weight(FontWeight::MEDIUM)
                                            .text_color(palette.fg)
                                            .child(title.clone()),
                                    )
                                    .child(
                                        div()
                                            .text_size(px(12.0))
                                            .text_color(palette.fg_muted)
                                            .child(detail.clone()),
                                    )
                            })
                            .disabled(true),
                        )
                        .separator()
                        .item(PopupMenuItem::new(t!("update.menu.restart")).on_click(
                            move |_, window, cx| {
                                let _ = weak
                                    .update(cx, |view, cx| view.request_update_restart(window, cx));
                            },
                        ))
                        .item(
                            PopupMenuItem::new(t!("update.menu.notes"))
                                .on_click(move |_, _, cx| cx.open_url(&notes_url)),
                        )
                }),
        )
    }

    /// "Restart now" in the button's menu: always confirms first, since restarting closes every tab and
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
