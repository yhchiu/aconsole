# 從原始碼建置

[English](building.md) | 繁體中文

一般使用者可直接[下載發行版](installation.zh-TW.md)。以下指令在儲存庫根目錄執行。

~~~sh
git clone https://github.com/yhchiu/aconsole.git
cd aconsole
~~~

## 需求

使用 Rust 1.94 或較新版本。

- **Linux**　C 編譯工具和 pkg-config。Debian 13 另需 `libwayland-dev`。執行時需要[執行期套件](installation.zh-TW.md#執行期套件)。
- **Windows**　Rust MSVC 工具鏈、Visual Studio C++ Build Tools，以及包含 `rc.exe` 的 Windows SDK。

## 本機建置

~~~sh
cargo build --locked --release
cargo run --locked --release
~~~

執行檔位於 `target/release/aconsole`，在 Windows 為 `target/release/aconsole.exe`。Linux 本機版使用建置機的 glibc，在較舊的系統上可能無法啟動。要給其他機器使用時，請建置[可攜發行包](#linux-發行包)。

## 建置腳本

`tools/build.sh` 可在 Linux 或其他 POSIX shell 使用。預設每次只執行一項編譯工作，開發與測試建置省略除錯符號，可在約 4 GiB RAM、無 swap 的環境完成。請逐項執行，避免多個建置同時占用記憶體。可用 `CARGO_BUILD_JOBS` 和 `CARGO_PROFILE_DEV_DEBUG` 覆寫預設值。若 `PATH` 中沒有 Cargo，請設定 `CARGO_HOME` 及需要的 `RUSTUP_HOME`。

| 用途 | 指令 | 主要產物 |
|---|---|---|
| Linux 開發測試 | `sh tools/build.sh dev` | `target/debug/aconsole` |
| Linux 本機使用 | `sh tools/build.sh release` | `target/release/aconsole` |
| Linux 跨版本部署 | `sh tools/build.sh linux` | `target/x86_64-unknown-linux-gnu/release/aconsole` |
| Linux 建置並封裝 | `sh tools/build.sh package-linux` | `target/dist/aconsole-VERSION-linux-*` |
| Windows x64 交叉編譯 | `sh tools/build.sh windows` | `target/x86_64-pc-windows-gnu/release/aconsole.exe` |
| Windows x64 建置並封裝 | `sh tools/build.sh package-windows` | `target/dist/aconsole-VERSION-windows-*` |
| 格式、Clippy 與測試 | `sh tools/build.sh check` | |

若設定了 `CARGO_TARGET_DIR`，請將路徑開頭的 `target/` 換成該目錄。`VERSION` 是 `Cargo.toml` 中的版號。封裝時會移除 `target/dist` 中同一平台的其他版本。Git 會忽略 `target/`，打包產物不需要提交。

開發版（`debug`）啟用除錯斷言，編譯較快。正式版（`release`）啟用最佳化，執行較快。兩種 Windows 版本都使用 GUI 子系統，從檔案總管開啟時只會看到 aconsole 視窗。

## Linux 發行包

Debian、Fedora 和 RHEL 共用同一個動態連結的 x86-64 執行檔，最低 glibc 為 2.28。建置主機需要 Rust 1.94.0、C 編譯工具、pkg-config、`libwayland-dev`、binutils、GNU tar、cpio、dpkg-deb、rpmbuild 及 Python 3.11 以上（含 venv）。

~~~sh
python3 -m venv target/zig-tools
. target/zig-tools/bin/activate
python -m pip install cargo-zigbuild==0.20.1 ziglang==0.14.1
export PATH="$(python -c 'import ziglang; print(ziglang.__path__[0])'):$PATH"
sh tools/package-linux.sh
sh tools/test-linux-abi.sh target/x86_64-unknown-linux-gnu/release/aconsole
(cd target/dist && sha256sum -c SHA256SUMS)
~~~

腳本使用 [cargo-zigbuild 的 glibc 版本目標](https://github.com/rust-cross/cargo-zigbuild#specify-glibc-version) `x86_64-unknown-linux-gnu.2.28`，將免安裝的 `.tar.gz`、`.deb`、`.rpm` 和 `SHA256SUMS` 寫入 `target/dist`。三種套件的執行檔相同。建置與解包後都會用 `readelf` 檢查架構、載入器、直接依賴和版本需求。若未來 Zig 連結遇到相容性問題，可用 Debian 10 建置環境或對應的 sysroot 重建，再通過相同的 ELF 與桌面檢查。

## Windows 發行包

從 Linux 交叉編譯需要 Rust 的 `x86_64-pc-windows-gnu` 目標，以及包含 `x86_64-w64-mingw32-windres` 的 MinGW-w64。封裝另需 Python 3.11 以上、GNU `sha256sum` 和 [NSIS](https://nsis.sourceforge.io) 3。

~~~sh
sh tools/build.sh package-windows
(cd "${CARGO_TARGET_DIR:-target}/dist" && sha256sum -c --ignore-missing SHA256SUMS)
~~~

封裝腳本會讀回 ZIP 逐檔比對，確認執行檔為 Windows x86-64 GUI 程式、包含各尺寸圖示且版號相符，再用同一個執行檔製作[安裝程式](../packaging/installer.nsi)。全部通過後才會取代舊檔，並更新 `SHA256SUMS` 中對應的項目，保留 Linux 的校驗碼。

兩個免安裝壓縮檔都包含授權、兩種語言的 README 與 `docs/` 文件、截圖、範例設定、字型授權與圖示。Windows 安裝程式、Debian 套件和 RPM 不含說明文件與截圖。發布方式見[發布版本](releasing.zh-TW.md)。

## 診斷版本

效能調查使用繼承 `release` 設定的 `diagnostic` 版本。兩個 Windows 指令共用輸出路徑，要保留兩版時，請先複製執行檔。

| 指令 | 診斷功能 | 執行檔 |
|---|---|---|
| `sh tools/build.sh probe-linux` | Linux 效能量測 | `target/diagnostic/aconsole` |
| `sh tools/build.sh probe-windows` | Windows 效能量測 | `target/x86_64-pc-windows-gnu/diagnostic/aconsole.exe` |
| `sh tools/build.sh probe-heap` | Windows 效能與堆積記憶體量測 | `target/x86_64-pc-windows-gnu/diagnostic/aconsole.exe` |
