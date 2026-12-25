# Remote KVM tests

English | [繁體中文](README.zh-TW.md)

The control machine needs Linux, Python 3.11 or later, and OpenSSH. Copy `config.example.toml` outside the repository, then set an SSH target with a verified host key and a dedicated remote directory. Dry runs need neither SSH nor KVM. Run all commands from the repository root.

~~~sh
python3 -B -m unittest discover -s tools/vm/tests -t tools/vm
python3 -B tools/vm/lab.py test all --dry-run
python3 -B tools/vm/lab.py --config "$LAB" prepare
~~~

Exit code 0 means the requested cases passed, 1 means a test failed, 2 means the arguments or environment are incomplete, and 3 means cleanup failed or could not be confirmed. Results go to `target/vm/results` as JSON and Markdown. The run ID printed on standard error is only for local recovery.

Log in to the host over a dedicated SSH account with systemd administration rights. Create the dedicated directory in advance, owned by root and traversable but not writable by libvirt-qemu (0710). All runs share one host lock, and an uncleaned run manifest blocks the next run. If the control machine disconnects, wait for the original job to release the lock, then run cleanup with the original config and the printed run ID. Cleanup is safe to repeat. If the manifest does not match the directory or the systemd services, the tool keeps that run for the administrator to inspect.

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" cleanup --run "$RUN"
~~~

## Import base images

The host needs QEMU, systemd, OVMF, swtpm, dpkg-deb, genisoimage, cloud-localds, and a libvirt-qemu that can use KVM. Put a shut-down Ubuntu cloud image and a Windows 11 image with a dedicated local account outside the work directory, and use them read-only. Run `sha256sum` on each and record the digests in the external config. The Windows directory holds `system.qcow2`, `vars.fd`, and `tpm/tpm2-00.permall`, in that order. They must come from the same firmware and TPM. If swtpm uses separate libraries, set `windows.library`.

`prepare` verifies the two standalone qcow2 images, the firmware variables, and the TPM state. It fetches tools from pinned release sources and still checks SHA-256 on cache hits. Set the optional `windows.iso` to verify existing media, or `windows.url` to download an ISO from Microsoft. Only the zh-TW evaluation edition of Windows 11 Enterprise LTSC 2024 is accepted at present. To create a new base image, use verified media in an isolated, offline Q35 guest with Secure Boot OVMF and TPM 2.0. `provision/unattend.xml` contains only an installation template. `provision.install.answer` adds the license acceptance field only when it receives the Boolean `True`. Partition the disk and create the test account by hand, remove the answer file and automatic logon, eject the installation disc, and shut down normally before importing. `prepare` never installs an operating system or overwrites an existing disk.

Local logon uses an English keyboard, a single dedicated account, 1280×800, and 100% scaling. Build `login_shape` from a sign-in prompt that an administrator has checked: capture a P6 image over QMP, pass its RGB pixels to `provision.guest.shape`, and store only the digest in the external config. The password file must be host root 0600 with 12 to 100 characters from letters, digits, and `!.-`. Keys are sent only after the prompt area matches twice. After logon, tests start from a read-only disc. Test keys and scripts are never written to the base image.

Within your authorized scope, generate the installation fragment as follows. Write the output to a protected temporary directory outside the repository. If the import check finds an answer file under Panther, remove it as an administrator inside a separate overlay disk, shut down normally, and export a standalone disk with `qemu-img convert`. Copy that run's `vars.fd` and TPM state as well, update the external digests, then run `prepare` again.

~~~sh
(cd tools/vm && python3 -B -m provision.install --accept-eula "$STAGING/Autounattend.xml")
~~~

## Quick regression

Use the same Rust and MinGW-w64 environment as `tools/build.sh windows`. Each call builds the GNU release and the ConPTY test once and takes the executables from Cargo's JSON output. Both the control machine and the remote host verify the PE architecture, commit format, complete file list, and digests. The three base SHA-256 digests are read again before every boot. The guest checks its own temporary area and writes markers with the same file names, requires all three tests to run, and confirms that the window responds and exits normally. The time limit includes host checks and startup.

~~~sh
python3 tools/vm/lab.py --config "$LAB" test smoke
python3 tools/vm/lab.py --config "$LAB" test smoke
~~~

## Windows desktop

~~~sh
python3 tools/vm/lab.py --config "$LAB" test desktop
~~~

