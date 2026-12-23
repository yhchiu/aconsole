"""Retake the guide screenshots with synthetic content in a private Xvfb. See docs/testing.md."""
import argparse
from collections import Counter
from concurrent.futures import ProcessPoolExecutor
import os
from pathlib import Path
import shutil
import struct
import subprocess
import sys
import tempfile
import time
import zlib

REPO = Path(__file__).resolve().parents[1]
SCREEN = 2600, 1400
TOOLS = {"Xvfb": "xvfb", "xdotool": "xdotool", "xclip": "xclip", "git": "git", "unshare": "util-linux"}
TEXT = {
    "en": ("aurora build logs notes",
           "Copy long lines without extra line breaks.\nWide text lines up: 終端機 · 端末 · 터미널 · café\n"),
    "zh-TW": ("aurora 編譯 紀錄 筆記",
              "複製長行時，不會插入多餘的換行。\n中英文混排依格線對齊：繁體中文 ABC 123，「標點」也正確。\n"),
}
PALETTE = r'''"""Show the 16 terminal colors and a true color gradient."""
for base in (40, 100):
    print(" ".join(f"\x1b[{base + i}m    \x1b[0m" for i in range(8)))
a, b = (38, 190, 222), (232, 62, 155)
print("".join("\x1b[48;2;{};{};{}m ".format(*(round(x + (y - x) * i / 63) for x, y in zip(a, b))) for i in range(64)) + "\x1b[0m")
'''
LOG = [
    ("32mINFO ", "request completed path=/api/items status=200"),
    ("32mINFO ", "cache refreshed entries=128"),
    ("33mWARN ", "slow query table=items took=412ms"),
    ("32mINFO ", "worker started id=3"),
    ("31mERROR", "upstream timeout host=db.aurora.example"),
]
TESTS = ("wrap::joins_soft_breaks", "wrap::keeps_hard_breaks", "width::wide_cells",
         "color::parses_truecolor", "color::resets_style", "input::bracketed_paste")
# Each new tab shows the next scene. The prompt sets the title, so a title means the scene is complete.
SHELL = r'''cd ~/aurora
n=$(($(cat ~/.count) + 1)); echo $n > ~/.count
set -- $(cat ~/.titles)
PS1="\[\e]0;${!n}\a\e[1;32m\]demo@aurora\[\e[0m\]:\[\e[1;34m\]~/aurora\[\e[0m\]$ "
HISTFILE=; export GIT_PAGER=cat
ls() { command ls --color=auto "$@"; }
show() { printf '\e[1;32mdemo@aurora\e[0m:\e[1;34m~/aurora\e[0m$ %s\n' "$*"; }
run() { show "$@"; "$@"; }
case $n in
1) run git log --oneline --graph --all; run git status --short; run ls
   run cat docs/greeting.txt; run python3 tools/palette.py ;;
2) show cargo test; cat ~/build.txt ;;
3) show tail -n 60 service.log; cat ~/service.log ;;
4) run cat docs/greeting.txt ;;
esac
'''
CONFIG = '''[ui]
language = "{language}"
theme = "{ui}"
[terminal]
theme = "{terminal}"
[font]
cjk_locale = "zh-TW"
[cursor]
blink = false
[window]
initial_columns = 96
initial_rows = 24
hide_title_bar = {hide_title_bar}
[shell]
program = "/bin/bash"
args = ["--rcfile", "/home/demo/.demorc", "-i"]
[tabs]
position = "{position}"
close_button = {{ visible = false }}
'''


