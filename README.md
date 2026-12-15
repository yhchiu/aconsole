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

## 啟動與日常操作

~~~sh
aconsole --config ./aconsole.toml --working-directory . --title Demo
aconsole --profile dev -e git status --short
~~~

第二個例子假設已定義 dev Profile。程式會保留該 Profile 的環境變數，將 -e 後面的程式與每個參數直接交給子行程。命令列目錄優先於分頁目錄政策，初始分頁以外的新增分頁使用目前有效的設定。主檔與 general.keymap_file 會自動重讀。驗證失敗時保持上一組有效設定。

| 操作 | 預設方式 |
|---|---|
| 開啟 Profile | 右鍵點分頁列上的 + |
| 切換或整理分頁 | Ctrl+Tab、Ctrl+Shift+Tab、拖曳標籤或在標籤上按右鍵 |
| 直通前景程式 | Ctrl+Shift+F12，再按一次退出。選單以括號標記暫停攔截的鍵位 |
| 複製選取文字 | Ctrl+Shift+C，或 Ctrl+Shift+1、2、3 分別選用純文字、ANSI、HTML |
| 複製分頁含回捲 | Ctrl+Shift+D |
| 搜尋 | Ctrl+Shift+F，Ctrl+R 切換正規表示式。Enter、Shift+Enter 導覽，Esc 離開 |
| 顯示及開啟連結 | 按住 Ctrl 移到連結上查看目的地，Ctrl 加左鍵開啟 HTTP 或 HTTPS |
| 縮放 | Ctrl 加滾輪，前景程式接管滑鼠時加按 Shift。Ctrl+0 還原 |
| 全螢幕與診斷 | F11 切換全螢幕。Ctrl+Shift+I 顯示或隱藏用量與峰值 |
| 復原 | 工作階段異常退出後按 Enter 重啟，顯示初始化失敗時按 F5 重試 |

[設定範例](examples/aconsole.toml)含完整預設值。colors 使用 RGB 三個整數，每項介於 0 到 255。cursor.shape 可選 block、bar、underline，cursor.blink 控制閃爍。clipboard.copy_on_select 和 window.remember 預設關閉。開啟記憶功能後只將一般視窗的大小、可用的位置和 DPI 寫入設定檔旁的 aconsole-window.toml。Wayland 下視窗位置由合成器決定。

## 測試

~~~sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo run --locked --release --example lifecycle
cargo test --locked --test tui -- --ignored
~~~

先建置 release 版，再使用專用的 Xvfb 顯示器執行合成測試。需要 python3、xauth、xvfb、xdotool 和 xclip。測試會送出鍵盤事件並覆寫該顯示器的剪貼簿。

~~~sh
xvfb-run -a python3 tools/smoke.py
xvfb-run -a -s "-screen 0 1600x1100x24" python3 tools/bench.py
~~~

量測工具只輸出統計。Linux 私有記憶體包含同一行程內的軟體繪圖成本。子行程另列，外部 GPU 記憶體及 Windows 主控台宿主仍需額外取樣。自繪選單共用字型與表面，目前沒有原生螢幕閱讀器語意，鍵盤導覽和邊界定位由應用程式維護。

TUI 測試需要 Vim、less 和 tmux。另可用 Weston、Xvfb 測試 Wayland 啟動、確認關閉與持續運作。下列最後兩項預設分別量測 30 分鐘及 72 小時，另計暖機時間。

~~~sh
timeout 45 sh tools/wayland.sh
xvfb-run -a python3 tools/soak.py cycles
xvfb-run -a python3 tools/soak.py steady
xvfb-run -a python3 tools/soak.py rotate
~~~

已執行的案例與限制見[實作與驗證紀錄](docs/plans/20261215_aconsole/verification.md)。
