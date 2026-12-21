//! The list of tabs and which one is active, as plain data: what opening, closing, moving
//! between and naming tabs does, tested without a window. Each tab holds a `T`, the view of its
//! terminal in the app.

/// The tabs of the window, in order, and the active one.
#[derive(Debug, Clone)]
pub struct Tabs<T> {
    tabs: Vec<T>,
    active: usize,
}

impl<T> Default for Tabs<T> {
    fn default() -> Self {
        Self {
            tabs: Vec::new(),
            active: 0,
        }
    }
}

impl<T> Tabs<T> {
    /// Whether there is no tab (the window closes then).
    pub fn is_empty(&self) -> bool {
        self.tabs.is_empty()
    }

    /// Whether a tab can be closed from the bar: only with two tabs or more. The bar always
    /// shows, and a single tab has no close button: closing it is closing the window (A4).
    pub fn closable(&self) -> bool {
        self.tabs.len() > 1
    }

    /// The index of the active tab.
    pub fn active_index(&self) -> usize {
        self.active
    }

    /// The active tab.
    pub fn active(&self) -> Option<&T> {
        self.tabs.get(self.active)
    }

    /// The tab at `index`, to change it (its panes, #33).
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        self.tabs.get_mut(index)
    }

    /// Every tab, in order.
    pub fn iter(&self) -> impl Iterator<Item = &T> {
        self.tabs.iter()
    }

    /// Adds a tab after the active one and activates it.
    pub fn open(&mut self, tab: T) {
        let at = if self.tabs.is_empty() {
            0
        } else {
            self.active + 1
        };
        self.tabs.insert(at, tab);
        self.active = at;
    }

    /// Adds a tab at the end and activates it: a pane that leaves its tab (#57, design J5).
    pub fn open_last(&mut self, tab: T) {
        self.tabs.push(tab);
        self.active = self.tabs.len() - 1;
    }

    /// Adds a tab at `slot`, 0 before the first and the number of tabs after the last, and
    /// activates it: a tab dropped on the bar of another window (#66, design J6).
    pub fn insert(&mut self, slot: usize, tab: T) {
        let at = slot.min(self.tabs.len());
        self.tabs.insert(at, tab);
        self.active = at;
    }

    /// Removes the tab at `index` and returns it. The active tab stays the same one when another
    /// tab closes; when the active one closes, the one that took its place (or the previous, at
    /// the end) becomes active.
    pub fn close(&mut self, index: usize) -> Option<T> {
        if index >= self.tabs.len() {
            return None;
        }
        let tab = self.tabs.remove(index);
        if index < self.active || (index == self.active && self.active >= self.tabs.len()) {
            self.active = self.active.saturating_sub(1);
        }
        Some(tab)
    }

    /// Activates the tab at `index`, if there is one.
    pub fn activate(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.active = index;
            true
        } else {
            false
        }
    }

    /// Activates the next tab, wrapping around.
    pub fn next(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + 1) % self.tabs.len();
        }
    }

    /// Activates the previous tab, wrapping around.
    pub fn previous(&mut self) {
        if !self.tabs.is_empty() {
            self.active = (self.active + self.tabs.len() - 1) % self.tabs.len();
        }
    }

    /// Moves the tab at `from` to the place of the tab at `to` (past the end: to the end), as
    /// dragging it onto that tab does. The active tab stays the same one.
    pub fn move_tab(&mut self, from: usize, to: usize) {
        if from >= self.tabs.len() {
            return;
        }
        let to = to.min(self.tabs.len() - 1);
        if from == to {
            return;
        }
        let active = self.active;
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.active = if active == from {
            to
        } else if from < active && active <= to {
            active - 1
        } else if to <= active && active < from {
            active + 1
        } else {
            active
        };
    }

    /// The indices of the tabs a Close item of the tab menu closes, in order (telaio's
    /// [`telaio_ui::components::close_targets`], with no unsaved tabs).
    pub fn close_targets(
        &self,
        index: usize,
        scope: telaio_ui::components::CloseScope,
    ) -> Vec<usize> {
        telaio_ui::components::close_targets(&vec![false; self.tabs.len()], index, scope)
    }

    /// The index of the first tab that matches.
    pub fn position(&self, matches: impl Fn(&T) -> bool) -> Option<usize> {
        self.tabs.iter().position(matches)
    }
}

/// The slot of the bar a tab dropped at `x` takes (#66, design J6): before the first tab whose
/// middle is past `x`, or after the last. `tabs` are the left edges and widths of the tabs, in
/// order.
pub fn drop_slot(x: f32, tabs: &[(f32, f32)]) -> usize {
    tabs.iter()
        .take_while(|(left, width)| left + width / 2.0 <= x)
        .count()
}

