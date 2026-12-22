"""Exercise preferences in a disposable X11 session with synthetic data."""
import os
from pathlib import Path
import subprocess
import sys
import tempfile
import time
import tomllib

sys.dont_write_bytecode = True
from bench import sample, xdo
from titlebar import wait_for

# Controls keep this position in windows at least 960 wide, the default.
MENU_BAR = 517, 169  # The show_menu_bar checkbox on the General page.


def key(*keys):
    xdo("key", "--delay", "50", *keys)
    time.sleep(.25)


def editors(pid):
    found = []
    for children in Path("/proc", str(pid), "task").glob("*/children"):
        try:
            for child in children.read_text().split():
                argv = Path("/proc", child, "cmdline").read_bytes().split(b"\0")
                if argv[1:3] == [b"--settings", b"--config"]:
                    found.append(child)
        except (FileNotFoundError, ProcessLookupError):
            continue
    return found


def wait_window(window, settings):
    pid = xdo("getwindowpid", window)
    deadline = time.monotonic() + 10
    while time.monotonic() < deadline:
        pids = editors(pid)
        assert len(pids) <= 1
        if settings and pids:
            editor = xdo("search", "--sync", "--onlyvisible", "--pid", pids[0])
            assert xdo("getwindowname", editor).endswith(("— Settings", "— 設定"))
            xdo("windowfocus", editor)
            time.sleep(.65)
            assert xdo("getwindowfocus") == editor
            return editor
        if not settings and not pids:
            xdo("windowfocus", window)
            time.sleep(.25)
            assert xdo("getwindowfocus") == window
            return window
        time.sleep(.05)
    raise AssertionError("Settings focus did not change")


def click(window, x, y):
    # Deliver motion, press and release across frames on software-rendered Xvfb.
    xdo("mousemove", "--window", window, str(x), str(y), "sleep", ".08",
        "mousedown", "1", "sleep", ".07", "mouseup", "1")
    time.sleep(.20)


def expect_unsaved(editor):
    wait_for(lambda: xdo("getwindowname", editor).endswith(
        ("— Unsaved settings", "— 尚未儲存的設定")), "unsaved settings dialog")


def editor_height(editor):
    geom = xdo("getwindowgeometry", "--shell", editor)
    return int(dict(line.split("=") for line in geom.splitlines())["HEIGHT"])