Run smoke first. On a 1280×800 desktop, the right side of a 120-column window extends past the screen, so the test positions the pointer only within the first 82 columns and checks the full text separately. The desktop test overwrites only the isolated guest's clipboard. `windows-copy.ps1` verifies 100% scaling, 12×24 cells, and the window size, then uses the three specified shells at 40, 80, and 120 columns. It checks soft wraps, hard breaks, forward and backward drags, triple clicks, ANSI, and HTML with plain text against the raw formats. `CheckGuards` deliberately supplies the wrong foreground process and skips keystrokes to confirm that neither can produce a valid result.

The desktop test uses US English and Microsoft Bopomofo keyboard layouts, starting with English. It checks the window handle before every key or click. English and Traditional Chinese each use a clean config file, and results are judged from titles, file contents, and new clipboard output from the foreground tab. The Bopomofo test opens the candidate window, selects a character, switches back to English, and confirms that the first key typed afterwards appears exactly once. The candidate window position and glyphs still need a visual check.

The test then uses 20 separate markers to check tabs, rebinding through hot reload, and the tab menu. Each of the three shells keeps its first tab, warms up once, then opens and closes ten tabs. A pass requires the child process to exit and the first tab's marker to return. Neovim and offline Codex use tools with automatically verified digests and separate temporary directories. The test covers paging, the new-tab key during passthrough, exiting, and returning to the shell, and needs no login. Run `prepare` again after updating the tool list.

## SSH and tmux

~~~sh
python3 tools/vm/lab.py --config "$LAB" test ssh
~~~

The Linux image needs cloud-init, OpenSSH, tmux, Vim, less, htop, and Git. Windows needs the optional OpenSSH Client feature. The test creates one-time settings with cloud-localds and uses two Ed25519 key pairs, one for the server and one for the client. The Linux port exists only on the loopback interface of a dedicated network namespace, which both QEMU guests share. Windows verifies the host strictly against the known_hosts file delivered on the disc. Local selection, the remote buffer, OSC 52, pasting into the second tab, and cancellation must match piece by piece. Git uses only a temporary local repository. Finally, the test disconnects this run's Windows network adapter through QMP and requires OpenSSH to detect the lost connection while another tab stays usable.

## Desktop across clients

~~~sh
python3 tools/vm/lab.py --config "$LAB" test rdp
~~~

The Windows guest under test must already have Remote Desktop with NLA enabled, and the test account must be allowed to log on remotely. The Linux viewer targets Debian 13. `prepare` finds the exact versions and SHA-256 digests of missing packages through the host's verified APT index and downloads them to a dedicated cache without installing them on the host. If the index is updated and the cache no longer matches, run `prepare` again. Xvfb and FreeRDP run in separate services with private temporary directories on the same test network. Only the text clipboard is allowed, and no host directory is shared.

A second Windows guest mounts only the MSTSC driver and this run's logon data, and uses the certificate fingerprint that the guest under test provides over the serial port. Neither Windows guest keeps disk changes from an earlier session. The viewers request 1440×900, 1024×688, and 1280×800 in turn against the same guest, checking the actual pixels and both tmux panes each time.

## Reports

You can pass `--baseline PATH` more than once to point to `result.json` files from at least two earlier runs of the same artifact. Results are compared only when the case, environment, exclusivity, units, sample counts, and baseline version all match. The baseline center is the median and the variation is the maximum minus the minimum. A new regression is flagged only when a measurement exceeds the center plus the variation. The original and candidate keep their own specification results. P95 uses the nearest rank, so 1,000 samples use the 950th. CPU counts one logical core as 100%. JSON and Markdown come from the same allowlist of fields. Runs with missing samples or diagnostic values cannot produce a formal verdict.

## Exclusive measurements

A normal `benchmark` always uses a 120×40 terminal and a 14-point font with cursor blinking off. The current product default is 12 points, so check the font size a run actually used before comparing old reports.

~~~sh
python3 tools/vm/lab.py --config "$LAB" test benchmark --quick
python3 tools/vm/lab.py --config "$LAB" test benchmark --platform windows
~~~

The default platform is Linux. Windows uses the GNU release over RDP. Ten seconds after connecting, the RDP viewer used for measurements moves the pointer outside the terminal and then moves it one pixel per minute, away from the taskbar. The driver still confirms focus for every key and does not resume after a disconnection. Both platforms use 4 virtual cores, a 1600×1200 desktop, and a 120×40 terminal. The rendering backend and device type are listed separately. When the virtual desktop's refresh rate is unknown, `refresh` is 0. Linux needs the Mesa Vulkan software renderer, XKB, and DejaVu fonts installed on the Debian 13 host. Run `prepare` first after changing packages.

