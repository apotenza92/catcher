"""Offline GTK composer for a private Xvfb session."""

import gi
import sys
from pathlib import Path
from urllib.parse import urlsplit

gi.require_version("Gtk", "3.0")
from gi.repository import Gtk, Gdk, GLib

target = int(sys.argv[1])
GLib.set_application_name(["T3 Code", "ChatGPT", "Claude", "Hermes Agent"][target])
window = Gtk.Window(title="Catcher test")
box = Gtk.Box(orientation=Gtk.Orientation.VERTICAL)
window.add(box)
if target == 3:
    tabs = Gtk.Notebook()
    tabs.append_page(Gtk.Button(label="Test agent"), Gtk.Label(label="Test agent"))
    box.add(tabs)
field = Gtk.TextView()
field.get_accessible().set_name(
    [
        "Message New thread",
        "Ask ChatGPT",
        "Write your prompt to Claude",
        "Message Hermes",
    ][target]
)
box.add(field)
send = Gtk.Button(label=["Submit message", "Send", "Send message", "Send"][target])
box.add(send)
buf = field.get_buffer()
clip = Gtk.Clipboard.get(Gdk.SELECTION_CLIPBOARD)
clip.set_text("Catcher test", -1)
attached = []


def paste(view):
    if clip.wait_is_target_available(Gdk.Atom.intern("image/png", False)):
        data = clip.wait_for_contents(Gdk.Atom.intern("image/png", False))
        assert data.get_data().startswith(b"\x89PNG")
        names = ["image.png"]
    elif clip.wait_is_uris_available():
        names = [Path(urlsplit(uri).path).name for uri in clip.wait_for_uris()]
    else:
        return
    for name in names:
        button = Gtk.Button(label="Remove " + name)
        attached.append(button)
        box.add(button)
        button.show()
    send.set_sensitive(False)
    GLib.timeout_add(450, lambda: send.set_sensitive(True))
    view.stop_emission_by_name("paste-clipboard")


field.connect("paste-clipboard", paste)


def submit(_):
    print("SUBMIT", buf.get_text(*buf.get_bounds(), True), len(attached), flush=True)
    buf.set_text("")
    for button in attached:
        box.remove(button)


send.connect("clicked", submit)
window.show_all()
window.present()
field.grab_focus()
Gtk.main()
