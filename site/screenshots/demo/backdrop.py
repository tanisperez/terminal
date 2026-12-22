#!/usr/bin/env python3
"""A plain window behind the app, for capture.sh: black, or white after SIGUSR1 (and back)."""

import signal

import gi

gi.require_version("Gdk", "4.0")
gi.require_version("Gtk", "4.0")
from gi.repository import Gdk, GLib, Gtk  # noqa: E402

white = False
css = Gtk.CssProvider()


def paint():
    css.load_from_string("window { background: %s; }" % ("#fff" if white else "#000"))


def toggle():
    global white
    white = not white
    paint()
    return GLib.SOURCE_CONTINUE


def activate(app):
    paint()
    Gtk.StyleContext.add_provider_for_display(
        Gdk.Display.get_default(), css, Gtk.STYLE_PROVIDER_PRIORITY_USER
    )
    Gtk.ApplicationWindow(application=app, decorated=False).present()


app = Gtk.Application(application_id="codes.tanis.backdrop")
app.connect("activate", activate)
GLib.unix_signal_add(GLib.PRIORITY_DEFAULT, signal.SIGUSR1, toggle)
app.run()
