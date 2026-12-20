# 階段 11 獨立設定視窗驗證紀錄

2026-12-20 · [實作計畫](plan.md) · [階段 9 量測紀錄](../20261216_performance_investigation/verification.md) · [階段 10 自動化紀錄](../20261216_vm_test_automation/verification.md)

## 2026-12-20　計畫建立

本次核對文件與 `703e1cc` 的程式路徑。兩份文件共 33 個相對連結均可解析，表格欄數及九項工作編號檢查通過。A1 至 C3 均待執行，尚無獨立設定行程的量測或驗收結果。

| 核對項目 | 現況與後續驗證 |
|---|---|
| 啟動 | [主程式](../../../src/main.rs)會建立第一個 PTY。A3 須在建立終端命令前分流，驗證設定模式沒有啟動 shell。 |
| 套用 | [設定頁](../../../src/settings.rs)儲存後直接套用，另有[檔案監看](../../../src/reload.rs)。B2 須核對通知遺失與重複時的最終設定及原工作階段。 |
| 桌面驅動 | [Windows](../../../tools/vm/drivers/input.ps1) 檢查主視窗標題，[Linux](../../../tools/vm/linux_desktop.py) 讀取終端的設定首幀訊號。B2 與 C1 須驗證獨立視窗的實際焦點、首幀及退出。 |
| 歷史量測 | 階段 9 A3 的單頁結果只涵蓋未開啟設定的終端。W1b、L1a、L1b 的開關設定數據限診斷用途。A1 須重建同版基準，C2、C3 分列診斷與正式結果。 |

後續每項提交在此追加日期、項目編號、版本、環境、重跑方式、測試結果與限制。效能項目另記獨占檢查、樣本數、各輪統計、原門檻、對照判定與作廢原因。只保留匿名彙總。

## 2026-12-20　A1　原版 X11 基準

`7aa1fb4`，tools/build.sh release，SHA-256 `7b71a482db03e53d99e4e5bd5da072c8f80a75f737300a33a9b16988670aa297`。Debian 13、Xvfb 1920×1200×24（虛擬螢幕，無實體更新率）、100%、120×40、14 點、X11 Cpu → Vulkan Cpu。執行兩次 `xvfb-run -a -s "-screen 0 1920x1200x24" python3 -B tools/vm/settings_memory.py target/release/aconsole`，每輪重啟、兩次取消。沿用 exclusive / check_load，另有兩輪 busy 作廢（關閉後及開始前各一次）。sh tools/vm/test.sh 通過 68 項，含合成時序、缺樣、PID 重用、結束與干擾。

| 輪次 | 前 60 秒中位 KiB | 開啟首幀後最高 KiB | 後 60 秒中位 KiB | 增量 KiB | 首開 / 再開 ms |
|---|---:|---:|---:|---:|---:|
| 1 | 64952 | 206444 | 187088 | 122136 | 324.9 / 64.0 |
| 2 | 64592 | 198280 | 156220 | 91628 | 339.6 / 58.5 |

前後每秒一筆，兩次開啟各 30 筆、間隔 100 ms，Swap 0。關閉後同版極差 30868 KiB，兩輪增量均超過此值。此為診斷，計時包含 xdotool 送鍵，未涵蓋首幀前峰值。儲存及候選版交錯對照另測。

## 2026-12-20　A2　表單與終端分離

基於 2a86d66。Settings 自持草稿、設定、字型、剪貼簿與重繪期限，保留內嵌轉接。Debian 13 tools/build.sh check 通過 111 項，6 項預設略過。含雙語、重設、快捷鍵、預覽與新增的 8 MiB 邊界測試。沙箱內 XOpenDisplayFailed，改用獨立 Xvfb 跑 `cargo test --locked --bin aconsole rebuild_with_live_sessions -- --ignored` 通過，涵蓋保留草稿、PTY、100 次裝置替換及手動重試。

## 2026-12-20　A3　獨立設定入口

