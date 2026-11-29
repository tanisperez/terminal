//! The marker file of a tab or pane dragged between windows on Wayland (#65, design J3).
//!
//! Wayland does not tell an app where its windows are, so a drag that leaves its window becomes
//! a drag of the system, which carries files only. It carries a small marker file: the window
//! it is dropped on recognizes the marker, by its folder, and asks the source window for the tab.
//! A marker is never typed into a terminal as a dropped file, even one of another tterm process.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};

/// What the marker says, for whoever finds it: a file manager the tab was dropped on.
const MARKER_TEXT: &str =
    "A tab of Tanis Terminal being moved between windows. This file can be deleted.\n";

/// The prefix of a marker's name.
const MARKER_PREFIX: &str = "tab-";

/// The folder of the markers, next to the pasted images: `~/.cache/tterm/drag` on Linux.
pub fn drag_dir() -> Option<PathBuf> {
    super::images::images_dir()?
        .parent()
        .map(|cache| cache.join("drag"))
}

/// Whether `path` is a marker in `dir`.
pub fn is_marker(path: &Path, dir: &Path) -> bool {
    path.parent() == Some(dir)
        && path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(MARKER_PREFIX))
}

/// Whether every path of a drop is a marker: such a drop is never typed into a terminal.
pub fn only_markers(paths: &[PathBuf]) -> bool {
    match drag_dir() {
        Some(dir) => !paths.is_empty() && paths.iter().all(|path| is_marker(path, &dir)),
        None => false,
    }
}

/// Writes a new marker in `dir` and returns its path: unique in this process and among
/// processes, by the process id.
pub fn write_marker(dir: &Path) -> std::io::Result<PathBuf> {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    fs::create_dir_all(dir)?;
    let number = NEXT.fetch_add(1, Ordering::Relaxed);
    let path = dir.join(format!(
        "{MARKER_PREFIX}{}-{number}.txt",
        std::process::id()
    ));
    fs::write(&path, MARKER_TEXT)?;
    Ok(path)
}

/// How old a marker is when a tterm that ended during its drag left it behind.
pub const STALE_MARKER_AGE: std::time::Duration = std::time::Duration::from_secs(60 * 60);

/// Deletes a marker once its drag ended.
pub fn remove_marker(path: &Path) {
    if let Err(error) = fs::remove_file(path) {
        log::debug!("could not delete the drag marker: {error}");
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used)]
mod tests {
    use super::*;

    #[test]
    fn a_marker_is_a_tab_file_in_the_drag_folder() {
        let dir = tempfile::tempdir().unwrap();
        let marker = write_marker(dir.path()).unwrap();
        assert!(is_marker(&marker, dir.path()));
        assert_eq!(fs::read_to_string(&marker).unwrap(), MARKER_TEXT);
        let other = write_marker(dir.path()).unwrap();
        assert_ne!(marker, other);
        // A file of the user, elsewhere or with another name, is not one.
        assert!(!is_marker(&dir.path().join("notes.txt"), dir.path()));
        assert!(!is_marker(Path::new("/home/me/tab-1-0.txt"), dir.path()));
        remove_marker(&marker);
        assert!(!marker.exists());
    }
}
