# <img src="assets/icon/aconsole.png" width="40" height="40" alt=""> aconsole

aconsole 是一款支援 Windows 與 Linux 的輕量桌面終端機，設計目標是在長時間使用多個分頁時，仍能維持低 CPU 與低記憶體用量。

## 核心特色

- **降低閒置 CPU 用量** — 閒置時等待事件，畫面有變化時合併重繪請求，減少重複繪製。
- **輕量多分頁** — 同一視窗的分頁共用字型庫與繪圖資源，減少新增分頁時的記憶體開銷。
- **控制記憶體成長** — 回捲歷史、字形快取與終端輸入輸出佇列各有容量上限，避免資料隨使用時間無限累積。
- **按需載入設定** — 開啟設定視窗時才啟動獨立行程。關閉視窗後，該行程隨即結束並釋放字型與繪圖資源。

aconsole 以 Rust 編寫，使用 winit、wgpu、cosmic-text 和 alacritty_terminal。專案仍在開發中，Windows 與 Linux 的 72 小時多分頁測試尚待完成，測試條件詳見[驗收計畫](docs/plans/20261215_aconsole/acceptance.md)。

## 授權

aconsole 採用 [GNU 通用公共授權條款第 3 版](LICENSE)（僅限第 3 版，`GPL-3.0-only`），不提供任何擔保。第三方程式庫和字型保留各自的授權。

「設定 → 關於」顯示 aconsole 版本和授權摘要。選擇「檢視授權條款」可離線閱讀 GPL 全文。「第三方元件與字型授權」為每個套件版本和內嵌字型各設一個唯讀分頁，依名稱的字母順序排列。切換分頁不會修改設定檔。

分頁列出上游宣告的授權。若可擇一使用，隨附的全文可能只涵蓋採用的授權。aconsole 依 Apache-2.0 使用 `self_cell`，依 MIT 使用修改過的 `wgpu-hal`。後者修正了 OpenGL ES 紋理配置的高度，並明確標示 EGL 鎖定期間的生命週期。

建置時會離線讀取 Cargo 針對目標平台解析的套件（含建置相依套件），將授權聲明編入執行檔。更新套件或字型時，請核對上游版權聲明、授權全文，以及 `build_licenses.rs` 中的備用授權來源與字型清單。

Linux 和 Windows 發行壓縮檔的根目錄均附有 `LICENSE`。發行執行檔時，請依 GPL 第 6 節提供該版本的完整對應原始碼，包含本專案的建置腳本及 `vendor/wgpu-hal` 的原始碼。

## Debian 10 至 13 共用發行版

四個版本共用同一個 **x86-64 動態連結執行檔**，最低 glibc 為 2.28。發行包解壓後直接執行 `./aconsole`。也可以只複製 `aconsole` 到目標機器，保留執行權限。目標機器需要可用的 X11 或 Wayland 工作階段和 wgpu 可使用的圖形驅動。執行檔已內建英文字型，顯示中日韓文字仍需安裝對應的系統字型。

若桌面環境未備齊函式庫，以下是 Debian 測試使用的執行期套件，另加繁中字型。依實體 GPU 選用對應的驅動。Xvfb、Weston、Rust 和 Zig 只在測試或建置時需要。

~~~sh
sudo apt-get install libx11-xcb1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 \
  libwayland-client0 libwayland-egl1 libegl1 libgles2 libgl1-mesa-dri \
  libvulkan1 mesa-vulkan-drivers fonts-dejavu-core fonts-noto-cjk
~~~