基於 4d1462e。Debian 13 tools/build.sh check 通過 112 項，6 項略過。新增參數組合及 -e 原樣傳遞測試。執行 `xvfb-run -a python3 -B tools/settings_direct.py target/debug/aconsole`，兩次模擬 Wayland 不可用，回退 X11 後各只有一個可見視窗，無子行程、ptmx 或終端幾何寫入。涵蓋預設路徑取消與中文含空格的相對新路徑儲存。初測未編輯就按 Ctrl+S，因表單停用儲存而逾時，補上實際編輯後通過。

## 2026-12-20　B1　跨行程儲存與外部異動

基於 0de1e8f。Debian 13 tools/build.sh check 通過，含兩個測試行程讀完同版再同步儲存，既有檔與首次建立各恰有一次成功、一次 Changed。另測唯讀後重試、符號連結、模式保留、無效 TOML、手動重載與鍵位檔異動。設定視窗共用 150 ms 監看延遲，提示異動並保留草稿。

同步暫存檔後，Unix 鎖父目錄，Windows 鎖同目錄固定的 .aconsole-settings.lock（保留空檔以免分裂等待者），持鎖複查版本及替換。鎖只協調 aconsole 寫入者，外部程式在最後複查至替換之間的寫入仍可能被覆蓋。Windows 實機待測。

## 2026-12-20　B2　終端啟動、回收與套用

基於 9bacd2a。Debian 13 tools/build.sh check、sh tools/vm/test.sh（68 項）及兩份相容性 shell 腳本語法通過。測試涵蓋未收到監看通知、先後順序、無效檔、兩個終端與原分頁。子行程以 10 表示已儲存，0 表示取消，直啟兩者均為 0。喚回由私有輸入管線通知，實際前景由桌面決定。

獨立 Xvfb 跑 `python3 -B tools/settings.py target/debug/aconsole`。初版 900 點寬導致英文說明換行，測試點擊落空，改為 960×620 後英文及繁中皆通過。涵蓋選單、F9、重複開啟、取消、衝突、重試、重載、快捷鍵套用、崩潰後重開、父行程先關閉後儲存。各以 1920×1200 Xvfb 跑 `python3 -B tools/vm/linux_desktop.py x11 settings --binary target/debug/aconsole` 及 wayland 模式，X11 Cpu 和 Weston Vulkan Cpu 各兩語言，取消及儲存後均確認相同 PTY 與首鍵有序回顯。Windows 驅動已更新，實測待補。

## 2026-12-20　B3　終端移除內嵌分支

基於 f015bae。Debian 13 tools/build.sh check、cargo check --locked --features perf-probes、sh tools/vm/test.sh（68 項）通過。兩個圖形測試分別在獨立 Xvfb 執行 `cargo test --locked --bin aconsole rebuild_editor_with_draft -- --ignored` 和 rebuild_with_live_sessions。設定注入裝置失效、過時回呼、連續逾時與手動重試後草稿仍在。終端強制 pixels，保留兩個實際 PTY、回捲與輸出，通過 100 次重建和 F5 恢復。共享裝置建立及 X11 軟體裝置復原選擇。移除診斷中已不存在的內嵌停點，Windows 啟動探針改記縮放後與裝置復原後。未實測 Windows 或跨桌面重連。

## 2026-12-20　C1　Linux 桌面回歸，Windows 待測

候選 e032091，tools/build.sh release，SHA-256 `136bf8600deec529fcb266780f64b336ede7504b9707a333ce969cb776b06c5e`。Debian 13 獨立 Xvfb 跑 tools/settings_direct.py、tools/settings.py，並以 1920×1200 Xvfb 跑 tools/vm/linux_desktop.py 的 x11 與 wayland settings。X11 Cpu、Weston Vulkan Cpu 各英文與繁中，取消與儲存後均為原 PTY，首鍵驗證通過。X11 另在編輯中切回終端確認有序回顯，重複開啟後草稿可存，測過剪貼簿、預覽頁縮放視窗、異常結束與父行程先結束。sh tools/vm/test.sh 通過 68 項。Windows 加入設定退出碼與預覽頁縮放操作，未取得可用的遠端實驗室配置，Windows、注音輸入、DPI 切換與 RDP 重連尚未實測。