Reserve enough time for the whole run and make sure the host has no other work before setting the top-level `exclusive` to true. The tool takes the host lock and checks for other QEMU processes and common compilers before starting and about every three seconds during the run. After excluding the systemd control groups of this run's guest and viewer, any sampling interval in which other user-space processes use more than 10% of one core in total voids the run and reports `busy`. This checks for host interference and does not change the product limits. It cannot stop other people from starting work, or catch every process that ends between two checks. The default is diagnostic mode. `--quick` validates only the workflow, with shorter warm-ups, sampling, and fewer open and close cycles. Both kinds of diagnostics are expected to exit with code 2.

The short benchmark also toggles the diagnostics panel in the process that always shows the menu bar, sampling for four seconds before opening, while open, and after closing. It lists the driver's median private memory next to readings from a separate starting point, with increments from two kinds of CPU time. Windows uses raw CIM process counters. Linux uses full smaps and the process CPU clock. These three segments are not part of acceptance.

Longer runs warm up for 60 seconds, once with the menu bar always visible and once with it hidden, then record every second for 300 seconds. Tab growth is the difference between the 60-second medians for one and ten tabs, divided by nine. Ten batches each open and close 100 tabs. `cycles` is the largest increase of the 60-second median over the baseline after each batch returns to one tab. The report keeps the baseline, every batch median, and the thread and HANDLE or FD counts at the end of each window, and checks the batch order and largest increase. If a run stops early, `stage` shows only the last statistic or batch received, and partial results are not used for acceptance. The main menu, foreground echo, echo after the menu test, and output in nine background tabs each take 1,000 samples after a warm-up. Both artifacts must support `ACONSOLE_BENCH=verified` to confirm numbered foreground echoes and frame submission. For detailed attribution of objects, caches, and GPU memory, see phase 9.

To enable the `reference` table in the example, set the absolute path of the original release on the control machine, its 40-character commit, its SHA-256, and the target platform. The original is measured twice first, then original, candidate, candidate, and original each cold-boot in that order. Without a reference, only the current working tree runs once. `timeout` is in seconds per run. Ten batches of PowerShell startups on Windows are slower, so raise it to suit the host.

### Single tab and settings window

Under the same release and exclusive conditions, each cold boot runs only one scenario. `idle` measures with the menu bar hidden and `idle-bar` with it always visible. `settings` and `settings-bar` open and cancel settings once in the same terminal, confirm that the child process has exited and the original PTY remains, then measure the same process. You can change the platform to linux.

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe settings
~~~

The settings scenario first takes 10 one-second samples of private memory before opening. After confirming the first settings frame and focus, it takes 30 pairs every 100 ms and lists medians for the main process, the settings process, and their synchronized sum. The peak is the largest sum of any pair. This diagnostic excludes the moment of startup. Shared mappings between processes can change which process Linux private pages are attributed to.

A single tab warms up for 60 seconds, then takes 300 one-second memory samples with the average CPU for that period, followed by 1,000 verified echoes. Only a complete single scenario lists limit verdicts. It cannot judge the whole benchmark, so the expected exit code is 2. Do not use `--quick` or combine separate runs.

## Continuous output and ten-tab rotation

~~~sh
python3 tools/vm/lab.py --config "$LAB" test soak --duration 30m --quick
python3 tools/vm/lab.py --config "$LAB" test soak --duration 72h --quick --platform windows
python3 tools/vm/lab.py --config "$LAB" test soak --duration 30m
~~~

`--quick` shortens continuous output to 12 seconds and the ten-tab rotation to 24 seconds, and checks only the procedure. The full rotation needs an explicit `test soak --duration 72h` and a longer `timeout`, such as 266400. Reserve a host, network, and guest license that can run without interruption. `test all` includes only the 30-minute run. `--platform` applies only to benchmark and soak. The roles in other cases stay the same.

1. Each tab uses a 1,000-line scrollback, prints 2,500 numbered ASCII lines, then keeps printing in batches of ten lines with 100 ms between batches. A full-tab copy confirms that earlier lines were evicted, line numbers are continuous, the line count equals the history plus the 40-line screen, and the first line advances between two snapshots. A formal run also compares two 30-second warm-up windows. Their median private memory must differ by no more than the larger of 10 MiB or 5%.
2. Continuous output takes 1,800 one-second samples in six segments and compares the first and last five minutes. The rotation prints for 30 seconds in each tab in turn, switches to it, and idles for 60 seconds after all ten tabs. It runs ten rounds per hour, keeps data from the same phase of the last 60 seconds, and takes the sample medians of the first and last six hours. The last segment must be within the larger of 10 MiB or 5% above the start. Medians of handles or file descriptors and threads are listed per segment, and a strict increase in every segment is a failure.
3. Sampling also checks the synthetic output programs and activity signals. A one-second sample that is 850 ms late, a stopped program, output that never saturates, missing or duplicate segments, or a timeout all prevent a pass. After an interruption, start again from a clean overlay disk. There is no way to merge short runs. Public results contain only segment statistics and numeric checkpoints, never raw lines or per-second samples.