/// The label of a tab: the title the program set, or else the shell and the folder it is in
/// (`zsh · postino`), as in the design.
pub fn tab_label(title: &str, shell: &str, folder: Option<&str>) -> String {
    let title = title.trim();
    // Windows names a console after the program's path (`C:\...\powershell.exe`): the
    // profile's name says it better.
    if !title.is_empty() && !is_program_path(title) {
        return title.to_string();
    }
    match folder.filter(|folder| !folder.is_empty()) {
        Some(folder) => format!("{shell} · {folder}"),
        None => shell.to_string(),
    }
}

/// Whether `title` is only the path Windows gives a console before its program sets a title.
pub fn is_program_path(title: &str) -> bool {
    title.trim().to_ascii_lowercase().ends_with(".exe")
}

/// The last component of a folder path, `~` for the home folder.
pub fn folder_name(path: &std::path::Path, home: Option<&std::path::Path>) -> String {
    if home.is_some_and(|home| home == path) {
        return "~".to_string();
    }
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}

/// Whether `title` is Claude Code's, and whether it is working: Claude Code titles its terminal
/// `✳ <topic>` while it waits and `◐ <topic>` or `◑ <topic>` while it works. How a WSL tab, whose
/// programs Windows cannot see, tells that it runs Claude Code (#43).
pub fn claude_code_title(title: &str) -> Option<bool> {
    let mut chars = title.trim_start().chars();
    let mark = chars.next()?;
    if chars.next() != Some(' ') {
        return None;
    }
    match mark {
        '\u{2733}' => Some(false),
        '\u{25d0}' | '\u{25d1}' => Some(true),
        _ => None,
    }
}

/// A path for the tab's tooltip: under `~` when it is in the home folder (design A5).
pub fn home_path(path: &std::path::Path, home: Option<&std::path::Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) if rest.as_os_str().is_empty() => "~".to_string(),
        Some(rest) => format!("~{}{}", std::path::MAIN_SEPARATOR, rest.display()),
        None => path.display().to_string(),
    }
}

/// The folder of an OSC 7 report, as a path: `file://host/path` (percent encoded), or
/// `kitty-shell-cwd://host/path` (raw, as Ghostty's shell integration sends it). Other forms
/// are taken as a plain path.
pub fn pwd_path(report: &str) -> std::path::PathBuf {
    // Skip the host: the path starts at the first slash after it.
    let path_of = |rest: &str| {
        rest.find('/')
            .map_or(String::new(), |slash| rest[slash..].to_string())
    };
    if let Some(rest) = report.strip_prefix("kitty-shell-cwd://") {
        return std::path::PathBuf::from(path_of(rest));
    }
    if let Some(rest) = report.strip_prefix("file://") {
        return std::path::PathBuf::from(percent_decode(&path_of(rest)));
    }
    std::path::PathBuf::from(report)
}

