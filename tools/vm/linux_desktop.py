"""Run the guest menu workload and preferences on a private Debian display."""

import argparse
import os
import subprocess
import sys
import tempfile
import time
import tomllib
from contextlib import contextmanager, chdir
from pathlib import Path

from artifacts import digest
from linux_memory import Guard, helpers, idle
from provision.measure import exclusive

sys.path.insert(0, str(Path(__file__).resolve().parent / "drivers"))
import linux
from replies import read_line


def kiosk_size(visible, legacy):
    # The kiosk fills the output. Allow the same 120 × 40 workload on old builds.
    cw, ch = (12, 24) if legacy else (11, 26)
    return 120 * cw + 20, 41 * ch + 22 + (ch + 8 if visible else 0)


@contextmanager
def desktop(wayland, visible, guard, legacy):
    if not wayland:
        yield None
        return
    # One fullscreen client, so bar hit targets are in compositor coordinates.
    os.environ["WAYLAND_DISPLAY"] = "test-weston"
    width, height = kiosk_size(visible, legacy)
    with subprocess.Popen(
        [
            "weston",
            "--backend=x11",
            "--renderer=pixman",
            "--no-config",
            "--shell=kiosk-shell.so",
            "--socket=test-weston",
            f"--width={width}",
            f"--height={height}",
        ],
        stderr=subprocess.DEVNULL,
    ) as weston:
        try:
            window = linux.xdo(
                "search",
                "--sync",
                "--onlyvisible",
                "--class",
                "^Weston Compositor$",
            )
            linux.check(window.isdecimal() and weston.poll() is None)
            if guard:
                guard.owned.update(k for k in exclusive() if k[0] == str(weston.pid))
            linux.xdo("mousemove", "--window", window, "510", "350")
            linux.xdo("windowfocus", window)
            yield window
        finally:
            weston.terminate()


def settings(window, lang):
    config = (
        f'[ui]\nlanguage="{lang}"\n[keys]\nsettings="F9"\n' + linux.benchmark_config()
    )
    os.environ["ACONSOLE_SETTINGS_FRAME"] = "1"
    print("settings", lang, *linux.start(config, window))
    path = Path("test.toml")
    linux.wait(lambda: any(Path(".").glob("ready-*")))
    pids = linux.children()
    time.sleep(2)
    if window:
        linux.xdo("click", "1")
    linux.echo()
    for action in ("Escape", "ctrl+s"):
        linux.xdo("mousemove", "--window", linux.handle, "540", "345")
        linux.key("F9")
        frame = read_line(linux.app.stdout, timeout=20)
        linux.check(frame == "settings_frame")
        editor, = linux.children() - pids
        target = window or linux.xdo("search", "--sync", "--onlyvisible", "--pid", editor)
        if not window:
            linux.xdo("windowfocus", target)
        time.sleep(0.4)
        linux.xdo("mousemove", "--window", target, "517", "169")
        time.sleep(0.25)
        linux.xdo("click", "1")
        time.sleep(0.3)
        if not window:
            # Input still reaches the original PTY while a modified draft is open.
            linux.xdo("windowfocus", linux.handle)
            linux.echo()
            linux.key("F9")
            time.sleep(.25)
            linux.check(linux.children() == pids | {editor})
            linux.xdo("windowfocus", target)
        linux.check(linux.xdo("getwindowfocus") == target)
        if action == "ctrl+s":
            # Apply, then keep editing in the same window and save a second change.
            bounds = linux.xdo("getwindowgeometry", "--shell", target)
            height = int(dict(row.split("=") for row in bounds.splitlines())["HEIGHT"])
            linux.xdo("mousemove", "--window", target, "140", str(height - 20))
            time.sleep(.25)
            linux.xdo("click", "1")
            linux.wait(lambda: tomllib.loads(path.read_text())["ui"].get("show_menu_bar") is True)
            if not window:
                linux.wait(lambda: linux.xdo("getwindowname", linux.handle).endswith(
                    ("— Settings reloaded", "— 設定已重新載入")))
            linux.check(linux.children() == pids | {editor})
            linux.check(linux.xdo("getwindowfocus") == target)
            linux.xdo("mousemove", "--window", target, "517", "169")
            time.sleep(.25)
            linux.xdo("click", "1")
            time.sleep(.3)
        linux.xdo("key", "--delay", "60", action)
        if action == "Escape":
            if not window:
                linux.wait(lambda: linux.xdo("getwindowname", target).endswith(
                    ("— Unsaved settings", "— 尚未儲存的設定")))
            time.sleep(.3)
            linux.xdo("key", "--delay", "60", "shift+Tab", "Return")
        linux.wait(lambda: linux.children() == pids)
        if not window:
            linux.xdo("windowfocus", linux.handle)
        time.sleep(0.5)
        if action == "Escape":
            linux.check(path.read_text() == config)
        else:
            linux.check(
                tomllib.loads(path.read_text())["ui"].get("show_menu_bar") is False
            )
        linux.echo()
        linux.check(linux.children() == pids)
        print(action, "same PTY and first echo ok")


