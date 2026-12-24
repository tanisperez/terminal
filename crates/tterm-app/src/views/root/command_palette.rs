//! The command palette (#87, design O1): telaio's `CommandPalette` over the other open tabs, the
//! profiles and the app's actions, each with its shortcut. Everything is listed once, when it
//! opens; typing only ranks the labels.

use std::rc::Rc;

use gpui_kit::component::command::{CommandGroup, CommandItem};
use gpui_kit::component::kbd::Kbd;
use telaio_ui::components::command_palette::fuzzy;
use telaio_ui::components::{
    CommandPalette, PaletteHandles, highlighted, icon_leading, palette_list, palette_row,
};

use crate::actions::OpenCommandPalette;
use crate::state::command_palette::{ActionId, group_order, tab_text};
use crate::state::shortcuts;

use super::*;

/// What a row runs.
#[derive(Clone)]
enum Target {
    /// Shows the tab with this terminal.
    Tab(WeakEntity<TerminalView>),
    /// Opens a tab with the profile.
    Profile(Profile),
    Action(ActionId),
}

/// A row, as listed when the palette opens.
struct Row {
    target: Target,
    label: String,
    icon: IconName,
    shortcut: Option<SharedString>,
}

/// The rows of a group and their labels, apart for the ranking.
struct Group {
    title: SharedString,
    rows: Vec<Row>,
    labels: Vec<String>,
}

impl Group {
    fn new(title: impl Into<SharedString>, rows: Vec<Row>) -> Self {
        let labels = rows.iter().map(|row| row.label.clone()).collect();
        Self {
            title: title.into(),
            rows,
            labels,
        }
    }
}

impl AppView {
    /// Opens the palette (`Ctrl+Shift+P`). A no-op while another dialog, the usage screen or the
    /// profile picker shows.
    pub(super) fn open_command_palette(
        &mut self,
        _: &OpenCommandPalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.usage.is_some() || self.picker.is_some() {
            return;
        }
        let groups = Rc::new(self.palette_groups(window, cx));
        let weak = cx.weak_entity();
        CommandPalette::new(t!("palette.hint")).open(window, cx, move |handles, _, cx| {
            render(&groups, &weak, handles, cx)
        });
    }

    /// The groups of the palette, in the order of an empty query: tabs, profiles, actions.
    fn palette_groups(&self, window: &Window, cx: &App) -> [Group; 3] {
        let active = self.tabs.active_index();
        let tabs = self
            .tabs
            .iter()
            .enumerate()
            .filter(|(index, _)| *index != active)
            .map(|(_, tab)| {
                let terminal = tab.focused.read(cx);
                let info = terminal.hover_info();
                let label = tab_text(terminal.label(), &info.title, info.folder.as_deref());
                Row {
                    target: Target::Tab(tab.focused.downgrade()),
                    label,
                    icon: IconName::Terminal,
                    shortcut: None,
                }
            })
            .collect();
        let profiles = self
            .profiles
            .list
            .iter()
            .map(|profile| Row {
                target: Target::Profile(profile.clone()),
                label: profile.name.clone(),
                icon: IconName::SquareTerminal,
                shortcut: profile
                    .shortcut
                    .and_then(|number| shortcut_of(&OpenProfile(number), window)),
            })
            .collect();
        let updates = crate::views::update::updater(cx).read(cx).enabled();
        let actions = ActionId::available(self.tab_count(), updates)
            .into_iter()
            .map(|action| Row {
                target: Target::Action(action),
                label: action.label(),
                icon: icon(action),
                shortcut: action_shortcut(action, window),
            })
            .collect();
        [
            Group::new(t!("palette.tabs"), tabs),
            Group::new(t!("palette.profiles"), profiles),
            Group::new(t!("palette.actions"), actions),
        ]
    }

    /// Runs the row picked, once the palette is gone and the terminal has the focus again.
    fn run_palette(&mut self, target: Target, window: &mut Window, cx: &mut Context<Self>) {
        let action = match target {
            Target::Tab(terminal) => {
                // The tab may have closed or moved while the palette was open.
                if let Some(index) = terminal
                    .upgrade()
                    .and_then(|terminal| self.tab_of(&terminal))
                {
                    self.activate(index, window, cx);
                }
                return;
            }
            Target::Profile(profile) => {
                self.open_tab(Some(&profile), None, window, cx);
                return;
            }
            Target::Action(action) => action,
        };
        match action {
            ActionId::NewTab => self.new_tab(&NewTab, window, cx),
            ActionId::NewWindow => self.new_window(&NewWindow, window, cx),
            ActionId::CloseTab => self.close_tab(&CloseTab, window, cx),
            ActionId::Find => self.find(&Find, window, cx),
            ActionId::SplitRight => self.split_active(PaneSplit::Right, window, cx),
            ActionId::SplitDown => self.split_active(PaneSplit::Down, window, cx),
            ActionId::MoveTabToNewWindow => {
                self.move_tab_to_new_window(self.tabs.active_index(), None, window, cx)
            }
            ActionId::ZoomIn => self.zoom_in(&ZoomIn, window, cx),
            ActionId::ZoomOut => self.zoom_out(&ZoomOut, window, cx),
            ActionId::ZoomReset => self.zoom_reset(&ZoomReset, window, cx),
            ActionId::Usage => self.open_usage(&OpenUsage, window, cx),
            ActionId::Settings => self.open_settings(&OpenSettings, window, cx),
            ActionId::Shortcuts => self.open_shortcuts(&OpenShortcuts, window, cx),
            ActionId::WhatsNew => crate::views::whats_new::open(window, cx),
            ActionId::CheckForUpdates => crate::views::update::updater(cx)
                .update(cx, |updater, cx| updater.check_manually(window, cx)),
        }
    }