## 2026-12-20　C2　X11 軟體繪圖對照

沿用 A1 的 A 與 C1 的 B（e032091），Debian 13 Xvfb 1920×1200×24、100%、120×40、14 點、無閃爍、X11 Cpu。原版第一次開啟切至 Vulkan Cpu。每輪在獨立 Xvfb 執行 `python3 -B tools/vm/settings_memory.py <binary>`，儲存加 --save。均以 F9 開兩次，儲存前切換兩次選單列以保持相同外觀。每次都核對首幀、焦點、設定內容與原子行程。前後各 60 筆一秒中位數，送鍵後至首幀每約 50 ms 取樣，首幀後每 100 ms 取 30 筆。合計峰值取同時段主、子行程之和的最大值，Swap 均 0。sh tools/vm/test.sh 通過 69 項。

| 操作 | 版 | 前 KiB | 合計峰值 KiB | 後 KiB | 後減前 KiB | 首開 / 再開 ms |
|---|---|---:|---:|---:|---:|---:|
| 取消 | A | 64736 | 199284 | 157224 | 92488 | 307.1 / 44.5 |
| 取消 | B | 64980 | 140796 | 65020 | 40 | 334.6 / 146.4 |
| 取消 | B | 64828 | 140744 | 64828 | 0 | 333.3 / 148.7 |
| 取消 | A | 64740 | 198368 | 156308 | 91568 | 303.6 / 43.3 |
| 儲存 | A | 64596 | 195212 | 153220 | 88624 | 313.0 / 42.6 |
| 儲存 | B | 65020 | 141020 | 65084 | 64 | 331.9 / 147.8 |
| 儲存 | B | 64880 | 140732 | 78496 | 13616 | 337.6 / 146.3 |
| 儲存 | A | 64704 | 199972 | 157908 | 93204 | 298.3 / 44.1 |

- 以各兩輪的中位數比較，取消與儲存關閉後分別少 89.7、81.8 MiB，均超過 A1 同版波動 30.1 MiB。B 首次開啟穩定期主行程 30448–30680 KiB、設定 110116–110572 KiB。觀測峰值分別低 56.7、55.4 MiB，受私有頁面共享、B 的獨立 960×620 視窗與 A 的全終端表單尺寸差異影響，無法單獨歸因於行程拆分。可能漏掉送鍵期間及樣本間的尖峰。計時由 xdotool 啟動到首幀訊號，包含送鍵成本。B 每次重建視窗、字型與裝置，重開約多 104 ms。
- --cycles 兩輪各 100 次取消，每十次查核均只剩原 shell、5 條執行緒、16 FD、Swap 0。第 10 至 100 次各增加 16 KiB。第二輪頭尾私有 64960 → 64976，匿名 18176 → 18192，檔案 46784、繪圖程式庫 31692 不變。小幅階梯成長原因未定，未證明長期上界。另兩輪 busy 作廢。一次儲存測程第二次點擊前指標未移動，關閉逾時，改為先移出再移入。B 儲存有一輪增加 13616 KiB，另測八次儲存最高增加 56 KiB，未重現，保留離群值。
- 初測 Ctrl+Shift+, 連續開關兩輪首幀逾時，後者焦點在終端且沒有設定子行程。以記錄輸入的 raw PTY 重查兩次各 100 輪通過，第二次並核對無誤送，原因未定。此處僅為 X11 診斷。Windows、Wayland、實體 GPU 對照、修改外觀與精確受理時間待補。

## 2026-12-20　C3　建置與交付檢查，正式驗收未完成