def edit_fonts(target, kiosk, closed):
    """Cancel a search, pick the built-in font, and move the first fallback font down."""

    def click(x, y):
        linux.xdo("mousemove", "--window", target, str(x), str(y))
        time.sleep(.25)
        linux.xdo("click", "1")
        time.sleep(.3)

    def search():
        click(868, 195)
        linux.xdo("type", "--delay", "40", "jetbrains")
        time.sleep(.2)

    time.sleep(.4)
    click(60, 192)
    search()
    # Held down, Escape closes the list and nothing else.
    linux.xdo("keydown", "Escape")
    time.sleep(1.2)
    linux.xdo("keyup", "Escape")
    time.sleep(.2)
    search()
    linux.xdo("key", "--delay", "60", "Return")
    # The full-screen kiosk has room for a longer name before the buttons.
    click(965 if kiosk else 781, 455)
    linux.check(not closed())
    linux.xdo("key", "--delay", "60", "ctrl+s")


FALLBACK = '["DejaVu Sans", "Not Installed", "DejaVu Sans"]'


def check_fonts(path, source):
    font = tomllib.loads(path.read_text())["font"]
    linux.check(font["family"] == "JetBrains Mono NL")
    linux.check(font["fallback"] == ["Not Installed", "DejaVu Sans", "DejaVu Sans"])
    linux.check(font["size"] == 14 and "# mine" in path.read_text())
    linux.check("cjk_locale" not in font and source != path.read_text())


def fonts(window, lang):
    config = f'[ui]\nlanguage="{lang}"\n[keys]\nsettings="F9"\n' + linux.benchmark_config()
    config = config.replace("[font]\n", f"[font]\nfallback={FALLBACK}\n")
    config = config.replace("size=14.0", "size=14.0 # mine")
    os.environ["ACONSOLE_SETTINGS_FRAME"] = "1"
    print("fonts", lang, *linux.start(config, window))
    path = Path("test.toml")
    linux.wait(lambda: any(Path(".").glob("ready-*")))
    pids = linux.children()
    time.sleep(2)
    if window:
        linux.xdo("click", "1")
    linux.echo()
    linux.key("F9")
    linux.check(read_line(linux.app.stdout, timeout=20) == "settings_frame")
    editor, = linux.children() - pids
    target = window or linux.xdo("search", "--sync", "--onlyvisible", "--pid", editor)
    if not window:
        linux.xdo("windowfocus", target)
    edit_fonts(target, bool(window), lambda: linux.children() == pids)
    linux.wait(lambda: linux.children() == pids)
    check_fonts(path, config)
    if not window:
        linux.xdo("windowfocus", linux.handle)
    time.sleep(.5)
    # The first key reaches the same shell once.
    linux.echo()
    linux.check(linux.children() == pids)
    print("terminal", "same PTY and first echo ok")
    linux.stop()

    path.write_text(config)
    env = dict(os.environ)
    if window:
        del env["DISPLAY"]
    with subprocess.Popen(
        ["./aconsole", "--settings", "--config", path], env=env, stdout=subprocess.PIPE, bufsize=0
    ) as app:
        try:
            linux.check(read_line(app.stdout, timeout=20) == "settings_frame")
            target = window or linux.xdo("search", "--sync", "--onlyvisible", "--pid", str(app.pid))
            linux.xdo("windowfocus", target)
            edit_fonts(target, bool(window), lambda: app.poll() is not None)
            linux.check(app.wait(timeout=15) == 0)
            check_fonts(path, config)
            print("direct", "ok")
        finally:
            if app.poll() is None:
                app.terminate()


