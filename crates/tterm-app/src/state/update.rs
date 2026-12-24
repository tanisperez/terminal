//! The in-app updater, as ted's: tterm's [`SETUP`] for telaio-app's `Updater`, which runs the
//! checks, the downloads and the installs (`views/update.rs` holds the glue).
//!
//! The feature exists only in builds made with `TTERM_UPDATER=github` (the release CI sets it
//! for macOS, Windows and Linux) on a platform `telaio-update` knows. On Linux, a copy the
//! install script installed in a prefix the user can write (`~/.local` by default) downloads and
//! installs updates like macOS and Windows; the other manual installs (the tarball unpacked by
//! hand, a script install under `/usr/local`) only announce new versions, and a copy a package
//! manager installed shows nothing (tterm ships no Linux packages, but a distribution may).

use telaio_app::update::UpdaterSetup;
use telaio_update::UpdaterConfig;

/// tterm's updater: releases of `tanisperez/terminal`, `TTERM_UPDATE_URL` to test an update
/// between pre-releases (`docs/releasing.md`). The app name `tterm` names the macOS bundle
/// (`tterm.app`), and the folder name the staging folder and the download cache
/// (`tterm/updates`).
pub const UPDATER: UpdaterConfig = UpdaterConfig {
    owner: "tanisperez",
    repo: "terminal",
    app_name: "tterm",
    dir_name: "tterm",
    url_env: "TTERM_UPDATE_URL",
    version: env!("CARGO_PKG_VERSION"),
};

/// The command that installs tterm on Linux and, run again, updates it. The same as on the
/// website.
pub const INSTALL_COMMAND: &str = "curl -fsSL https://terminal.tanis.codes/install.sh | bash";

/// What tterm tells telaio-app's `Updater`.
pub static SETUP: UpdaterSetup = UpdaterSetup {
    config: UPDATER,
    build_flag: option_env!("TTERM_UPDATER"),
    install_command: INSTALL_COMMAND,
};

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_names_follow_the_binary() {
        assert_eq!(UPDATER.bundle_name(), "tterm.app");
        assert_eq!(UPDATER.dir_name, "tterm");
        assert_eq!(
            UPDATER.latest_url(),
            "https://github.com/tanisperez/terminal/releases/latest/download/latest.json"
        );
    }
}
