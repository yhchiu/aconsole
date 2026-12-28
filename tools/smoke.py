"""Synthetic desktop checks. Run inside a disposable Xvfb display."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time

binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/aconsole"

def run(*args):
    return subprocess.check_output(args, timeout=10)

def key(*keys):
    run("xdotool", "key", "--delay", "35", *keys)
    time.sleep(.45)

def clipboard(kind="UTF8_STRING"):
    return run("xclip", "-selection", "clipboard", "-o", "-target", kind)

def smoke(lang):
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "aconsole"
        config.mkdir()
        (config / "aconsole.toml").write_text(f"""
[ui]
language = "{lang}"
[shell]
program = "/bin/sh"
args = ["-c", "printf 'abc<123>'; exec /bin/cat"]
[window]
initial_columns = 80
initial_rows = 24
[keys]
copy_tab = "Ctrl+Shift+D"
""")
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root)
        with subprocess.Popen([binary], env=env) as p:
            try:
                window = run("xdotool", "search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                run("xdotool", "windowfocus", window)
                time.sleep(3)
                key("ctrl+shift+m", "Right", "Escape")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>"
                # The context menu consumes navigation without pasting or typing.
                run("xdotool", "mousemove", "--window", window, "200", "150", "click", "3")
                key("Down", "Escape", "ctrl+shift+d")
                assert clipboard() == b"abc<123>"
                key("ctrl+shift+a", "ctrl+shift+3")
                assert b"abc&lt;123&gt;" in clipboard("text/html")
                assert clipboard() == b"abc<123>"
                key("Escape", "ctrl+shift+v")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>abc<123>"
                run("xdotool", "keydown", "ctrl+shift", "click", "3", "keyup", "ctrl+shift")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>" * 4
                key("ctrl+shift+t")
                key("ctrl+shift+w", "Return")
                key("ctrl+shift+w", "Right", "Return")
                key("ctrl+shift+d")
                assert clipboard() == b"abc<123>" * 4
                key("ctrl+shift+w", "Right", "Return")
                assert p.wait(timeout=5) == 0
                print(lang, "ok")
            finally:
                if p.poll() is None:
                    p.terminate()

def session_exit(lang):
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "config.toml"
        source = f"""
