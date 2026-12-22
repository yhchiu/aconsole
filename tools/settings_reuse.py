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
from settings import MENU_BAR, click, editors
from titlebar import wait_for


def window(pid):
    return xdo("search", "--sync", "--onlyvisible", "--pid", str(pid)).splitlines()[0]


def active(window):
    try:
        return xdo("getactivewindow") == window
    except subprocess.CalledProcessError:
        # xfwm4 can briefly clear _NET_ACTIVE_WINDOW during a focus change.
        return False


def activate(terminal):
    xdo("windowactivate", "--sync", terminal)
    wait_for(lambda: active(terminal), "terminal activation")


def raised(editor):
    # Never assign focus to the editor in this test.
    wait_for(lambda: active(editor), "original editor not activated")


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
        click(editor, *MENU_BAR)  # Change show_menu_bar, leave the draft unsaved.
        xdo("windowminimize", "--sync", editor)
        activate(b)
        xdo("key", "F9")
        raised(editor)
        wait_for(lambda: "settings window is already open" in xdo("getwindowname", b),
                 "missing notice in the second terminal")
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
        reuse = [binary, "--settings", "--config", path.name]
        direct = subprocess.run(reuse, cwd=root, env=dict(os.environ, LANGUAGE="zh_TW.UTF-8"),
                                capture_output=True, text=True, timeout=5, check=True)
        assert "設定視窗已開啟" in direct.stderr and not direct.stdout
        raised(editor)
        assert other.poll() is None
        # A child that lost the launch race reports reuse to its terminal instead.
        activate(different)
        child = subprocess.run(reuse, cwd=root, env=dict(os.environ, ACONSOLE_SETTINGS_CHILD=str(first.pid)),
                               capture_output=True, timeout=5)
        assert child.returncode == 11 and not child.stderr
        raised(editor)

        activate(b)
        xdo("key", "F9")
        raised(editor)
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

        def terminal(config):
            app = start("--config", config, "-e", "/bin/cat")
            activate(window(app.pid))
            xdo("key", "ctrl+shift+comma")
            return app

        # Direct launches stay independent even after a terminal raises them.
        caller = terminal("other.toml")
        raised(different)
        caller.terminate()
        caller.wait(timeout=5)
        time.sleep(.4)
        assert other.poll() is None

        # The most recent terminal takes over a clean editor. Closing the
        # original launcher first must not close the shared settings window.
        clean = terminal("clean.toml")
        wait_for(lambda: len(editors(clean.pid)) == 1, "clean editor")
        clean_pid, = editors(clean.pid)
        clean_window = window(clean_pid)
        raised(clean_window)
        latest = terminal("clean.toml")
        raised(clean_window)
        clean.terminate()
        clean.wait(timeout=5)
        time.sleep(.4)
        assert active(clean_window)
        activate(window(latest.pid))
        xdo("key", "ctrl+shift+w", "Right", "Return")
        assert latest.wait(timeout=5) == 0
        wait_for(lambda: os.waitpid(int(clean_pid), os.WNOHANG)[0] == int(clean_pid),
                 "clean editor survived the associated terminal")
        assert not (root / "clean.toml").exists()
        assert second.poll() is None

        applied = terminal("applied.toml")
        wait_for(lambda: len(editors(applied.pid)) == 1, "applied editor")
        applied_pid, = editors(applied.pid)
        applied_window = window(applied_pid)
        raised(applied_window)
        time.sleep(.8)
        click(applied_window, *MENU_BAR)
        click(applied_window, 140, 600)
        wait_for(lambda: (root / "applied.toml").exists(), "apply")
        assert editors(applied.pid) == [applied_pid]
        applied.terminate()
        applied.wait(timeout=5)
        wait_for(lambda: os.waitpid(int(applied_pid), os.WNOHANG)[0] == int(applied_pid),
                 "applied editor survived the associated terminal")
        print("independent editor, terminal handoff, clean and applied exit ok")

        for lang, normal, prompt in [("en", "Settings", "Unsaved settings"),
                                     ("zh-TW", "設定", "尚未儲存的設定")]:
            config = root / (lang + ".toml")
            source = f'[ui]\nlanguage="{lang}"\n'
            config.write_text(source)
            caller = terminal(config)
            wait_for(lambda: len(editors(caller.pid)) == 1, "editable window")
            draft_pid, = editors(caller.pid)
            draft = window(draft_pid)
            raised(draft)
            time.sleep(.8)
            click(draft, *MENU_BAR)

            def expect(title):
                wait_for(lambda: xdo("getwindowname", draft) == "aconsole — " + title, title)
                raised(draft)
                time.sleep(.2)

            def close_owner(app):
                xdo("windowminimize", "--sync", draft)
                app.terminate()
                app.wait(timeout=5)
                expect(prompt)

            xdo("key", "alt+F4")
            expect(prompt)
            xdo("key", "Escape")
            expect(normal)
            assert config.read_text() == source
            close_owner(caller)
            if lang == "en":
                config.chmod(0o400)
                xdo("key", "ctrl+s")  # Saving fails, returning to the intact draft.
                expect(normal)
                config.chmod(0o600)
            else:
                xdo("keydown", "Escape")
                try:
                    time.sleep(1.2)
                finally:
                    xdo("keyup", "Escape")
                expect(normal)
            assert config.read_text() == source
            # The same draft can be linked again. A new owner supersedes
            # an unanswered prompt from a previous terminal.
            for _ in range(2):
                caller = terminal(config)
                expect(normal)
                close_owner(caller)
            xdo("key", "Tab" if lang == "en" else "shift+Tab")
            time.sleep(.2)
            xdo("key", "Return")
            wait_for(lambda: os.waitid(os.P_PID, int(draft_pid),
                                      os.WEXITED | os.WNOWAIT | os.WNOHANG), "dialog exit")
            _, status = os.waitpid(int(draft_pid), 0)
            if lang == "en":
                assert os.waitstatus_to_exitcode(status) == 10
                assert tomllib.loads(config.read_text())["ui"]["show_menu_bar"] is True
            else:
                assert os.waitstatus_to_exitcode(status) == 0
                assert config.read_text() == source
        print("unsaved dialog, failed save, held Escape, handoff, save and discard ok")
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