Both drivers use `ACONSOLE_BENCH=budgets`. Every time a full-tab copy confirms line numbers, the application also prints one set of figures. This happens twice for each tab opened, once at the end of each of the two 30-second warm-up windows, and once at the end. The whole run is void if the checkpoint order or tab count is wrong, the scrollback is not full, a peak goes down, or glyph usage, peak, item peak, or eviction count differ between the two warm-up windows. Windows also reports as a Boolean whether an activated Windows product was found, without reading the key.

- The high-water mark of each PTY direction is checked per tab and must be ≤ 1 MiB, including pieces retained but not yet consumed or written. Each tab keeps at most 1,000 history lines and 32 MiB, with 128 MiB for the whole window. The window total is summed after the same eviction. Glyphs are limited to 64 MiB and 8,192 items.
- Other checks: OSC or DCS buffers 2 MiB, titles 1,024 bytes, links 1 MiB and 256 items, and local copies including extra formats 8 MiB. This run only prints numbered lines and copies whole tabs. OSC 52, pasting, searching, or the diagnostics panel is marked `unexpected` and fails a formal run. The nonzero limits of those paths need separate unit and desktop tests.
- These high-water marks apply only to this fixed workload. Older records without internal data remain an external measurement reference and do not count as passing the new test.

## Full regression

~~~sh
python3 tools/vm/lab.py --config "$LAB" test all --quick
~~~

This creates fresh smoke, desktop, ssh, rdp, benchmark, and steady environments in order. A short run shortens only the last two. Check that the first four passed, the last two have measurements with the reason `samples`, and every item's cleanup is `done`. The overall exit code is then 2. For the full run, drop `--quick` and reserve exclusive time as described above.

The `stage` in a desktop report is the last checkpoint completed. `tui-tools` means the offline tools were copied, `editor-ready` means Neovim reported VimEnter, `editor` requires the actual screen to match, and `tui2` means both TUIs have exited. The RDP `stage` is the current coordination phase, and `collect` means it started collecting results. Check `reason` and `cleanup` as well for both.

### Interpreting echo failures

`verified_us` in phase 9A reports key sequence numbers and microseconds from the same process in order. Both versions must support this format. Sequence numbers include menus and warm-up, while terminal echo numbers count only `x`. Timing starts when the GUI handles the keyboard event and ends when the same tab submits the complete echo or the menu. Both platforms stop at the first error and do not take extra samples. Reports distinguish `missing` (missing report or skipped number), `duplicate` (repeated or old number), `timeout` (a full five seconds), `tab_change` (switched tab or reset input), `overlap`, and `redraw` (drawing failure). The control machine separately limits the time of the whole run.

Run the following negative cases on an isolated Linux desktop. The foreground deliberately does not reply while the second tab keeps printing the same number, covering a tab switch, a second key, and a timeout. Drawing failures are injected by `tools/build.sh check`.

~~~sh
tools/build.sh release
xvfb-run -a -s '-screen 0 1600x1200x24 -nolisten tcp' python3 -B tools/vm/tests/verified_x11.py
~~~

### Windows background echo diagnostics

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe background
~~~

This uses RDP, a software device, and verified samples. It keeps the A3 Dx12 / Cpu setup and also recognizes Gdi / Cpu, listing backends separately. Every row restarts the application, warms up with one key, and lists the five largest values and the P95 of 100 samples. Do not combine it with quick, reference, or baseline. The report produces no formal metrics, and a complete diagnostic exits with code 2.

