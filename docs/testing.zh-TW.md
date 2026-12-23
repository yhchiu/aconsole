# 測試與畫面驗證指南

[English](testing.md) | 繁體中文

從儲存庫根目錄執行。先依[選擇測程](#選擇測程)決定要跑的項目，再參照[執行測試](#執行測試)的指令。修改介面時，另須在執行中的程式核對畫面和操作結果。

開始前先讀[驗收計畫](plans/20261215_aconsole/acceptance.md)與該功能的規格，寫下要重現的操作、應看到的畫面和應發生的結果。修復錯誤時，先在修改前的版本重現，再用同一組步驟驗證修正。歷次 `verification.md` 描述各自測過的版本，現行預設值可核對[設定範例](../examples/aconsole.toml)。

## 選擇測程

依改動合併適用的列。Rust 變更先跑 `sh tools/build.sh check`。桌面測試使用本次建置的執行檔，Linux 跑 `sh tools/build.sh release`，從 Linux 交叉建置 Windows 跑 `sh tools/build.sh windows`。原生建置見[從原始碼建置](building.zh-TW.md)。

| 改動 | 自動檢查 | 在執行中的程式驗證 |
|---|---|---|
| 字型、格線、游標、反白、繪圖後端 | 畫布與字形測試、獨立 X11 的 `--ignored` 測試及 `legacy_gl` | 讀回受影響區域，檢查全形字、裁切、捲動及重繪後的殘影。另核對游標位置與複製文字 |
| 滑鼠、鍵盤、選單、分頁、搜尋 | 事件分派測試、[smoke.py](../tools/smoke.py)、Windows [desktop](../tools/vm/README.zh-TW.md#windows-桌面) | 用實際輸入打開、操作、取消，再完成一次。核對焦點、目標分頁、剪貼簿及 PTY 收到的資料 |
| 設定、視窗、顯示復原 | [設定視窗測程](../tools/vm/README.zh-TW.md#獨立設定視窗)、[titlebar.py](../tools/titlebar.py)、[settings_reuse.py](../tools/settings_reuse.py) | 分別直接啟動設定及由終端開啟。比對草稿、檔案、重開後畫面與原工作階段，視改動加入縮放、失焦或重建 |
| PTY、終端協定、遠端工作階段 | [TUI](../tests/tui.rs)、[ConPTY](../tests/conpty.rs)、[SSH 與 tmux](../tools/vm/README.zh-TW.md#ssh-與-tmux) | 核對前景程式收到的位元組、畫面與尺寸，退出或重連後確認同一工作階段仍可操作 |
| VM 工具 | `sh tools/vm/test.sh`、`python3 -B tools/vm/lab.py test all --dry-run` | 依改動在授權環境跑對應案例，核對報告、退出碼及清理結果。試跑只列出測程 |
| 打包與發布流程 | `sh tools/test-build.sh`、`python3 tools/test-workflow.py` | 在受影響的平台[安裝、升級、啟動並移除套件](#安裝套件) |
| 可能影響效能或資源回收 | 依 [AGENTS.md](../AGENTS.md) 選擇受影響路徑與基準版本 | 依[驗收計畫第 4 節](plans/20261215_aconsole/acceptance.md#4-記憶體與效能)另跑獨占量測。截圖、逐像素讀回及人工觀察與計時分開執行 |

## 執行測試

### 一般檢查

~~~sh
sh tools/build.sh check
cargo run --locked --release --example lifecycle
cargo test --locked --test tui -- --ignored
~~~

`check` 依序檢查格式、執行 Clippy 和測試所有 Cargo 目標。TUI 測試需要 Vim、less 和 tmux。

### Windows

一般測試包含 Windows PowerShell 5.1。安裝 PowerShell 7 與 Git for Windows 後，可在 PowerShell 執行下列指令。若使用可攜版，請將環境變數 `ACONSOLE_PWSH` 與 `ACONSOLE_GIT_BASH` 分別指向 `pwsh.exe` 與 `bin\bash.exe`。

~~~powershell
cargo test --locked --bin aconsole conpty_preserves_control_chords
cargo test --locked --test conpty -- --include-ignored
cargo build --locked --release
.\tools\windows-copy.ps1
~~~

第一項測試會等 ConPTY 要求 Win32 Input Mode，再將合成的按鍵事件交給 aconsole，由 Windows PowerShell 讀回按鍵。它不經過桌面的鍵盤訊息。請另用實際視窗檢查[按鍵、長按、輸入法與直通](plans/20261223_win32_input/verification.md#按鍵辨識)。

最後一項依[驗收計畫 COPY-01](plans/20261215_aconsole/acceptance.md) 測試三種 shell 在 40、80、120 欄的選取及複製。請使用獨立、已解鎖的 Windows 測試桌面，顯示縮放設為 100%，使用英文鍵盤，保留至少 1280×800 的畫面。腳本會移動滑鼠、送出按鍵並覆寫系統剪貼簿。可用 `-App` 指定其他位置的 release 執行檔。

### Linux 桌面

先以 `sh tools/build.sh release` 建置，再使用專用的 Xvfb 執行合成測試。需要 Python 3.11 以上、xauth、xvfb、xdotool 和 xclip。字型及像素測試另需 fonts-noto-cjk 和 Mesa 軟體 OpenGL。測試會送出鍵盤事件並覆寫該顯示器的剪貼簿。在 Wayland 桌面執行時，先在測試用的子 shell 內取消設定 `WAYLAND_DISPLAY` 和 `WAYLAND_SOCKET`。

~~~sh
xvfb-run -a cargo test --locked --bin aconsole -- --ignored
ACONSOLE_TEST_BINARY="$PWD/target/release/aconsole" xvfb-run -a cargo test --locked --test legacy_gl -- --ignored
xvfb-run -a python3 tools/smoke.py
xvfb-run -a python3 tools/settings.py
xvfb-run -a -s "-screen 0 1600x1100x24" python3 tools/bench.py
~~~

另裝 xfwm4、xprop 和 dbus-run-session，可在獨立桌面驗證標題列切換、拖移、縮放、視窗按鈕、全螢幕、工作階段保留及跨終端喚回設定視窗。

~~~sh
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- python3 tools/titlebar.py
xvfb-run -a -s "-screen 0 1600x1000x24" dbus-run-session -- python3 tools/settings_reuse.py
~~~

Weston 和 Xvfb 可測試 Wayland 啟動、確認關閉與持續運作。最後兩項預設分別量測 30 分鐘及 72 小時，另計暖機時間。

~~~sh
timeout 45 sh tools/wayland.sh
xvfb-run -a python3 tools/soak.py cycles
xvfb-run -a python3 tools/soak.py steady
xvfb-run -a python3 tools/soak.py rotate
~~~

量測工具只輸出統計。Linux 私有記憶體包含同一行程內的軟體繪圖成本。子行程另列，外部 GPU 記憶體及 Windows 主控台宿主仍需額外取樣。自繪選單目前沒有原生螢幕閱讀器語意。

### Debian 相容性

先產生[Linux 發行包](building.zh-TW.md#linux-發行包)，再於 Linux x86-64 主機執行下列指令。主機需安裝 Docker 與支援穩定版 xdg-shell 的 Weston。四個容器共用主機核心，逐版檢查同一份執行檔的 ABI、動態依賴、X11、設定頁、PTY 和 Wayland。最後一項使用前面建立的 buster 映像檔，在 QEMU 啟動 Debian 10 的 Linux 4.19 核心，驗證沒有 pidfd 時仍能回收忽略 SIGHUP 的子行程。

~~~sh
for suite in buster bullseye bookworm trixie; do
    sh tools/compat/debian.sh "$suite" || exit 1
done
sh tools/compat/kernel.sh
~~~

### 安裝套件

`tools/test-build.sh` 用替身執行檔檢查打包腳本，需要 Python 3.11 以上、dpkg-deb、rpmbuild、cpio、NSIS、7z 和 desktop-file-validate。`tools/test-workflow.py` 以模擬的 `gh` 執行發布 workflow 中的 shell 步驟，需要 PyYAML。

以下測試使用 `target/dist` 中的檔案，並比對安裝後與免安裝版的執行檔。`deb.sh` 和 `rpm.sh` 需要 Docker 和網路。它們會為每個發行版在乾淨的容器中由 apt 或 dnf 解析相依套件，再從模擬的舊版升級，在 X11 和 Wayland 啟動安裝後的程式，最後移除。AlmaLinux 8 沒有 Weston 套件，AlmaLinux 10 沒有 X server，因此分別只測 X11 和 Wayland。

~~~sh
sh tools/check-release.sh
for suite in buster bullseye bookworm trixie; do
    sh tools/compat/deb.sh "$suite" || exit 1
done
for image in fedora:45 almalinux:8 almalinux:9 almalinux:10; do
    sh tools/compat/rpm.sh "$image" || exit 1
done
~~~

在 Windows 測試時，將 `target/dist` 複製過去，在可拋棄且已解鎖的桌面以 Windows PowerShell 執行下列指令。若已安裝 aconsole 或已有設定，腳本會停止。它會啟動免安裝版和安裝後的程式，讀回畫面並在終端輸入文字，也涵蓋靜默安裝、升級、兩種捷徑選擇和移除。

~~~powershell
.\tools\test-windows-package.ps1
~~~

### 遠端 KVM

從 Linux 驅動可還原的 Windows 和 Linux 客體，請參閱[遠端 KVM 測試](../tools/vm/README.zh-TW.md)。以下指令在本機檢查工具並列出完整測程，不會連線至遠端。

~~~sh
sh tools/vm/test.sh
python3 -B tools/vm/lab.py test all --dry-run
~~~

### 已知限制

Windows 與 Linux 的 72 小時多分頁測試尚待完成。已執行的案例與限制見[實作與驗證紀錄](plans/20261215_aconsole/verification.md)。

## 準備桌面

只在隔離桌面使用合成文字、臨時設定與專用剪貼簿。記下版本、桌面、實際繪圖後端、字型、語言、縮放及終端欄列。固定游標、滑鼠位置與捲動位置。比較兩版時保持這些條件一致。效能驗收固定 120×40、14 點、100% 縮放及不閃爍游標。功能案例依測資選尺寸，例如 COPY-01 需要 40、80、120 欄。

- **Linux X11**　使用獨立 Xvfb。測視窗管理操作時依[Linux 桌面](#linux-桌面)加入 xfwm4 及 D-Bus。`legacy_gl` 使用無視窗管理員的 24 位元 Xvfb，檢查終端末列紅色色塊及設定標題區的深淺像素。通過只代表[指定區域](../tests/legacy_gl.rs)符合條件。
- **Linux Wayland**　以 `timeout 45 sh tools/wayland.sh` 測 Weston 啟動及設定視窗重用。輸入與焦點另跑[巢狀 Weston 測程](../tools/vm/README.zh-TW.md#debian-桌面輸入與選單)。目視時可在外層專用 X11 桌面擷取 Weston 視窗，或在實際 Wayland 桌面用合成器的截圖功能。確認受測程式走 Wayland，另列實機輸入法及跨螢幕結果。
- **Windows**　在已解鎖的專用 Windows 桌面跑 [windows-copy.ps1](../tools/windows-copy.ps1) 或授權的 [KVM 桌面測程](../tools/vm/README.zh-TW.md#windows-桌面)。確認前景視窗、縮放與可見範圍。可用剪取工具延遲擷取選單，或參考 [GetPixel](../tools/vm/drivers/input.ps1) 讀回指定點。注音選字成功後仍需檢查候選窗與游標的相對位置。剪取工具可能改變焦點及剪貼簿，這兩項另跑一次。

軟體繪圖、實體 GPU、本機桌面與遠端桌面分列結果。交叉建置只能證明可建置。無法取得某個受影響的桌面時，將該項列為未執行並說明原因。

## 擷取並檢查畫面

先定位本輪的視窗與程序，確認焦點後送出操作。等待這次操作的畫面提交訊號或特定區域出現預期變化，設逾時上限。視窗已建立、固定等待時間已過、畫面兩次相同，都無法單獨證明新內容已顯示。擷取前排除遮擋，保留能判斷邊界與焦點的範圍。

### 擷取主選單開啟與關閉的畫面

以下指令使用 Linux release、Xvfb、xauth、xdotool 及一般 Debian 命令列工具。只在這次建立的虛擬桌面送鍵。Xvfb 的 `-fbdir` 會提供整個桌面的 XWD 畫面。先等 [menu_state](../src/benchmark.rs) 回報面板已提交，再依同一輪的關閉訊號擷取第二張。前景接收器將按鍵原樣寫到暫存檔。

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

用支援 XWD 的檢視器開啟兩張圖，或用 ImageMagick 7 執行 `magick "$shots/open.xwd" "$shots/open.png"`，關閉圖同法轉換。在同一個 shell 操作以沿用 `$shots`。以原尺寸檢查下面三項。

1. **展開**　分頁列下方可見主選單面板，「新增分頁」反白，「複製」停用，「分頁」與「編輯」右側有子選單箭頭，快捷鍵與文字不重疊。左上角的 `A中B文C` 仍在原位。
2. **關閉**　Esc 後面板及陰影消失，原內容、分頁及格線位置不變。訊號中的 `11` 代表主面板，`99` 代表無選單。啟動也會出現 `99`，所以範例只接受展開後的關閉訊號。
3. **輸入**　`PTY OK` 表示接收器只收到一個 `a`。畫面結果須另外檢視兩張圖。逾時、失焦或擷取不完整時，記錄失敗步驟並查明原因。

把語言換成 `en` 重跑。比較不同版本時，在重建前保留上一版的擷取結果，逐一比對相同狀態。完成後只清理本輪建立的暫存目錄。

### 重拍使用指南截圖

外觀有變動時，重拍 `docs/images` 的圖片。需要 Linux release、git、xvfb、xdotool、xclip 和 fonts-noto-cjk。

~~~sh
sh tools/build.sh release
python3 tools/screenshots.py
~~~

[screenshots.py](../tools/screenshots.py) 會啟動專用的 Xvfb，以 200% 縮放和合成內容操作程式，所有場景都成功後才更新圖片。程式看到的是暫存的 `/home/demo`，看不到真正的 `/home`，因此需要 root 權限或系統允許一般使用者建立 user namespace。`--language en` 只拍一種語言，`--output DIR` 改存到其他目錄，不動現有圖片。`cargo test` 的輸出與服務記錄是示範文字。

字型版本相同時，外觀沒變的場景會產生完全相同的檔案，用 `git status` 就能看出哪些圖有變。資源面板例外，數字每次都不同。以原尺寸檢查每張有變的圖，並核對前後說明與替代文字。控制項移動位置時，需調整腳本裡的點選座標。

### 選擇比對方式

- **逐像素或區域比對**　適合邊框、背景、反白、游標及殘影。固定尺寸與後端，先查應改變的範圍，再查相鄰不應改變的範圍。比對背景時避開字形、游標與圓角。讀畫布時確認 RGBA 或 BGRA 通道順序，再用實際視窗讀回驗證呈現結果。
- **目視檢查**　適合字形、對齊、文字可讀性、候選窗、選單遮擋與縮放。跨平台或字型版本可能有反鋸齒差異，依字元、位置與邊界判讀。閃爍或瞬間殘影需觀察操作過程或連續幀。
- **回歸判定**　先寫出預期差異。修正反白時，舊版錯誤區域應改變，其他欄位應保持原樣。畫面有差異時記錄區域、預期值和實測值，避免只用整張圖的差異百分比判定。

## 同時驗證操作結果

挑選與變更相關的項目，先確認初始值，再執行操作。每次確認結果屬於本次動作，例如為不同分頁輸出不同標記，複製前放入不同的剪貼簿文字。

- **版面**　英文和繁中、一般和窄視窗、100% 與受影響的高 DPI、四角及超長文字。檢查裁切、重疊、停用狀態及可點擊區域。
- **滑鼠**　經過、按下、拖出、拖回、放開及點外部。檢查反白和焦點，確認動作只生效一次，關閉浮層時點擊不穿透。
- **鍵盤與輸入法**　用鍵盤完成相同動作，測方向鍵、Enter、Esc、長按、組字取消及失焦。確認焦點還原，操作鍵不漏送，回到原工作階段的第一鍵只出現一次。
- **外部結果**　剪貼簿核對原始格式、空白與換行。PTY 可用 [smoke.py](../tools/smoke.py) 的原始輸入接收器核對實際位元組。設定改動比對取消、套用、儲存後檔案和重開結果。測試失敗或取消時，核對應保持不變的狀態。

### 拖選中文

在專用桌面用 14 點字型、100% 縮放、預設自動複製，輸出 `A中B文C`。沿用上例時，在產生的 TOML 加入 `[font]` 及下一行 `size=14.0`，於 `xdotool key a` 前插入拖選操作。每例獨立測試，避免連按被判為雙擊。

先確認格線起點及每格尺寸。實測第一格左上角為 (10, 40)，每格 12×24 像素。用 `xdotool mousemove --window "$win" 45 52 mousedown 1` 按住「中」最右像素，再用 `xdotool mousemove --window "$win" 47 52` 向右移 2 像素。每次移動後讀回畫面，最後用 `xdotool mouseup 1` 放開。此例的啟動位置是 x=48，B 的中點是 x=52。其他尺寸依實際座標及一格寬度的 25% 換算。

| 操作 | 畫面 | 獨立核對 |
|---|---|---|
| 從「中」最右像素按下，往右移 2 像素，再移 1 像素 | 前兩像素沒有反白，達 3 像素時「中」兩格一起反白 | 放開後用 `xclip -selection clipboard -o` 讀到「中」 |
| 重新拖曳，停在 B 中點，再多移 1 像素 | 到中點仍只有「中」，越過才納入 B | 放開後只得到「中B」 |
| 先放入不同的剪貼簿標記，拖出選區後回到按下位置再放開 | 反白完全消失，鄰格與游標無殘影 | 剪貼簿保留原標記 |

另測反向及跨行，開啟滑鼠回報後用 Shift 拖選，確認前景程式沒有收到本機手勢。參考[拖選實測紀錄](plans/20261221_selection/verification.md)與[選取邊界測試](../src/selection.rs)。

## 紀錄與完成條件

把結果寫入所屬計畫的 `verification.md`。每一列對應一個平台與案例，畫面與行為分開判讀。可複製以下格式。

~~~markdown
## 日期與受測版本

- 版本、建置方式、對照版本、平台與後端
- 語言、字型、縮放、欄列、初始設定、測資與重跑指令

| 案例及操作 | 預期畫面與行為 | 實際畫面及檢查方式 | 實際操作結果及證據 | 判定及原因 |
|---|---|---|---|---|
| | | | | |

- 既有失敗、新增退步、未執行項目及原因
~~~

畫面和行為都符合預期才列為通過。已觀察到不符就列為失敗，證據不足列為無法判定，沒有跑的項目列為未執行。只提交匿名摘要、合成測資與可重跑的步驟。原始截圖、錄影、日誌、主機資訊和實際使用者內容一律留在版本庫及公開產物之外。
