"""Offline Codex fixture and selection replay. Use only on an isolated desktop."""
import argparse
from contextlib import contextmanager
import ctypes as ct
import http.server
import json
import math
import os
from pathlib import Path
import shutil
import statistics
import subprocess
import tempfile
import threading
import time


def row(index):
    bits = "".join("x" if index & (1 << j) else "." for j in range(10))
    return f"row {index:04d} | {bits} | synthetic terminal output with 中文 and punctuation -+/*()[] | {index}"


def response(lines):
    # Stream an actual answer. Resuming a saved thread can truncate the history.
    def event(name, **fields):
        data = json.dumps({"type": name, **fields}, ensure_ascii=False)
        return f"event: {name}\ndata: {data}\n\n"

    text = "```text\n" + "\n".join(lines) + "\n```"
    msg = dict(type="message", id="msg_fixture", role="assistant", content=[],
               status="in_progress", phase="final_answer")
    reply = dict(id="resp_fixture", object="response", status="in_progress", model="offline", output=[])
    part = dict(type="output_text", text="", annotations=[])
    position = dict(output_index=0, content_index=0, item_id=msg["id"])
    yield event("response.created", response=reply)
    yield event("response.output_item.added", output_index=0, item=msg)
    yield event("response.content_part.added", **position, part=part)
    for i in range(0, len(text), 16384):
        yield event("response.output_text.delta", **position, delta=text[i:i+16384])
    part["text"] = text
    msg.update(status="completed", content=[part])
    reply.update(status="completed", output=[msg])
    yield event("response.output_text.done", **position, text=text)
    yield event("response.output_item.done", output_index=0, item=msg)
    yield event("response.completed", response=reply)


class Offline(http.server.BaseHTTPRequestHandler):
    def log_message(self, *args):
        pass

    def do_POST(self):
        if self.path != "/v1/responses":
            self.send_error(404)
            return
        size = int(self.headers.get("Content-Length", 0))
        if not 0 < size <= 4 * 1024 * 1024:
            self.send_error(413)
            return
        self.rfile.read(size)
        self.send_response(200)
        self.send_header("Content-Type", "text/event-stream")
        self.send_header("Content-Length", str(len(self.server.body)))
        self.end_headers()
        self.wfile.write(self.server.body)


def summary(values):
    if not values or not all(math.isfinite(x) and x > 0 for x in values):
        raise ValueError("samples")
    return len(values), statistics.median(values), sorted(values)[math.ceil(.95 * len(values)) - 1]


def validate(text, lines, last, count=None):
    actual = [s.strip(" ") for s in text.rstrip("\r\n ").splitlines()]
    start = last + 1 - len(actual)
    if (not actual or not 0 <= start <= last < len(lines)
            or count is not None and len(actual) != count
            or actual != lines[start:last+1]):
        raise ValueError("selection")
    return len(actual)


def xdo(*args):
    return subprocess.check_output(["xdotool", *map(str, args)], timeout=12, text=True).strip()


def read_copy(trigger, focused, timeout=4):
    if not focused():
        raise ValueError("focus")
    start = time.monotonic()
    trigger()
    while time.monotonic() - start < timeout:
        if not focused():
            raise ValueError("focus")
        clip = subprocess.run(["xclip", "-selection", "clipboard", "-o"], capture_output=True, timeout=2)
        elapsed = time.monotonic() - start
        if not clip.returncode and clip.stdout and clip.stdout != b"sentinel" and elapsed <= timeout:
            return elapsed * 1000, clip.stdout.decode("utf-8")
        time.sleep(.005)
    raise ValueError("timeout")


def reset_clip():
    # Do not count a previous successful copy as completion of an identical one.
    subprocess.run(["xclip", "-selection", "clipboard"], input=b"sentinel", check=True, timeout=3)


