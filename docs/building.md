# Building from source

English | [繁體中文](building.zh-TW.md)

Most users can [download a release](installation.md) instead. Run the commands below from the repository root.

~~~sh
git clone https://github.com/yhchiu/aconsole.git
cd aconsole
~~~

## Requirements

Use Rust 1.94 or later.

- **Linux**: a C toolchain and pkg-config. Debian 13 also needs `libwayland-dev`. Running aconsole needs the [runtime packages](installation.md#runtime-packages).
- **Windows**: the Rust MSVC toolchain, Visual Studio C++ Build Tools, and a Windows SDK that includes `rc.exe`.

## Build for your own machine

~~~sh
cargo build --locked --release
cargo run --locked --release
~~~

The executable is `target/release/aconsole`, or `target/release/aconsole.exe` on Windows. A local Linux build uses the build machine's glibc and may not start on older systems. To run it elsewhere, build the [portable package](#linux-packages).

## Build script

`tools/build.sh` works on Linux and in other POSIX shells. By default it runs one compile job at a time and leaves debug symbols out of development and test builds, so it completes with about 4 GiB of RAM and no swap. Run one command at a time to avoid several builds competing for memory. Override the defaults with `CARGO_BUILD_JOBS` and `CARGO_PROFILE_DEV_DEBUG`. If Cargo is not on your `PATH`, set `CARGO_HOME`, and `RUSTUP_HOME` if needed.

| Purpose | Command | Main output |
|---|---|---|
| Linux development | `sh tools/build.sh dev` | `target/debug/aconsole` |
| Linux, this machine | `sh tools/build.sh release` | `target/release/aconsole` |
| Linux, portable | `sh tools/build.sh linux` | `target/x86_64-unknown-linux-gnu/release/aconsole` |
| Linux packages | `sh tools/build.sh package-linux` | `target/dist/aconsole-VERSION-linux-*` |
| Windows x64 cross-build | `sh tools/build.sh windows` | `target/x86_64-pc-windows-gnu/release/aconsole.exe` |
| Windows x64 packages | `sh tools/build.sh package-windows` | `target/dist/aconsole-VERSION-windows-*` |
| Formatting, Clippy, and tests | `sh tools/build.sh check` | |

If `CARGO_TARGET_DIR` is set, replace the leading `target/` with that directory. `VERSION` is the package version in `Cargo.toml`. Packaging removes files of other versions for the same platform from `target/dist`. Git ignores `target/`, so do not commit the packages.

Development builds (`debug`) turn on debug assertions and compile faster. Release builds are optimized and run faster. Both Windows variants use the GUI subsystem, so opening one from File Explorer shows only the aconsole window.

## Linux packages

Debian, Fedora, and RHEL share one dynamically linked x86-64 executable that needs glibc 2.28 or later. The build host needs Rust 1.94.0, a C toolchain, pkg-config, `libwayland-dev`, binutils, GNU tar, cpio, dpkg-deb, rpmbuild, and Python 3.11 or later with venv.

~~~sh
python3 -m venv target/zig-tools
. target/zig-tools/bin/activate
python -m pip install cargo-zigbuild==0.20.1 ziglang==0.14.1
export PATH="$(python -c 'import ziglang; print(ziglang.__path__[0])'):$PATH"
sh tools/package-linux.sh
sh tools/test-linux-abi.sh target/x86_64-unknown-linux-gnu/release/aconsole
(cd target/dist && sha256sum -c SHA256SUMS)
~~~

The script uses [cargo-zigbuild's glibc version target](https://github.com/rust-cross/cargo-zigbuild#specify-glibc-version) `x86_64-unknown-linux-gnu.2.28` and writes a portable `.tar.gz`, a `.deb`, an `.rpm`, and `SHA256SUMS` to `target/dist`. All three packages contain the same executable. After building and again after unpacking, it checks the architecture, loader, direct dependencies, and version requirements with `readelf`. If linking with Zig ever causes compatibility problems, rebuild on Debian 10 or with a matching sysroot, then pass the same ELF and desktop checks.

## Windows packages

Cross-building from Linux needs Rust's `x86_64-pc-windows-gnu` target and a MinGW-w64 toolchain that includes `x86_64-w64-mingw32-windres`. Packaging also needs Python 3.11 or later, GNU `sha256sum`, and [NSIS](https://nsis.sourceforge.io) 3.

~~~sh
sh tools/build.sh package-windows
(cd "${CARGO_TARGET_DIR:-target}/dist" && sha256sum -c --ignore-missing SHA256SUMS)
~~~

The packaging script reads the ZIP back, compares every file, and confirms that the executable is a Windows x86-64 GUI program with every icon size and the current version. It then builds the [installer](../packaging/installer.nsi) around the same executable. Only after that does it replace the previous files and update their entries in `SHA256SUMS`, leaving the Linux checksums in place.

The two portable archives contain the license, the README and `docs/` guides in both languages, screenshots, the example config, the font license, and icons. The installer, the Debian package, and the RPM leave out the guides and screenshots. To publish the files, see [Releasing](releasing.md).

## Diagnostic builds

Performance investigations use the `diagnostic` profile, which inherits from `release`. The two Windows commands share an output path, so copy the executable first if you need both.

| Command | Diagnostics | Executable |
|---|---|---|
| `sh tools/build.sh probe-linux` | Linux performance | `target/diagnostic/aconsole` |
| `sh tools/build.sh probe-windows` | Windows performance | `target/x86_64-pc-windows-gnu/diagnostic/aconsole.exe` |
| `sh tools/build.sh probe-heap` | Windows performance and heap | `target/x86_64-pc-windows-gnu/diagnostic/aconsole.exe` |
