"""Verify real foreground changes under a dedicated Xvfb and xfwm4 session."""
import ctypes
import os
from pathlib import Path
import signal
import subprocess
import sys
import tempfile
import time
import tomllib

sys.dont_write_bytecode = True
from bench import private, sample, xdo
from settings import click, editors
from titlebar import wait_for


def window(pid):
    return xdo("search", "--sync", "--onlyvisible", "--pid", str(pid)).splitlines()[0]


def activate(terminal):
    xdo("windowactivate", "--sync", terminal)
    wait_for(lambda: xdo("getactivewindow") == terminal, "terminal activation")


def raised(editor):
    # Never assign focus to the editor in this test.
    wait_for(lambda: xdo("getactivewindow") == editor, "original editor not activated")


def usage(pid):
    proc = Path("/proc", str(pid))
    return (len(list((proc / "fd").iterdir())), len(list((proc / "task").iterdir())),
            private(proc)[0])


def exercise(binary, root):
    processes = []

    def start(*args):
        app = subprocess.Popen([binary, *args], cwd=root, start_new_session=True)
        processes.append(app)
        return app

    path = root / "設定 file.toml"
    try:
        # Before the file exists, relative and absolute starts race for ownership.
        launches = [start("--settings", "--config", path if i % 2 else path.name)
                    for i in range(8)]
        wait_for(lambda: sum(p.poll() is None for p in launches) == 1, "startup race")
        owner, = [p for p in launches if p.poll() is None]
        assert all(p.returncode == 0 for p in launches if p != owner)
        window(owner.pid)
        assert not path.exists()
        owner.kill()
        owner.wait(timeout=5)

        original = '[ui]\nlanguage="en"\n[keys]\nsettings="F9"\n[cursor]\nblink=false\n'
        path.write_text(original)
        first, second = [start("--config", path, "-e", "/bin/cat") for _ in range(2)]
        a, b = window(first.pid), window(second.pid)
        activate(a)
        xdo("key", "F9")
        wait_for(lambda: len(editors(first.pid)) == 1, "reopen after crash")
        pid, = editors(first.pid)
        editor = window(pid)
        raised(editor)
        time.sleep(1)
        click(editor, 185, 187)  # Change show_menu_bar, leave the draft unsaved.
        xdo("windowminimize", "--sync", editor)
        activate(b)
        xdo("key", "F9")
        raised(editor)
        before = usage(pid)
        for i in range(100):
            activate(a if i % 2 else b)
            xdo("key", "--delay", "4", "F9")
            raised(editor)
        assert editors(first.pid) == [pid] and not editors(second.pid)
        after = usage(pid)
        print("editor FD, threads, private KiB before/after 100 requests", before, after)
        assert after[0] <= before[0] and after[1] <= before[1]
        assert path.read_text() == original
        time.sleep(1)
        print("idle editor")
        sample(Path("/proc", pid), 3)

        other = start("--settings", "--config", "other.toml")
        different = window(other.pid)
        assert different != editor
        raised(different)
        assert start("--settings", "--config", path.name).wait(timeout=5) == 0
        raised(editor)
        assert other.poll() is None

        first.terminate()
        first.wait(timeout=5)
        activate(b)
        xdo("key", "F9")
        raised(editor)
        assert not editors(second.pid)
        xdo("key", "ctrl+s")
        wait_for(lambda: os.waitpid(int(pid), os.WNOHANG)[0] == int(pid), "orphan save")
        assert tomllib.loads(path.read_text())["ui"]["show_menu_bar"] is True
        print("concurrent launch, crash, restore, foreground, direct reuse and draft ok")
    finally:
        for proc in processes:
            if proc.poll() is None:
                os.killpg(proc.pid, signal.SIGTERM)
                proc.wait(timeout=5)


if __name__ == "__main__":
    # Reap the settings editor after its original terminal has exited.
    assert ctypes.CDLL(None).prctl(36, 1, 0, 0, 0) == 0
    with tempfile.TemporaryDirectory() as temp:
        os.environ.pop("WAYLAND_DISPLAY", None)
        os.environ.update(HOME=temp, XDG_CONFIG_HOME=temp, XDG_RUNTIME_DIR=temp)
        with subprocess.Popen(["xfwm4", "--compositor=off"]) as wm:
            try:
                wait_for(lambda: "window id" in subprocess.check_output(
                    ["xprop", "-root", "_NET_SUPPORTING_WM_CHECK"], text=True), "window manager")
                binary = sys.argv[1] if len(sys.argv) > 1 else "target/release/aconsole"
                exercise(Path(binary).resolve(), Path(temp))
            finally:
                wm.terminate()
