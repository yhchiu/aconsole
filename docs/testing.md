# Testing and visual verification

English | [繁體中文](testing.zh-TW.md)

Run everything from the repository root. Decide what to run under [Choose tests](#choose-tests), then use the commands in [Run tests](#run-tests). Changes to the interface also need a check of the display and its behavior in the running application.

Before you start, read the [acceptance plan](plans/20261215_aconsole/acceptance.md) and the spec for the feature, and write down the steps to reproduce, what you should see, and what should happen. When fixing a bug, reproduce it first on the version before the change, then verify the fix with the same steps. Each `verification.md` describes the version tested at the time, so check current defaults in the [example config](../examples/aconsole.toml). The records under `docs/plans` are in Traditional Chinese.

## Choose tests

Combine every row that applies to your change. For Rust changes, run `sh tools/build.sh check` first. Desktop tests use the executable you just built: `sh tools/build.sh release` on Linux, or `sh tools/build.sh windows` to cross-build for Windows from Linux. For native builds, see [Building from source](building.md).

| Change | Automated checks | Verify in the running application |
|---|---|---|
| Fonts, grid, cursor, highlighting, rendering backend | Canvas and glyph tests, `--ignored` tests on a separate X11 display, and `legacy_gl` | Read back the affected area and check wide characters, clipping, scrolling, and leftovers after redraws. Also check the cursor position and copied text |
| Mouse, keyboard, menus, tabs, search | Event dispatch tests, [smoke.py](../tools/smoke.py), Windows [desktop](../tools/vm/README.md#windows-desktop) | Open, operate, and cancel with real input, then complete the action once. Check focus, the target tab, the clipboard, and the data the PTY received |
| Settings, windows, display recovery | [Settings window tests](../tools/vm/README.md#standalone-settings-window), [titlebar.py](../tools/titlebar.py), [settings_reuse.py](../tools/settings_reuse.py) | Open settings directly and from a terminal. Compare the draft, the file, the display after reopening, and the original session. Add resizing, focus loss, or device recreation if relevant |
| PTY, terminal protocols, remote sessions | [TUI](../tests/tui.rs), [ConPTY](../tests/conpty.rs), [SSH and tmux](../tools/vm/README.md#ssh-and-tmux) | Check the bytes, display, and size that the foreground program receives. After exiting or reconnecting, confirm that the same session still works |
| VM tools | `sh tools/vm/test.sh`, `python3 -B tools/vm/lab.py test all --dry-run` | Run the relevant cases in an authorized environment and check the report, exit code, and cleanup. A dry run only lists the tests |
| Packaging and release workflow | `sh tools/test-build.sh`, `python3 tools/test-workflow.py` | [Install, upgrade, start, and remove the packages](#packages) on each affected platform |
| Possible effect on performance or resource cleanup | Choose the affected paths and baseline versions according to [AGENTS.md](../AGENTS.md) | Run exclusive measurements separately, following [section 4 of the acceptance plan](plans/20261215_aconsole/acceptance.md#4-記憶體與效能). Keep screenshots, pixel readback, and visual checks apart from timing |

## Run tests

### General checks

~~~sh
sh tools/build.sh check
cargo run --locked --release --example lifecycle
cargo test --locked --test tui -- --ignored
~~~

`check` verifies formatting, runs Clippy, and tests every Cargo target, in that order. The TUI test needs Vim, less, and tmux.

### Windows

The general tests cover Windows PowerShell 5.1. With PowerShell 7 and Git for Windows installed, run these commands in PowerShell. For portable copies, set `ACONSOLE_PWSH` and `ACONSOLE_GIT_BASH` to the paths of `pwsh.exe` and `bin\bash.exe`.

~~~powershell
cargo test --locked --bin aconsole conpty_preserves_control_chords
cargo test --locked --test conpty -- --include-ignored
cargo build --locked --release
.\tools\windows-copy.ps1
~~~

The first test waits for ConPTY to request Win32 Input Mode, injects synthetic key events into aconsole and reads the keys back in Windows PowerShell. It bypasses the desktop message loop. Also check [key identity, repeats, IME and passthrough](plans/20261223_win32_input/verification.md#按鍵辨識) in a live window.

The last command follows [COPY-01 in the acceptance plan](plans/20261215_aconsole/acceptance.md) and tests selection and copying in three shells at 40, 80, and 120 columns. Use a dedicated, unlocked Windows test desktop at 100% scaling with an English keyboard and at least 1280×800 of screen space. The script moves the mouse, sends keys, and overwrites the system clipboard. Use `-App` to test a release executable in another location.

### Linux desktop

Build with `sh tools/build.sh release`, then run the synthetic tests in a dedicated Xvfb. They need Python 3.11 or later, xauth, xvfb, xdotool, and xclip. The font and pixel tests also need fonts-noto-cjk and Mesa software OpenGL. The tests send keyboard events and overwrite that display's clipboard. On a Wayland desktop, first unset `WAYLAND_DISPLAY` and `WAYLAND_SOCKET` in a subshell for the tests.

~~~sh
xvfb-run -a cargo test --locked --bin aconsole -- --ignored
ACONSOLE_TEST_BINARY="$PWD/target/release/aconsole" xvfb-run -a cargo test --locked --test legacy_gl -- --ignored
xvfb-run -a python3 tools/smoke.py
xvfb-run -a python3 tools/settings.py
xvfb-run -a -s "-screen 0 1600x1100x24" python3 tools/bench.py
~~~

With xfwm4, xprop, and dbus-run-session installed, you can verify toggling the title bar, moving, resizing, window buttons, fullscreen, session preservation, and returning to the settings window from another terminal on a separate desktop.

~~~sh
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- python3 tools/titlebar.py
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- python3 tools/settings_reuse.py
~~~

Weston and Xvfb test startup, close confirmation, and continuous operation on Wayland. By default, the last two commands measure for 30 minutes and 72 hours, plus warm-up.

~~~sh
timeout 45 sh tools/wayland.sh
xvfb-run -a python3 tools/soak.py cycles
xvfb-run -a python3 tools/soak.py steady
xvfb-run -a python3 tools/soak.py rotate
~~~

The measurement tools print only statistics. Private memory on Linux includes software rendering in the same process. Child processes are listed separately, and external GPU memory and the Windows console host need their own sampling. The custom-drawn menus currently have no native screen reader semantics.

### Debian compatibility

Build the [Linux packages](building.md#linux-packages) first, then run these commands on a Linux x86-64 host with Docker and a Weston version that supports stable xdg-shell. The four containers share the host kernel and check the same executable's ABI, dynamic dependencies, X11, settings, PTY, and Wayland on each release. The last command uses the buster image to boot Debian 10's Linux 4.19 kernel in QEMU and verifies that child processes ignoring SIGHUP are still cleaned up without pidfd.

~~~sh
for suite in buster bullseye bookworm trixie; do
    sh tools/compat/debian.sh "$suite" || exit 1
done
sh tools/compat/kernel.sh
~~~

### Packages

`tools/test-build.sh` checks the packaging scripts with stand-in executables. It needs Python 3.11 or later, dpkg-deb, rpmbuild, cpio, NSIS, 7z, and desktop-file-validate. `tools/test-workflow.py` runs the shell steps of the release workflow with a stub `gh` and needs PyYAML.

The following tests use the files in `target/dist` and compare the installed executable with the portable one. `deb.sh` and `rpm.sh` need Docker and network access. For each distribution, they let apt or dnf resolve the dependencies in a clean container, upgrade from a simulated older version, start the installed program on X11 and Wayland, and remove it. AlmaLinux 8 has no Weston package and AlmaLinux 10 has no X server, so those two cover only X11 or only Wayland.

~~~sh
sh tools/check-release.sh
for suite in buster bullseye bookworm trixie; do
    sh tools/compat/deb.sh "$suite" || exit 1
done
for image in fedora:45 almalinux:8 almalinux:9 almalinux:10; do
    sh tools/compat/rpm.sh "$image" || exit 1
done
~~~

On Windows, copy `target/dist` over and run this in Windows PowerShell on a disposable, unlocked desktop. The script stops if aconsole is already installed or has settings. It starts the portable and the installed program, reads the display back, types into the terminal, and covers silent installation, upgrades, both shortcut choices, and removal.

~~~powershell
.\tools\test-windows-package.ps1
~~~

### Remote KVM

To drive restorable Windows and Linux guests from Linux, see [Remote KVM tests](../tools/vm/README.md). These commands check the tools and list every test locally without connecting to a remote host.

~~~sh
sh tools/vm/test.sh
python3 -B tools/vm/lab.py test all --dry-run
~~~

### Known gaps

The 72-hour multi-tab tests on Windows and Linux are still to be completed. For the cases already run and their limits, see the [implementation and verification record](plans/20261215_aconsole/verification.md).

## Prepare the desktop

Use only an isolated desktop with synthetic text, temporary settings, and its own clipboard. Record the version, desktop, actual rendering backend, font, language, scaling, and terminal size. Fix the cursor, pointer position, and scroll position, and keep them the same when comparing two versions. Performance acceptance always uses 120×40, 14 points, 100% scaling, and a steady cursor. Functional cases choose their own size, for example 40, 80, and 120 columns for COPY-01.

- **Linux X11**: use a separate Xvfb. For window management, add xfwm4 and D-Bus as described under [Linux desktop](#linux-desktop). `legacy_gl` uses a 24-bit Xvfb without a window manager and checks the red block on the terminal's last row and the light and dark pixels in the settings heading. Passing it only means that [those areas](../tests/legacy_gl.rs) meet the conditions.
- **Linux Wayland**: use `timeout 45 sh tools/wayland.sh` to test startup in Weston and reuse of the settings window. Test input and focus separately with the [nested Weston tests](../tools/vm/README.md#input-and-menus-on-a-debian-desktop). For visual checks, capture the Weston window from a dedicated outer X11 desktop, or use the compositor's screenshot tool on a real Wayland desktop. Confirm that the application under test uses Wayland, and list results for real input methods and multiple monitors separately.
- **Windows**: run [windows-copy.ps1](../tools/windows-copy.ps1) or the authorized [KVM desktop test](../tools/vm/README.md#windows-desktop) on an unlocked, dedicated Windows desktop. Confirm the foreground window, scaling, and visible area. Use Snipping Tool with a delay to capture menus, or read back specific points as in [GetPixel](../tools/vm/drivers/input.ps1). After a successful Bopomofo selection, still check the position of the candidate window relative to the cursor. Snipping Tool may change the focus and clipboard, so test those two in a separate run.

List software rendering, physical GPUs, local desktops, and remote desktops separately. A cross-build only proves that the code compiles. If an affected desktop is not available, mark it as not run and explain why.

## Capture and inspect the display

Find the window and process from this run, confirm focus, and then send input. Wait, with a time limit, until this action's frame is submitted or a specific area changes as expected. An existing window, a fixed delay, or two identical frames do not prove that new content is on screen. Before capturing, remove anything covering the window, and keep enough around it to judge edges and focus.

### Capture the main menu open and closed

These commands use the Linux release, Xvfb, xauth, xdotool, and standard Debian command-line tools. Send keys only to the virtual desktop created here. Xvfb's `-fbdir` provides an XWD image of the whole desktop. The script waits for [menu_state](../src/benchmark.rs) to report that the panel was submitted, then takes the second image after the matching close signal. The foreground receiver writes keys unchanged to a temporary file.

~~~sh
sh tools/build.sh release &&
shots=$(mktemp -d /tmp/aconsole-ui.XXXXXXXX) &&
xvfb-run -a -s "-screen 0 1024x768x24 -nolisten tcp -fbdir $shots" \
    env shots="$shots" timeout 30 sh -eu <<'SH'
unset WAYLAND_DISPLAY WAYLAND_SOCKET
export XDG_RUNTIME_DIR="$shots" XDG_CONFIG_HOME="$shots" WINIT_X11_SCALE_FACTOR=1
printf '[ui]\nlanguage="zh-TW"\n[cursor]\nblink=false\n' > "$shots/test.toml"
ACONSOLE_BENCH=verified ACONSOLE_MENUS=1 target/release/aconsole \
    --config "$shots/test.toml" -e /bin/sh -c \
    'stty raw -echo; printf "A中B文C\033]2;UI-ready\007"; exec cat > "$XDG_RUNTIME_DIR/input"' \
    > "$shots/states" &
app=$!
trap 'kill "$app" 2>/dev/null || true; wait "$app" 2>/dev/null || true' EXIT
win=$(xdotool search --sync --onlyvisible --all --pid "$app" --name UI-ready)
xdotool windowfocus --sync "$win"
test "$(xdotool getwindowfocus)" = "$win"
xdotool key ctrl+shift+m
until grep -q '^menu_state [0-9]* 11 ' "$shots/states"; do sleep 0.05; done
cp "$shots/Xvfb_screen0" "$shots/open.xwd"
test "$(xdotool getwindowfocus)" = "$win"
xdotool key Escape
until awk '$1=="menu_state" && $3==11 {opened=1}
           opened && $1=="menu_state" && $3==99 {closed=1}
           END {exit !closed}' "$shots/states"; do sleep 0.05; done
cp "$shots/Xvfb_screen0" "$shots/closed.xwd"
test "$(xdotool getwindowfocus)" = "$win"
xdotool key a
until test -s "$shots/input"; do sleep 0.05; done
printf a | cmp - "$shots/input"
printf 'PTY OK, inspect %s/open.xwd and %s/closed.xwd\n' "$shots" "$shots"
SH
~~~

Open both images in a viewer that supports XWD, or convert them with ImageMagick 7 using `magick "$shots/open.xwd" "$shots/open.png"`, and the same for the closed image. Stay in the same shell to reuse `$shots`. Check these three points at full size. The example runs the interface in Traditional Chinese.

1. **Open**: the main menu panel appears below the tab bar with 新增分頁 (New tab) highlighted and 複製 (Copy) disabled. 分頁 (Tabs) and 編輯 (Edit) have submenu arrows on the right, and shortcuts do not overlap the text. `A中B文C` stays in place at the top left.
2. **Closed**: after Esc, the panel and its shadow are gone, and the content, tabs, and grid have not moved. In the signals, `11` is the main panel and `99` means no menu. `99` also appears at startup, so the example accepts a close signal only after the menu opened.
3. **Input**: `PTY OK` means the receiver got exactly one `a`. You still need to inspect both images. If the script times out, loses focus, or captures incompletely, record the failing step and find out why.

Run it again with the language set to `en`. When comparing versions, keep the captures from the previous version before rebuilding, and compare the same states one by one. Afterwards, remove only the temporary directory created by this run.

### Retake the guide screenshots

After a visible change, retake the images in `docs/images`. This needs the Linux release build, git, xvfb, xdotool, xclip, and fonts-noto-cjk.

~~~sh
sh tools/build.sh release
python3 tools/screenshots.py
~~~

[screenshots.py](../tools/screenshots.py) starts its own Xvfb at 200% scaling, operates the application with synthetic content, and replaces the images only after every scene succeeded. The application sees a temporary `/home/demo` instead of the real `/home`, which needs root or unprivileged user namespaces. Use `--language en` for one language and `--output DIR` to leave the current images alone. The `cargo test` output and the service log are sample text.

An unchanged scene gives an identical file with the same font versions, so `git status` lists what changed. The resource panel is the exception, because its numbers differ in every run. Look at each changed image at full size, and check the text and alt text around it. If a control moved, adjust the click positions in the script.

### Choose how to compare

- **Pixel or area comparison** suits borders, backgrounds, highlighting, cursors, and leftovers. Fix the size and backend, check the area that should change, then the neighboring area that should not. Avoid glyphs, the cursor, and rounded corners when comparing backgrounds. When reading a canvas, confirm whether the channels are RGBA or BGRA, then verify the result by reading back the actual window.
- **Visual inspection** suits glyphs, alignment, legibility, candidate windows, covered menus, and scaling. Antialiasing can differ between platforms and font versions, so judge by characters, positions, and edges. For flicker or brief leftovers, watch the action or consecutive frames.
- **Deciding on a regression**: write down the expected difference first. When you fix highlighting, the wrong area from the old version should change and other columns should stay the same. If the images differ, record the area, the expected value, and the actual value instead of relying on a percentage for the whole image.

## Verify the result of the action

Choose the items that relate to the change, confirm the initial value, then perform the action. Each time, make sure the result comes from this action. For example, print different markers in different tabs, and put different text on the clipboard before copying.

- **Layout**: English and Traditional Chinese, normal and narrow windows, 100% and the affected high DPI, all four corners, and very long text. Check clipping, overlap, disabled states, and clickable areas.
- **Mouse**: hover, press, drag out, drag back, release, and click outside. Check highlighting and focus, confirm that an action happens only once, and that a click closing an overlay does not pass through it.
- **Keyboard and input methods**: perform the same action from the keyboard and test the arrow keys, Enter, Esc, holding a key, cancelling composition, and losing focus. Confirm that focus returns, control keys do not leak to the program, and the first key back in the original session appears only once.
- **External results**: check the raw format, spaces, and line breaks on the clipboard. For the PTY, the raw input receiver in [smoke.py](../tools/smoke.py) shows the actual bytes. For settings, compare cancel, apply, the saved file, and the result after reopening. When a test fails or is cancelled, check that what should not change did not.

### Select wide characters by dragging

On a dedicated desktop with a 14-point font, 100% scaling, and automatic copying on, print `A中B文C`. When reusing the example above, add `[font]` and `size=14.0` on the next line to the generated TOML, and insert the drag before `xdotool key a`. Test each case separately so that repeated presses are not taken as a double-click.

First confirm the grid origin and cell size. In this setup, the first cell starts at (10, 40) and each cell is 12×24 pixels. Hold the rightmost pixel of 中 with `xdotool mousemove --window "$win" 45 52 mousedown 1`, then move 2 pixels right with `xdotool mousemove --window "$win" 47 52`. Read back the display after every move, and finally release with `xdotool mouseup 1`. Here the selection starts at x=48 and the midpoint of B is x=52. For other sizes, convert from the actual coordinates and 25% of a cell's width.

| Action | Display | Independent check |
|---|---|---|
| Press on the rightmost pixel of 中, move 2 pixels right, then 1 more | No highlight for the first two pixels. At 3 pixels, both cells of 中 are highlighted together | After releasing, `xclip -selection clipboard -o` returns 中 |
| Drag again to the midpoint of B, then 1 pixel further | Only 中 is selected at the midpoint, and B joins once you pass it | After releasing, you get only 中B |
| Put a different marker on the clipboard, drag out a selection, then return to where you pressed and release | The highlight disappears completely, with nothing left around the neighboring cells or cursor | The clipboard keeps the marker |

Also test backward and multi-line selection. With mouse reporting on, hold Shift while dragging and confirm that the foreground program receives nothing from the local gesture. See the [selection test record](plans/20261221_selection/verification.md) and the [selection boundary tests](../src/selection.rs).

## Records and completion

Write the results to the plan's `verification.md`. Each row covers one platform and case, with the display and behavior judged separately. You can copy this format.

~~~markdown
## Date and version tested

- Version, build method, comparison version, platform, and backend
- Language, font, scaling, columns and rows, initial settings, test data, and commands to repeat the run

| Case and steps | Expected display and behavior | Actual display and how it was checked | Actual result and evidence | Verdict and reason |
|---|---|---|---|---|
| | | | | |

- Existing failures, new regressions, items not run, and reasons
~~~

A case passes only when both the display and the behavior match. A mismatch you observed is a failure, missing evidence is inconclusive, and anything you did not run is not run. Commit only anonymized summaries, synthetic test data, and repeatable steps. Keep raw screenshots, recordings, logs, host information, and real user content out of the repository and public artifacts.