def demo_home(home, language):
    """Create the files behind the scenes. Fixed dates keep the commit IDs the same in every run."""
    repo = home / "aurora"
    for path in (home / ".config/aconsole", repo / "src", repo / "docs", repo / "tools"):
        path.mkdir(parents=True)
    titles, greeting = TEXT[language]
    env = {"PATH": os.environ["PATH"], "HOME": str(home), "GIT_CONFIG_NOSYSTEM": "1"}
    for role in ("AUTHOR", "COMMITTER"):
        env |= {f"GIT_{role}_NAME": "demo", f"GIT_{role}_EMAIL": "demo@aurora.example"}

    def git(*args, day=1):
        date = f"2026-01-0{day}T10:00:00Z"
        subprocess.run(["git", *args], cwd=repo, check=True,
                       env=env | {"GIT_AUTHOR_DATE": date, "GIT_COMMITTER_DATE": date})

    def commit(day, message, files):
        for name, text in files.items():
            (repo / name).write_text(text)
        git("add", "-A")
        git("commit", "-qm", message, day=day)

    git("init", "-qb", "main")
    commit(1, "feat: parse color themes", {
        "Cargo.toml": '[package]\nname = "aurora"\nversion = "0.3.0"\n',
        "README.md": "# aurora\n", "src/lib.rs": "pub mod color;\n"})
    commit(2, "docs: add greeting sample", {"docs/greeting.txt": greeting})
    git("branch", "wide-text")
    commit(3, "feat: join soft-wrapped lines", {"src/wrap.rs": "// wrap\n"})
    git("checkout", "-q", "wide-text")
    commit(4, "fix: measure wide characters", {"src/width.rs": "// width\n"})
    git("checkout", "-q", "main")
    git("merge", "-q", "--no-ff", "-m", "Merge branch 'wide-text'", "wide-text", day=5)
    commit(6, "chore: add demo tools", {"tools/palette.py": PALETTE})
    (repo / "src/lib.rs").write_text("pub mod color;\npub mod theme;\n")
    (repo / "src/theme.rs").write_text("// theme\n")

    (home / ".demorc").write_text(SHELL)
    (home / ".titles").write_text(titles)
    (home / "service.log").write_text("".join(
        f"\x1b[90m10:{i * 7 // 60:02}:{i * 7 % 60:02}\x1b[0m \x1b[{level}\x1b[0m {text}\n"
        for i, (level, text) in enumerate(LOG * 12)))
    steps = [("   Compiling", "aurora v0.3.0"), ("    Finished", "test profile in 4.21s"),
             ("     Running", "unittests src/lib.rs")]
    (home / "build.txt").write_text(
        "".join(f"\x1b[1;32m{verb}\x1b[0m {text}\n" for verb, text in steps)
        + f"\nrunning {len(TESTS)} tests\n"
        + "".join(f"test {name} ... \x1b[32mok\x1b[0m\n" for name in TESTS)
        + f"\ntest result: \x1b[32mok\x1b[0m. {len(TESTS)} passed; 0 failed; 0 ignored\n\n")


def palette(colors):
    """Map each color to an index in a palette of at most 256 entries.

    The most common colors stay exact, so only rare antialiasing shades are averaged.
    """
    rgb = {c: (c >> 16 & 255, c >> 8 & 255, c & 255) for c in colors}
    if len(colors) <= 256:
        return {c: i for i, c in enumerate(colors)}, list(rgb.values())
    exact = [c for c, _ in colors.most_common(96)]
    index = {c: i for i, c in enumerate(exact)}
    entries = [rgb[c] for c in exact]

    def spread(box, k):
        return max(rgb[c][k] for c in box) - min(rgb[c][k] for c in box)

    def scored(box):
        return max(spread(box, k) for k in range(3)) * sum(colors[c] for c in box) ** .35, box

    boxes = [scored([c for c in colors if c not in index])]
    while len(entries) + len(boxes) < 256:
        at = max(range(len(boxes)), key=lambda i: boxes[i][0])
        box = boxes[at][1]
        k = max(range(3), key=lambda k: spread(box, k))
        box.sort(key=lambda c: rgb[c][k])
        middle = (rgb[box[0]][k] + rgb[box[-1]][k]) / 2
        cut = next(i for i, c in enumerate(box) if rgb[c][k] > middle)
        boxes[at:at + 1] = [scored(box[:cut]), scored(box[cut:])]
    for _, box in boxes:
        total = sum(colors[c] for c in box)
        index |= dict.fromkeys(box, len(entries))
        entries.append(tuple(round(sum(rgb[c][k] * colors[c] for c in box) / total) for k in range(3)))
    return index, entries


def png(pixels, width, height):
    """Encode 0xRRGGBB pixels as an 8-bit palette PNG."""
    rows = [pixels[y * width:(y + 1) * width] for y in range(height)]
    index, entries = palette(Counter(pixels))
    raw = b"".join(b"\0" + bytes(index[c] for c in row) for row in rows)

    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))

    return (b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 3, 0, 0, 0))
            + chunk(b"PLTE", b"".join(map(bytes, entries))) + chunk(b"IDAT", zlib.compress(raw, 9))
            + chunk(b"IEND", b""))


def encode(path, data, width, height):
    path.write_bytes(png([c & 0xffffff for c in memoryview(data).cast("I")], width, height))