[ui]
language = "{lang}"
[shell]
program = "/bin/sh"
args = ["-c", "exit 0"]
[tabs]
close_on_exit = "never"
"""
        config.write_text(source)
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root)
        script = r"printf '\033]2;ready\007'; read line; printf FINAL; exit 7"
        with subprocess.Popen([binary, "--config", config, "-e", "/bin/sh", "-c", script],
                              env=env) as app:
            try:
                window = run("xdotool", "search", "--sync", "--pid", str(app.pid)).splitlines()[0]
                run("xdotool", "windowfocus", window)

                def title(expected):
                    deadline = time.monotonic() + 8
                    while time.monotonic() < deadline:
                        actual = run("xdotool", "getwindowname", window).decode()
                        if expected in actual:
                            return
                        time.sleep(.05)
                    raise AssertionError((expected, actual))

                message = ("Session ended (exit code {}). Press Enter to restart or Ctrl+D to close."
                           if lang == "en" else "工作階段已結束（結束碼 {}），按 Enter 重新啟動，按 Ctrl+D 關閉。")
                def hold_ctrl_d(expected_code):
                    run("xdotool", "keydown", "ctrl+d")
                    try:
                        title(message.format(expected_code))
                        time.sleep(1.2)  # Allow X11 keyboard auto-repeat on the retained tab.
                        title(message.format(expected_code))
                    finally:
                        run("xdotool", "keyup", "ctrl+d")

                title("ready")
                hold_ctrl_d(7)  # EOF ends the shell, but must not close its tab.
                key("ctrl+shift+a")
                assert b"FINAL" in clipboard()
                key("Escape", "Escape")
                title(message.format(7))
                key("ctrl+shift+t")
                title(message.format(0))
                hold_ctrl_d(7)  # A new press closes only the second tab.
                key("Return")
                title("ready")
                if lang == "en":
                    config.write_text(source.replace('"never"', '"always"'))
                    title("Settings reloaded")
                    key("Return")
                else:
                    key("Return")
                    title(message.format(7))
                    key("ctrl+d")
                assert app.wait(timeout=5) == 0
                print(lang, "EOF, hold Ctrl+D, Escape, restart and last tab ok")
            finally:
                if app.poll() is None:
                    app.terminate()


for locale in ("en", "zh-TW"):
    smoke(locale)
    session_exit(locale)


def local_mouse_actions():
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "mouse.toml"
        defaults = "[ui]\nlanguage='en'\n[mouse]\nkeep_right_click=true\nkeep_middle_click=true\n"
        config.write_text(defaults)
        received = Path(root) / "input"
        # Ask for SGR drag reporting and bracketed paste before announcing readiness.
        script = (r"stty raw -echo; printf 'abcdefghi\033[?1002h\033[?1006h\033[?2004h\033]2;ready\007'; "
                  r'exec cat > "$1"')
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root, WINIT_X11_SCALE_FACTOR="1")
        with subprocess.Popen([binary, "--config", config, "-e", "/bin/sh", "-c",
                               script, "fixture", received], env=env) as app:
            try:
                window = run("xdotool", "search", "--sync", "--all", "--onlyvisible",
                             "--pid", str(app.pid), "--name", "ready").splitlines()[0]
                run("xdotool", "windowfocus", window)
                # Shift starts a local drag, then grows it at either end under SGR reporting.
                run("xdotool", "keydown", "Shift", "mousemove", "--window", window, "31", "46",
                    "mousedown", "1", "mousemove", "--window", window, "59", "46", "mouseup", "1")
                time.sleep(.2)
                assert clipboard() == b"cde"
                for x, expected in [("79", b"cdefg"), ("11", b"abcdefg")]:
                    run("xdotool", "mousemove", "--window", window, x, "46", "click", "1")
                    assert clipboard() == expected
                run("xdotool", "keyup", "Shift")
                assert received.read_bytes() == b""
                subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"sample", check=True)
                run("xdotool", "mousemove", "--window", window, "200", "150", "click", "3")
                key("Down", "Escape")
                assert received.read_bytes() == b""
                run("xdotool", "click", "2")
                deadline = time.monotonic() + 5
                while not received.read_bytes() and time.monotonic() < deadline:
                    time.sleep(.05)
                key("x")
                pasted = b"\x1b[200~sample\x1b[201~x"
                assert received.read_bytes() == pasted

                config.write_text(defaults + "right_click='none'\nmiddle_click='menu'\n")
                run("xdotool", "search", "--sync", "--all", "--pid", str(app.pid),
                    "--name", "Settings reloaded")
                run("xdotool", "click", "3")
                key("y")  # A disabled right click must leave the terminal ready for input.
                run("xdotool", "click", "2")
                key("Down", "Escape", "z")  # Only the last key should pass the menu.
                assert received.read_bytes() == pasted + b"yz"
                print("local paste, menu and no action with mouse reporting ok")

                # If a completed local selection survives, it swallows Escape.
                expected = pasted + b"yz"
                for action in ("click", "x"):
                    run("xdotool", "keydown", "Shift", "mousemove", "--window", window, "31", "46",
                        "mousedown", "1", "mousemove", "--window", window, "59", "46",
                        "mouseup", "1", "keyup", "Shift")
                    time.sleep(.2)
                    assert clipboard() == b"cde"
                    if action == "click":
                        run("xdotool", "mousemove", "--window", window, "31", "46", "click", "1")
                        expected += b"\x1b[<0;3;1M\x1b[<0;3;1m"
                    else:
                        key("x")
                        expected += b"x"
                    key("Escape")
                    expected += b"\x1b"
                    assert received.read_bytes() == expected
                    assert clipboard() == b"cde"
                print("Shift selection clears on reported click and typing ok")
            finally:
                app.terminate()


local_mouse_actions()


def reload_and_restore():
    import tomllib
    with tempfile.TemporaryDirectory() as root:
        file = Path(root) / "custom.toml"
        mapping = Path(root) / "keys.toml"
        config = """