    /// Splits the pane with the focus of the active tab.
    fn split_active(&mut self, split: PaneSplit, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(terminal) = self.tabs.active().map(|tab| tab.focused.clone()) {
            self.split_pane(&terminal, split, window, cx);
        }
    }
}

/// The search row and the groups, ranked against the query.
fn render(
    groups: &Rc<[Group; 3]>,
    weak: &WeakEntity<AppView>,
    handles: &PaletteHandles,
    cx: &mut App,
) -> AnyElement {
    let query = handles.query(cx);
    let ranked = [0, 1, 2].map(|group: usize| fuzzy::rank_labels(&query, &groups[group].labels));
    let order = group_order([0, 1, 2].map(|group: usize| ranked[group].first().map(|m| m.score)));
    let mut command = palette_list(handles, cx);
    // The targets of each section shown, to read `on_confirm`'s index path.
    let mut shown: Vec<Vec<Target>> = Vec::new();
    for group in order {
        if ranked[group].is_empty() {
            continue;
        }
        let mut section = CommandGroup::new().label(groups[group].title.clone());
        for found in &ranked[group] {
            let (rows, index) = (groups.clone(), found.index);
            let positions = found.positions.clone();
            section = section.item(CommandItem::new().child(move |_, cx| {
                let row = &rows[group].rows[index];
                palette_row(
                    icon_leading(row.icon, cx),
                    highlighted(&row.label, &positions, cx),
                    row.shortcut.clone(),
                    cx,
                )
            }));
        }
        shown.push(
            ranked[group]
                .iter()
                .map(|found| groups[group].rows[found.index].target.clone())
                .collect(),
        );
        command = command.group(section);
    }
    let weak = weak.clone();
    command
        .on_confirm(move |path, window, cx| {
            let Some(target) = shown
                .get(path.section)
                .and_then(|section| section.get(path.row))
                .cloned()
            else {
                return;
            };
            window.close_dialog(cx);
            let weak = weak.clone();
            // On the next turn, once the dialog is gone: Settings opens another one.
            window.defer(cx, move |window, cx| {
                let _ = weak.update(cx, |view, cx| view.run_palette(target, window, cx));
            });
        })
        .into_any_element()
}

fn icon(action: ActionId) -> IconName {
    match action {
        ActionId::NewTab => IconName::Plus,
        ActionId::NewWindow | ActionId::MoveTabToNewWindow => IconName::AppWindow,
        ActionId::CloseTab => IconName::X,
        ActionId::Find => IconName::Search,
        ActionId::SplitRight => IconName::Columns2,
        ActionId::SplitDown => IconName::Rows2,
        ActionId::ZoomIn => IconName::ZoomIn,
        ActionId::ZoomOut => IconName::ZoomOut,
        ActionId::ZoomReset => IconName::Search,
        ActionId::Usage => IconName::ChartNoAxesColumn,
        ActionId::Settings => IconName::Settings,
        ActionId::Shortcuts => IconName::Keyboard,
        ActionId::WhatsNew => IconName::FileText,
        ActionId::CheckForUpdates => IconName::RefreshCw,
    }
}

/// The keys of an action, read from the key bindings so they never drift from them. The panes'
/// keys are not bindings (`state/panes.rs`): they come from the cheat sheet's.
fn action_shortcut(action: ActionId, window: &Window) -> Option<SharedString> {
    match action {
        ActionId::NewTab => shortcut_of(&NewTab, window),
        ActionId::NewWindow => shortcut_of(&NewWindow, window),
        ActionId::CloseTab => shortcut_of(&CloseTab, window),
        ActionId::Find => shortcut_of(&Find, window),
        ActionId::SplitRight => Some(without_ligatures(&shortcuts::split_keys("+"))),
        ActionId::SplitDown => Some(without_ligatures(&shortcuts::split_keys("-"))),
        ActionId::ZoomIn => shortcut_of(&ZoomIn, window),
        ActionId::ZoomOut => shortcut_of(&ZoomOut, window),
        ActionId::ZoomReset => shortcut_of(&ZoomReset, window),
        ActionId::Usage => shortcut_of(&OpenUsage, window),
        ActionId::Settings => shortcut_of(&OpenSettings, window),
        ActionId::Shortcuts => shortcut_of(&OpenShortcuts, window),
        ActionId::MoveTabToNewWindow | ActionId::WhatsNew | ActionId::CheckForUpdates => None,
    }
}

fn shortcut_of(action: &dyn Action, window: &Window) -> Option<SharedString> {
    let context = KeyContext::parse(CONTEXT).ok()?;
    let binding = window.highest_precedence_binding_for_action_in_context(action, context)?;
    let keystroke = binding.keystrokes().first()?;
    Some(without_ligatures(&Kbd::format(keystroke.as_keystroke())))
}

/// `keys` with a zero width space before the last character: the terminal font, which the row uses,
/// draws `++` and `+-` as one sign.
fn without_ligatures(keys: &str) -> SharedString {
    let mut keys = keys.to_string();
    if let Some((last, _)) = keys.char_indices().next_back() {
        keys.insert(last, '\u{200B}');
    }
    keys.into()
}
