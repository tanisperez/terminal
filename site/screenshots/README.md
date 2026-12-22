# Website screenshots

`capture.sh` regenerates the screenshots of the website into `site/img/` as WebP, one light and one
dark version of each: `hero`, `profiles`, `usage`, `panes` and `colors`, and
`og.png`, the image of shared links, from the dark `hero`. Run it with
`make screenshots`, or give step names to run only those (`capture.sh panes colors`), and
`THEMES=dark` to take one theme. It is Postino's `site/screenshots/capture.sh`, adapted.

## What it does

- Makes a demo home in a temporary folder: three projects under `~/dev`, a `.bashrc` with a
  short prompt (`demo/bashrc`), canned output for each project (`demo/show.sh`), a fake `claude`
  (a copy of `sleep`, so the usage screen finds an agent running) and 60 days of made up Claude
  Code logs (`demo/usage.py`, usage numbers only). The app runs with `HOME` set there, so no
  path, user or machine name of yours shows.
- Launches `target/debug/tterm` (built with `cargo build` if missing; `TTERM_BIN` picks another
  binary) in a headless sway at 1.5x, 1200 x 750, with an isolated config, state and cache, so
  your real settings are never touched. The UI is in English, the font CaskaydiaCove Nerd Font
  Mono. Nothing shows on the desktop, and its keyboard and mouse stay free.
- Opens what it can with the `TTERM_OPEN` debug hook (Settings, Colors), and virtual keys
  and clicks for the rest: the profiles chevron, the usage button and the pane shortcuts. Click
  coordinates are screenshot pixels, shadow included.
- Makes sway announce the minimize and maximize buttons, as KDE and GNOME do
  (`demo/window-buttons.c`).
- Captures the window with `grim` over a black and a white window (`demo/backdrop.py`), which gives
  the transparency of the shadow and the corners (`demo/unmatte.py`), and converts it with
  ImageMagick. `OUT=<folder>` writes the images somewhere else, to check them first.

## Requirements

- Linux, with `sway`, `wtype`, `grim`, a C compiler and the headless sway helpers in
  `~/.local/share/wl-test/`. No other headless sway of those helpers may be running.
- `python3` with GTK 4 (PyGObject), NumPy and Pillow, and ImageMagick (`magick`) built with WebP
  support.

It takes a little over a minute.