產品程式沿用 e032091，後續僅調整測試與文件。Debian 13 tools/build.sh check 通過、sh tools/vm/test.sh 71 項通過、VM all --dry-run 列出六個工作。設定恢復測試用獨立行程避免 winit 重複建立迴圈，Xvfb 整批 `cargo test --locked --bin aconsole -- --ignored` 四項通過。更新 README、產品規格、VM 操作及開關前後的同終端量測。

- tools/build.sh package-windows 交叉編譯與 ZIP 逐檔核對通過，SHA-256 `194c43ada0c67851467950a0d0e85e8cd2f7cb65b5cb193221b68b6e29da64f9`。Windows 桌面啟動未測。
- tools/build.sh package-linux 初次 Zig 快取唯讀失敗，取得快取寫入權限後通過。封裝執行檔 SHA-256 `19cbeb39bf5891de99981b08fc61c06e0024bacc6e1ad152aa783ed13c8ea4e4`，sh tools/test-build.sh、sh tools/test-linux-abi.sh target/dist/aconsole 與 SHA256SUMS 通過，最高 GLIBC_2.28。從 target/dist 跑直啟與 X11 雙語儲存、取消、原 PTY 與回顯通過。
- 獨占主機不足。原生 release 跑 x11 settings-idle 四次（一次暖機前、三次暖機中）、x11 menu-cycles 一次均觸發 busy，沒有完整的正式樣本。主機另有使用者空間工作負載，不調降門檻。設定後單頁兩種選單的 60 + 300 秒私有記憶體與 CPU、各 1,000 筆 P95、十頁增量與十批分頁回收仍待獨占環境重測。C2 的 X11 回收改善只屬診斷結果，無法判定整體驗收。既有 Windows 回顯超標仍列失敗，兩平台 72 小時留待後續，本次未執行長測。

## 2026-12-20　後續功能　套用後繼續編輯

基於 8b1cea8，Debian 13。新增「套用」與「已套用」狀態，使用既有的主檔儲存、版本檢查及終端熱載入。套用成功後保留當前頁面，更新草稿基準並重建監看。取消只捨棄後續未儲存的修改。tools/build.sh check、sh tools/vm/test.sh（71 項）通過，含連續套用、外部衝突、自己的寫入通知與鍵位檔後續變更。

tools/build.sh release 後以獨立 Xvfb 執行 tools/settings.py，並以 1920×1200 Xvfb 跑 tools/vm/linux_desktop.py 的 x11 與 wayland settings。兩種語言皆通過套用選單列後繼續編輯、Ctrl+S、原 PTY 與首鍵回顯。X11 初測終端完全遭遮擋，無法從視窗標題判定快捷鍵效果。錯開視窗後確認設定視窗未關閉時 F8 即生效、唯讀失敗可重試、取消保留已套用值。Linux 與 Windows 發行包重建及校驗通過，Linux 最高 GLIBC_2.28。Windows 桌面驅動已更新，尚未實測。

## 2026-12-20　遠端量測前核對字級

產品版 `5bfba78` 預設 12 點。舊 VM benchmark 驅動只固定 120×40，Windows 另檢查 14 點對應的視窗寬度。兩平台驅動現明定 14 點及關閉游標閃爍，Linux 本機 settings-idle 共用相同設定。已啟動的 12 點 Linux 測程另列，不能用於 14 點驗收。未修改產品程式或門檻。兩平台 tools/build.sh release、windows 建置成功，sh tools/vm/test.sh 通過 72 項，含解析兩平台測試用 TOML 的尺寸、字級與閃爍設定。

## 2026-12-20　遠端單頁及開關設定取樣

