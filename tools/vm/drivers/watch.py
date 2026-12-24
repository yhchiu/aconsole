"""Runs as an unprivileged Linux viewer in a private X11 and network namespace."""

import os
import socket
import subprocess
import sys
import threading
import time
from contextlib import closing
from pathlib import Path


def wait(check, timeout=120):
    end = time.monotonic() + timeout
    while time.monotonic() < end:
        if check():
            return
        time.sleep(0.35)
    raise TimeoutError()


def read():
    try:
        return subprocess.check_output(
            ["xclip", "-o", "-selection", "clipboard"],
            timeout=3,
            stderr=subprocess.DEVNULL,
        ).decode()
    except (subprocess.SubprocessError, UnicodeError):
        return ""


def measure_session(proc, pointer=True, between=False):
    # In a long replay only wake the RDP client between cases. Its pointer
    # must never overwrite a guest-side drag coordinate.
    if between:
        index = 0
        while proc.poll() is None:
            try:
                proc.wait(timeout=1)
            except subprocess.TimeoutExpired:
                if Path(f"between{index}").exists():
                    subprocess.run(
                        ["xdotool", "mousemove", str(1570 + index), "905"],
                        check=True, timeout=5,
                    )
                    index += 1
        Path("viewer-exit").write_text(str(proc.returncode))
        return
    # Guest-side injected keys are invisible to the RDP client. Keep the
    # pointer in the unused margin of the 1600x1200 measurement desktop.
    if not pointer:
        # Do not move the guest cursor between positioning and a menu click.
        Path("viewer-exit").write_text(str(proc.wait(timeout=360000)))
        return
    deadline = time.monotonic() + 360000
    x = 1580
    interval = 10
    while time.monotonic() < deadline:
        try:
            code = proc.wait(timeout=interval)
            Path("viewer-exit").write_text(str(code))
            return
        except subprocess.TimeoutExpired:
            subprocess.run(
                ["xdotool", "mousemove", str(x), "900"], check=True, timeout=5
            )
            interval = 60
            x = 3161 - x
    raise TimeoutError()


def disconnect(stream):
    # No client logs or arbitrary strings leave the viewer.
    reason = "unknown"
    for line in iter(lambda: stream.readline(1024), b""):
        for marker, category in (
            (b"ERRINFO_IDLE_TIMEOUT", "idle"),
            (b"ERRINFO_LOGON_TIMEOUT", "logon"),
            (b"ERRINFO_RPC_INITIATED_DISCONNECT", "server"),
            (b"ERRINFO_RPC_INITIATED_LOGOFF", "logoff"),
            (b"ERRINFO_DISCONNECTED_BY_OTHERCONNECTION", "replaced"),
            (b"ERRINFO_SERVER_DENIED_CONNECTION", "denied"),
            (b"ERRINFO_SERVER_SHUTDOWN", "shutdown"),
            (b"ERRINFO_GRAPHICS", "graphics"),
            (b"ERRCONNECT_CONNECT_TRANSPORT_FAILED", "transport"),
            (b"BIO_read", "read"),
            (b"BIO_write", "write"),
            (b"ERRINFO_", "other"),
        ):
            if marker in line and reason == "unknown":
                reason = category
    Path("viewer-status").write_text(reason)


def phase(i, size, password):
    wait(lambda: Path("go" + i).exists(), 480)
    with closing(socket.socket()) as sock:
        sock.settimeout(5)
        sock.connect(("127.0.0.1", 3389))
    proc = subprocess.Popen(
        [
            "xfreerdp3",
            "/v:127.0.0.1",
            "/u:" + sys.argv[1],
            "/from-stdin:force",
            "/cert:tofu",
            "/sec:nla",
            "/size:" + size,
            "/clipboard:files-to:off",
            "/log-level:INFO" if sys.argv[3] == "measure" else "/log-level:ERROR",
        ],
        stdin=subprocess.PIPE,
        stdout=subprocess.PIPE if sys.argv[3] == "measure" else subprocess.DEVNULL,
        stderr=subprocess.STDOUT,
    )
    try:
        proc.stdin.write(password + b"\n")
        proc.stdin.close()
        Path("connecting" + i).touch()
        if sys.argv[3] == "measure":
            observer = threading.Thread(
                target=disconnect, args=(proc.stdout,), daemon=True
            )
            observer.start()
            measure_session(proc, sys.argv[4] == "move", sys.argv[4] == "between")
            observer.join(2)
            return
        marker = sys.argv[2] + i
        wait(lambda: proc.poll() is not None or read() == "server" + marker)
        if proc.poll() is not None:
            raise RuntimeError()
        Path("clipboard" + i).touch()
        subprocess.run(
            ["xclip", "-selection", "clipboard"],
            input=("client" + marker).encode(),
            check=True,
            timeout=4,
        )
        wait(lambda: Path("leave" + i).exists(), 180)
    finally:
        if proc.poll() is None:
            proc.terminate()
        proc.wait(timeout=20)
    Path("left" + i).touch()


def main():
    home = Path.cwd()
    lib = home / "deps/usr/lib/x86_64-linux-gnu"
    os.environ.update(
        HOME=str(home),
        DISPLAY=":81",
        LD_LIBRARY_PATH=f"{lib}:{lib}/pulseaudio",
        PATH="/usr/bin",
    )
    password = Path("login").read_bytes().rstrip(b"\r\n")
    Path("login").unlink()
    x = subprocess.Popen(
        ["Xvfb", ":81", "-nolisten", "tcp", "-screen", "0", "1600x1200x24"]
    )
    try:
        wait(lambda: Path("/tmp/.X11-unix/X81").exists(), 15)
        Path("display").touch()
        if sys.argv[3] == "measure":
            Path("go0").touch()
            phase("0", "1600x1200", password)
            return
        phase("0", "1440x900", password)
        phase("2", "1280x800", password)
    finally:
        x.terminate()
        x.wait(timeout=10)


if __name__ == "__main__":
    main()