class Desktop:
    """One Xvfb and the environment that the application sees."""

    def __init__(self, root, binary):
        self.root = root
        self.home = root / "home/demo"
        (root / "run").mkdir(mode=0o700)
        # Anything below the real /home is hidden from the application, so use a copy.
        self.binary = shutil.copy2(binary, root / "aconsole")
        read, write = os.pipe()
        self.server = subprocess.Popen(
            ["Xvfb", "-displayfd", str(write), "-screen", "0", "{}x{}x24".format(*SCREEN),
             "-nolisten", "tcp", "-noreset", "-fbdir", root], pass_fds=[write], stderr=subprocess.DEVNULL)
        os.close(write)
        with open(read) as number:
            display = number.readline().strip()
        if not display:
            sys.exit("Xvfb did not start")
        self.env = {"PATH": os.environ["PATH"], "DISPLAY": ":" + display, "HOME": "/home/demo",
                    "LC_ALL": "C.UTF-8", "XDG_RUNTIME_DIR": str(root / "run"), "WINIT_X11_SCALE_FACTOR": "2"}

    def command(self, *args):
        """Run the application where /home holds only the demo user."""
        unshare = ["unshare", "-m"] if os.geteuid() == 0 else ["unshare", "-rm"]
        return [*unshare, "sh", "-c", 'mount --bind "$0" /home && exec "$@"',
                self.root / "home", self.binary, *args]

    def xdo(self, *args):
        return subprocess.run(["xdotool", *map(str, args)], env=self.env, check=True, timeout=15,
                              stdout=subprocess.PIPE, text=True).stdout.strip()

    def frame(self):
        """Read the window's pixels from the XWD file that Xvfb maintains."""
        data = (self.root / "Xvfb_screen0").read_bytes()
        header = struct.unpack(">25I", data[:100])
        assert header[11] == 32, "expected 32 bits per pixel"
        start, stride = header[0] + header[19] * 12, header[12]
        return b"".join(data[start + y * stride:start + y * stride + self.width * 4]
                        for y in range(self.height))


class App:
    """A running window. Leaving the block ends it."""

    def __init__(self, desktop, save, *args):
        self.desktop, self.save, self.args = desktop, save, args

    def __enter__(self):
        d = self.desktop
        (d.home / ".count").write_text("0")
        self.process = subprocess.Popen(d.command(*self.args), env=d.env, stdout=subprocess.DEVNULL,
                                        stderr=subprocess.DEVNULL)
        try:
            self.window = d.xdo("search", "--sync", "--onlyvisible", "--pid", self.process.pid).split()[-1]
            d.xdo("windowfocus", "--sync", self.window)
            shape = dict(line.split("=") for line in d.xdo("getwindowgeometry", "--shell", self.window).split())
            assert (shape["X"], shape["Y"]) == ("0", "0"), "the window must start in the corner"
            d.width, d.height = int(shape["WIDTH"]), int(shape["HEIGHT"])
            assert d.width < SCREEN[0] and d.height < SCREEN[1], "the window does not fit the screen"
            # The window is black until its first frame.
            self.last = bytes(d.width * d.height * 4)
            self.park()
        except BaseException:
            self.__exit__()
            raise
        return self

    def __exit__(self, *_):
        self.process.terminate()
        self.process.wait(timeout=10)

    def key(self, *keys):
        self.desktop.xdo("key", *keys)

    def type(self, text):
        self.desktop.xdo("type", "--delay", 40, text)

    def click(self, x, y):
        self.desktop.xdo("mousemove", x, y, "click", 1)

    def park(self):
        """Keep the pointer out of the picture and off every control."""
        self.desktop.xdo("mousemove", SCREEN[0] - 10, SCREEN[1] - 10)

    def titled(self, title):
        deadline = time.monotonic() + 10
        while (name := self.desktop.xdo("getwindowname", self.window)) != f"aconsole — {title}":
            assert time.monotonic() < deadline, f"expected the tab {title}, but the window shows {name}"
            time.sleep(.05)

    def open_tabs(self, titles):
        self.titled(titles[0])
        for title in titles[1:]:
            self.key("ctrl+shift+t")
            self.titled(title)
        self.key("alt+1")
        self.titled(titles[0])

    def snap(self, name=None, still=.4):
        """Wait for a new frame that stays the same for a moment, then save it."""
        deadline = time.monotonic() + 15
        frame, since = None, 0
        while True:
            now, current = time.monotonic(), self.desktop.frame()
            if current != frame:
                frame, since = current, now
            elif frame != self.last and now - since >= still:
                break
            assert self.process.poll() is None, "aconsole exited"
            assert now < deadline, f"no new, steady frame for {name}"
            time.sleep(.05)
        self.last = frame
        if name:
            self.save(name, frame, self.desktop.width, self.desktop.height)