- `single` and `idle` are one and ten idle tabs. `one`, `three`, `five`, and `nine` have 1, 3, 5, and 9 background tabs at 20 lines per second each. `total1` to `total9` split 180 lines per second evenly. Two nine-tab groups repeat the same conditions.
- Steady-state groups first confirm the first write of every child process, then wait two seconds to exclude the startup of other tabs before checking rates in parallel. The first line must arrive within five seconds of the child process starting. Line counts in three consecutive one-second windows and every full window after them must be within ±10% of the target, with no pause over 500 ms. Focus is checked with a process marker unique to the first tab, and every tab is checked again after sampling. Late starts, stopped output, and wrong rates are recorded as `late`, `stopped`, and `rate`, and that result is discarded. Only writes at the producer are checked. VT parsing is not verified line by line.
- `immediate` uses the same producer and measures as soon as nine tabs open. `legacy` keeps the A3 behavior of sleeping 50 ms per line. `ordered` runs the 10D short test's echo, menu, tab growth, and two open and close cycles first. None of the three waits for the first line. They require only that the child process exists and the foreground echo matches. `unchecked` means rates were not checked, including controls without continuous output.

### Windows segment timing

~~~sh
for mode in timing minimal console console-minimal; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe "$mode"
done
~~~

The first two use RDP at 1600×1200. The last two use the local desktop at 1280×800, which clips the window. `minimal` uses a C# console program that only reads keys and writes numbers. The others use PowerShell. Both go through ConPTY. Only tracing sets `ACONSOLE_TRACE`. Each group warms up once and takes 1,000 samples. Menu operations and an equal idle period each start after running one tab in a new process. The nine-tab background group uses its own process and the old output command, and waits eight seconds after switching back. Use the background diagnostics to check rates.

The report lists the key sequence number of the 950th sample and the microseconds accumulated since that key. The acquire and upload column ends when pixels enters the `render_with` callback, covering surface acquisition, encoder creation, and texture upload. On Dx12, P95 minus this column is scaling, encoding, submission, and presentation. Gdi has no surface acquisition or upload, so this column equals the time after text drawing, and the remaining time includes acquiring the DC and sending pixels directly. Wakeups count `user_event` calls and frames count successful submissions. Both are cumulative for the process. Read and write queues are the foreground tab's peak bytes. CPU is the difference in process time within the group, in ms. `Host` adds conhost and OpenConsole, and `other` is PowerShell and the echo program excluding the foreground and the sampler. Over-limit samples are counted at >16.7 ms, and segment counts can overlap. Tracing cannot be combined with formal acceptance.

### Windows memory diagnostics by stage

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe footprint
~~~

This runs `tools/build.sh probe-windows` automatically. The build uses the same optimizations and locked versions as the release but goes to the diagnostic directory. Only `perf-probes` compiles in the code that steps in sync with the sampler. Each variable cold-starts one process. `base` and `repeat` use 1460×1006 at 14 points, `larger` uses 1510×1100, and `font` keeps the original size at 12 points. The logical terminal is fixed at 120×40 and ignores events that would change its rows or columns.

Stages cover an empty process, the window, a standalone Dx12 device, its release, a blank pixels surface, font loading, the terminal, the first ConPTY, and full release. The reserved and committed fields sum the region states from VirtualQueryEx, and committed includes mappings. Private resident memory counts non-shared pages from QueryWorkingSet. Private Bytes, Working Set, HANDLEs, threads, and GDI and USER objects are listed separately. The device and PTY columns count only objects held by the test, not driver internals. The report accepts only a complete, ordered set of 36 rows, gives no formal verdict, and exits with code 2.

### Windows first frame and recovery diagnostics

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe startup
~~~

This uses the diagnostic build and the same 120×40 foreground PowerShell. Once the window and first PTY are ready, it measures from device selection to the return of the first draw. It runs pixels, legacy, and native in order and then in reverse, each in a new process. `pixels` uses Dx12 directly, `legacy` creates pixels before switching to GDI, and `native` follows the current selection path. It also tries starting with only Gl or Vulkan. When no device is available, it checks that the shell survives an F5 retry. A zero under `unavailable` means there is no sample.

After a successful start, it checks repeated resizing, terminal device recreation, F5 after a simulated initialization failure, and that the child process stays the same. The paged peak is Windows PeakPagedMemorySize64. Private KiB are also listed 150 ms after the first frame, after resizing, and after device recovery. This command does not measure key P95. Formal latency and idle values come from the benchmark without probes.

### Menu diagnostics

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform linux --probe menu-idle
for platform in windows linux; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform "$platform" --probe menus
done
~~~

`menu-idle` uses new processes, first with the menu bar hidden and then always visible, each with a 60-second warm-up and 300 seconds of memory sampling. It then measures twice in reverse order, sizing the window of the always-visible process to match the hidden one's pixel count and recording the actual columns and rows. The fixed pixel count is only for attribution.

