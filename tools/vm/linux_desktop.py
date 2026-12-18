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
from linux_memory import Guard, helpers
from provision.measure import exclusive

sys.path.insert(0, str(Path(__file__).resolve().parent / "drivers"))
import linux
from replies import read_line, verified


@contextmanager
def desktop(wayland, visible, guard):
    if not wayland:
        yield None
        return
    # One fullscreen client, so bar hit targets are in compositor coordinates.
    os.environ["WAYLAND_DISPLAY"] = "test-weston"
    with subprocess.Popen(
        [
            "weston",
            "--backend=x11",
            "--renderer=pixman",
            "--no-config",
            "--shell=kiosk-shell.so",
            "--socket=test-weston",
            "--width=1460",
            "--height=" + ("1038" if visible else "1006"),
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
    print("settings", lang, *linux.start(config, window))
    path = Path("test.toml")
    linux.wait(lambda: any(Path(".").glob("ready-*")))
    pids = linux.children()
    time.sleep(2)
    if window:
        linux.xdo("click", "1")
    linux.echo()
    for i, action in enumerate(("Escape", "ctrl+s"), start=2):
        linux.xdo("mousemove", "--window", linux.handle, "540", "345")
        linux.key("F9")
        frame = read_line(linux.app.stdout, timeout=20)
        if frame.startswith("adapter "):
            print(frame)
            frame = read_line(linux.app.stdout, timeout=20)
        linux.check(frame == "settings_frame")
        time.sleep(0.4)
        linux.xdo("mousemove", "--window", linux.handle, "185", "187")
        time.sleep(0.25)
        linux.xdo("click", "1")
        time.sleep(0.3)
        linux.check(linux.xdo("getwindowfocus") == linux.handle)
        linux.xdo("key", "--delay", "60", action)
        time.sleep(0.5)
        if action == "Escape":
            linux.check(path.read_text() == config)
        else:
            linux.check(
                tomllib.loads(path.read_text())["ui"].get("show_menu_bar") is True
            )
        linux.key("x")
        for _ in range(100):
            frame = read_line(linux.app.stdout)
            if frame != "settings_frame":
                verified(frame, i)
                break
        else:
            raise RuntimeError("missing echo")
        linux.check(linux.children() == pids)
        print(action, "same PTY and first echo ok")


def run():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("display", choices=("x11", "wayland"))
    parser.add_argument("case", choices=("settings", "menus", "menu-cycles"))
    parser.add_argument("--binary", type=Path, default=Path("target/release/aconsole"))
    args = parser.parse_args()
    # Never direct xdotool at the caller's desktop.
    linux.check(len(helpers(exclusive())) == 2)
    binary = args.binary.resolve(strict=True)
    print(args.display, args.case, digest(binary))
    idle_frames = []
    for mode, root in (
        (("en", 0), ("zh-TW", 0)) if args.case == "settings" else linux.MODES
    ):
        with tempfile.TemporaryDirectory() as work, chdir(work):
            Path("aconsole").symlink_to(binary)
            os.environ.update(XDG_RUNTIME_DIR=work, XDG_CONFIG_HOME=work)
            os.environ.pop("WAYLAND_DISPLAY", None)
            guard = None if args.case == "settings" else Guard()
            with desktop(args.display == "wayland", mode == "bar", guard) as window:
                try:
                    if guard:
                        extra = linux.menus(
                            linux.benchmark_config(),
                            args.case == "menu-cycles",
                            modes=[(mode, root)],
                            compositor=window,
                            guard=guard,
                        )
                        idle_frames.append(extra)
                    else:
                        settings(window, mode)
                finally:
                    if getattr(linux, "app", None) and linux.app.poll() is None:
                        linux.stop()
    if args.case == "menu-cycles" and any(idle_frames):
        raise RuntimeError("unexpected redraw while a menu was idle")


if __name__ == "__main__":
    run()
