//! What's new, as in ted and Postino but in a modal: the release notes of the running version,
//! embedded at build time from `release-notes/X.Y.Z.md` (`build.rs`), the same file the GitHub
//! release is created from. It opens by itself once after an update, never on a first install
//! nor on a pre-release build: `telaio_app::whats_new` decides it, and links the issues.
//! `views/whats_new.rs` renders it.

mod embedded {
    include!(concat!(env!("OUT_DIR"), "/release_notes.rs"));
}

/// The release notes of this version, `None` when `release-notes/X.Y.Z.md` does not exist (a
/// development build before the notes are written).
pub const NOTES: Option<&str> = embedded::NOTES;

/// The running version.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stable_build_has_its_release_notes() {
        // Fails the release build when `release-notes/X.Y.Z.md` was not written.
        if telaio_app::whats_new::records(VERSION) {
            assert!(NOTES.is_some(), "release-notes/{VERSION}.md is missing");
        }
    }
}
