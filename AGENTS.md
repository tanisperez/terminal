# AGENTS.md

Guidance for AI agents working on Tanis Terminal (`tterm`).

The rules shared by every Rust desktop app (design first, stack, telaio, performance,
translations, logging, CLI, docs, releases, packaging, CI, testing) are imported below. This file
only adds what is specific to tterm, and wins where the two differ.

@~/.claude/rust/RULES.md

## Project

Tanis Terminal is a native terminal emulator for Linux, Windows and macOS, written in Rust with
`gpui` (through `gpui-kit`) and telaio. Postino (`~/dev/postino`) is the reference
implementation and ted (`~/dev/ted`) the closest sibling: copy their skeleton, conventions and
patterns, and rename.

The terminal emulation is **libghostty-vt**, Ghostty's VT parser and screen state, through the
`ghostty-vt` crate (a safe Rust API over the official release, linked statically). tterm owns
everything around it: the pseudo terminal, the rendering, the input, the tabs and the settings.

It is a desktop project, unrelated to the Expo mobile apps in `~/dev`. Do not reuse the
Expo/React Native conventions here.

## Decisions taken

- Name: **Tanis Terminal**, binary `tterm`, crates `tterm-*`, app id `codes.tanis.tterm`, env
  prefix `TTERM_`, website `terminal.tanis.codes`, repository `tanisperez/terminal` (decided on
  2026-11-23).
- License: Apache-2.0, as Postino. Ghostty (MIT) is credited in `NOTICE`.
- Stack: Rust (edition 2024, stable toolchain) + `gpui-kit` 1.0.0 + telaio (`telaio-ui`,
  `telaio-app`, `telaio-update`) pinned to one tag in `[workspace.dependencies]`.
  `cargo tree -d --depth 0 | grep gpui` must stay empty.
- Emulator: `ghostty-vt` 0.9 (libghostty-vt 1.0.1). On Linux and Windows MSVC its build script
  compiles libghostty-vt from source with **Zig 0.17** (`pacman -S zig`); macOS and Windows GNU
  download a prebuilt static library. The handles are `!Send`: the emulator lives on the window's
  thread.