[window]
remember = true
[general]
keymap_file = 'keys.toml'
[profiles.demo]
program = '/bin/cat'
[keys]
copy_tab = 'F7'
"""
        file.write_text(config)
        mapping.write_text("[keys]\ncopy_screen='F6'")
        env = dict(os.environ, XDG_RUNTIME_DIR=root)
        command = [binary, "--config", file, "--title", "Synthetic",
                   "--profile", "demo", "--working-directory", root, "-e", "/bin/sh", "-c",
                   "printf '%s' \"$1\"; exec /bin/cat", "fixture", "--flag two"]
        for first in (True, False):
            with subprocess.Popen(command, env=env) as p:
                try:
                    window = run("xdotool", "search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                    run("xdotool", "windowfocus", window)
                    time.sleep(3)
                    assert b"Synthetic" in run("xdotool", "getwindowname", window)
                    if first:
                        run("xdotool", "windowsize", window, "720", "480")
                        key("F7")
                        assert clipboard() == b"--flag two"
                        key("x")
                        mapping.write_text("[keys]\ncopy_screen='F7'")
                        time.sleep(.8)
                        key("F6")
                        assert clipboard() == b"--flag twox"
                        mapping.write_text("[keys]\ncopy_screen='F8'")
                        file.write_text(config + "\n[cursor]\nshape='bar'\nblink=true\n")
                        time.sleep(.8)
                        key("y", "F8")
                        assert clipboard() == b"--flag twoxy"
                        key("ctrl+shift+i", "ctrl+shift+i", "F11", "F11")
                        run("xdotool", "windowsize", window, "720", "480")
                    else:
                        assert b"720x480" in run("xdotool", "getwindowgeometry", window)
                    key("ctrl+shift+w", "Right", "Return")
                    assert p.wait(timeout=5) == 0
                    geo = tomllib.loads((file.parent / "aconsole-window.toml").read_text())
                    assert set(geo) <= {"width", "height", "pos", "dpi", "maximized"}
                    assert geo["maximized"] is False
                    assert (geo["width"], geo["height"]) == (720, 480)
                finally:
                    if p.poll() is None:
                        p.terminate()
        print("launch, reload and restore ok")

reload_and_restore()


def unavailable_display():
    # Restrict the loader to an empty Vulkan driver list on this desktop only.
    with tempfile.TemporaryDirectory() as root:
        env = dict(os.environ, XDG_RUNTIME_DIR=root, XDG_CONFIG_HOME=root,
                   WGPU_BACKEND="vulkan", VK_DRIVER_FILES=os.devnull,
                   VK_ICD_FILENAMES=os.devnull)
        for lang in ("en", "zh-TW"):
            config = Path(root) / "test.toml"
            config.write_text(f'[ui]\nlanguage="{lang}"')
            with subprocess.Popen([binary, "--config", config,
                                   "-e", "/bin/cat"], env=env) as app:
                try:
                    w = run("xdotool", "search", "--sync", "--pid", str(app.pid)).splitlines()[0]
                    run("xdotool", "windowfocus", w)
                    for event in ("x", "F5", "Return"):
                        key(event)
                        assert b"F5" in run("xdotool", "getwindowname", w)
                        assert app.poll() is None
                finally:
                    app.terminate()
        print("unavailable display and retry ok")


unavailable_display()


def sync_input():
    """Check the independent raw PTYs after switching, canceling and reordering."""
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "sync.toml"
        config.write_text(r"""
[shell]
program = "/bin/sh"
args = ["-c", 'stty raw -echo; exec cat > "$XDG_CONFIG_HOME/tab-$$"']
[keys]
sync_input = "F6"
sync_off = "F7"
sync_all = "F8"
sync_selected = "F9"
[window]
initial_columns = 80
initial_rows = 24
[cursor]
blink = false
""")
        seen = set()

        def receiver():
            deadline = time.monotonic() + 5
            while time.monotonic() < deadline:
                new = set(Path(root).glob("tab-*")) - seen
                if new:
                    path, = new
                    seen.add(path)
                    return path
                time.sleep(.05)
            raise AssertionError("no new PTY")

        env = dict(os.environ, XDG_CONFIG_HOME=root, XDG_RUNTIME_DIR=root,
                   WINIT_X11_SCALE_FACTOR="1")
        with subprocess.Popen([binary, "--config", config], env=env) as app:
            try:
                window = run("xdotool", "search", "--sync", "--pid", str(app.pid)).splitlines()[0]
                run("xdotool", "windowfocus", window)
                a = receiver()
                key("ctrl+shift+t")
                b = receiver()
                key("ctrl+shift+t")
                c = receiver()
                # The empty profile submenu is disabled in this fixture.
                menu = ("ctrl+shift+m", "Down", "Down", "Down", "Right")
                key("alt+1", "a", *menu, "Down", "Down", "Return", "Up", "space", "Return")
                key("b", "alt+3", "c", "alt+2", "d")
                key(*menu, "Down", "Down", "Return", "space", "Escape", "e", "alt+1")
                # Drag A past C. The new order is B, C, A. A remains active.
                run("xdotool", "mousemove", "--window", window, "75", "15", "mousedown", "1",
                    "mousemove", "--window", window, "120", "16",
                    "mousemove", "--window", window, "580", "16", "mouseup", "1")
                key("f", "alt+1", "g", "alt+2", "h")
                subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"one\ntwo", check=True)
                key("ctrl+shift+v")
                key("Escape")
                assert [p.read_bytes() for p in (a, b, c)] == [b"abcfh", b"deg", b"bcfh"]
                key(*menu, "Down", "Return", "i", "ctrl+shift+t")
                d = receiver()
                key("j", *menu, "Return", "k")
                assert [p.read_bytes() for p in (a, b, c, d)] == [
                    b"abcfhij", b"degij", b"bcfhij", b"jk"
                ]
                # Cancel both pickers, then select D and the first tab (B).
                key("F8", "l", "F6", "Escape", "m", "F9", "space", "Escape", "n")
                key("F9", "Down", "space", "Return", "o", "F7", "p")
                key("ctrl+shift+F12", "F8", "ctrl+shift+F12", "q")
                assert [p.read_bytes() for p in (a, b, c, d)] == [
                    b"abcfhijlmn", b"degijlmno", b"bcfhijlmn", b"jklmnop\x1b[19~q"
                ]
                assert run("xdotool", "getwindowfocus").strip() == window
                print("sync input, cancellation, membership, new tabs and shortcuts ok")
            finally:
                app.terminate()


sync_input()


def snippets(lang):
    """Compare both raw PTYs with the complete sequence, including later typing."""
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "test.toml"
        config.write_text(f"""