fn percent_decode(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let Ok(value) = u8::from_str_radix(&text[i + 1..i + 3], 16)
        {
            out.push(value);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// How much of the visible width an arrow of the tab strip scrolls, so the last tab seen stays
/// in view.
const PAGE_FRACTION: f32 = 0.9;
/// Layout values closer than this (in pixels) are the same, to ignore rounding noise.
const EPSILON: f32 = 0.5;

/// What the tab strip shows besides the tabs when they do not fit (as telaio's `DocumentTabs`,
/// in Postino and ted): the arrows and the list of tabs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct StripFlags {
    /// The arrows and the list button are visible: the tabs overflow.
    pub show_controls: bool,
    /// The left arrow scrolls.
    pub can_scroll_left: bool,
    /// The right arrow scrolls.
    pub can_scroll_right: bool,
}

impl StripFlags {
    /// The flags for a strip `viewport` wide, scrolled by `offset` (zero or negative), that can
    /// scroll `max` pixels, while the controls (`controls` wide) `were_shown`. The controls take
    /// room from the strip, so the test is against the room the tabs have without them; testing
    /// the visible width instead would flip the controls on and off for tabs that fit only
    /// without them.
    pub fn new(offset: f32, max: f32, viewport: f32, controls: f32, were_shown: bool) -> Self {
        let content = viewport + max;
        let room = if were_shown {
            viewport + controls
        } else {
            viewport
        };
        let show_controls = content > room + EPSILON;
        Self {
            show_controls,
            can_scroll_left: show_controls && offset < -EPSILON,
            can_scroll_right: show_controls && -offset < max - EPSILON,
        }
    }
}

/// The scroll offset after an arrow click: one page (about the visible width) towards `forward`
/// or back, clamped to the scrollable range. Offsets are zero or negative.
pub fn paged_offset(offset: f32, max: f32, viewport: f32, forward: bool) -> f32 {
    let page = viewport * PAGE_FRACTION;
    let target = if forward {
        offset - page
    } else {
        offset + page
    };
    target.clamp(-max.max(0.0), 0.0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;
    use std::path::Path;

    fn tabs(names: &[&'static str]) -> Tabs<&'static str> {
        let mut tabs = Tabs::default();
        for name in names {
            tabs.open(*name);
        }
        tabs
    }

    fn names(tabs: &Tabs<&'static str>) -> Vec<&'static str> {
        tabs.iter().copied().collect()
    }

    #[test]
    fn a_tab_opened_last_goes_to_the_end_and_is_active() {
        let mut tabs = Tabs::default();
        tabs.open('a');
        tabs.open('b');
        tabs.activate(0);
        tabs.open_last('c');
        assert_eq!(
            tabs.iter().copied().collect::<Vec<_>>(),
            vec!['a', 'b', 'c']
        );
        assert_eq!(tabs.active_index(), 2);
    }

    #[test]
    fn a_tab_inserted_at_a_slot_lands_there_and_is_active() {
        let mut tabs = tabs(&["a", "b"]);
        tabs.insert(1, "x");
        assert_eq!(names(&tabs), vec!["a", "x", "b"]);
        assert_eq!(tabs.active_index(), 1);
        tabs.insert(9, "y");
        assert_eq!(names(&tabs), vec!["a", "x", "b", "y"]);
        assert_eq!(tabs.active_index(), 3);
    }

    #[test]
    fn the_drop_slot_is_the_gap_nearest_the_pointer() {
        let bar = [(8.0, 140.0), (150.0, 140.0)];
        assert_eq!(drop_slot(10.0, &bar), 0);
        assert_eq!(drop_slot(100.0, &bar), 1);
        assert_eq!(drop_slot(200.0, &bar), 1);
        assert_eq!(drop_slot(240.0, &bar), 2);
        assert_eq!(drop_slot(600.0, &bar), 2);
        assert_eq!(drop_slot(50.0, &[]), 0);
    }

    #[test]
    fn a_tab_can_be_changed_in_place() {
        let mut tabs = tabs(&["a", "b"]);
        if let Some(tab) = tabs.get_mut(0) {
            *tab = "z";
        }
        assert_eq!(names(&tabs), vec!["z", "b"]);
        assert!(tabs.get_mut(5).is_none());
    }

    #[test]
    fn a_new_tab_opens_after_the_active_one_and_activates() {
        let mut list = tabs(&["a", "b", "c"]);
        list.activate(0);
        list.open("d");
        assert_eq!(names(&list), vec!["a", "d", "b", "c"]);
        assert_eq!(list.active(), Some(&"d"));
    }

    #[test]
    fn moving_a_tab_keeps_the_active_one() {
        let mut list = tabs(&["a", "b", "c", "d"]);
        list.activate(1);
        list.move_tab(0, 2);
        assert_eq!(names(&list), vec!["b", "c", "a", "d"]);
        assert_eq!(list.active(), Some(&"b"));
        list.move_tab(3, 0);
        assert_eq!(names(&list), vec!["d", "b", "c", "a"]);
        assert_eq!(list.active(), Some(&"b"));
        // The dragged tab is the active one; past the end means the end.
        list.move_tab(1, usize::MAX);
        assert_eq!(names(&list), vec!["d", "c", "a", "b"]);
        assert_eq!(list.active(), Some(&"b"));
        list.move_tab(9, 0);
        assert_eq!(names(&list), vec!["d", "c", "a", "b"]);
    }

    #[test]
    fn the_close_items_name_their_tabs() {
        use telaio_ui::components::CloseScope;
        let list = tabs(&["a", "b", "c"]);
        assert_eq!(list.close_targets(1, CloseScope::Others), vec![0, 2]);
        assert_eq!(list.close_targets(1, CloseScope::Right), vec![2]);
        assert_eq!(list.close_targets(1, CloseScope::Left), vec![0]);
        assert_eq!(list.close_targets(1, CloseScope::All), vec![0, 1, 2]);
    }

    #[test]
    fn a_single_tab_is_not_closed_from_the_bar() {
        assert!(!tabs(&["a"]).closable());
        assert!(tabs(&["a", "b"]).closable());
    }

    #[test]
    fn closing_another_tab_keeps_the_active_one() {
        let mut list = tabs(&["a", "b", "c"]);
        list.activate(2);
        assert_eq!(list.close(0), Some("a"));
        assert_eq!(list.active(), Some(&"c"));
    }

    #[test]
    fn closing_the_active_tab_activates_its_neighbour() {
        let mut list = tabs(&["a", "b", "c"]);
        list.activate(1);
        list.close(1);
        assert_eq!(list.active(), Some(&"c"));
        list.close(1);
        assert_eq!(list.active(), Some(&"a"));
        list.close(0);
        assert!(list.is_empty());
        assert_eq!(list.close(0), None);
    }

    #[test]
    fn next_and_previous_wrap_around() {
        let mut list = tabs(&["a", "b", "c"]);
        list.next();
        assert_eq!(list.active(), Some(&"a"));
        list.previous();
        assert_eq!(list.active(), Some(&"c"));
    }

    #[test]
    fn the_label_is_the_title_or_the_shell_and_folder() {
        assert_eq!(tab_label("vim", "zsh", Some("postino")), "vim");
        assert_eq!(tab_label("  ", "zsh", Some("postino")), "zsh · postino");
        assert_eq!(tab_label("", "bash", None), "bash");
        assert_eq!(
            tab_label(r"C:\WINDOWS\System32\cmd.exe", "Símbolo del sistema", None),
            "Símbolo del sistema"
        );
    }

    #[test]
    fn tooltip_paths_start_with_a_tilde_under_home() {
        let home = Path::new("/home/me");
        assert_eq!(home_path(home, Some(home)), "~");
        assert_eq!(
            home_path(Path::new("/home/me/dev/terminal"), Some(home)),
            format!("~{}dev/terminal", std::path::MAIN_SEPARATOR)
        );
        assert_eq!(home_path(Path::new("/etc"), Some(home)), "/etc");
    }

    #[test]
    fn folder_names_use_a_tilde_for_home() {
        let home = Path::new("/home/me");
        assert_eq!(folder_name(home, Some(home)), "~");
        assert_eq!(folder_name(Path::new("/home/me/dev"), Some(home)), "dev");
    }

    #[test]
    fn osc7_reports_become_paths() {
        assert_eq!(
            pwd_path("file://host/home/me/my%20dev"),
            Path::new("/home/me/my dev")
        );
        assert_eq!(pwd_path("/tmp"), Path::new("/tmp"));
        assert_eq!(
            pwd_path("kitty-shell-cwd://thinkpad/home/me/dev/my%20dir"),
            Path::new("/home/me/dev/my%20dir")
        );
    }

    #[test]
    fn tabs_that_fit_show_no_controls() {
        assert_eq!(
            StripFlags::new(0.0, 0.0, 600.0, 90.0, false),
            StripFlags::default()
        );
    }

    #[test]
    fn the_arrows_follow_the_offset() {
        let start = StripFlags::new(0.0, 300.0, 500.0, 90.0, true);
        assert!(start.show_controls && !start.can_scroll_left && start.can_scroll_right);
        let middle = StripFlags::new(-150.0, 300.0, 500.0, 90.0, true);
        assert!(middle.can_scroll_left && middle.can_scroll_right);
        let end = StripFlags::new(-300.0, 300.0, 500.0, 90.0, true);
        assert!(end.can_scroll_left && !end.can_scroll_right);
    }

    #[test]
    fn tabs_that_fit_only_without_the_controls_do_not_flip_them() {
        // 560 px of tabs: with the controls shown the strip is 500 px and scrolls 60, but
        // without them it would be 590 px and fit.
        assert!(!StripFlags::new(0.0, 60.0, 500.0, 90.0, true).show_controls);
        assert!(StripFlags::new(0.0, 100.0, 500.0, 90.0, true).show_controls);
    }

    #[test]
    fn a_page_is_about_the_visible_width_and_stops_at_both_ends() {
        assert_eq!(paged_offset(0.0, 1000.0, 400.0, true), -360.0);
        assert_eq!(paged_offset(-900.0, 1000.0, 400.0, true), -1000.0);
        assert_eq!(paged_offset(-100.0, 1000.0, 400.0, false), 0.0);
    }

    #[test]
    fn claude_code_is_known_by_its_title() {
        assert_eq!(claude_code_title("\u{2733} Fix the modal"), Some(false));
        assert_eq!(claude_code_title("\u{25d0} Fix the modal"), Some(true));
        assert_eq!(claude_code_title("\u{25d1} Claude Code"), Some(true));
        assert_eq!(claude_code_title("tanis@host: ~"), None);
        assert_eq!(claude_code_title("\u{2733}"), None);
    }
}