def settings_idle(window, mode, guard):
    visible = str(mode == "bar").lower()
    config = (
        f'[ui]\nshow_menu_bar={visible}\n'
        '[keys]\nsettings="F9"\n' + linux.benchmark_config()
    )
    os.environ["ACONSOLE_SETTINGS_FRAME"] = "1"
    adapter = ["adapter", *linux.start(config, window)]
    linux.wait(lambda: any(Path(".").glob("ready-*")))
    original = linux.children()

    def focused():
        return linux.xdo("getwindowfocus") == linux.handle

    for phase in ("before", "after"):
        if phase == "after":
            linux.key("F9")
            linux.check(read_line(linux.app.stdout, timeout=20) == "settings_frame")
            editor, = linux.children() - original
            target = window or linux.xdo("search", "--sync", "--onlyvisible", "--pid", editor)
            if not window:
                linux.xdo("windowfocus", target)
            time.sleep(.5)
            linux.check(linux.xdo("getwindowfocus") == target)
            linux.xdo("key", "Escape")
            linux.wait(lambda: linux.children() == original)
            if not window:
                linux.xdo("windowfocus", linux.handle)
        idle(linux.app, guard, f"{mode}-{phase}", adapter=adapter, focus=focused)
        linux.echo()
        values = []
        for _ in range(1000):
            guard.check(linux.app.pid)
            values.append(linux.echo())
        linux.check(linux.children() == original)
        print("echo_ms", mode, phase, len(values), sorted(values)[949], flush=True)


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("display", choices=("x11", "wayland"))
    parser.add_argument("case", choices=("settings", "fonts", "settings-idle", "menus", "menu-cycles"))
    parser.add_argument("--binary", type=Path, default=Path("target/release/aconsole"))
    parser.add_argument("--legacy-grid", action="store_true",
                        help="size the Wayland kiosk for a reference build with 12 × 24 px cells")
    args = parser.parse_args()
    # Never direct xdotool at the caller's desktop.
    linux.check(len(helpers(exclusive())) == 2)
    binary = args.binary.resolve(strict=True)
    print(args.display, args.case, digest(binary))
    idle_frames = []
    modes = {
        "settings": (("en", 0), ("zh-TW", 0)),
        "fonts": (("en", 0), ("zh-TW", 0)),
        "settings-idle": (("hidden", 0), ("bar", 0)),
    }.get(args.case, linux.MODES)
    for mode, root in modes:
        with tempfile.TemporaryDirectory() as work, chdir(work):
            Path("aconsole").symlink_to(binary)
            os.environ.update(XDG_RUNTIME_DIR=work, XDG_CONFIG_HOME=work)
            os.environ.pop("WAYLAND_DISPLAY", None)
            guard = None if args.case in ("settings", "fonts") else Guard()
            with desktop(args.display == "wayland", mode == "bar", guard, args.legacy_grid) as window:
                try:
                    if args.case == "settings-idle":
                        settings_idle(window, mode, guard)
                    elif guard:
                        extra = linux.menus(
                            linux.benchmark_config(),
                            args.case == "menu-cycles",
                            modes=[(mode, root)],
                            compositor=window,
                            guard=guard,
                        )
                        idle_frames.append(extra)
                    elif args.case == "fonts":
                        fonts(window, mode)
                    else:
                        settings(window, mode)
                finally:
                    if getattr(linux, "app", None) and linux.app.poll() is None:
                        linux.stop()
    if args.case == "menu-cycles" and any(idle_frames):
        raise RuntimeError("unexpected redraw while a menu was idle")


if __name__ == "__main__":
    run()
