# Tanis Terminal design system

Reference for anyone (human or agent) touching the UI. It is written from the design in the
claude.ai Artifact https://claude.ai/artifact/Q6FaRuYGpdcoaJ2mkMT4nX, built on telaio's design
system, as the shared rules ask (1.3). Once the UI is implemented the code is the source of truth
and this file its readable summary: if they disagree, the code wins; fix this file.

The shared part (tokens, `Palette`, theme JSON, metrics, fonts and the standard components) lives
in [telaio](https://github.com/tanisperez/telaio). tterm uses telaio's default tokens unchanged
(its dark accent is the indigo `#5b63e6` of the design) and adds only the terminal colors and the
metrics of its own layout.

## Rules

- Colors only through `cx.palette()` and the `TerminalColors` extension trait
  (`theme/palette.rs`), never from `cx.theme()` and never as a literal in a view.
- Sizes only from telaio's `metrics` or tterm's `theme/metrics.rs`.
- Icons are Lucide, through `gpui_kit::assets::IconName`.
- Every clickable control has a hover and a pressed state (shared rules, section 19).

## Terminal colors

The ground is pure black, not telaio's `bg`: the terminal is the whole window. By default the
terminal takes the author's kitty palette in the dark mode (#30, `state::colors::KITTY`) and
`state::colors::LIGHT` in the light one. Each mode can take a bundled theme instead (#72,
`state::themes`, design F6), and the user changes its colors one by one in Settings, Colors
(`[colors]` and `[colors_light]` in `settings.toml`). The active tab takes the terminal's
background, whatever the theme.

| Use | Dark (kitty) | Light |
| --- | --- | --- |
| Terminal background, active tab | `#000000` | `#ffffff` |
| Terminal text | `#dddddd` | `#1f2029` |
| Cursor | `#cccccc` | `#4f57d8` |
| Selection | inverted | `#d9dcff` |
| Tab bar | `#111115` | `#f3f4f6` |
| Line under the bar, around the active tab | `#23252c` | `#e3e5ea` |
| Line between inactive tabs | `#1c1d23` | `#eaecf0` |

The 16 ANSI colors of the dark theme are kitty's: `#000000 #cc0403 #19cb00 #cecb00 #0d73cc
#cb1ed1 #0dcdcd #dddddd`, bright `#767676 #f2201f #23fd00 #fffd00 #1a8fff #fd28ff #14ffff
#ffffff`. Programs may change them for a while (OSC 4, 10, 11, 12).

## Metrics

| Constant | Value | Use |
| --- | --- | --- |
| `TAB_BAR_HEIGHT` | 40 | The tab bar, also the title bar |
| `TAB_TOP_GAP` | 6 | Between the top of the window and the tabs, as Windows Terminal (A6) |
| `TAB_HEIGHT` | 34 | A tab, the rest of the bar |
| `TAB_STRIP_LEFT` | 8 | Before the first tab |
| `TAB_RADIUS` | 8 | Top corners of a tab; the active one, in the terminal's color, joins it |
| `TAB_MAX_WIDTH`, `TAB_MIN_WIDTH` | 168, 72 | A tab, shrinking when they do not fit |
| `TAB_ACCENT_HEIGHT` | 2 | The accent line on top of the active tab |
| `TAB_CLOSE_SIZE` | 20 | The X of a tab, shown on the active tab and on hover |
| `BAR_BUTTON_SIZE` | 28 | New tab, agent usage and settings buttons |
| `TERMINAL_PADDING_X`, `_Y` | 10, 10 | Space around the grid, kitty's `window_padding_width` (board C); the grid is centered across and starts at the top (A4) |
| `PIXELS_PER_POINT` | 96 / 72 | The terminal font size is in points, as kitty's; rows are the font's own height (ascent plus descent, rounded up) |
| `CURSOR_THICKNESS` | 2 | Bar and underline cursors |

## Screens

- **A1, tabs**: the bar shows the tabs (prompt icon, label, X), the + button with its tooltip
  ("New tab", Ctrl Shift T), and at the right the agent usage and settings buttons, then the
  window controls (Linux and Windows) or the traffic lights at the left (macOS).
- **A4, one tab**: the bar always shows, with the single tab (no close button), the new tab
  button and the profiles chevron, so nothing moves when the second tab opens.
- **F, Settings**: telaio's Settings dialog. General: theme (Dark, Light, System), font and size,
  cursor (Block, Bar, Underline), paste images, language. About: version, libghostty-vt
  version, privacy line.
- **F4, Settings > translucent background**: the opacity slider (30 % to 100 %), blur (a switch,
  or Windows 11's materials None, Acrylic, Mica and Mica Alt), cells with their own background,
  and on Linux a note on which compositors blur. Only the terminal is translucent: the tab bar
  and the active tab stay opaque.
- **M1, W1, U, profiles menu**: the chevron next to + (only with several profiles) opens every
  profile with its chip (`ProfileColor`: indigo, green, blue, yellow, gray from the palette's
  accent, success, info, warning and fg_subtle), its tag (WSL or the start program), "default"
  and its shortcut keys, then "Configure profiles…".
- **P1, Settings > Profiles**: detected profiles (eye to hide, default badge) and the user's,
  edited in a form (name, shell, start folder, start command, color, shortcut, default).
- **E, pasted image**: the success notification "Clipboard image pasted".
- **H2, agent usage**: in place of the terminals, with its own bar (back to the terminal,
  "Agents" and the period, the 7/30/90 days/All control, Esc). "Now" lists the tabs running
  Claude Code (Working while its log was written in the last 15 s); the totals compare with the
  period before (success up, danger down); the day chart draws input up in `border_hover` and
  output down in `accent`; the models share one bar (accent, info, success, warning,
  fg_subtle).
- **W2, profile picker**: Ctrl+Shift+Space (Cmd+Shift+Space on macOS) opens "New tab with…"
  over a scrim: every profile with its chip, the WSL tag, "default" and its number; arrows,
  Enter, a number, Esc, and the hints bar of telaio's modals.
- Tab labels: a user's profile is named by the profile; others by the program's title (a
  title that is a program path is ignored), or the shell and its folder.
- **G1, icon** (#91): `packaging/icons/tterm.svg`, the near black square with the white prompt
  and the indigo underscore, filling the canvas with Postino's corner radius; PNGs and the Windows
  `.ico` generated from it (`packaging/icons/README.md`).
- **A11, the active tab follows the terminal** (#92): it takes the background of its focused
  pane, as a program may have changed it (OSC 11), and its title, icon and close button take the
  light or the dark palette, whichever reads over that background (`palette_over`).
- **B1 and B2, find bar** (#93): 400 wide, 8 under the top and 20 from the right of the pane,
  `overlay` with a `border_strong` border. A field with the count inside, up, down and close.
  Matches are `#6b5200` with white text and the current one `#ffb224` with black text, in both
  modes. Without results the field and "No results" are in `danger`.
- **C, resize**: while the grid changes size, the `scrim` with a dashed `accent` frame on
  `accent_subtle` at 55% over the grid, "cols × rows" in the terminal font at 28 and
  "Columns × rows. What is left is shared out on both sides" in `accent_text`. It stays 150 ms
  after the last change and fades out in 150 ms.
- **D, drop overlay**: while files are dragged over a terminal, the `scrim` with a dashed
  `accent` frame on `accent_subtle` at 55%, the image's thumbnail (224 x 140), its name, size
  and a PNG's dimensions, "Drop to paste the image" (or the path) and "The path is typed on the
  command line" in `accent_text`. Dropping types the paths as the tab's shell reads them: single
  quotes for POSIX shells, `/mnt/<drive>/...` in WSL, double quotes in cmd and PowerShell.

## Typography

- Interface: Geist 13 from telaio.
- Terminal: the `font` setting, CaskaydiaCove Nerd Font Mono 12 pt by default (#35, board T2).
  CaskaydiaCove Nerd Font Mono, JetBrains Mono, Fira Code and Noto Sans Mono are bundled
  (`theme/fonts.rs`, OFL 1.1), Geist Mono comes from telaio; the searchable select lists them
  first, then every font installed. Symbols Nerd Font Mono (MIT) is bundled as the fallback of
  every terminal font, so the Nerd Font icons show with any of them. Ligatures are on.
