#!/bin/bash
# Regenerates the website screenshots into site/img/ (WebP, light and dark). The app opens in a
# headless sway at 1.5x (the wl-test helpers) and grim captures its window with its shadow, so
# nothing shows on the desktop and its keyboard and mouse stay free.
# Usage: capture.sh [STEP...], every step when none is given. Steps: hero, profiles, usage,
# panes, colors. THEMES="dark" limits the themes. See README.md here for the requirements.
set -u

HERE="$(cd "$(dirname "$0")" && pwd)"
ROOT="$(cd "$HERE/../.." && pwd)"
# TTERM_BIN picks the binary, target/debug/tterm by default.
BIN="${TTERM_BIN:-$ROOT/target/debug/tterm}"
OUT="${OUT:-$ROOT/site/img}"
SCALE=1.5
WL_TEST="$HOME/.local/share/wl-test"
WORK="$(mktemp -d)"
# The app runs with HOME pointing here, so the paths it shows read "~/dev/terminal".
HOME_DIR="$WORK/home"

cleanup() {
    [ -n "${APP_PID:-}" ] && kill "$APP_PID" 2>/dev/null
    [ -n "${BACKDROP_PID:-}" ] && kill "$BACKDROP_PID" 2>/dev/null
    [ -n "${SWAYSOCK_OURS:-}" ] && "$WL_TEST/stop.sh"
    rm -rf "$WORK"
}
trap cleanup EXIT INT TERM

die() { echo "capture.sh: $*" >&2; exit 1; }

for tool in sway swaymsg wtype grim magick python3 cc; do
    command -v "$tool" >/dev/null || die "missing required tool: $tool"
done
[ -x "$WL_TEST/start.sh" ] || die "missing the headless sway helpers in $WL_TEST"
# start.sh replaces the running headless sway, which may belong to another test.
if [ -f "$XDG_RUNTIME_DIR/wl-test.pid" ] && kill -0 "$(cat "$XDG_RUNTIME_DIR/wl-test.pid")" 2>/dev/null; then
    die "a headless sway is already running, stop it with $WL_TEST/stop.sh"
fi
if [ ! -x "$BIN" ]; then
    (cd "$ROOT" && cargo build) || die "cargo build failed"
fi
mkdir -p "$OUT"

# The demo home: three projects, a short prompt, a fake `claude` (a copy of sleep, so the usage
# screen finds it running in a tab) and 30 days of made up agent logs.
make_home() {
    rm -rf "$HOME_DIR"
    mkdir -p "$HOME_DIR/dev/terminal" "$HOME_DIR/dev/postino" "$HOME_DIR/dev/telaio" "$HOME_DIR/bin"
    cp "$HERE/demo/bashrc" "$HOME_DIR/.bashrc"
    # The detected bash is a login shell, which reads .bash_profile.
    echo '. ~/.bashrc' > "$HOME_DIR/.bash_profile"
    cp "$HERE/demo/show.sh" "$HOME_DIR/bin/show"
    cp "$(command -v sleep)" "$HOME_DIR/bin/claude"
    python3 "$HERE/demo/usage.py" "$HOME_DIR"
}

# settings THEME: the isolated settings.toml. Tabs run the detected bash, whose .bashrc prints the
# demo output, so they are named after their folder; two profiles fill the profiles menu.
settings() {
    local theme="$1"
    mkdir -p "$HOME_DIR/.config/tterm" "$HOME_DIR/.local/state"
    cat > "$HOME_DIR/.config/tterm/settings.toml" <<EOF
theme = "$theme"
language = "en"
font = "CaskaydiaCove Nerd Font Mono"
font_size = 12.0
check_updates = false
cursor_blink = false
default_profile = "bash"
${COLOR_THEMES:-}

[[profiles]]
name = "claude · telaio"
cwd = "~/dev/telaio"
startup = "claude 3600"
color = "indigo"
shortcut = 3

[[profiles]]
name = "ssh · server"
startup = "show"
color = "green"
EOF
    printf 'width = 1200.0\nheight = 750.0\nmaximized = false\n' > "$HOME_DIR/.config/tterm/window.toml"
    # This version already ran, so What's new does not open over the screenshots.
    sed -n 's/^version = "\(.*\)"/\1/p' "$ROOT/Cargo.toml" > "$HOME_DIR/.config/tterm/last-version.txt"
}

APP_PID=""

# window origin|region: the place of the app's window with its shadow (20 px on each side), as
# "x y" or as grim's "x,y WxH".
window() {
    swaymsg -t get_tree | python3 -c '
import json, sys
def walk(node):
    if node.get("pid") == int(sys.argv[1]):
        rect = node["rect"]
        rect = {"x": rect["x"] - 20, "y": rect["y"] - 20,
                "width": rect["width"] + 40, "height": rect["height"] + 40}
        form = "{x} {y}" if sys.argv[2] == "origin" else "{x},{y} {width}x{height}"
        print(form.format(**rect))
    for child in node["nodes"] + node["floating_nodes"]:
        walk(child)
walk(json.load(sys.stdin))' "$APP_PID" "$1"
}

