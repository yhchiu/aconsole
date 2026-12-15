# aconsole

以 Rust、winit、wgpu、cosmic-text 和 alacritty_terminal 建立的桌面終端機。仍在開發中，[驗收計畫](docs/plans/20261215_aconsole/acceptance.md)列出實機與長時間負載要求。

## 建置

使用 Rust 1.94 或較新版本。Debian 13 需要 C 編譯工具、pkg-config、libwayland-dev、libxkbcommon-x11-0、圖形驅動及支援繁體中文的字型，例如 fonts-noto-cjk。Windows 11 可使用 Rust MSVC 工具鏈搭配 Visual Studio C++ Build Tools。

~~~sh
cargo build --locked --release
cargo run --locked --release
~~~

Linux 執行 target/release/aconsole，Windows 執行 target/release/aconsole.exe。預設啟動系統 shell 或 Windows PowerShell。將[範例](examples/aconsole.toml)複製至 Linux 的 $XDG_CONFIG_HOME/aconsole/aconsole.toml（預設 ~/.config/aconsole/aconsole.toml）或 Windows 的 %APPDATA%\aconsole\aconsole.toml。[規格](docs/plans/20261215_aconsole/spec.md)另有 Git Bash、PowerShell 7 和按鍵設定範例。

按 Ctrl+Shift+M 開啟主選單，方向鍵導覽。Ctrl+Shift+T 新增分頁，Ctrl+Shift+W 關閉，確認時以 Tab 切換選項再按 Enter。右鍵和中鍵預設直接貼上，Ctrl+Shift+右鍵顯示操作選單。使用系統 ssh 連線時可按住 Shift 選取本機文字。OSC 52 預設允許焦點分頁寫入剪貼簿，可將 clipboard.osc52_write 設為 false。

## 測試

~~~sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo run --locked --release --example lifecycle
~~~

先建置 release 版，再使用專用的 Xvfb 顯示器執行合成測試。需要 python3、xauth、xvfb、xdotool 和 xclip。測試會送出鍵盤事件並覆寫該顯示器的剪貼簿。

~~~sh
xvfb-run -a python3 tools/smoke.py
xvfb-run -a -s "-screen 0 1600x1100x24" python3 tools/bench.py
~~~

量測工具只輸出統計。Linux 私有記憶體包含同一行程內的軟體繪圖成本。子行程另列，外部 GPU 記憶體及 Windows 主控台宿主仍需額外取樣。自繪選單共用字型與表面，目前沒有原生螢幕閱讀器語意，鍵盤導覽和邊界定位由應用程式維護。