@contextmanager
def pixel_reader(window):
    """Read a background pixel inside a row before and after highlighting it."""
    lib = ct.CDLL("libX11.so.6")
    ptr = ct.c_void_p
    lib.XOpenDisplay.restype = ptr
    lib.XGetImage.restype = ptr
    lib.XGetImage.argtypes = [ptr, ct.c_ulong, ct.c_int, ct.c_int, ct.c_uint,
                              ct.c_uint, ct.c_ulong, ct.c_int]
    lib.XGetPixel.argtypes = [ptr, ct.c_int, ct.c_int]
    lib.XGetPixel.restype = ct.c_ulong
    lib.XDestroyImage.argtypes = [ptr]
    lib.XCloseDisplay.argtypes = [ptr]
    display = lib.XOpenDisplay(None)
    if not display:
        raise ValueError("display")

    def sample(x, y):
        image = lib.XGetImage(display, int(window), x, y, 1, 1, -1, 2)
        if not image:
            raise ValueError("image")
        try:
            return lib.XGetPixel(image, 0, 0)
        finally:
            lib.XDestroyImage(image)

    try:
        yield sample
    finally:
        lib.XCloseDisplay(display)


def run(app, lines, repeat, auto, distance):
    window = xdo("search", "--sync", "--onlyvisible", "--pid", app.pid).splitlines()[0]
    xdo("windowmove", window, 80, 100, "windowfocus", "--sync", window)

    def focused():
        return app.poll() is None and xdo("getwindowfocus") == window

    def action(*args):
        if not focused():
            raise ValueError("focus")
        xdo(*args)

    def key(chord):
        action("key", "--delay", 5, chord)

    def move(x, y):
        action("mousemove", int(geom["X"])+x, int(geom["Y"])+y)

    # Default single top bar, no menu, 100% scaling. Reject clipped/resized grids.
    geom = dict(s.split("=") for s in xdo("getwindowgeometry", "--shell", window).splitlines())
    cw, rem = divmod(int(geom["WIDTH"]) - 20, 120)
    ch, extra = divmod(int(geom["HEIGHT"]) - 22, 41)
    if rem or extra or not 6 <= cw <= 20 or not 10 <= ch <= 40:
        raise ValueError("grid")
    top = ch + 16
    time.sleep(5)
    key("s")
    time.sleep(.6)
    key("Return")
    time.sleep(2)

    def select_all():
        key("ctrl+shift+a")
        if not auto:
            key("ctrl+shift+c")

    deadline = time.monotonic() + 50
    while True:
        reset_clip()
        _, screen = read_copy(select_all, focused)
        data = [s.lstrip(" •").rstrip() for s in screen.splitlines() if "row " in s]
        key("Escape")
        if data == lines:
            break
        if time.monotonic() > deadline:
            raise ValueError(f"history ({len(data)} rows)")
        time.sleep(2)

    # Locate the last numbered line from a small calibration selection.
    def drag(first, last, kind, pixel):
        key("ctrl+shift+End")
        time.sleep(.15)
        move(70*cw, top+15*ch)
        action("click", 1)
        reset_clip()
        middle = (99*cw, top + 15*ch + ch//2)
        before = pixel(*middle)
        move(106*cw, top + last*ch + ch//2)
        action("mousedown", 1)
        try:
            move(55*cw, top + (last-1)*ch + ch//2)
            hold = 0
            if kind == "range":
                for _ in range(25):
                    key("shift+Page_Up")
                    time.sleep(.085)
            if kind == "jump":
                key("ctrl+shift+Home")
                time.sleep(.35)
            start = time.monotonic()
            move(11, top + first*ch + ch//2)
            if kind == "short":
                while before == pixel(*middle):
                    if time.monotonic() - start > 2:
                        raise ValueError("highlight")
                    time.sleep(.002)
            highlight = (time.monotonic() - start)*1000
            if kind == "edge":
                time.sleep(.1)
                start = time.monotonic()
                move(11, top-distance)
                time.sleep(2)
                move(11, top + first*ch + ch//2)
                hold = time.monotonic() - start
            time.sleep(.15)
            if not auto:
                action("mouseup", 1)
                time.sleep(.165)
            ms, text = read_copy(lambda: action("mouseup", 1) if auto else key("ctrl+shift+c"), focused)
            return text, ms, hold, highlight
        finally:
            xdo("mouseup", 1)

    with pixel_reader(window) as sample:
        text, _, _, _ = drag(2, 30, "short", sample)
        last = int(text.splitlines()[-1].strip().split()[1])
        bottom = 30 + 4998 - last
        if not 29 <= bottom <= 36:
            raise ValueError("calibration")
        for kind in ("short", "edge", "jump", "range"):
            first = 25 if kind == "jump" else bottom-29
            if kind == "range":
                first = bottom+1
            copies, rates, highlights = [], [], []
            for trial in range(repeat + 1):
                text, ms, hold, highlight = drag(first, bottom, kind, sample)
                expected = {"short": 30, "edge": None, "range": 1000, "jump": 4980 if trial else None}[kind]
                n = validate(text, lines, 4998, expected)
                if trial:
                    copies.append(ms)
                    if kind == "short":
                        highlights.append(highlight)
                    if hold:
                        rates.append((n-30)/hold)
                elif kind == "jump":
                    first += n - 4980
                    if not 0 < first < 40:
                        raise ValueError("start")
            print(kind, "ms", *summary(copies), flush=True)
            if highlights:
                print("highlight ms", *summary(highlights), flush=True)
            if rates:
                print("rows/s", *summary(rates), flush=True)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--fixture", type=Path, help="write Windows replay inputs and exit")
    parser.add_argument("--app", type=Path, default=Path("target/release/aconsole"))
    parser.add_argument("--codex", default="codex")
    parser.add_argument("--auto", action="store_true")
    parser.add_argument("--repeat", type=int, default=5)
    parser.add_argument("--distance", type=int, default=40)
    args = parser.parse_args()
    lines = [row(i) for i in range(5000)]
    body = "".join(response(lines)).encode()
    if args.fixture:
        args.fixture.mkdir()
        (args.fixture / "lines.txt").write_bytes(("\n".join(lines)+"\n").encode())
        (args.fixture / "sse.txt").write_bytes(body)
        return
    if not 1 <= args.repeat <= 100 or not 1 <= args.distance <= 100:
        parser.error("repeat and distance must be in 1..100")
    codex = shutil.which(args.codex)
    if not codex:
        parser.error("codex not found")
    with tempfile.TemporaryDirectory() as temp, http.server.ThreadingHTTPServer(("127.0.0.1", 0), Offline) as server:
        server.body = body
        threading.Thread(target=server.serve_forever, daemon=True).start()
        work = Path(temp).resolve()
        config = work / "config.toml"
        config.write_text(f"""model_provider="offline"
check_for_update_on_startup=false
[model_providers.offline]
name="Offline"
base_url="http://127.0.0.1:{server.server_port}/v1"
wire_api="responses"
requires_openai_auth=false
[projects.{json.dumps(str(work))}]
trust_level="trusted"
""")
        terminal = work / "aconsole.toml"
        terminal.write_text(f"""[font]
size=14.0
[window]
initial_columns=120
initial_rows=40
[cursor]
blink=false
[clipboard]
copy_on_select={str(args.auto).lower()}
""")
        env = {k: os.environ[k] for k in ("PATH", "XAUTHORITY", "DISPLAY") if k in os.environ}
        env.update(LANG="C.UTF-8", HOME=str(work), CODEX_HOME=str(work), XDG_RUNTIME_DIR=str(work),
                   XDG_CONFIG_HOME=str(work), WINIT_X11_SCALE_FACTOR="1")
        with subprocess.Popen([args.app.resolve(), "--config", terminal, "-e", codex,
                               "--no-daemon", "--no-alt-screen", "-m", "offline"], cwd=work, env=env) as app:
            try:
                run(app, lines, args.repeat, args.auto, args.distance)
            finally:
                app.terminate()
                server.shutdown()


if __name__ == "__main__":
    main()