# launch [VAR=value ...] -- [FOLDER ...]: starts tterm with the isolated home and waits for it.
# Coordinates of clicks are screenshot pixels, the shadow included (the bar is at y 65).
launch() {
    local vars=()
    while [ $# -gt 0 ] && [ "$1" != "--" ]; do vars+=("$1"); shift; done
    [ "${1:-}" = "--" ] && shift
    (cd "$HOME_DIR/dev/terminal" && exec env HOME="$HOME_DIR" \
        PATH="$HOME_DIR/bin:$PATH" SHELL=/bin/bash \
        XDG_CONFIG_HOME="$HOME_DIR/.config" XDG_STATE_HOME="$HOME_DIR/.local/state" \
        XDG_CACHE_HOME="$HOME_DIR/.cache" "${vars[@]}" \
        "$BIN" "$@" >"$WORK/app.log" 2>&1) &
    # Our own process, never another tterm that is open: quit_app kills it.
    APP_PID=$!
    local i
    for i in $(seq 1 40); do
        [ -n "$(window origin)" ] && break
        sleep 0.5
    done
    [ -n "$(window origin)" ] || die "the tterm window never appeared"
    sleep 3
}

quit_app() {
    [ -n "$APP_PID" ] && kill "$APP_PID" 2>/dev/null
    local i
    for i in $(seq 1 20); do kill -0 "$APP_PID" 2>/dev/null || break; sleep 0.25; done
    APP_PID=""
}

# pointer X Y: moves to a screenshot pixel.
pointer() {
    local origin
    read -r -a origin <<<"$(window origin)"
    ptr move "$(python3 -c "print(round(${origin[0]} + $1 / $SCALE))")" \
        "$(python3 -c "print(round(${origin[1]} + $2 / $SCALE))")"
    sleep 0.3
}

click() { pointer "$1" "$2"; ptr click; sleep 0.8; }

key() { keys "$@"; sleep 1.2; }

# Parks the pointer in the terminal, away from the bar, so no hover state is captured.
park() { pointer 1700 1000; }

# shot NAME THEME [keep]: captures the window into site/img/NAME-THEME.webp.
shot() {
    local name="$1" theme="$2"
    [ "${3:-}" = keep ] || park
    sleep 0.8
    # Over black and over white, to get the transparency of the shadow and the corners back.
    local region
    region=$(window region)
    grim -g "$region" "$WORK/black.png" || die "grim failed"
    kill -USR1 "$BACKDROP_PID"; sleep 0.5
    grim -g "$region" "$WORK/white.png" || die "grim failed"
    kill -USR1 "$BACKDROP_PID"
    python3 "$HERE/demo/unmatte.py" "$WORK/black.png" "$WORK/white.png" "$WORK/$name.png" \
        || die "unmatte.py failed"
    magick "$WORK/$name.png" -quality 85 -define webp:method=6 -define webp:alpha-quality=90 \
        "$OUT/$name-$theme.webp" || die "magick failed (no WebP support?)"
    echo "wrote $OUT/$name-$theme.webp"
}

step_hero() {
    settings "$1"
    launch -- "$HOME_DIR/dev/terminal" "$HOME_DIR/dev/postino" "$HOME_DIR/dev/telaio"
    shot hero "$1"
    # The image of shared links: the top of the dark window, without its shadow.
    if [ "$1" = dark ]; then
        magick "$WORK/hero.png" -crop 1800x945+30+30 +repage -background '#1b1c22' -flatten \
            -resize 1200x630 "$OUT/og.png" || die "magick failed"
        echo "wrote $OUT/og.png"
    fi
    quit_app
}

step_profiles() {
    settings "$1"
    launch -- "$HOME_DIR/dev/terminal" "$HOME_DIR/dev/postino"
    # The chevron after the + button, with two tabs of 200 px, in screenshot pixels.
    click 715 65
    shot profiles "$1" keep
    quit_app
}

step_usage() {
    settings "$1"
    launch TTERM_DEMO_CLAUDE=1 -- "$HOME_DIR/dev/terminal"
    # The usage button, before the shortcuts and settings buttons: the screen lists the tabs
    # running the (fake) agent when it opens.
    click 1555 65
    sleep 2
    shot usage "$1"
    quit_app
}

step_panes() {
    settings "$1"
    launch -- "$HOME_DIR/dev/terminal"
    key -M alt -M shift -k plus -m shift -m alt
    key -M alt -M shift -k underscore -m shift -m alt
    shot panes "$1"
    quit_app
}

step_colors() {
    # A theme in each mode shows the theme list off, instead of the default palette.
    COLOR_THEMES=$'color_theme = "Catppuccin Mocha"\ncolor_theme_light = "Catppuccin Latte"' settings "$1"
    launch TTERM_OPEN=settings-colors -- "$HOME_DIR/dev/terminal"
    shot colors "$1"
    quit_app
}

STEPS=("$@")
[ ${#STEPS[@]} -eq 0 ] && STEPS=(hero profiles usage panes colors)
make_home
cc -shared -fPIC -o "$WORK/window-buttons.so" "$HERE/demo/window-buttons.c" || die "cc failed"
# A copy of sway, since the loader ignores LD_PRELOAD for the installed one, which has capabilities.
mkdir "$WORK/bin" && cp "$(command -v sway)" "$WORK/bin/sway"
eval "$(PATH="$WORK/bin:$PATH" LD_PRELOAD="$WORK/window-buttons.so" "$WL_TEST/start.sh")"
SWAYSOCK_OURS=1
swaymsg -q "output HEADLESS-1 mode --custom 2400x1500 scale $SCALE" || die "sway did not start"
swaymsg -q 'no_focus [app_id="codes.tanis.backdrop"]'
swaymsg -q 'for_window [app_id="codes.tanis.backdrop"] floating disable'
python3 "$HERE/demo/backdrop.py" 2>/dev/null &
BACKDROP_PID=$!
for theme in ${THEMES:-dark light}; do
    for step in "${STEPS[@]}"; do
        "step_$step" "$theme"
    done
done