- 原生 Wayland 需要合成器提供 `xdg_wm_base`。Debian 10 的 Weston 5 缺少這個協定。若同時有 `DISPLAY` 與 `WAYLAND_DISPLAY`，Wayland 事件迴圈初始化失敗時會在啟動 shell 前以 X11 重試一次。收到預先開啟的 `WAYLAND_SOCKET` 時不自動重試。只有舊合成器且沒有 X11 的環境需改用支援穩定版 xdg-shell 的合成器。
- X11 預設選到 Vulkan 或 OpenGL 的 CPU 軟體裝置且支援 32 位元 BGRA 畫布時，終端直接透過 X11 提交畫面。開關設定時，終端繼續使用 X11。若 Vulkan CPU 裝置失效，X11 自動復原優先試用 OpenGL，建立失敗時沿用原後端。明確指定 WGPU_BACKEND 或 WGPU_ADAPTER_NAME 會保留指定的選擇。
- 圖形問題可用 `WGPU_BACKEND=gl ./aconsole` 或 `WGPU_BACKEND=vulkan ./aconsole` 分別測試。需要手動指定 X11 且已設定 `DISPLAY` 時可用 `WAYLAND_DISPLAY= ./aconsole`。動態載入的圖形與輸入函式庫仍需用桌面啟動測試確認。
- 四版容器、Debian 10 核心模擬與尚未實測的範圍見[相容性驗證紀錄](docs/plans/20261215_aconsole/verification.md#linux-舊版本相容性)。

### Linux 桌面圖示

主視窗與設定視窗使用「極光 A」。X11 直接使用程式內建的圖示。Wayland 桌面通常透過 `aconsole.desktop` 尋找對應的圖示。若要加入應用程式選單，請在 Linux 發行包解壓目錄執行下列指令，並確認桌面工作階段的 `PATH` 包含 `$HOME/.local/bin`。

~~~sh
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
install -Dm755 aconsole "$HOME/.local/bin/aconsole"
install -Dm644 assets/icon/aconsole.svg "$data/icons/hicolor/scalable/apps/aconsole.svg"
install -Dm644 assets/icon/aconsole.png "$data/icons/hicolor/512x512/apps/aconsole.png"
install -Dm644 assets/aconsole.desktop "$data/applications/aconsole.desktop"
~~~

### 建置與核對發行包

在 x86-64 Linux 使用 Rust 1.94.0、C 編譯工具、pkg-config、libwayland-dev、binutils、GNU tar 及 Python venv。以下指令在倉庫根目錄執行。

~~~sh
python3 -m venv target/zig-tools
. target/zig-tools/bin/activate
python -m pip install cargo-zigbuild==0.20.1 ziglang==0.14.1
export PATH="$(python -c 'import ziglang; print(ziglang.__path__[0])'):$PATH"
sh tools/package-linux.sh
sh tools/test-linux-abi.sh target/dist/aconsole
(cd target/dist && sha256sum -c SHA256SUMS)
~~~

只建置執行檔可執行 `sh tools/build-linux.sh`。腳本使用 [cargo-zigbuild 的 glibc 版本目標](https://github.com/rust-cross/cargo-zigbuild#specify-glibc-version) `x86_64-unknown-linux-gnu.2.28`，輸出至 `target/x86_64-unknown-linux-gnu/release/aconsole`。封裝腳本會產生 `target/dist/aconsole`、`aconsole-linux-x86_64.tar.gz` 和 `SHA256SUMS`。建置與解包後都會用 `readelf` 檢查架構、載入器、直接依賴和版本需求。若未來 Zig 連結遇到相容性問題，使用 Debian 10 建置環境或對應 sysroot 重建，再通過相同的 ELF 與桌面檢查。

### 低記憶體建置

在 Linux 或其他可執行 POSIX shell 的開發環境，使用 `tools/build.sh`。預設每次只執行一項 Cargo 編譯工作，開發與測試建置省略除錯符號。這是本專案在約 4 GiB RAM、無 swap 的 Linux 環境通過的設定。腳本沿用目前的 Rust 工具鏈與快取，若 Cargo 未在 PATH，請先設定 `CARGO_HOME` 及需要的 `RUSTUP_HOME`。

建議逐項執行，避免多個建置同時占用記憶體。可用 `CARGO_BUILD_JOBS` 和 `CARGO_PROFILE_DEV_DEBUG` 覆寫預設值。直接執行既有 Linux 發行腳本也預設只用一項編譯工作。

## 建置版本與執行檔位置

以下以 Linux 主機和預設輸出目錄為例。若設定了 `CARGO_TARGET_DIR`，請將路徑開頭的 `target/` 換成指定目錄。Cargo 指定 `--target` 時會在版本目錄前多加一層目標平台名稱。

| 用途 | 指令 | 主要產物 |
|---|---|---|
| Linux 開發測試 | `sh tools/build.sh dev` | `target/debug/aconsole` |
| Linux 本機使用 | `sh tools/build.sh` 或 `sh tools/build.sh release` | `target/release/aconsole` |
| Linux 跨版本部署 | `sh tools/build.sh linux` | `target/x86_64-unknown-linux-gnu/release/aconsole` |
| Linux 建置並封裝 | `sh tools/build.sh package-linux` | `target/dist/aconsole` |
| Windows x64 交叉編譯 | `sh tools/build.sh windows` | `target/x86_64-pc-windows-gnu/release/aconsole.exe` |
| Windows x64 建置並封裝 | `sh tools/build.sh package-windows` | `target/dist/aconsole-windows-x86_64.zip` |
| Windows x64 交叉編譯開發版 | `cargo build --locked --target x86_64-pc-windows-gnu` | `target/x86_64-pc-windows-gnu/debug/aconsole.exe` |

- **開發版與正式版**。開發版（`debug`）預設不做最佳化，啟用除錯斷言，通常編譯較快。正式版（`release`）預設啟用最佳化、關閉除錯斷言，通常執行較快、檔案較小。
- **Linux 相容性**。本機版使用建置機的 glibc，較舊系統可能無法啟動。`linux` 和 `package-linux` 使用[上述 Zig 環境](#建置與核對發行包)，以 glibc 2.28 為相容基準。只有 `package-linux` 會同步更新 `target/dist/` 內的 Linux 執行檔、壓縮包和校驗碼。
- **Windows 交叉編譯**。需安裝 Rust 的 `x86_64-pc-windows-gnu` 目標及 MinGW-w64。`sh tools/build.sh windows` 只建置執行檔，已有的 ZIP 會保留原版本。

### 建置與核對 Windows ZIP

在 Linux 上另備 Python 3 和 GNU `sha256sum`，確認 MinGW-w64 工具鏈包含 `x86_64-w64-mingw32-windres`。從倉庫根目錄執行以下指令即可建置 Windows 正式版、封裝並核對校驗碼。

~~~sh
sh tools/build.sh package-windows
(cd "${CARGO_TARGET_DIR:-target}/dist" && sha256sum -c --ignore-missing SHA256SUMS)
~~~

ZIP 根目錄包含 `aconsole.exe` 和 `README.md`，另附範例設定、字型授權、專案文件及 `assets/icon/` 下的 ICO 與 PNG。檔案總管、視窗與工作列使用執行檔內嵌的圖示，單獨複製執行檔也可使用。封裝腳本會讀回 ZIP，逐檔比對原始內容，確認執行檔為 Windows x86-64 GUI 程式且包含 ICO 的各尺寸圖像。通過後才替換 `aconsole-windows-x86_64.zip` 並更新 `SHA256SUMS` 中對應的項目，保留 Linux 的校驗碼。

### 檢查、診斷與暫存目錄

`sh tools/build.sh check` 依序檢查格式、執行 Clippy 和測試所有 Cargo 目標。效能調查則使用繼承 `release` 設定的 `diagnostic` 版本。

| 指令 | 診斷功能 | 執行檔 |
|---|---|---|
| `sh tools/build.sh probe-linux` | Linux 效能量測 | `target/diagnostic/aconsole` |
| `sh tools/build.sh probe-windows` | Windows 效能量測 | `target/x86_64-pc-windows-gnu/diagnostic/aconsole.exe` |
| `sh tools/build.sh probe-heap` | Windows 效能與堆積記憶體量測 | `target/x86_64-pc-windows-gnu/diagnostic/aconsole.exe` |

兩個 Windows 診斷指令共用輸出路徑。若要保留兩版，請在建置另一版前先複製執行檔。

各版本目錄內的 `deps/`、`build/` 和 `incremental/` 存放 Cargo 相依套件、建置腳本產物與增量編譯快取。`target/` 下也可能有測試環境與結果（`compat/`、`desktop-check/`、`phase9/`、`vm/`）、工具環境與快取（`zig-tools/`、`tool-cache/`）和暫存目錄（`tmp/`）。部署時不需複製這些目錄。

### 本機開發與 Windows 建置

使用 Rust 1.94 或較新版本。Debian 13 需要 C 編譯工具、pkg-config、libwayland-dev、libxkbcommon-x11-0、圖形驅動及支援繁體中文的字型，例如 fonts-noto-cjk。Windows 11 可使用 Rust MSVC 工具鏈搭配 Visual Studio C++ Build Tools 和 Windows SDK（含 `rc.exe`）。

~~~sh
cargo build --locked --release
cargo run --locked --release
~~~

在 Windows 上直接執行上述原生建置指令會產生 `target/release/aconsole.exe`。從 Linux 交叉編譯時，請使用[建置版本與執行檔位置](#建置版本與執行檔位置)表中的 Windows 路徑。

Windows 開發版與正式版都使用 GUI 子系統。從檔案總管直接開啟 `aconsole.exe` 時，應只看到 aconsole 視窗，PowerShell 在分頁內執行。若從既有的 Windows Terminal 啟動，原本的視窗會保留。

預設啟動系統 shell 或 Windows PowerShell。將[範例](examples/aconsole.toml)複製至 Linux 的 $XDG_CONFIG_HOME/aconsole/aconsole.toml（預設 ~/.config/aconsole/aconsole.toml）或 Windows 的 %APPDATA%\aconsole\aconsole.toml。[規格](docs/plans/20261215_aconsole/spec.md)另有 Git Bash、PowerShell 7 和按鍵設定範例。

點分頁列的 **☰** 或按 Ctrl+Shift+M 開啟主選單面板。面板依分頁、編輯、檢視、設定、說明分組，右側顯示快捷鍵，已開啟的狀態會打勾。上下鍵移動，左右鍵跳到上一組或下一組，帶 › 的項目按右鍵或 Enter 展開子選單，Esc 或左鍵返回。「縮放」列可直接點 − 與 +，點百分比還原。開啟「常駐選單列」時，Ctrl+Shift+M 改為開啟選單列的「檔案」。垂直分頁列的 ☰ 位於下方。

Ctrl+Shift+T 新增分頁，Ctrl+Shift+W 關閉，確認時以 Tab 切換選項再按 Enter。也可以點分頁上的 × 或用中鍵點分頁來關閉。分頁寬度會隨數量縮放，放不下時分頁列右側顯示 ‹ N ›，點左半或右半捲動。

在「設定 → 分頁 → 分頁最小寬度」可設定上方或下方分頁的最小寬度，範圍是 4 到 26 字格，預設為 12。想同時看到更多分頁，可在 TOML 的 `[tabs]` 下設 `min_width = 8`。調大數值可保留更多標題文字，但會較早需要捲動。套用後立即生效。分頁列移到左側或右側時會保留設定值，側欄寬度不變。

目前分頁的底色混入 30% 的強調色，靠近終端區的分隔線在該頁加粗並顯示強調色。滑鼠停在其他分頁時，該頁會顯示內縮的圓角背景，目前分頁的標記保持不變。

「設定 → 分頁」可分別調整兩種關閉按鈕。

- **分頁上的關閉按鈕**（`tabs.tab_close_button`）只關閉所點的分頁。預設為「啟用或懸停時顯示」（`"active_or_hover"`），也可選「永遠顯示」（`"always"`）或「隱藏」（`"never"`）。分頁寬度不足 8 字格時會省略 ×。隱藏後仍可用中鍵或快捷鍵關閉分頁。
- **顯示分頁列關閉按鈕**（`tabs.close_button.visible`）控制另一個 ×，點擊會關閉目前啟用的分頁。「分頁列關閉按鈕位置」（`tabs.close_button.position`）可選開頭（`"start"`）、末端（`"end"`）或最後一頁後方（`"after_last"`）。隱藏此按鈕時，位置選項會停用並保留原值。

沒有設定檔時，分頁列的 × 預設隱藏，位置預設為末端。從設定視窗首次建立檔案時會寫入顯示狀態。為保留舊版行為，現有檔案若省略 `tabs.close_button.visible`（包括手動建立的空檔，或按「重設」移除此欄位），則會顯示分頁列的 ×。手動編輯時可在 `[tabs]` 下寫入 `close_button = { visible = false, position = "end" }` 來隱藏。

在「設定 → 滑鼠 → 滑鼠指標形狀」選擇「箭頭（預設）」或「I 字形（文字選取）」。也可將 `mouse.cursor` 設為 `"default"` 或 `"text"`。變更只影響終端文字區，分頁列、捲軸、搜尋框和視窗縮放指標維持原樣。套用後即使滑鼠沒有移動也會更新，並保留目前的縮放比例與分頁。

在「設定 → 滑鼠」中，右鍵（`mouse.right_click`）和中鍵（`mouse.middle_click`）都能各自選擇「貼上」（`paste`）、「選單」（`menu`）或「無動作」（`none`）。終端區預設右鍵開選單、中鍵貼上。Ctrl+Shift+右鍵可暫時對調右鍵的貼上與選單功能。右鍵選「無動作」時，這組快捷鍵也不執行動作。

按住左鍵，從按下位置移動達單格寬度的 25% 時，會選取完整的起始字元。往任一方向拖曳，都要越過下一個字元的中點才會選到它。中文字以完整兩格計算中點。拖回原按下位置會清空選區，按住左鍵再移開即可繼續選取，無須再次達到門檻。

選取文字後，按住 **Shift** 再用左鍵點選範圍前方或後方，可保留另一端並擴大選區。也可以按住左鍵繼續拖曳。沒有選區時，Shift 加左鍵拖曳會建立本機選區。

tmux 等程式啟用滑鼠回報時，按住 Shift 再點中鍵或右鍵可暫時使用本機設定。若想省去 Shift，可在「設定 → 滑鼠」分別勾選「保留中鍵給 aconsole」（`mouse.keep_middle_click`）和「保留右鍵給 aconsole」（`mouse.keep_right_click`）。兩項預設都關閉，套用後從下一次按下起生效。

例如將中鍵設為「選單」並勾選「保留中鍵給 aconsole」，就能在 tmux 裡直接按中鍵開啟本機選單。若希望某個按鍵完全停用，請選「無動作」並勾選保留該鍵。未保留的按鍵仍可由前景程式接收。

使用系統 ssh 連線時可按住 Shift 選取本機文字。OSC 52 預設允許焦點分頁寫入剪貼簿，可將 `clipboard.osc52_write` 設為 `false`。

## 工作階段結束時

在「設定 → 一般 → 工作階段結束時」選擇 shell 或 `-e` 指定程式結束後如何處理分頁。也可在 TOML 的 `[tabs]` 設定 `close_on_exit`。

| 選項 | 設定值 | 行為 |
|---|---|---|
| 僅正常結束時關閉（預設） | `"success"` | 結束碼為 0 時關閉，非零時保留最後畫面 |
| 一律自動關閉 | `"always"` | 任何結束碼都關閉分頁 |
| 一律保留畫面 | `"never"` | 任何結束碼都保留最後畫面 |

變更會套用到接下來結束的工作階段，包含正在執行的分頁。已保留的畫面會留在原分頁。程式啟動失敗或 PTY 通訊錯誤時，所有選項都會保留錯誤資訊並允許重啟。

保留畫面時可捲動、搜尋及複製輸出。視窗標題和畫面下方會顯示結束碼或錯誤資訊。按 **Enter** 以原命令重新啟動，按 **Ctrl+D** 直接關閉該頁，略過關閉確認。最後一頁關閉時視窗也會結束。

工作階段仍在執行時，**Ctrl+D** 維持原本的終端輸入行為。若用 **Ctrl+D** 結束 shell 且畫面保留，必須放開 **D** 再按 **Ctrl+D** 才能關閉該頁。長按不會連續關閉分頁。**Esc** 仍用於取消選取、退出搜尋或關閉選單與對話框。

Bash 的 `exit` 若未指定結束碼，會沿用上一個指令的狀態。例如先執行 `false` 再輸入 `exit`，預設會保留畫面。輸入 `exit 0` 可明確回報正常結束。

## 終端機與介面配色

在「外觀 → 配色方案」分別選擇介面與終端機的配色。介面預設為「Aconsole · 淺色」，終端機預設為「Aconsole · 深色」。下方的「搭配預覽」會即時顯示分頁列、終端機文字、背景、選取範圍和 16 個 ANSI 顏色，包含尚未儲存的自訂顏色。按 Ctrl+S 套用，或按 Esc 取消。

| 內建淺色方案 | 內建深色方案 |
|---|---|
| Aconsole（`aconsole-light`） | Aconsole（`aconsole-dark`） |
| 紙張（`paper`） | 石墨（`graphite`） |
| 高對比（`high-contrast-light`） | 高對比（`high-contrast-dark`） |

終端機另可選「跟隨介面」（`terminal.theme = "follow-ui"`）。切換介面方案時，終端機會跟著切換。兩邊的自訂顏色各自保留，介面的文字、背景或強調色覆寫不會套用到終端機。

若要保留預設的淺色介面，讓終端機顯示純黑底白字，可在「終端機」調整文字與背景，或使用以下設定。範例另將終端機選取範圍設為深藍色。

~~~toml
[ui]
theme = "aconsole-light"

[terminal]
theme = "aconsole-dark"

[colors]
foreground = [255, 255, 255]
background = [0, 0, 0]
selection = [0, 72, 160]
~~~

在「介面」可單獨設定文字（`ui.colors.foreground`）與背景（`ui.colors.background`）。介面背景的亮度決定深淺色模式。分頁列、邊框和次要文字等自動色彩會隨介面文字與背景調整，強調色與提示色等則沿用介面方案色彩。

「終端機」各色的「重設」會恢復目前終端機方案的顏色。「介面」各色的「改回自動」會依目前介面方案重新計算。「配色方案」兩個選擇器旁的「重設」只恢復該選擇器的預設方案，保留已自訂的顏色。

## 終端字型

終端、分頁與自繪選單預設使用內建的 **JetBrains Mono NL Regular 和 Bold**，不必另裝。NL 版不含程式碼連字。若要使用連字，請選用支援連字的字型並開啟 `font.ligatures`。目前終端只會合併部分符號對。

在「字型與游標」重設「字型名稱」，或移除 `font.family`，即可恢復內建字型。也可以在既有的 `[font]` 區段指定其他等寬字型及遞補順序。例如在 Debian 上保留內建英文，優先用 Noto 顯示繁中，只需設定 `fallback`。

~~~toml
[font]
# family = "DejaVu Sans Mono"
fallback = ["Noto Sans CJK TC", "Noto Sans TC"]
~~~

主字型缺字時先依序嘗試 `font.fallback`。繁中介面的漢字、注音和全形標點接著優先使用 Microsoft JhengHei、Noto Sans CJK TC 或 Noto Sans TC。其他缺字由系統字型遞補。Debian 可安裝 `fonts-noto-cjk`。終端第一次繪字時掃描系統字型，所有分頁共用同一份字型庫。設定視窗另行載入字型，關閉時一併釋放。

執行 `aconsole --font-license` 可離線查看字型的版權聲明及 SIL Open Font License 1.1。Linux 發行包也附有[授權全文](assets/jetbrains-mono/OFL.txt)。

## 圖形設定

按 **Ctrl+Shift+M**，在面板的設定組選「偏好設定」。也可連按兩次左方向鍵再按 Enter。也可直接按 **Ctrl+Shift+,**（逗號），可在「快捷鍵」頁修改，或在 TOML 的 `[keys]` 改成例如 `settings = "F9"`。

同一使用者在同一桌面工作階段中，每份主設定檔只會開啟一個設定視窗。再次選「偏好設定」時，程式會嘗試還原原視窗並移到前景，保留目前頁面與未儲存的草稿。

在 ☰ 面板或「說明」選單選「關於」，會直接開啟設定視窗的「關於」首頁。若視窗已開啟，會在原視窗切換頁面並保留草稿。也可在 `[keys]` 中為 `about` 自訂快捷鍵，預設未綁定。

從同一個或其他終端再次開啟時，發出要求的終端會短暫顯示「設定視窗已開啟，若未顯示請手動切換。」若桌面環境限制焦點切換，可用桌面的視窗切換功能找到原視窗。從命令列重複執行 `aconsole --settings` 時，會以系統語言將提示寫到標準錯誤輸出，並以結束碼 0 返回。

不同主設定檔可分別開啟。從終端開啟的設定視窗會跟隨最近一次開啟或喚回它的終端視窗。關閉該終端時，若沒有未儲存的修改，設定視窗會一併關閉。已套用的設定會保留。關閉其他終端不影響它。

若有未儲存的修改，終端會正常結束，設定視窗會留下來詢問如何處理草稿。若另一個終端在此時喚回設定，會保留草稿並改由該終端接手。

以 `aconsole --settings` 獨立啟動的設定視窗會保持獨立，即使之後從終端喚回也一樣。若系統無法提供行程結束通知，設定視窗會保留。若設定行程異常結束，可從終端重新開啟。

在「一般」勾選「隱藏標題列」並按「套用」，即可隱藏終端主視窗的原生標題列與邊框。設定視窗保留標題列。也可在 TOML 的 `[window]` 設定 `hide_title_bar = true`，預設為 `false`。桌面環境可能限制視窗外框的顯示方式。

多個深色視窗重疊時，可沿著視窗內框辨認各自的範圍。aconsole 預設在終端主視窗內側畫一圈細線，寬度為 1 個邏輯像素，隨螢幕縮放。隱藏標題列後仍會顯示，最大化或全螢幕時自動隱藏。如果桌面已有清楚的外框，可在「一般」取消勾選「顯示視窗內框」，或在 `[window]` 設定 `show_border = false`。

內框依終端機背景自動配色，取得焦點時對比更高。可在「外觀 → 介面」分別調整聚焦和失焦顏色，或在 `[ui.colors]` 設定 `window_border` 和 `unfocused_window_border`。選「改回自動」即可恢復自動配色。

隱藏標題列後，拖曳分頁列空白處可移動視窗，雙擊可切換最大化與還原。拖曳分頁標籤仍可排序。一般視窗可拖曳四邊或角落調整大小。

分頁列的 ☰ 後方會顯示最小化、最大化／還原和關閉視窗按鈕。垂直分頁列會將三個按鈕並排在最下方。最末端的 × 會關閉整個視窗，沿用「關閉前確認」設定。分頁上的 × 只關閉該頁。全螢幕或空間不足時會隱藏視窗按鈕，仍可用 F11 切換全螢幕或以 Ctrl+Shift+, 開啟偏好設定。

也可直接執行 `aconsole --settings`，或以 `aconsole --settings --config "my config.toml"` 指定主檔。此模式只接受設定檔選項，不啟動 shell 或變更終端的視窗位置與大小。

九個分類涵蓋一般、啟動設定、快捷鍵、分頁、字型與游標、外觀、滑鼠、剪貼簿和資源。「外觀」分成三頁。「配色方案」可用兩個下拉選單分別切換介面和終端機方案。「終端機」可覆寫文字、背景、選取範圍和 ANSI 色盤。「介面」可調整文字、背景與個別元件顏色，存檔只寫入有指定的項目。詳見[終端機與介面配色](#終端機與介面配色)。滑鼠停在欄位標題可查看 TOML 名稱。

- **套用** 會寫入設定檔並保持設定視窗開啟。終端會自動重讀主檔與鍵位檔，驗證通過後即可看到變更。可切回終端查看效果，再繼續調整。
- **儲存**（Ctrl+S）會儲存修改並關閉設定視窗。快捷鍵重複、Profile 無效或數值超出範圍時，先修正頁面下方列出的問題。變更啟動程式、參數與環境只影響新分頁。
- 按 **Esc**、選「取消」或關閉設定視窗時，若有未儲存的修改，可選「儲存並關閉」、「捨棄並關閉」或「繼續編輯」。預設選取「繼續編輯」，在確認視窗按 Esc 也會保留草稿。儲存失敗時可回到原畫面修正。捨棄草稿不會撤銷已套用的設定。
- **重設** 移除單一欄位的主檔覆寫。快捷鍵留空會解除綁定，按「＋ 按鍵」可替同一個動作再加一組按鍵，重設則恢復從鍵位檔或內建值繼承。
- **重新載入** 捨棄草稿並讀取最新檔案。若其他視窗或外部編輯器改過主檔，請先記下要保留的變更，再重新載入。讀取或驗證失敗時會保留尚未儲存的草稿。
- 頁面上方顯示目前的主檔路徑，包含 `--config` 指定的檔案。首次儲存可建立主檔。Windows 會在同一目錄保留空的 `.aconsole-settings.lock` 供寫入時短暫鎖定，與視窗重用無關。請避免同時用外部編輯器存檔。獨立鍵位檔維持原樣。唯讀檔案或符號連結無法直接覆寫。TOML 語法損壞時，先以文字編輯器修正再重新載入。

## 啟動與日常操作

~~~sh
aconsole --config ./aconsole.toml --working-directory . --title Demo
aconsole --profile dev -e git status --short
~~~

第二個例子假設已定義 dev Profile。程式會保留該 Profile 的環境變數，將 -e 後面的程式與每個參數直接交給子行程。命令列目錄優先於分頁目錄政策，初始分頁以外的新增分頁使用目前有效的設定。主檔與 general.keymap_file 會自動重讀。驗證失敗時保持上一組有效設定。

`[keys]` 的每個動作可以寫一組按鍵，或用清單寫多組，例如 `copy = ["Ctrl+Shift+C", "Ctrl+Insert"]`，選單顯示清單裡的第一組。按鍵依實體位置比對，以美式鍵盤的位置命名，可用的鍵包括字母、數字、F1 到 F12、方向鍵、Tab、PageUp、PageDown、Home、End、Insert、Equal、Minus、Comma、NumpadAdd 和 NumpadSubtract。第 11 到 19 頁預設不綁按鍵，因為 Alt+Shift+數字是 shell 和編輯器常用的鍵，需要時可在 `[keys.select_tab]` 自行指定。

送往前景程式的 Ctrl 組合依鍵盤配置和 Shift 產生的字元編碼。例如 Ctrl+/ 和 Ctrl+7 都送出 `0x1F`，Ctrl+2 與 Ctrl+空白都送出 `0x00`。本機快捷鍵優先。美式鍵盤的 Ctrl+Shift+2 預設複製 ANSI，按 Ctrl+Shift+F12 開啟直通後才會送出 Ctrl+@。詳見[控制碼對照表](docs/plans/20261222_control_keys/map.md)。

| 操作 | 預設方式 |
|---|---|
| 開啟 Profile | 右鍵點分頁列上的 + |
| 切換或整理分頁 | Ctrl+Tab、Ctrl+Shift+Tab，或 Ctrl+PageDown、Ctrl+PageUp。Alt+1 到 Alt+9 切到第 1 到 9 頁，Alt+0 切到第 10 頁。也可拖曳標籤或在標籤上按右鍵 |
| 直通前景程式 | Ctrl+Shift+F12，再按一次退出。選單以括號標記暫停攔截的鍵位 |
| 複製選取文字 | Ctrl+Shift+C 或 Ctrl+Insert，或 Ctrl+Shift+1、2、3 分別選用純文字、ANSI、HTML |
| 貼上 | Ctrl+Shift+V 或 Shift+Insert |
| Ctrl+C 複製、Ctrl+V 貼上 | 預設關閉。將 `clipboard.ctrl_copy_paste` 設為 `"on"` 後，有選取文字時 Ctrl+C 複製並取消選取，沒有選取時照常送出中斷。Ctrl+V 則會貼上。設為 `"platform"` 時，Windows 開啟、Linux 關閉。也可在設定頁的「剪貼簿」切換 |
| 捲動回看 | Shift+PageUp、Shift+PageDown 捲動一頁，Ctrl+Shift+Home、Ctrl+Shift+End 捲到最上或最下面。vim、less 等全螢幕程式執行時，這些按鍵會交給程式 |
| 複製分頁含回捲 | 從選單的編輯組選用，預設沒有快捷鍵 |
| 搜尋 | Ctrl+Shift+F 開啟右上角搜尋框，顯示目前位置與總數，畫面上的其他結果會一併標示。Ctrl+R 或點 .* 切換正規表示式。Enter、Shift+Enter 或點 ↑ ↓ 導覽，Esc 或點 × 離開 |
| 顯示及開啟連結 | 按住 Ctrl 移到連結上查看目的地，Ctrl 加左鍵開啟 HTTP 或 HTTPS |
| 縮放 | Ctrl+= 或 Ctrl++ 放大，Ctrl+- 縮小，數字鍵盤的 + 和 - 也可以；Ctrl 加滾輪，前景程式接管滑鼠時加按 Shift。Ctrl+0 還原 |
| 全螢幕與診斷 | F11 切換全螢幕。Ctrl+Shift+I 顯示或隱藏用量與峰值 |
| 復原 | 工作階段結束後保留畫面時，按 Enter 重啟或 Ctrl+D 關閉分頁。視窗標題提示顯示失敗時按 F5 重試 |

[設定範例](examples/aconsole.toml)含完整預設值。`[colors]` 和 `[ui.colors]` 只需寫要改的項目，每個 RGB 色值由三個 0 到 255 的整數組成。cursor.shape 可選 block、bar、underline，cursor.blink 控制閃爍。選取文字後預設自動複製，可將 `clipboard.copy_on_select` 設為 `false` 關閉。

「設定 → 一般 → 記住視窗大小與位置」（`window.remember`）預設關閉。開啟後，終端會將一般視窗的大小、可用的位置、DPI 及是否最大化寫入設定檔旁的 `aconsole-window.toml`。若關閉時已最大化，下次啟動也會最大化，按還原可回到原本的視窗大小。全螢幕和最小化不會取代先前的視窗狀態。Wayland 下視窗位置由合成器決定。

## 顯示復原

Windows 啟動時依 pixels 的規則選介面卡，若選到 Dx12 軟體裝置，會略過建立裝置，將同一份畫面以 BGRA 格式直接交給 GDI。Wayland 和硬體裝置沿用 pixels。設定視窗由同一執行檔另開行程，以 egui 和 pixels 繪製，不切換終端的繪圖後端。喚回原視窗時會沿用繪圖裝置和字型資源。設定視窗關閉時會結束設定行程並釋放資源。

視窗尺寸為零或暫停時保留最後有效的 PTY 欄列。單次顯示逾時會延後重繪。確認無法顯示時，原有分頁仍會處理輸出，只有故障的視窗暫停接收新操作。設定視窗會保留草稿。終端發生顯示故障時，未確認的貼上會取消，已開始的貼上只送往原工作階段。

若視窗標題提示 **F5**，請在顯示環境恢復後按一下重試。需要手動重試時會暫時離開全螢幕並顯示標題列。完整畫面提交後即可操作，並恢復原先的全螢幕狀態及目前的標題列設定。顯示復原不會重啟 shell 或重連 SSH。遠端檢視端離線時，作業系統必須保留原桌面與程式，才能接回同一工作階段。

## 測試

先依[測試與畫面驗證指南](docs/testing.md)選擇測程。修改介面時，在執行中的程式核對畫面和操作結果。指南提供可重跑的選單擷取範例、滑鼠拖選案例及驗證紀錄格式。各功能的預期結果見[驗收計畫](docs/plans/20261215_aconsole/acceptance.md)。

從 Linux 驅動可還原的 Windows 和 Linux 客體，請參閱[遠端 KVM 測試](tools/vm/README.md)。可先在本機執行以下指令，檢查工具及列出完整測程，不會連線至遠端。

~~~sh
sh tools/vm/test.sh
python3 -B tools/vm/lab.py test all --dry-run
~~~

~~~sh
cargo fmt --check
cargo clippy --locked --all-targets -- -D warnings
cargo test --locked --all-targets
cargo run --locked --release --example lifecycle
cargo test --locked --test tui -- --ignored
~~~

Windows 的一般測試包含 Windows PowerShell 5.1。安裝 PowerShell 7 與 Git for Windows 後，可在 PowerShell 執行下列指令。若使用可攜版，請將環境變數 `ACONSOLE_PWSH` 與 `ACONSOLE_GIT_BASH` 分別指向 `pwsh.exe` 與 `bin\bash.exe`。

~~~powershell
cargo test --locked --test conpty -- --include-ignored
cargo build --locked --release
.\tools\windows-copy.ps1
~~~

最後一項依[驗收計畫 COPY-01](docs/plans/20261215_aconsole/acceptance.md)測試三種 shell 在 40、80、120 欄的選取及複製。請使用獨立、已解鎖的 Windows 測試桌面，顯示縮放設為 100%，使用英文鍵盤，保留至少 1280×800 的畫面。腳本會移動滑鼠、送出按鍵並覆寫系統剪貼簿。可用 `-App` 指定其他位置的 release 執行檔。

先以 `sh tools/build.sh release` 建置，再使用專用的 Xvfb 顯示器執行合成測試。需要 Python 3.11 或更新版本、xauth、xvfb、xdotool 和 xclip。字型及像素測試另需 fonts-noto-cjk 和 Mesa 軟體 OpenGL。測試會送出鍵盤事件並覆寫該顯示器的剪貼簿。在 Wayland 桌面執行下列 X11 測試時，先在測試用的子 shell 內取消設定 `WAYLAND_DISPLAY` 和 `WAYLAND_SOCKET`。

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

量測工具只輸出統計。Linux 私有記憶體包含同一行程內的軟體繪圖成本。子行程另列，外部 GPU 記憶體及 Windows 主控台宿主仍需額外取樣。自繪選單共用字型與表面，目前沒有原生螢幕閱讀器語意，鍵盤導覽和邊界定位由應用程式維護。

TUI 測試需要 Vim、less 和 tmux。另可用 Weston、Xvfb 測試 Wayland 啟動、確認關閉與持續運作。下列最後兩項預設分別量測 30 分鐘及 72 小時，另計暖機時間。

~~~sh
timeout 45 sh tools/wayland.sh
xvfb-run -a python3 tools/soak.py cycles
xvfb-run -a python3 tools/soak.py steady
xvfb-run -a python3 tools/soak.py rotate
~~~

### Debian 相容性回歸

先產生發行包，再於 Linux x86-64 主機執行下列指令。主機需安裝 Docker 與支援穩定版 xdg-shell 的 Weston。四個容器共用主機核心，逐版檢查同一份執行檔的 ABI、動態依賴、X11、設定頁、PTY 和 Wayland。最後一項使用前面建立的 buster 映像檔，在 QEMU 啟動 Debian 10 的 Linux 4.19 核心，驗證沒有 pidfd 時仍能回收忽略 SIGHUP 的子行程。

~~~sh
for suite in buster bullseye bookworm trixie; do
    sh tools/compat/debian.sh "$suite" || exit 1
done
sh tools/compat/kernel.sh
~~~

已執行的案例與限制見[實作與驗證紀錄](docs/plans/20261215_aconsole/verification.md)。
