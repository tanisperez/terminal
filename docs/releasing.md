# Releasing Tanis Terminal

Publishing a version means pushing a tag. The `Release` workflow
(`.github/workflows/release.yml`) builds tterm for every platform, attaches the packages to the
GitHub release of that tag and publishes it, with `latest.json`, the manifest of the in-app
updater. It is ted's workflow, plus Zig 0.17 on Linux and Windows to build libghostty-vt, with
fewer Linux packages: the tarball and the install script only (decided on 2026-11-23). Once the
release is published, `website.yml` rebuilds the site. To try an update between pre-releases, start a build made with
`TTERM_UPDATER=github` with `TTERM_UPDATE_URL` set to the address of another `latest.json`.

## Versions and tags

- The version lives in one place: `version` under `[workspace.package]` in `Cargo.toml`.
  Versions follow SemVer.
- Between two releases the version is the next one with the `-dev` suffix (`0.2.0-dev`). Right
  after a release, bump `version` to the next `X.Y.Z-dev`.
- A development build shows the short commit next to the version in Settings, About, in
  `tterm --version` (`tterm 0.2.0-dev (4e74e2d)`) and in the startup log line. It comes from
  `tterm-cli/build.rs` (`git rev-parse --short HEAD`, or `TTERM_COMMIT` when set at build time,
  nothing without a repository). Releases and release candidates show the bare version.
- The tag is `v` plus that version: `v0.1.0`. The workflow fails if they differ, so set the final
  version (drop `-dev`) before tagging.
- A tag with a pre-release suffix (`v0.1.0-rc.1`) is accepted when the part before the suffix
  matches the version (or when the version itself has the same suffix). It is published as a
  GitHub pre-release, never marked as the latest one, so the updater never offers it.

## Steps

The work of a version is tracked by its GitHub milestone (`gh issue list --milestone X.Y.Z`).

1. Check that every issue of the milestone is closed and `make format`, `make lint` and
   `make test` pass on `main`, with the `Build` workflow green.
2. Optionally, run the workflow by hand on `main` first (`gh workflow run release.yml`): a dry
   run builds every package and keeps them as the run's artifacts, without touching any release.
3. Finish `release-notes/X.Y.Z.md`, the release notes in English Markdown (what changes and which
   milestone issues went in, as `#N`). Set `version` in `Cargo.toml` to the release (drop
   `-dev`), run `cargo check` so `Cargo.lock` follows, and commit.
4. Tag and push (ask before pushing):

   ```
   git tag v0.1.0
   git push origin main v0.1.0
   ```

5. Create the release as a **draft**, with the notes file of step 3:

   ```
   gh release create v0.1.0 --draft --verify-tag --title v0.1.0 --notes-file release-notes/0.1.0.md
   ```

6. Wait for the `Release` workflow (`gh run watch`). It checks that every package is there,
   writes `SHA256SUMS` and `latest.json`, uploads everything to the draft and then publishes it.
   If the draft does not exist yet when the builds finish, the workflow creates one with
   placeholder notes; edit them afterwards with
   `gh release edit v0.1.0 --notes-file release-notes/0.1.0.md`. A stable release then starts
   the `Website` workflow.
7. Bump `version` to the next `X.Y.Z-dev` and commit.

### When GitHub gives no runner for a platform

It happened to ted several times with macOS, so the macOS job is pinned to `macos-15` and a
platform that fails does not cancel the others.

1. Cancel the stuck run, then publish what builds:

   ```
   gh workflow run release.yml --ref main -f tag=v1.1.0 -f allow_missing=true
   ```

   The platforms that fail are left out of the release, of `latest.json` and of `SHA256SUMS`.
2. Later, build the missing platform alone:

   ```
   gh workflow run release.yml --ref main -f tag=v1.1.0 -f platforms=macos-arm64
   ```

   Its packages are added to the release, and `latest.json` and `SHA256SUMS` keep the entries the
   release already had. A release already published keeps its state: an older tag never becomes
   the latest release.