`menus` starts five new processes with the release, `verified`, and `ACONSOLE_MENUS`. It opens the main panel and the menu bar's File menu with Ctrl+Shift+M, and uses right click to open the terminal menu, the first tab's menu, and the new-tab button's profile menu. The RDP viewer does not move the pointer during mouse tests. Every attempt checks the menu type, the first submission, the closing submission after Esc, and the columns and rows. The first round stays open for three seconds to list extra submissions during that time, then opens and closes 100 times. Frame is the writable length of pixels or the GDI allocation, and glyphs is the estimated cache usage, both in bytes. The exit code is 2, and neither goes into the formal acceptance fields.

### Full regression for every menu type

~~~sh
for platform in windows linux; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform "$platform" --probe menu-cycles
done
~~~

Run this exclusively. Each type uses its own process, warms up while open for three seconds, verifies 1,000 opening and closing submissions, then warms up again after closing and measures 1,000 ordered echoes. Glyph usage, Private Bytes or Linux private pages, HANDLEs or FDs, and thread counts are read at cycle 0 and after every 100 closes. Both P95 values use the 950th sample and are compared with 16,700 μs separately. Results are listed only when all five groups and 55 checkpoints are complete. This run does not cover the other parts of the benchmark, so the overall exit code is still 2.

### Cost of continuous output on Windows

~~~sh
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe cost
~~~

Each group starts a new process of the diagnostic build. A C# producer reports the 64-character lines it has written through a shared counter, and the application checks the numbers in the terminal grid. Every non-idle group first writes 1,200 lines to confirm that history is full. `slow` prints 20 lines per second and the others 100. `full` draws normally. `background` prints in the second tab and sends an ordered echo to the first tab every second. `minimized` minimizes and restores the window. `parse` handles only the PTY and parsing after warm-up. `static` freezes text drawing but submits normally. `short` uses full presentation with only one line of history.

Each group collects fifteen one-second windows after warm-up. The `cost` fields in JSON are, in order, the group, second, elapsed ms, lines produced, lines parsed, frames submitted, wakeups, CPU time for the application, producer, console host, and sampler (each in 100 ns units), pending and peak output bytes, history lines, glyph bytes, and foreground echo μs (zero means not measured in other groups). CPU seconds per thousand lines use the parsed count as the denominator. Production and parsing near a boundary may fall in adjacent windows. After stopping, the sequence numbers must catch up and the queues must be empty. This is diagnostic only and exits with code 2.

### Private pages on Debian X11

Recheck phase 8 in a dedicated Xvfb after stopping builds and other desktop work. The VM's exclusivity check applies, with extra exclusions only for the process under test, the sampler itself, and the Xvfb started by the same xvfb-run whose display number and authority file both match. Other applications on the same display change how shared pages are attributed. You can list several locked release artifacts after `idle`, and they start one at a time in argument order.

```sh
tools/build.sh release
tools/build.sh probe-linux
xvfb-run -a -s '-screen 0 1600x1080x24 -nolisten tcp' python3 -B tools/vm/linux_memory.py idle target/release/aconsole
for backend in vulkan gl; do
    WGPU_BACKEND="$backend" xvfb-run -a -s '-screen 0 1600x1080x24 -nolisten tcp' python3 -B tools/vm/linux_memory.py stages target/diagnostic/aconsole
done
```

`idle` warms up for 60 seconds and then samples every second for 300 seconds. The first four summary fields are the artifact digest, backend, device, and sample count. The next six are medians in KiB for total private memory, anonymous mappings, file mappings, the graphics library subset, the anonymous executable subset, and swap. The last two are the CPU percentages of the program and the sampler on one core. Mappings are separated by inode, and copy-on-write pages in a file mapping still count towards that mapping.

`stages` pauses at synchronized stops. After each stage name it lists the same six KiB values, then glibc used, free, and mmap bytes, frame bytes, and glyph cache bytes. The last two fields are the device and session counts. Memory reported by the allocator is not necessarily all resident. Only the diagnostic build calls `malloc_trim` after a PTY stop. This run gives no formal verdict.

### Tab reclamation on Windows

```sh
for mode in pty blank shell grid paint ime noime long; do
    python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe "reclaim-$mode"
done
```