- Pseudo terminal: `portable-pty` (WezTerm's, MIT): Unix pty and Windows ConPTY.
- Shell integration (#10): bash, zsh and fish load Ghostty's scripts (shipped by `ghostty-vt`,
  written to a cache folder), injected as Ghostty does: zsh through `ZDOTDIR`, bash with
  `--posix` and `ENV`, fish through `XDG_DATA_DIRS` (`tterm-term/src/integration.rs`). They
  report the folder (OSC 7, `kitty-shell-cwd://`) and the prompts (OSC 133).
  `GHOSTTY_SHELL_FEATURES` is empty: tterm names its tabs and draws its cursor itself. A new
  tab starts in the active tab's folder, from OSC 7 or, on Linux, the foreground program's
  folder in `/proc`. A WSL tab runs `wsl.exe --cd <folder> -e sh tterm-wsl.sh`: a launcher
  written next to the scripts, which starts the user's login shell in the distribution with
  the same injection. A folder under `/mnt/<drive>` opens a Windows tab in that drive.
- Images (#78, decided on 2026-12-10): the Kitty graphics protocol, which libghostty-vt
  receives and stores (10 MB per terminal, PNG decoded by the `png` feature of `ghostty-vt`).
  `tterm-term/src/images.rs` reads the visible placements into the frame and
  `views/terminal.rs` paints them in their three layers. The pseudo terminal reports its size
  in device pixels, as kitty, so programs size images to the screen. No Sixel: libghostty-vt
  does not parse it.
- Programs see `TERM=xterm-ghostty` with Ghostty's terminfo (written to a cache folder by
  `ghostty_vt::terminfo::dir`), `COLORTERM=truecolor` and `TERM_PROGRAM=tterm`.
- Languages of the UI: **English** (source and fallback) and **Spanish**, as ted.
- Design: the prototype lives in a claude.ai Artifact,
  https://claude.ai/artifact/Q6FaRuYGpdcoaJ2mkMT4nX (canvas "Tanis Terminal", built on telaio's
  design system). UI changes are designed there first; read its boards with the Artifact tool,
  never a local copy. It is a snapshot of the app as it is (0.3.2, 2026-11-26: every bar redrawn
  from the running app, with gpui-component's window buttons); explorations
  are dropped once decided. Boards: A1 tabs, A4 one tab (the bar always shows), C resizing, D
  dropping a screenshot, E a screenshot pasted into Claude Code, F settings, W1/W2 Windows
  profiles, M1 macOS profiles, P1 profile settings, U the bar on the three platforms, G the
  old icon, R the update ready in the bar and its restart dialog; for 0.2.0, F2 general settings
  (start folder, opacity), P2 profile order, S1 split panes, X1 moving a tab to a new
  window, A5 the tab tooltip, T2 Nerd Font icons and the font select; for 0.3.0, A9 the tabs
  (bar #1b1c22, the active tab black and joined to the terminal with the accent line over its
  middle half; one, several and too many tabs), K1 the shortcuts on F1 (K2 its button in the bar), N1 what's new, H3 to H5
  the usage screen (spend, projects, habits); for 0.4.0, a proposal under review: J1 to J4 a tab
  dropped on a terminal joins it as a pane (#56), J5 a pane moved back to a tab or window (#57);
  for 0.5.0, F4 the translucent background (#63), J6 a tab or pane dropped on the bar of
  another window (#66); for 0.6.0, the Settings dialog as it ships: F5 General (language
  first, tabs, profile, input), F4 Appearance, F6 Colors with the color themes per mode (#72,
  #73); for 1.1.0, page "1.1.0", which replaces F4, F5 and R: A10 the tabs in light mode with
  each interface theme, F7 Appearance, F8 Terminal, O1 the command palette, R2 the update button;
  for 1.2.0, page "1.2.0": A11 the tab with the terminal's color, B1 and B2 the find bar, and the
  icon is G1 of page "Icono".
- The tab bar is the title bar and always shows, with one tab too (A4, U, decided on
  2026-11-23). A single tab has no close button: closing it is closing the window. The grid is
  centered across and starts at the top, under the bar (A4, C).
- Rounded corners on Linux (#74, decided on 2026-12-10; `rounded_corners` turns them off, #84): telaio rounds the client drawn frame
  (10 px, Breeze's radius on Wayland). What paints a background in a window corner (the bar, a
  pane in a corner and its overlays, the usage screen, the profile picker) rounds it with
  `telaio_app::window::content_corner_radii`, inside the frame's border.
- Interface themes (#86, design A10, F7, decided on 2026-12-21): telaio's Blue Moon, Indigo (the
  default, the look tterm had) and Graphite, saved as `interface_theme`. They color the bar, the
  menus and the dialogs; the terminal keeps its own themes per mode in Colors. The bar is the
  theme's `surface`, darker in light mode so the active tab stands out (`theme/palette.rs`). A
  profile's indigo stays indigo with every theme.
- Command palette (#87, design O1, decided on 2026-12-21): Ctrl+Shift+P (Cmd+Shift+P), since
  Ctrl+K belongs to the shell. telaio's `CommandPalette` over the other tabs, the profiles and
  the actions of `state/command_palette.rs`: a new action gets a row there.
- Find bar (#93, designs B1 and B2, decided on 2026-12-24): Ctrl+Shift+F (Cmd+F), since Ctrl+F
  belongs to the shell, vim and less. The search is `ghostty_vt::Search` (`tterm-term/src/find.rs`),
  run in steps of 4 ms on the window's thread (`views/terminal/find.rs`): ASCII letters in any
  case, no regular expressions. The bar is next to the terminal's element, not inside it, so its
  keys never reach the shell. A terminal that moves to another window loses its bar.
- The active tab takes the background its terminal really has (#92, A11), OSC 11 included, and
  what is on it reads over that color (`palette_over`), whatever the mode of the interface.
- Settings follow the order and words of ted and Postino (#85, F7, F8): Appearance, Terminal,
  Colors, Profiles, About. There is no General page.
- Settings apply at once and are saved (shared rules, section 10). Board F's Cancel and Save buttons
  are not built.
- The default theme is Dark, the pure black of the design. Its terminal colors are the author's
  kitty palette (#30, `state/colors.rs`), changed in Settings, Colors and saved as `[colors]`.
- Color themes (#72, design F6, decided on 2026-12-02): each mode has a theme (`color_theme`,
  `color_theme_light`; empty is Tanis, the kitty palette or `LIGHT`) and its own changes on top
  (`[colors]`, `[colors_light]`). Picking another theme clears that mode's changes. The themes are
  the Ghostty ones of iTerm2-Color-Schemes (MIT, in `NOTICE`), converted by `make themes` into
  `assets/themes/themes.txt`, never fetched at build or run time. A theme's mode comes from the
  luminance of its background. Themes bring `cursor_text` and `selection_text`, which the
  emulator draws.
- Pasted clipboard images (#3, decided on 2026-11-23) are saved as PNG in the OS cache folder
  (`~/.cache/tterm/images/`, `~/Library/Caches/tterm/images/`,
  `%LOCALAPPDATA%\tterm\cache\images\`), never in Downloads or `/tmp`, so a resumed agent
  session still finds them. Images older than `pasted_images_days` (14 by default) are deleted at
  startup.
- Agent usage (#6, decided on 2026-11-23) comes from Claude Code only, for now: the `usage` of
  each assistant message in `~/.claude/projects/*/*.jsonl`, read in the background when the
  screen opens. Ctrl+Shift+A (Cmd+Shift+A) opens the screen and closes it, as Esc does (#58). Since 0.3.0 the screen has three sections (designs H3 to H5): Spend
  (the 5-hour block against the largest one, the context of the open sessions, the cost at API
  prices against the period before, where the tokens come from), Projects (by `cwd`, and the
  latest sessions with their peak context) and Habits (prompts by weekday and hour, the days
  with agents, the models by week). Prices are in `tterm-usage/src/insights.rs`; a new model
  needs a row there. Only the usage lines are read, never the content. Input tokens include the cache
  (creation and reads), with the breakdown in the tooltip. Open sessions are the tabs running
  `claude`.
- Packaging and updates (#11, decided on 2026-11-23): copied from ted (`docs/releasing.md`).
  Linux gets the tarball and the self-updating install script only: no deb, rpm, Arch package,
  AppImage or AUR (decided on 2026-11-23). The macOS bundle is `tterm.app`, shown as
  Tanis Terminal, and `telaio-update`'s `app_name` is `tterm`, so its folders match the
  binary's (`tterm/updates` in the cache). The Windows installer is per user in
  `%LOCALAPPDATA%\Programs\tterm`, with "Open in Tanis Terminal" on folders. No document types
  or MIME types: a terminal opens folders, not files. The update button sits in the bar before
  the usage button (#83, design R2), an accent button that pulses when it appears, and restarting always asks first, since it closes every tab.
- Copy and paste (decided on 2026-11-23), as the author's kitty: Ctrl+C copies the selection
  and clears it, or else goes to the program; Ctrl+V pastes. Ctrl+Shift+C and Ctrl+Shift+V stay.
  Ctrl+click (Cmd+click) opens the URL under the mouse (`state/links.rs`).
- The command at the prompt edits like a text field (#62, `Emulator::prompt_edit` and
  `prompt_move`), where the shell integration marks it (OSC 133 input cells, `cl=line`): a click
  moves the cursor there with arrow keys, and typing, pasting, Backspace or Delete over a
  selection in it replaces the selection. The selection is erased with left moves and Backspace
  only, so it must end before the cursor: a right move at the end of the command accepts a zsh
  or fish autosuggestion, drawn like typed text. A click on a suggestion accepts it. Typing
  clears any other selection, as Ghostty's `selection-clear-on-typing`.
- Profiles (#5, decided on 2026-11-23) live in `settings.toml`: detected profiles are not
  written; the user's own ones are `[[profiles]]` tables (`name`, `shell`, `cwd`, `startup`,
  `color`, `shortcut`), plus `default_profile` and `hidden_profiles`. `startup` is typed into the
  shell instead of replacing it, so the tab stays open when the program exits. A detected
  profile is edited as a copy of the user's with the same name, which takes its place;
  deleting the copy brings the detected one back.
- Start folder (#28): the first tab opens in the one of Settings, and new tabs inherit the active
  tab's folder unless Settings says otherwise.
- Fonts (#35): the bundled ones carry Nerd Font icons, CaskaydiaCove Nerd Font Mono by default.
- Translucent background (#63, design F4, decided on 2026-11-29): only the terminal's content is
  translucent (`background_opacity`, 30 % to 100 %, a telaio `Slider`); the tab bar and the active
  tab stay opaque. gpui cannot set a blur radius, so `background_blur` is on or off: a switch on
  macOS and Linux, and on Windows the material (None, Acrylic, Mica, Mica Alt). gpui does not say
  whether the compositor blurs, so Linux shows a fixed note (KDE Plasma or
  `ext-background-effect`). `cell_background_opacity` (on by default) applies the opacity to the
  cells with their own background and to the selection too.
- Tabs into panes (#56, #57, designs J1 to J5, `views/root/join.rs`): a tab dragged over a pane
  joins it on the side the pane's diagonals pick (`panes::drop_side`), whole with its own panes.
  Resting the dragged tab still for half a second on another tab opens it. Over another window
  it joins that window, found by its position. On Wayland, which does not say where windows
  are, a drag that leaves its window becomes a drag of the system carrying a marker file in
  `~/.cache/tterm/drag/` (#65, `state/transfer.rs`): the window it passes over shows the
  preview and takes the tab on the drop, and the source window opens a new one when no window
  took it. A marker is never typed into a terminal as a dropped file, and markers older than an
  hour go at startup. Over the bar of another window it becomes a tab there, at the slot an
  accent line marks (#66, J6), a pane too. The bar and its tabs are found by where they were
  painted: on Wayland the window draws a margin for its shadow around them. The pane menu moves a pane to a new tab or window, and
  so does dragging a pane with Alt held (J5): over another pane it joins it, on the bar it
  opens a tab, outside the window it joins the window under it or opens a new one.

## Pending decisions (ask before choosing)

- Agents other than Claude Code in the usage screen.
- Environment variables per profile.

## Architecture

A Cargo workspace of small crates, UI kept thin. Dependency direction, no cycles, no crate
depends on `tterm-app`:

```
tterm-app ──> tterm-term ──> ghostty-vt, portable-pty
   ├────────> tterm-usage (agent logs, standalone)
   ├────────> telaio-ui, telaio-app, telaio-update
   └────────> tterm-cli (standalone, depends on no other tterm crate)
```

- `tterm-term`: the terminal without a window. `pty` starts the shell in a pseudo terminal;
  `Emulator` wraps libghostty-vt's terminal, turns the shell's output into a plain `Frame`
  (lines of styled runs, background spans, the cursor, the scroll position) and encodes keys,
  pastes and focus reports. No gpui, tested with `cargo test`.
- `tterm-usage`: the token usage of the agents, read from Claude Code's logs
  (`~/.claude/projects/**/*.jsonl`, one entry per message id, prompts as tasks, the folder from
  `cwd`) and summed per period and local day for the usage screen; `insights` adds the cost at
  API prices, the 5-hour block, projects, sessions and habits (designs H3 to H5). Only usage
  numbers, never message contents. No gpui.
  `cargo run --release -p tterm-usage --example scan` prints the totals of this machine.
- `tterm-cli`: `-h/--help`, `-V/--version` and the folder arguments, `IDENTITY` (the
  `telaio_app::AppIdentity` of tterm), `build.rs` with the commit, as `ted-cli`.
- `tterm-app`: the gpui binary (`tterm`). `views/terminal.rs` paints a `Frame` and forwards
  input; `views/root.rs` holds the tabs and the bar; `views/settings.rs` the Settings dialog.
  UI state that can be tested without a window lives in `state/`.

What's new (decided on 2026-11-25) opens once after an update, in a modal over the terminal
(`views/whats_new.rs`): the notes are `release-notes/X.Y.Z.md`, embedded by `build.rs`, and the
last version that ran is `last-version.txt` in the config folder. A stable release needs its
notes (a test fails without them).

The keyboard shortcuts cheat sheet (F1, `Cmd+Shift+/` on macOS) is telaio's, listing
`state/shortcuts.rs`: a new binding gets a row there. A keyboard button in the bar, between
the usage and the settings buttons, opens it too (#69, design K2, decided on 2026-11-29).

How keys reach the shell: gpui's key bindings first (the app's shortcuts), then
`TerminalView::on_key_down` for keys without text (Enter, arrows, Ctrl and Alt combinations),
encoded by libghostty-vt. Text goes through the view's input handler (`EntityInputHandler`,
`replace_text_in_range`), as the platform composes it: dead keys, AltGr characters, input
methods (whose preedit is drawn at the cursor). On Windows a key handled in `on_key_down` skips
`TranslateMessage`, so handling a text key there would leave a pending dead key to spoil the
next characters (seen in the Windows 11 VM: `´` then `a` gave `ã`). Only a program that asks the
Kitty protocol to report every key gets text keys encoded.

How output reaches the screen: a thread per tab reads the pseudo terminal and sends chunks
through a bounded channel to a task on the window's thread, which joins what is waiting (up to
1 MB), feeds the emulator once, writes the answers back to the shell and repaints. A program that
writes faster than the window paints is slowed down by the pseudo terminal, not queued.

## Performance

The shared rules (section 8) apply in full. On top of that, for tterm:

- An idle terminal does no work: no timer, no polling, but for telaio's update check, once a day
  (#82). The cursor blinks (`cursor_blink`,
  on by default, decided on 2026-11-23) only for 15 s after a key or focus, as kitty, then
  stays shown. The reader thread sleeps in `read`, the window's task sleeps on the channel.
- `Emulator::frame` only rebuilds the rows libghostty-vt marks dirty; lines are `Arc`s, so a
  frame with one changed row costs one new line.
- Text is shaped per run with gpui's line cache and a forced cell width, so a frame that did not
  change costs no shaping.
- Block elements (U+2580 to U+259F) and box drawing lines (U+2500 to U+257F, but the dashed,
  double and diagonal ones) are painted as quads snapped to device pixels, not with the font
  (`state/box_drawing.rs`), as kitty and Ghostty do: logos and frames meet across cells.

## Testing and debug hooks

- Unit tests in every crate. The emulator is tested by feeding escape sequences and reading the
  frame; the pseudo terminal by running `/bin/sh -c ...`.
- Visual checks in the real app as in the shared rules (section 17): a headless sway
  (`~/.local/share/wl-test/start.sh`, `keys`, `ptr`, `grim`), isolated `XDG_CONFIG_HOME` and
  `XDG_STATE_HOME`, killing only our own PID. A dead key is `keys -k dead_acute -k a`.
- Windows: cross-build with cargo-xwin and `GHOSTTY_VT_PREBUILT_MSVC=1` (the prebuilt
  libghostty-vt links with lld-link), and test in the Windows 11 VM (see the user's memory).
  Cross-build in debug, with `GPUI_SHADERS_DIR=~/.local/share/vm-control/shaders`: gpui's
  build script needs Windows' `fxc` and, without that folder, leaves the shaders empty and the app
  aborts at startup ("Creating DirectX renderer"). After a gpui upgrade, run `compile.ps1` of
  that folder in the VM next to the new `shaders.hlsl` and copy the `.cso` files back. Windows debug builds embed the icons (rust-embed's `debug-embed`, in
  `tterm-app`'s Cargo.toml); without it they are read from the build machine's disk and every
  icon is empty in the VM.
- Debug hooks, read once at startup: `TTERM_LOG=<level>`, `TTERM_OPEN=<state>` (`settings`,
  `settings-appearance`, `settings-terminal`, `settings-colors`,
  `settings-profiles`, `settings-about`, `usage`, `whats-new`), `TTERM_UPDATE_URL=<latest.json>` (in a build
  made with `TTERM_UPDATER=github`, checks this manifest instead of GitHub's).

## Working rules

- Git remote `origin` is `tanisperez/terminal`. Commits are fine; never `git push` unless the
  user says so explicitly. Commit messages, issues and pull requests in English.
- Work is tracked in the GitHub milestone of each version (`gh issue list --milestone X.Y.Z`).
  Complex issues go on a branch.
- Keep changes small and traceable to the request. Do not refactor unrelated code.
- Run `make format`, `make lint` and `make test` before considering a task done.
- GPUI evolves quickly. Read the pinned `gpui-kit` source in `~/.cargo/registry/src/` instead of
  relying on memory of its API; the same for `ghostty-vt`.
- Writing style: never use the em dash in code, comments or docs. Use a comma or a period.

## Dependency review

Before each release, `cargo audit` (installed with `cargo install cargo-audit --locked`) must show
no vulnerability. "Unmaintained" warnings come from gpui's dependencies and are only noted. Look
first at what reads data tterm does not write:

- `ghostty-vt` (everything a program prints, and PNG images) and `portable-pty`.
- `ureq`, `tar`, `zip`, `sha2` and `serde_json`, through `telaio-update` (the manifest and the
  packages) and the agent logs. `ureq` stays at 3.5 (decided on 2026-12-21): 3.6 pulls in
  `aws-lc-rs`, a C library that needs CMake.
- The versions pinned by hand: gpui-kit, telaio and `ghostty-vt`.

Update with `cargo update -p <crate>`, never the whole lock file at once.

## Commands

See `make help`. Main targets: `run`, `build`, `release`, `check`, `lint`, `format`, `test`.