def edit(window, config, original):
    # Fixed Xvfb scale, 80 x 24 terminal. The settings page is independent
    # of the configured terminal typeface.
    geom = xdo("getwindowgeometry", "--shell", window)
    size = dict(line.split("=") for line in geom.splitlines())

    click(window, int(size["WIDTH"]) - 15, 10)  # Tab bar menu
    key("Left", "Left", "Return")
    editor = wait_window(window, True)
    click(editor, *MENU_BAR)  # Show menu bar
    key("Escape")
    expect_unsaved(editor)
    key("Return")  # Keep editing by default.
    assert wait_window(window, True) == editor
    click(editor, 213, editor_height(editor) - 20)  # Cancel
    expect_unsaved(editor)
    key("shift+Tab", "Return")  # Discard and close
    wait_window(window, False)
    assert config.read_text() == original

    key("F9")
    editor = wait_window(window, True)
    xdo("windowmove", editor, "160", "40")  # Keep the terminal partly visible.
    click(editor, 60, 123)  # Shortcuts
    click(editor, 300, 195)  # Find
    xdo("type", "--delay", "55", "about")
    click(editor, 588, 269)  # The only match
    xdo("type", "--delay", "55", "Ctrl+Shift+C")
    key("ctrl+s")
    wait_window(window, True)
    assert config.read_text() == original
    key("ctrl+a")
    subprocess.run(["xclip", "-selection", "clipboard", "-i"], input=b"F8", check=True)
    key("ctrl+v")
    time.sleep(.3)
    height = editor_height(editor)
    config.chmod(0o400)
    click(editor, 140, height - 20)  # Apply fails, keeping the draft
    wait_window(window, True)
    assert config.read_text() == original
    config.chmod(0o600)
    click(editor, 140, height - 20)  # Apply without closing
    assert wait_window(window, True) == editor
    edited = config.read_text()
    assert tomllib.loads(edited)["keys"]["about"] == "F8"
    assert edited.startswith("# hand edited")
    click(editor, 60, 56)  # General
    click(editor, *MENU_BAR)  # Leave an unsaved menu bar change.
    xdo("windowfocus", window)
    key("F8")
    assert wait_window(window, True) == editor
    # This spot toggles the change back on General, but is empty on About.
    click(editor, *MENU_BAR)
    key("Escape")
    expect_unsaved(editor)
    key("shift+Tab", "Return")
    wait_window(window, False)
    assert config.read_text() == edited

    key("ctrl+shift+m", "Up", "Return")  # About from the panel
    editor = wait_window(window, True)
    click(editor, *MENU_BAR)  # Opening About must not land on General.
    key("Escape")
    wait_window(window, False)
    assert config.read_text() == edited

    key("F9")
    editor = wait_window(window, True)
    click(editor, *MENU_BAR)
    external = edited + "\n[font]\nsize = 15.0 # external\n"
    config.write_text(external)
    time.sleep(.6)
    key("ctrl+s")
    wait_window(window, True)
    assert config.read_text() == external
    height = editor_height(editor)
    click(editor, 300, height - 20)  # Reload from disk
    xdo("windowsize", "--sync", editor, "960", "700")
    click(editor, *MENU_BAR)
    click(editor, 517, 253)  # Hide title bar
    click(editor, 517, 298)  # Turn off the inner window border
    click(editor, 650, 519)  # When a session ends
    click(editor, 580, 580)  # Always close
    click(editor, 60, 260)  # Mouse
    click(editor, 650, 123)  # Mouse pointer shape
    click(editor, 600, 184)  # I-beam
    key("ctrl+s")
    wait_window(window, False)
    saved = config.read_text()
    assert tomllib.loads(saved)["ui"]["show_menu_bar"] is True
    assert tomllib.loads(saved)["window"]["hide_title_bar"] is True
    assert tomllib.loads(saved)["window"]["show_border"] is False
    assert tomllib.loads(saved)["tabs"]["close_on_exit"] == "always"
    assert tomllib.loads(saved)["mouse"]["cursor"] == "text"
    assert "size = 15.0 # external" in saved
    assert tomllib.loads(saved)["keys"]["about"] == "F8"
    print("apply, live shortcut, cancel, conflict, retry, reload and save ok", flush=True)