This uses `tools/build.sh probe-heap`, the only build that counts Rust allocations. Each group starts separately, keeps one cmd.exe tab, warms up ten times, takes 60 one-second samples, and runs ten batches of 100. Every cycle confirms READY, returns to the first tab, and checks events for closed tabs and weak references to both pipe directions. `pty` has no window. The extra tab in `blank` has only a synthetic grid. `shell` also starts cmd.exe. `grid` skips drawing, and `noime` also skips window calls when switching tabs. `paint` and `ime` perform only the two redraws or input method resets of each cycle without opening tabs. `long` continues `blank` to 5,000 cycles, takes medians after a rest and after a diagnostic HeapCompact, then runs 1,000 more. When the default heap cannot be queried, two zero columns mark the missing values.

Working set and private memory are medians. The other values are taken at the end of each batch, and child processes count only cmd.exe started directly. The program waits at each stop for the external sampler to confirm. Use this data only to locate growth. The formal release still uses GUI operations and PowerShell runs.

### Recreating the software device

```sh
tools/build.sh probe-linux
for backend in vulkan gl; do
    WGPU_BACKEND="$backend" ACONSOLE_BENCH=1 xvfb-run -a cargo test --locked --bin aconsole rebuild_with_live_sessions -- --ignored --nocapture
    for mode in minimal app; do
        WGPU_BACKEND="$backend" xvfb-run -a python3 -B tools/vm/linux_memory.py "rebuild-$mode" target/diagnostic/aconsole
    done
done
python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows --probe rebuild
```

The isolated test keeps the shell, injects device-lost signals, and recreates the device 100 times. Each diagnostic group recreates it 500 times. The minimal group keeps only the winit window and pixels, and the full group keeps one PTY. Every ten times it waits for an external sample, with one device present. The Linux values are, in order, the round, live expired callbacks, pending retries, PTYs, strong window references, whether the device allocation report is available, allocation count and bytes, the three glibc fields, the six mapping fields above, FDs, and threads. When the allocation report is unavailable, the two zeros after it do not mean there were no allocations. Windows counts the default heap and private executable pages, with the working set listed separately. Only summary figures are returned.

### Input and menus on a Debian desktop

Install Weston 14, Xvfb, xauth, xdotool, the Mesa software driver, and Traditional Chinese fonts on Debian 13. Run it on a dedicated host with no overlapping tests or builds.

~~~sh
tools/build.sh release
for display in x11 wayland; do
    for task in settings fonts menu-cycles; do
        xvfb-run -a -s "-screen 0 1600x1200x24 -nolisten tcp" \
            python3 -B tools/vm/linux_desktop.py "$display" "$task"
    done
done
~~~

The fonts task holds Esc in an open list, picks the main font, reorders a fallback list with repeated and missing names, and saves, from the terminal and in a settings window started directly. Keys are sent only to the display owned by xvfb-run. Wayland uses a nested, full-screen Weston kiosk, and the application does not inherit DISPLAY. The settings test covers cancelling, applying, and saving in English and Traditional Chinese. After applying the always-visible menu bar, it confirms that the settings process is still in the same window, makes and saves another change, then checks the original child process and the ordered echo of the first key. Menus reuse the guest driver and exclusivity check, and any tool failure voids the run. `menu_point` lists the type, cycle count, glyph bytes, private KiB, FDs, and threads. `menu_check` lists the type, opening count and P95, echo count and P95, and extra frames over three idle seconds. P95 values are in μs, must each be ≤ 16,700, and idle time must not keep redrawing. `menus` takes only 100 opening samples after warm-up for diagnosis.

Use `--binary` to retest a saved release in alternation. For a Wayland reference build with 12 × 24 px cells at 14 pt, add `--legacy-grid` so the kiosk still fits 120 columns and 40 rows. The full run also checks extra frames while idle and lists total private, anonymous, file, graphics library, anonymous executable, and swap memory (KiB) in `mappings` at each checkpoint. Graphics libraries are included in file, and anonymous executable pages in anonymous.

### Standalone settings window

Verify direct startup and startup from a terminal in a dedicated Xvfb. X11 desktop operations need xclip. In a full run, the settings window's device recreation test starts a separate test process so that each process creates one winit event loop.

~~~sh
xvfb-run -a python3 -B tools/settings_direct.py target/release/aconsole
xvfb-run -a python3 -B tools/settings.py target/release/aconsole
xvfb-run -a cargo test --locked --bin aconsole rebuild_editor_with_draft -- --ignored
xvfb-run -a cargo test --locked --bin aconsole rebuild_with_live_sessions -- --ignored
~~~

Build both releases before a diagnostic run. A points to the original and B to the candidate. The exclusivity check applies, and the settings child process is also matched by parent process and start time. The default run cancels. `--save` toggles the menu bar back and forth and saves. `--cycles` needs the candidate.