基於 `fe70ad1`。擴充 tools/vm 的 benchmark，讓 Windows RDP 與 Linux X11 都能單獨量測初始單頁及開關設定後的同一終端。沿用獨占檢查與原取樣數，診斷的主、子行程私有量按同一取樣對相加。命令與各階段取樣數見[單頁與設定視窗](../../../tools/vm/README.md#單頁與設定視窗)。

sh tools/vm/test.sh 通過 73 項，含缺樣、重複、無效峰值、非獨占及短測拒絕。Ruff F、E9 檢查通過。控制端專屬 Xvfb 以 Linux release 驗證首幀、焦點、30 對取樣、取消、原 PTY 及有序回顯，僅驗證驅動操作。遠端實測另列。

## 2026-12-20　遠端 KVM 效能與記憶體

產品 `5bfba78`，含獨立設定視窗、套用及隱藏標題列時的視窗控制。驅動 `8331fea`，與產品版的差異限 tools/vm 和文件。以 tools/build.sh windows、release 建置，兩平台各輪均核對同一份執行檔的 SHA-256。

| 測試環境 | 終端後端 | release SHA-256 |
|---|---|---|
| Windows 11 26100，6 GiB，RDP | Gdi / Cpu | `08fc725a50bc2146751d98ae77234fdf9f9a9587bb9a8c7c36c12db2964c1661` |
| Ubuntu 24.04，2 GiB，Xvfb | X11 / Cpu | `2ec0591dbe6c5e8f526ce66b5d1fa8b2ad1be13af775810b59c896d0d5bf86b0` |

每輪冷啟，4 vCPU、1600×1200、100%、120×40、14 點，游標不閃爍，實體更新率未知。沿用 [tools/vm 獨占量測](../../../tools/vm/README.md#獨占量測)，開啟 exclusive、主機鎖和負載檢查，各輪串行執行。Windows 私有量為 Private Bytes，Linux 為 Private_Clean + Private_Dirty。數字不代表整機實體 RAM 用量。

### 正式 benchmark

兩平台各有一輪完整樣本。執行 `python3 -B tools/vm/lab.py --config "$LAB" test benchmark --platform windows`，Linux 改為 `--platform linux`。各選單狀態暖機 60 秒後逐秒取 300 筆。延遲用 verified 各取 1,000 筆，P95 為排序後第 950 筆。

| 項目 | Windows | Linux | 原門檻 |
|---|---:|---:|---:|
| 隱藏選單單頁私有中位 MiB | 12.836 | 68.496 | ≤ 80 |
| 常駐選單單頁私有中位 MiB | 13.258 | 68.219 | ≤ 80 |
| 隱藏／常駐單核心 CPU 平均 % | 0.0104／0.0104 | 0.0000／0.0000 | < 0.5 |
| 單頁回顯 P95 ms | 19.197 | 2.880 | ≤ 16.7 |
| 主選單開啟 P95 ms | 12.763 | 7.522 | ≤ 16.7 |
| 選單後回顯 P95 ms | 18.797 | 3.460 | ≤ 16.7 |
| 九頁背景輸出時前景回顯 P95 ms | 18.769 | 3.343 | ≤ 16.7 |
| 一頁到十頁平均每頁增量 MiB | 2.618 | 0.297 | ≤ 8 |
| 十批回收後最大增量 MiB | 0.844 | 0.176 | ≤ 10 |

- Linux 此輪 benchmark 通過。Windows 記憶體、CPU、分頁回收與主選單達標，三組回顯各自超標，整輪判定失敗。隱藏選單時 Windows 工作集 34.715 MiB，Linux Swap 0 MiB。
- 一頁與十頁各取 60 秒中位數。回到一頁另取 60 秒基準，每批開關 100 頁後再取 60 秒。Windows 基準 21.492 MiB，第五批起維持 22.336 MiB，HANDLE 均為 263。Linux 基準 77.289 MiB，第二批起維持 77.465 MiB，FD 均為 16。兩平台各檢查點均為 5 個執行緒。
- Windows 第一次完整測程在分頁回收基準 batch0 後中斷，檢視端結束碼 1、分類 server。該輪作廢，表內數字全部取自重新冷啟後的完整輪。

### 同一終端開啟並取消設定

兩平台各另跑 `--probe settings` 與 `--probe settings-bar`。先逐秒取 10 筆，再以 F9 開啟設定，確認首幀與焦點後每 100 ms 取 30 對私有量。下表均為 MiB。開啟前及開啟期間是診斷數據，合計取同一取樣對加總後的中位數，四輪觀測峰值均與合計中位數相同。未取樣啟動瞬間。

| 平台與選單 | 開啟前 | 開啟時終端 | 設定行程 | 開啟時合計 | 取消後終端 |
|---|---:|---:|---:|---:|---:|
| Windows 隱藏 | 13.191 | 13.254 | 444.613 | 457.867 | 12.895 |
| Windows 常駐 | 13.562 | 13.625 | 443.586 | 457.211 | 13.191 |
| Linux 隱藏 | 68.105 | 17.730 | 67.883 | 85.613 | 68.148 |
| Linux 常駐 | 68.285 | 18.109 | 68.168 | 86.277 | 68.305 |

取消後確認設定行程已退出、原 PTY 仍在。終端不重啟，暖機 60 秒再量 300 秒，另取 1,000 筆回顯。各輪只判定單項，工具依約回傳 2，未拼接為完整 benchmark。

| 平台與選單 | 單核心 CPU 平均 % | 工作集或 Swap MiB | 回顯 P95 ms |
|---|---:|---:|---:|
| Windows 隱藏 | 0.0260 | 47.648 | 19.101 |
| Windows 常駐 | 0.0156 | 48.098 | 19.022 |
| Linux 隱藏 | 0.0100 | 0 | 6.768 |
| Linux 常駐 | 0.0100 | 0 | 5.960 |

四輪取消後的私有量、CPU 均達標，與同輪開啟前的私有量相差小於 0.4 MiB。Windows 工作集仍高於另一輪未開設定的讀值，回顯仍超標。Linux 在兩個行程共用映射時，原屬私有的頁面可能改列共享，不能把終端私有量暫降解讀成相同大小的實體記憶體釋放。

### 其他測程與限制

- Linux 最初以 `5bfba78` 原驅動跑完整取樣，使用 12 點預設字級。隱藏／常駐私有量 66.688／66.465 MiB，CPU 與 Swap 為零。單頁、選單開啟、選單後及背景回顯 P95 依序為 5.745、8.317、4.889、4.573 ms。每頁增量 0.283 MiB，十批最高增量 0.176 MiB。此輪僅供補充，與 14 點驗收分列。
- Windows 14 點 `--quick` 隱藏／常駐私有量 13.059／13.582 MiB，各三筆。九頁背景輸出五筆回顯 P95 為 290.418 ms，正式 1,000 筆 P95 為 18.769 ms。短測不作驗收或退化判定。
- 九輪皆回報 cleanup done，收尾確認遠端測試服務與 QEMU 客體均為零。本次限兩種軟體裝置及取消設定，沒有跨版本交錯比較、實體 GPU、Wayland、儲存後對照或長測。保留階段 11 其餘待驗項目。

## 同一桌面與主檔共用設定視窗

2026-12-20，Debian 13 開發版。以 `tools/settings_reuse.py` 在 Xvfb 和 xfwm4 下同時啟動八次，混用相對與絕對路徑，主檔尚未建立時也只有一個設定行程留下。強制結束後能重開。再從兩個終端交替喚回 100 次，每次檢查桌面前景都是原視窗。另驗證最小化還原、不同主檔獨立開啟、直接啟動及原終端退出後仍可儲存草稿。

最後一輪的設定行程在 100 次喚回前後均為 23 個檔案描述符、24 條執行緒，私有記憶體從 121,132 KiB 變成 121,184 KiB。隨後閒置 3 秒，單核心 CPU 取樣為 0.0%。此為短測，數值受繪圖後端和暖機狀態影響。

Wayland 在 Labwc 驗證第二個終端以 F9 喚回原視窗，按 Esc 關閉的是設定視窗。Weston 無啟用協定時以 `tools/wayland.sh` 確認重複啟動會退出，原視窗仍在。Windows GNU 目標通過交叉編譯與 Clippy，Wine 通過路徑、獨占與釋放、並行啟動三項測試。Windows 原生桌面的焦點與最小化還原尚未實測。