## Packages

Targets: Linux x86_64 (built on Ubuntu 22.04, glibc 2.35), Windows x86_64, macOS arm64. The
scripts live in `packaging/`, and every one can run locally.

| Asset | Content |
| --- | --- |
| `tterm-X.Y.Z-linux-x86_64.tar.gz` | `bin/tterm`, the desktop entry, the icons and `install.sh` in a `/usr`-like layout; `curl -fsSL https://terminal.tanis.codes/install.sh \| bash` installs it in `~/.local` and the in-app updater keeps it up to date |
| `tterm-X.Y.Z-macos-arm64.dmg`, `.app.tar.gz` | `tterm.app`, ad-hoc signed; the tarball is for the updater |
| `tterm-X.Y.Z-windows-x86_64-setup.exe` | Inno Setup, **per-user** install, no administrator rights, with `tterm` on the `PATH` |
| `tterm-X.Y.Z-windows-x86_64-portable.zip` | `tterm.exe`, `LICENSE` and `NOTICE`, nothing to install |
| `latest.json`, `SHA256SUMS` | the updater manifest and the checksums of every asset |

Locally, on Linux, with Zig 0.17 on the `PATH`:

```
make release
packaging/linux/package.sh 0.1.0 target/release/tterm dist
```

`packaging/macos/bundle.sh` needs a Mac (`iconutil`, `codesign`, `hdiutil`), and
`packaging/windows/tterm.iss` Inno Setup 6 (`ISCC.exe`); both are run by the workflow.

## The in-app updater

`state/update.rs` and `views/update.rs`, on top of telaio-app's `Updater`, one for every window,
as in ted and Postino:

- compiled in only with `TTERM_UPDATER=github` at build time; the release workflow sets it on
  every platform. A local build has no updater, and Settings shows no Updates section;
- one check 10 seconds after startup and then one a day while tterm stays open (the "Check for
  updates automatically" setting, `check_updates` in `settings.toml`); "Check now" in Settings,
  About;
- macOS, Windows and a Linux copy installed by `install.sh` in a folder the user can write
  download the update in the background and verify its SHA-256; the bar then shows
  "Update to X.Y.Z", whose menu restarts or opens the notes (design R2). The restart always asks first, since it closes every tab.
  When the download fails, it announces the version as the copies below;
- a portable Windows copy or a Linux tarball unpacked by hand only announce the new version
  ("Version X.Y.Z" opens the release page); a script install under `/usr/local` copies the
  install command instead; a copy a package manager installed (tterm ships none, but a
  distribution may) shows nothing.

## Desktop integration

- **Icons:** one master, `packaging/icons/tterm.svg` (design G). The PNGs under
  `packaging/icons/png/` and `crates/tterm-app/assets/tterm.ico` are generated from it and
  committed (`packaging/icons/README.md`). The macOS `.icns` is built at bundle time.
- **Linux:** `codes.tanis.tterm.desktop` (the Wayland `app_id` and X11 `WM_CLASS` of the
  window), in the System and TerminalEmulator categories, with `Exec=tterm %F`: a folder dropped
  on the launcher opens there. The install script puts `tterm` in `~/.local/bin`.
- **Windows:** the installer adds a Start menu entry (with the AppUserModelID
  `codes.tanis.tterm`), an optional desktop icon, and two tasks checked by default: `tterm` on
  the user `PATH` (removed on uninstall) and "Open in Tanis Terminal" in the Explorer menu of a
  folder and of a folder's background. `tterm.exe` carries the icon as resource 1
  (`crates/tterm-app/build.rs`, `tterm.rc`), which gpui also uses for the window and the taskbar.
- **macOS:** `tterm.app`, shown as Tanis Terminal (`CFBundleDisplayName`). It declares no
  document types. A `.app` cannot put itself on the `PATH`.
- **Unsigned for now:** Gatekeeper and SmartScreen warn on the first launch. Signing and
  notarization are later steps, as in Postino.
