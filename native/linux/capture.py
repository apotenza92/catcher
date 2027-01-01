"""One Quick Capture handoff. Only invoke the verified composer's Send button."""

import json
import os
import re
from pathlib import Path
import subprocess
import sys
import time
from urllib.parse import urlsplit

import gi

gi.require_version("Atspi", "2.0")
gi.require_version("Gtk", "4.0")
gi.require_version("Gdk", "4.0")
from gi.repository import Atspi as A, Gdk, GLib, Gtk

A.set_timeout(350, 600)
APPS = (
    ("t3-code", "t3-code-nightly", "com.t3tools.t3code"),
    ("chatgpt", "com.openai.chatgpt"),
    ("claude-desktop", "claude"),
    ("hermes-agent", "hermes", "com.nousresearch.hermes-bundled"),
)
LABELS = (
    ("new thread",),
    ("ask chatgpt", "ask anything", "message chatgpt"),
    (
        "write your prompt to claude",
        "message claude",
        "how can i help",
        "reply to claude",
    ),
    ("message hermes",),
)
SEND = (
    ("submit message", "send message"),
    ("send", "send prompt", "send message"),
    ("send message", "send"),
    ("send",),
)


def require(ok):
    if not ok:
        raise SystemExit(1)


def wait(seconds):
    end = time.monotonic() + seconds
    while time.monotonic() < end:
        GLib.MainContext.default().iteration(False)
        time.sleep(0.003)


def state(node, flag):
    node.clear_cache()
    return node.get_state_set().contains(flag)


def walk(root, limit=300, depth=18):
    todo = [(root, depth)]
    while todo and limit:
        node, left = todo.pop()
        limit -= 1
        yield node
        if left and node.get_role() not in (A.Role.LIST_ITEM, A.Role.TABLE_CELL):
            for i in range(min(node.get_child_count(), limit)):
                child = node.get_child_at_index(i)
                if child:
                    todo.append((child, left - 1))


def active():
    for app in walk(A.get_desktop(0), 256, 1):
        if app.get_role() != A.Role.APPLICATION:
            continue
        for i in range(app.get_child_count()):
            window = app.get_child_at_index(i)
            if window and state(window, A.StateType.ACTIVE):
                return app, window
    return None, None


def native(app, target):
    return (
        app.get_name().lower()
        in (
            ("t3 code", "t3 code (nightly)", "t3-code", "t3-code-nightly"),
            ("chatgpt",),
            ("claude", "claude-desktop"),
            ("hermes agent", "hermes", "hermes-agent"),
        )[target]
    )


def web_origin(node, target):
    for _ in range(40):
        if not node:
            break
        if node.get_role() == A.Role.DOCUMENT_WEB:
            url = urlsplit(node.get_document_attribute_value("DocURL") or "")
            return (
                url.scheme == "https"
                and url.hostname == ("", "chatgpt.com", "claude.ai")[target]
                and url.path.rstrip("/") == ("", "", "/new")[target]
            )
        node = node.get_parent()
    return False


def text(field):
    return A.Text.get_text(field, 0, -1).replace("\r\n", "\n")


def composer(window, target, web):
    for node in walk(window, 1200, 45):
        if node.get_role() not in (A.Role.TEXT, A.Role.ENTRY, A.Role.PARAGRAPH):
            continue
        if not state(node, A.StateType.EDITABLE):
            continue
        attrs = node.get_attributes()
        label = " ".join(
            (
                node.get_name() or "",
                node.get_description() or "",
                attrs.get("placeholder-text", ""),
            )
        ).lower()
        if (
            any(s in label for s in LABELS[target])
            or (web and attrs.get("id") == "prompt-textarea")
        ) and (not web or web_origin(node, target)):
            if not state(node, A.StateType.FOCUSED):
                node.grab_focus()
                return None
            return node
    return None


def chord(*keys):
    if os.environ.get("WAYLAND_DISPLAY"):
        args = ["wtype"]
        for key in keys[:-1]:
            args += ["-M", key]
        args += ["-k", keys[-1]]
        for key in reversed(keys[:-1]):
            args += ["-m", key]
    else:
        args = ["xdotool", "key", "--clearmodifiers", "+".join(keys)]
    subprocess.run(args, check=True, timeout=3)


def controls(field, target):
    root = field
    names, send, busy = [], None, False
    for level in range(7):
        root = root.get_parent()
        if not root or root.get_role() in (
            A.Role.FRAME,
            A.Role.DOCUMENT_WEB,
            A.Role.APPLICATION,
        ):
            break
        names, send, busy = [], None, False
        for node in walk(root, 100, 10):
            role = node.get_role()
            if role in (A.Role.PROGRESS_BAR, A.Role.ALERT) or state(
                node, A.StateType.BUSY
            ):
                busy = True
            if role != A.Role.PUSH_BUTTON:
                continue
            name = node.get_name() or ""
            if name.lower().startswith("remove "):
                names.append(name[7:])
            if name.lower() in SEND[target] and state(node, A.StateType.ENABLED):
                if send:
                    busy = True
                send = node
        if send and (target != 2 or names or level >= 3):
            break
    return names, send, busy


def matches(names, expected, draft, value, target):
    pending = list(expected)
    for name in names:
        for original in pending:
            if (
                name == original
                or (
                    target == 3
                    and original == "image.png"
                    and re.fullmatch(r"image_[a-f0-9]{6}\.png", name)
                )
                or (
                    target == 2
                    and name.partition("_")[0].isdigit()
                    and name.partition("_")[2] == original
                )
                or (
                    target == 1
                    and Path(original).suffix.lower() in (".jpg", ".jpeg", ".png")
                    and name == Path(original).stem + ".webp"
                )
            ):
                pending.remove(original)
                break
        else:
            return False
    annotated = draft + "".join(" \n\n" + name for name in names) + " "
    return not pending and (
        value in (draft, draft + "\n") or (target == 0 and names and value == annotated)
    )