~~~sh
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py "$A" "$B" "$B" "$A"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --save "$A" "$B" "$B" "$A"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --cycles "$B"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --fonts "$A" "$B"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --list main --count 1000 "$B"
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py --list fallback --count 1000 "$B"
~~~

`before`, `open`, and `after` list the median combined private memory, combined peak, swap peak, and the private medians of the main and settings processes (KiB). The startup row lists the milliseconds from the key to the first frame and the peak observed during startup. `cycle` lists the count, terminal private KiB, swap KiB, threads, and FDs. `--fonts` opens settings twice, types a font name, and saves. It samples every 50 ms and lists each stage: sample count, milliseconds, combined private median and peak (KiB), then CPU milliseconds of the terminal and of settings. A gap, an exit, or a replaced process voids the run, and the saved file must contain the typed name. Pass `--field X,Y` if the font field is at another position in the window. `--list` times the font list of the main font or of a fallback font in its own settings process. `first_us`, `search_us`, and `reopen_us` run from the last input event the app received to the submitted frame, the last two as the median, P95, and maximum. Every line also proves that the names were read once. Every 100 openings it lists private memory, swap, threads, and FDs. For the scope and limits of these measurements, see the [phase 11 record](../../docs/plans/20261220_settings_process/verification.md) (Traditional Chinese).

The full idle and echo run for one release terminal before and after opening settings is below. Hidden and always-visible menu bars each start once. Settings open and cancel only after the first group is measured, and the run confirms the return to the original PTY. Both groups warm up for 60 seconds, take 300 one-second samples, warm up with one key, and verify 1,000 echoes. `echo_ms` lists the nearest-rank P95. Focus is checked every second under the exclusivity rules. For Wayland, change `x11` to `wayland`.

~~~sh
xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/linux_desktop.py x11 settings-idle
~~~

## Offline Codex selection replay

Use a disposable, isolated desktop. This test replaces the clipboard, injects input and serves a synthetic 5,000-line answer on loopback. It needs no account. Run from `tools/vm` with Codex CLI 0.178.0. On Linux use Xvfb, Xlib, xdotool and xclip.

```sh
xvfb-run -a -s '-screen 0 1920x1200x24 -nolisten tcp' python3 -B -m replay --app ../../target/release/aconsole --repeat 5
```

On the authorized KVM host, stage a copy of the checkout's `tools/vm` tree, the release executable and Microsoft's Windows Terminal 1.25.3551.0 x64 portable ZIP. Use the prepared Windows base and tool cache from this guide. Set `LAB` to the absolute path of the external config on that host with `exclusive = true`. The driver checks the ZIP digest, uses the lock and a fresh overlay, then discards the run on competing load or incomplete samples.

```sh
python3 -B -m replay.windows --config "$LAB" --app "$EXE" --wt "$ZIP" --order a7,w7,w5,a5,ab,wb
```

Use `a` for aconsole, `w` for Windows Terminal and `5`, `7` or `b` for Windows PowerShell, PowerShell 7 or Git Bash. Reverse the order on the second pass. Add `--auto` for copy on release, or vary `--distance` in pixels for manual edge scrolling. Windows `--quick` is diagnostic only. Read each sample group with `replay.fixture.summary` (count, median, nearest-rank P95). Times are milliseconds. Read cost is included in the copy time. For each drag subtract 30 from EdgeRows and divide by Hold in seconds. Linux includes external command latency. Compare only on the same platform. A failed or incomplete run has no usable samples.

For isolated encoding measurements run `cargo test --locked --release --bin aconsole encode_numbered_rows -- --ignored --nocapture` at the repository root. This checks all text after each timed pass and prints row count, bytes, median and P95 in microseconds. For a desktop breakdown, build with `perf-probes`, set `ACONSOLE_COPY_TRACE=1` for that process and redirect its stdout. Each `copy_time` reports microseconds from event dispatch to capture, capture to encoded output, clipboard write and time left until the next submitted frame, then payload bytes, combined output buffer capacity, attempted writes and success (0 or 1). Reject overlaps. Buffer capacity excludes the OS clipboard and allocator overhead. Run the same case on a normal release for acceptance.

Add `--edit` to the Windows command to measure 48 individual keys, a 74-character bilingual paste, Ctrl+J, Backspace and Ctrl+U. The guest checks the initial and target pixels, tests its draft validator against invalid strings, and verifies the final copied text. TypeRead and EditRead measure the initial pixel reads independently. A visual match here measures the guest desktop, whereas the benchmark timing probe follows a numbered PTY reply up to frame submission.
