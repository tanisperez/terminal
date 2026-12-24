//! Plain data behind the command palette (#87, design O1): the actions it lists and the order of
//! its groups, unit tested without a window. `views/root/command_palette.rs` renders it; the
//! matching is telaio's `command_palette::fuzzy`.

use rust_i18n::t;

/// An app action of the palette.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActionId {
    NewTab,
    NewWindow,
    CloseTab,
    Find,
    SplitRight,
    SplitDown,
    MoveTabToNewWindow,
    ZoomIn,
    ZoomOut,
    ZoomReset,
    Usage,
    Settings,
    Shortcuts,
    WhatsNew,
    CheckForUpdates,
}

impl ActionId {
    /// Every action, in the order of the empty palette, which also decides ties: Settings before
    /// "Text size from Settings".
    const ALL: [ActionId; 15] = [
        ActionId::NewTab,
        ActionId::NewWindow,
        ActionId::CloseTab,
        ActionId::Find,
        ActionId::SplitRight,
        ActionId::SplitDown,
        ActionId::MoveTabToNewWindow,
        ActionId::Usage,
        ActionId::Settings,
        ActionId::Shortcuts,
        ActionId::ZoomIn,
        ActionId::ZoomOut,
        ActionId::ZoomReset,
        ActionId::WhatsNew,
        ActionId::CheckForUpdates,
    ];

    /// The actions of a window with `tabs` tabs, in a copy with the updater or not (`updates`).
    /// A single tab is already in its own window.
    pub fn available(tabs: usize, updates: bool) -> Vec<ActionId> {
        Self::ALL
            .into_iter()
            .filter(|action| match action {
                ActionId::MoveTabToNewWindow => tabs > 1,
                ActionId::CheckForUpdates => updates,
                _ => true,
            })
            .collect()
    }

    /// The text of the row, the one of the cheat sheet or the menu that has the action too.
    pub fn label(self) -> String {
        match self {
            ActionId::NewTab => t!("shortcuts.action.new_tab"),
            ActionId::NewWindow => t!("shortcuts.action.new_window"),
            ActionId::CloseTab => t!("shortcuts.action.close"),
            ActionId::Find => t!("shortcuts.action.find"),
            ActionId::SplitRight => t!("shortcuts.action.split_right"),
            ActionId::SplitDown => t!("shortcuts.action.split_down"),
            ActionId::MoveTabToNewWindow => t!("palette.move_tab"),
            ActionId::ZoomIn => t!("shortcuts.action.zoom_in"),
            ActionId::ZoomOut => t!("shortcuts.action.zoom_out"),
            ActionId::ZoomReset => t!("shortcuts.action.zoom_reset"),
            ActionId::Usage => t!("shortcuts.action.usage"),
            ActionId::Settings => t!("shortcuts.action.settings"),
            ActionId::Shortcuts => t!("shortcuts.open"),
            ActionId::WhatsNew => t!("palette.whats_new"),
            ActionId::CheckForUpdates => t!("update.setting.check_for_updates"),
        }
        .into_owned()
    }
}

/// The text of a tab: the name it shows in the bar, then the title its program set (a profile's
/// name hides it) and its folder, unless they are already there.
pub fn tab_text(name: String, title: &str, folder: Option<&str>) -> String {
    let mut text = name;
    for part in [Some(title), folder].into_iter().flatten() {
        if !part.is_empty() && !text.contains(part) {
            text.push_str("  ");
            text.push_str(part);
        }
    }
    text
}

/// The order of the groups, given the best score of each (`None` without a match): the group with
/// the best match first, so Enter runs it. Ties, and an empty query, keep their order.
pub fn group_order(best: [Option<i32>; 3]) -> [usize; 3] {
    let mut order = [0, 1, 2];
    order.sort_by_key(|&group| std::cmp::Reverse(best[group]));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn some_actions_depend_on_the_window() {
        let alone = ActionId::available(1, false);
        assert!(!alone.contains(&ActionId::MoveTabToNewWindow));
        assert!(!alone.contains(&ActionId::CheckForUpdates));
        assert_eq!(ActionId::available(2, true), ActionId::ALL);
    }

    #[test]
    fn settings_goes_before_the_text_size_of_settings() {
        use telaio_ui::components::command_palette::fuzzy;
        let labels: Vec<String> = ActionId::ALL.map(ActionId::label).to_vec();
        let best = fuzzy::rank_labels("setting", &labels)[0].index;
        assert_eq!(ActionId::ALL[best], ActionId::Settings);
    }

    #[test]
    fn every_action_has_a_text() {
        for action in ActionId::ALL {
            let label = action.label();
            assert!(!label.is_empty() && !label.contains("action."), "{label}");
            assert!(!label.starts_with("palette."), "{label}");
        }
    }

    #[test]
    fn a_tab_says_its_name_its_title_and_its_folder_once() {
        let text = |name: &str, title, folder| tab_text(name.to_string(), title, folder);
        assert_eq!(
            text("claude", "Fix it", Some("~/dev")),
            "claude  Fix it  ~/dev"
        );
        assert_eq!(
            text("me@pc:~/dev", "me@pc:~/dev", Some("~/dev")),
            "me@pc:~/dev"
        );
        assert_eq!(text("Ubuntu", "Ubuntu", None), "Ubuntu");
    }

    #[test]
    fn the_group_with_the_best_match_goes_first() {
        assert_eq!(group_order([Some(0), Some(0), Some(0)]), [0, 1, 2]);
        assert_eq!(group_order([Some(5), Some(9), None]), [1, 0, 2]);
        assert_eq!(group_order([None, None, Some(1)]), [2, 0, 1]);
    }
}