def deliver(target, draft, files):
    Gtk.init()
    clip = Gdk.Display.get_default().get_clipboard()
    changed = []
    web = False
    for entry in APPS[target]:
        if (
            subprocess.run(
                ["gtk-launch", entry], timeout=5, stderr=subprocess.DEVNULL
            ).returncode
            == 0
        ):
            break
    else:
        require(target in (1, 2))
        web = True
        subprocess.Popen(
            ["xdg-open", ("", "https://chatgpt.com/", "https://claude.ai/new")[target]],
            stdin=subprocess.DEVNULL,
            stdout=subprocess.DEVNULL,
            stderr=subprocess.DEVNULL,
        )
    deadline = time.monotonic() + 22
    started = web
    main_tab = None
    while time.monotonic() < deadline:
        wait(0.12)
        app, window = active()
        if not window or (not web and not native(app, target)):
            continue
        if target == 3 and not started:
            zone = os.environ.get("CATCHER_HERMES_ZONE")
            tabs = [
                tab
                for tab in walk(window, 1800, 24)
                if tab.get_role() == A.Role.PAGE_TAB
                and state(tab, A.StateType.SELECTED)
                and (not zone or tab.get_name() == zone)
            ]
            if len(tabs) != 1:
                continue
            main_tab = tabs[0]
            started = True
        if not started:
            chord(*(("ctrl", "alt", "n") if target == 0 else ("ctrl", "n")))
            started = True
            wait(0.35)
        if target == 3 and not state(main_tab, A.StateType.SELECTED):
            continue
        field = composer(window, target, web)
        if field and not text(field).strip():
            break
    else:
        raise SystemExit(1)

    def verify():
        require(
            (
                target != 3
                or (
                    state(main_tab, A.StateType.SELECTED)
                    and (not zone or main_tab.get_name() == zone)
                )
            )
            and not changed
            and state(window, A.StateType.ACTIVE)
            and state(field, A.StateType.FOCUSED)
            and state(field, A.StateType.EDITABLE)
            and (not web or web_origin(field, target))
        )

    wayland = bool(os.environ.get("WAYLAND_DISPLAY"))
    # A background GTK client cannot normally request the Wayland selection.
    # wl-clipboard uses the compositor's data-control protocol when available.
    if wayland:
        data = [
            subprocess.check_output(["wl-paste", "--no-newline"], timeout=2).decode()
        ]
    else:
        data = []
        handler = clip.connect("changed", lambda *_: changed.append(True))
        clip.read_text_async(
            None, lambda cb, result: data.append(cb.read_text_finish(result))
        )
        for _ in range(100):
            if data:
                break
            wait(0.012)
    require(data == [draft or files[0].name])
    verify()
    require(not controls(field, target)[0] and not text(field).strip())
    if draft:
        verify()
        chord("ctrl", "v")
        for _ in range(50):
            wait(0.04)
            verify()
            if text(field) in (draft, draft + "\n"):
                break
        else:
            raise SystemExit(1)
    expected = [p.name for p in files]
    if files:
        verify()
        if len(files) == 1 and files[0].suffix.lower() == ".png":
            mime, payload = "image/png", files[0].read_bytes()
            expected = ["image.png"]
        else:
            mime = "text/uri-list"
            payload = "".join(p.as_uri() + "\r\n" for p in files).encode()
        verify()
        if wayland:
            subprocess.run(
                ["wl-copy", "--type", mime], input=payload, check=True, timeout=4
            )
        else:
            provider = Gdk.ContentProvider.new_for_bytes(mime, GLib.Bytes.new(payload))
            clip.disconnect(handler)
            require(clip.set_content(provider))
            clip.connect("changed", lambda *_: changed.append(True))
        verify()
        chord("ctrl", "v")
    deadline = time.monotonic() + (30 if files else 4)
    ready = None
    while time.monotonic() < deadline:
        wait(0.08)
        verify()
        names, button, busy = controls(field, target)
        if (
            busy
            or not button
            or not matches(names, expected, draft, text(field), target)
        ):
            ready = None
            continue
        if files and ready is None:
            ready = time.monotonic()
            continue
        if files and time.monotonic() - ready < 0.25:
            continue
        verify()
        require(
            state(button, A.StateType.ENABLED)
            and button.get_n_actions()
            and button.do_action(0)
        )
        for _ in range(50):
            wait(0.07)
            if (
                state(window, A.StateType.ACTIVE)
                and state(field, A.StateType.FOCUSED)
                and not text(field).strip()
                and not controls(field, target)[0]
            ):
                return
        break
    raise SystemExit(1)


if __name__ == "__main__":
    if sys.argv[1:] == ["--destinations"]:
        try:
            from gi.repository import GioUnix as Gio
        except ImportError:
            from gi.repository import Gio
        from shutil import which

        def installed(names):
            if not which("gtk-launch"):
                return None
            for name in names:
                try:
                    app = Gio.DesktopAppInfo.new(name + ".desktop")
                except TypeError:  # PyGObject raises for a missing desktop entry.
                    continue
                if app and not app.get_is_hidden() and which(app.get_executable() or ""):
                    return app.get_filename()
            return None

        print(json.dumps([installed(names) for names in APPS]))
        sys.exit(0)
    request = json.load(sys.stdin)
    deliver(request["target"], request["draft"], [Path(f) for f in request["files"]])