def capture(desktop, language, save):
    titles = TEXT[language][0].split()
    config = desktop.home / ".config/aconsole/aconsole.toml"

    def configure(ui, terminal, position="top", hide_title_bar="false"):
        config.write_text(CONFIG.format(language=language, ui=ui, terminal=terminal, position=position,
                                        hide_title_bar=hide_title_bar))

    configure("aconsole-light", "aconsole-dark")
    fonts = subprocess.run(desktop.command("--explain-font", "終"), env=desktop.env, text=True,
                           capture_output=True)
    if fonts.returncode:
        sys.exit(fonts.stderr + "Hiding /home needs root or unprivileged user namespaces.")
    if "Noto Sans" not in fonts.stdout:
        sys.exit("Install fonts-noto-cjk first. The screenshots use it for Chinese, Japanese, and Korean.")
    with App(desktop, save) as app:
        app.open_tabs(titles)
        app.snap("terminal")
        app.click(desktop.width - 30, 32)
        app.snap("menu")
        app.key("Escape")
        app.park()
        app.key("ctrl+shift+i")
        app.snap("resources", still=1.5)
        app.key("ctrl+shift+i", "alt+3")
        app.titled(titles[2])
        app.key("ctrl+shift+Home", "ctrl+shift+f")
        app.type("status")
        app.snap("search")
        app.key("Escape", "alt+4")
        app.titled(titles[3])
        subprocess.run(["xclip", "-selection", "clipboard"], env=desktop.env, check=True, text=True,
                       stderr=subprocess.DEVNULL, input="cargo fmt --check\ncargo clippy\ncargo test\n")
        app.key("ctrl+shift+v")
        app.snap("paste")
        app.key("Escape")
        app.snap()
        app.type("exit 3")
        app.key("Return")
        app.snap("session-end")

    configure("paper", "follow-ui")
    with App(desktop, save) as app:
        app.open_tabs(titles)
        app.snap("paper")

    configure("graphite", "follow-ui", "left", "true")
    with App(desktop, save) as app:
        app.open_tabs(titles)
        app.key("alt+2")
        app.titled(titles[1])
        app.snap("vertical-tabs")

    config.write_text(f'[ui]\nlanguage = "{language}"\n')
    with App(desktop, save, "--settings") as app:
        app.snap()
        for y, name in ((452, "settings-appearance"), (247, "settings-shortcuts")):
            app.click(120, y)
            app.park()
            app.snap(name)


def main():
    parser = argparse.ArgumentParser(description="Retake the guide screenshots.")
    parser.add_argument("binary", nargs="?", type=Path, default=REPO / "target/release/aconsole")
    parser.add_argument("--language", choices=TEXT, help="retake one language only")
    parser.add_argument("--output", type=Path, default=REPO / "docs/images", metavar="DIR")
    args = parser.parse_args()
    if missing := [package for tool, package in TOOLS.items() if not shutil.which(tool)]:
        sys.exit("Install these packages first: " + ", ".join(missing))
    if not args.binary.is_file():
        sys.exit(f"{args.binary} not found. Run sh tools/build.sh release first.")

    languages = [args.language] if args.language else list(TEXT)
    with (tempfile.TemporaryDirectory(prefix="aconsole-shots.", dir="/tmp") as tmp,
          ProcessPoolExecutor(max_workers=2) as pool):
        done = []
        for language in languages:
            root = Path(tmp) / language
            shots = root / "shots"
            shots.mkdir(parents=True)
            demo_home(root / "home/demo", language)
            desktop = Desktop(root, args.binary)
            try:
                capture(desktop, language, lambda name, data, width, height: done.append(
                    pool.submit(encode, shots / f"{name}.png", data, width, height)))
            finally:
                desktop.server.terminate()
                desktop.server.wait(timeout=10)
        # Replace the images only after every scene succeeded.
        for image in done:
            image.result()
        for language in languages:
            target = args.output / language
            target.mkdir(parents=True, exist_ok=True)
            for image in sorted((Path(tmp) / language / "shots").iterdir()):
                shutil.copyfile(image, target / image.name)
                print(target / image.name)


if __name__ == "__main__":
    main()