def check(lang):
    with tempfile.TemporaryDirectory() as root, tempfile.TemporaryFile() as stats:
        config = Path(root) / "custom.toml"
        source = f"""# hand edited
[ui]
language = "{lang}"
[shell]
program = "/bin/cat"
[window]
initial_columns = 80
initial_rows = 24
[keys]
settings = 'F9'
copy_tab = 'Ctrl+Shift+D'
"""
        config.write_text(source)
        env = dict(os.environ, XDG_RUNTIME_DIR=root, ACONSOLE_BENCH="1")
        with subprocess.Popen([sys.argv[1] if len(sys.argv) > 1 else "target/release/aconsole", "--config", config],
                              env=env, stdout=stats) as p:
            try:
                proc = Path("/proc") / str(p.pid)
                window = xdo("search", "--sync", "--pid", str(p.pid)).splitlines()[0]
                xdo("windowfocus", window)
                time.sleep(3)
                key("a", "ctrl+shift+d")  # Warm clipboard ownership before sampling.
                time.sleep(2.5)  # Let the copy notice expire.
                print(lang, "before", flush=True)
                sample(proc, 2)
                key("ctrl+shift+m", "Left", "Left", "Return")
                wait_window(window, True)
                time.sleep(1)
                start = stats.tell()
                print(lang, "open", flush=True)
                sample(proc, 2)
                assert start == stats.tell(), "unexpected idle redraw"
                editor = wait_window(window, True)
                # With no window manager, users need feedback in the requesting terminal.
                xdo("windowmove", editor, "160", "40")
                notice = ("The settings window is already open. Switch to it if needed."
                          if lang == "en" else "設定視窗已開啟，若未顯示請手動切換。")
                assert notice not in xdo("getwindowname", window)
                xdo("windowfocus", window)
                key("F9")
                assert notice in xdo("getwindowname", window)
                assert wait_window(window, True) == editor
                click(editor, 65, 226)  # Appearance preview
                xdo("windowsize", editor, "760", "540")
                time.sleep(.25)
                xdo("windowsize", editor, "960", "620")
                time.sleep(.25)
                key("z", "ctrl+shift+t", "Escape")
                wait_window(window, False)
                key("F9")
                wait_window(window, True)
                key("Escape")
                wait_window(window, False)
                assert config.read_text() == source
                key("b", "ctrl+shift+d")
                assert subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                               timeout=5) == b"ab"
                time.sleep(2.5)
                print(lang, "closed", flush=True)
                sample(proc, 2)
                edit(window, config, source)
                key("ctrl+shift+t")
                key("ctrl+shift+w", "Right", "Return")
                key("ctrl+shift+d")
                assert subprocess.check_output(["xclip", "-selection", "clipboard", "-o"],
                                               timeout=5) == b"ab"
                key("ctrl+shift+w", "Right", "Return")
                assert p.wait(timeout=5) == 0
            finally:
                if p.poll() is None:
                    p.terminate()


def lifecycle(binary):
    import ctypes
    import signal

    # Reap the deliberately orphaned editor even on hosts without a real init.
    assert ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0  # PR_SET_CHILD_SUBREAPER
    with tempfile.TemporaryDirectory() as root:
        config = Path(root) / "missing 設定.toml"
        env = dict(os.environ, XDG_RUNTIME_DIR=root)
        with subprocess.Popen([binary, "--config", config, "-e", "/bin/cat"], env=env) as app:
            try:
                main = xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid))
                xdo("windowfocus", main)
                time.sleep(1)
                shortcut = "ctrl+shift+comma"
                key(shortcut, shortcut)
                editor = wait_window(main, True)
                child = int(xdo("getwindowpid", editor))
                click(editor, *MENU_BAR)
                xdo("windowfocus", main)
                key(shortcut)
                assert wait_window(main, True) == editor
                os.kill(child, signal.SIGKILL)
                wait_window(main, False)
                assert not config.exists() and not Path("/proc", str(child)).exists()
                key(shortcut)
                editor = wait_window(main, True)
                child = int(xdo("getwindowpid", editor))
                click(editor, *MENU_BAR)
                xdo("windowfocus", main)
                key(shortcut)
                assert wait_window(main, True) == editor
                xdo("windowfocus", main)
                key("ctrl+shift+w", "Right", "Return")
                assert app.wait(timeout=5) == 0
                expect_unsaved(editor)
                xdo("windowfocus", editor)
                key("Return")  # Continue editing by default.
                assert xdo("getwindowname", editor).endswith(("— Settings", "— 設定"))
                assert not config.exists()
                key("ctrl+s")
                deadline = time.monotonic() + 5
                while time.monotonic() < deadline:
                    pid, status = os.waitpid(child, os.WNOHANG)
                    if pid:
                        assert os.waitstatus_to_exitcode(status) == 10
                        break
                    time.sleep(.05)
                else:
                    raise AssertionError("Editor survived save")
                assert tomllib.loads(config.read_text())["ui"]["show_menu_bar"]
                print("single editor, crash, reopen and parent exit ok")
            finally:
                if app.poll() is None:
                    app.terminate()


if __name__ == "__main__":
    for locale in ("en", "zh-TW"):
        check(locale)
    lifecycle(sys.argv[1] if len(sys.argv) > 1 else "target/release/aconsole")
