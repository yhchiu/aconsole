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