[ui]
language = "{lang}"
[shell]
program = "/bin/sh"
args = ["-c", 'stty raw -echo; exec cat > "$XDG_CONFIG_HOME/tab-$$"']
[cursor]
blink = false
[keys]
snippets = "F7"
""")
        catalog = Path(root) / "test.toml.snippets"
        catalog.mkdir()
        unit = "git status{Enter}{Ctrl+C}clear{Enter}{Esc}:wq{Enter}{Up}{Backspace}{Alt+B}"
        encoded = b"git status\r\x03clear\r\x1b:wq\r\x1b[A\x7f\x1bb"
        items = [
            ("Literal", "demo{Enter}", False),
            ("Stop", unit + "{{Enter}}", True),
            ("Limit", unit * 512, True),  # 4,096 strokes across multiple writer wakes.
            ("Invalid", unit + "{Typo}", True),
        ]
        with (catalog / "index.toml").open("w") as out:
            print(f"revision = {len(items)}", file=out)
            for i, (name, body, special) in enumerate(items, 1):
                flag = str(special).lower()
                print(f'[[items]]\nname="{name}"\ncategory="Demo"\nspecial={flag}\n'
                      f'confirm={flag}\nid={i}\nversion={i}', file=out)
                (catalog / f"{i}-{i}.txt").write_text(body)
        env = dict(os.environ, XDG_CONFIG_HOME=root, XDG_RUNTIME_DIR=root)
        with subprocess.Popen([binary, "--config", config], env=env) as app:
            try:
                window = run("xdotool", "search", "--sync", "--pid", str(app.pid)).splitlines()[0]
                run("xdotool", "windowfocus", window)
                key("ctrl+shift+t")
                receivers = list(Path(root).glob("tab-*"))
                assert len(receivers) == 2
                key("ctrl+shift+m", "Down", "Down", "Down", "Right", "Down", "Return")
                subprocess.run(["xclip", "-selection", "clipboard", "-i"],
                               input=b"unchanged", check=True)
                key("ctrl+shift+m", "Right", "Down", "Down", "Return")
                key("s", "t", "o", "Return")
                key("Return")  # Confirmation defaults to Cancel.
                key("F7")
                key("Up", "Return")  # Invalid suffix, no partial delivery.
                assert all(not p.read_bytes() for p in receivers)
                for word in ("sto", "lim"):
                    key("F7")
                    key(*word, "Return")
                    key("Right", "Return")
                key("alt+1", "F7")
                key("Return")  # Plain text, now sourced by the other tab.
                key("x")
                expected = encoded + b"{Enter}" + encoded * 512 + b"demo{Enter}x"
                assert all(p.read_bytes() == expected for p in receivers)
                assert clipboard() == b"unchanged"
                assert run("xdotool", "getwindowfocus").strip() == window
                print(lang, "snippet validation, cancellation and ordered PTY delivery ok")
            finally:
                app.terminate()


for locale in ("en", "zh-TW"):
    snippets(locale)
