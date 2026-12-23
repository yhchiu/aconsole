# Win32 Input Mode 驗證紀錄

2026-12-23。依 [KEY-01](../20261215_aconsole/acceptance.md#key-01find-01快捷鍵與搜尋) 檢查。比較基準為 `dd1f9bb`，含[原有的 Ctrl+J 修正](../20261223_ctrl_j/verification.md)。`096adbd` 加入逐筆編碼和模式追蹤，`b83f0a8` 接上 Windows 鍵盤事件。以下桌面結果來自 Linux。**Windows 原生驗收仍待執行。**

## 按鍵辨識

舊版先編成傳統控制碼，再針對少數結果重建鍵盤事件。在美式配置下，Ctrl+M、Shift+Enter 和 Enter 都會得到 CR，Ctrl+Shift+Z 和 Ctrl+Z 都會得到 SUB。這一步已經失去鍵別或修飾鍵資訊。新版在 Windows 收到 ConPTY 的要求後，直接使用視窗提供的虛擬鍵、[掃描碼與重複次數](https://learn.microsoft.com/en-us/windows/win32/inputdev/wm-keydown)，搭配 winit 取得的文字和 Windows 鍵盤狀態，依 [Win32 輸入格式](https://github.com/microsoft/terminal/blob/main/src/terminal/input/terminalInput.cpp)序列化。

下表為美式配置、左 Ctrl、鎖定鍵全關的合成事件。數值均為十進位。測試在 Linux 執行相同編碼器，比對整筆按下和放開序列，分別要求 `Kd=1` 與 `Kd=0`，單次按鍵 `Rc=1`。表中七組的預期值與編碼結果一致。實際鍵盤有提供文字時以系統翻譯結果為準。

| 按鍵 | 虛擬鍵 Vk | 掃描碼 Sc | UTF-16 碼元 Uc | 狀態 Cs | 對照鍵 |
| --- | ---: | ---: | ---: | ---: | --- |
| Ctrl+J | 74 | 36 | 10 | 8 | Ctrl+Enter 的 Vk 為 13 |
| Ctrl+M | 77 | 50 | 13 | 8 | Enter 的 Vk 為 13，Cs 為 0 |
| Shift+Enter | 13 | 28 | 13 | 16 | 數字鍵盤 Enter 的 Cs 含 256 |
| Ctrl+H | 72 | 35 | 8 | 8 | Backspace 的 Vk 為 8 |
| Ctrl+I | 73 | 23 | 9 | 8 | Tab 的 Vk 為 9 |
| Ctrl+Shift+Z | 90 | 44 | 26 | 24 | Ctrl+Z 的 Cs 為 8 |
| Ctrl+/ | 191 | 53 | 0 | 8 | 無字元訊息時保留 Vk，數字 7 和右側除號分別為 55 和 111 |

## 本機檢查

- Debian 13，Rust 1.94.0，兩階段皆通過 `sh tools/build.sh check` 的格式、Clippy 和所有預設測試，分別通過 300 和 309 項。另跑 `cargo test --locked --test tui -- --ignored`，Vim、less、tmux 均通過。需要本機通訊端的測試在允許通訊的環境執行。
- 兩階段 Windows GNU x86-64 全目標 Clippy 通過。Rust 1.100.1 的 `sh tools/build.sh windows`、`sh tools/build.sh release` 和 `cargo test --locked --target x86_64-pc-windows-gnu --release --bin aconsole --no-run` 通過。合併指令曾在 Linux 編譯期間中斷，拆開重跑完成。沿用的 wgpu-hal 有 DX12 `bind_cbv` 警告。
- 重跑鍵盤測試可用 `cargo test --locked --lib --bin aconsole -- win32 release_capacity`。Linux 的合成事件從 Windows 訊息欄位或應用程式分派處開始，未呼叫 Windows API。

| 操作 | 預期與觀察結果 | 證據 |
| --- | --- | --- |
| 分頁分別切換模式，分段輸入、取消、重設、同批停用再啟用 | 分頁互不影響，偽序列無效，重開後舊鍵不再送出。Linux 查詢回報 0 | 模式解析、查詢回覆與 raw PTY 測試通過 |
| 測 F3、F24、數字鍵盤數字與導覽、除號、Enter、AltGr、非美式配置、鎖定狀態、代理對 | 鍵別及狀態符合輸入，代理對整組重複，實體鍵只放開一次 | 編碼欄位與佇列內容比對通過 |
| 改綁 Ctrl+J，開啟直通，長按切換鍵，再按 Ctrl+J 並重複，開選單後放開、Esc 取消 | 改綁時執行縮放，直通只切換一次。PTY 收到 J 的按下、重複 3 次和放開。取消鍵沒有送入 PTY | 檢查字級、選單狀態與接收器檔案通過 |
| 切頁、失焦、解除模式、模擬組字與確認、括號貼上 | 原分頁結束已送出的鍵，新分頁不收到重複或放開。停用後無放開序列。組字操作鍵無輸出，確認及貼上各送一次 | 兩個 raw PTY 和獨立結尾標記比對通過 |
| 佇列接近 1 MiB，保留放開空間，加入一般輸入及終端回覆 | 滿載時拒絕新按鍵，原有按鍵仍能放開。最多追蹤 256 鍵，每鍵在原額度中保留 32 位元組，重設後歸還 | 佇列上限、失敗按下、釋放與重複測試通過 |

## Linux 桌面

兩版均使用 release，獨立 Xvfb、X11 CPU 後端、美式配置、英文介面、120 × 40 字格、14 點、100% 縮放與穩定游標。以 xdotool 核對焦點及送鍵，讀回新擷取的畫面並比對複製分頁文字或接收器紀錄。兩版觀察一致。

| 操作 | 預期與實測 | 判定 |
| --- | --- | --- |
| raw 接收器先要求 Win32 模式和括號貼上，依表中順序按七組鍵 | Linux 維持傳統編碼。畫面與 PTY 依序為 `0A 0D 0D 08 09 1A 1F` | 通過 |
| 打開主選單、Esc 取消，開直通、Ctrl+Shift+C、退出直通，貼上「中文」，再按 Esc、x | 畫面顯示選單後關閉。取消鍵未送出，直通收到一次 `03`，接著是完整括號貼上及 `1B 78`。畫面、剪貼簿及接收器一致 | 通過 |
| Codex CLI 0.180.0，離線提供者，`--no-daemon --no-alt-screen`，輸入 ab、Ctrl+J、cd | 草稿保留 ab 和 cd 兩行，游標在 cd 後，複製結果相符，沒有送出 | 通過 |
| 同一草稿再按兩次 Ctrl+J、輸入 e、開主選單、Esc、輸入 f | 畫面及複製文字依序為 ab、cd、空白行、ef | 通過 |
| `xvfb-run -a python3 tools/smoke.py` | 英文與繁中、長按 Ctrl+D、Esc、重啟、選單、貼上、設定重載及顯示恢復通過 | 通過 |

首次視窗等待逾時，延長啟動等待時間後重跑。Codex 測試曾在輸入框就緒前送鍵，暫存環境的背景服務也曾回報空間不足。改用獨立暫存資料夾及單機程序，等離線模型狀態出現再輸入。測試期間 Codex 提示無法在暫存目錄建立 PATH 別名，未使用這些別名。

## 效能與未驗證項目

沿用 winit、windows-sys 與既有 PTY 佇列，沒有新增相依套件、背景工作或輪詢。每個終端視窗只保留一筆待比對的鍵盤訊息及目前分頁的按鍵狀態。Linux 本機回顯用專案的 X11 驅動與獨占負載檢查，依序嘗試 `dd1f9bb` 兩次、`b83f0a8` 一次。三次均判定 `busy`，全部捨棄。沒有有效的 P95 比較。未另測中間提交 `096adbd`、穩定版 `v1.0.0`（`b97f555`）、雙平台完整基準或長期穩定性。

未提供 Windows 測試桌面或 VM。下列項目均未執行，交叉建置無法驗收這些行為。

1. 在 Windows 執行 `cargo test --locked --bin aconsole conpty_preserves_control_chords`。透過 ConPTY 讓 PowerShell 讀回七組合成按鍵，確認第二次 Ctrl+J 和單按 Esc 都能即時讀到，再送 Enter。這項測試從應用程式分派開始。
2. 在獨立的 Windows 視窗用實體鍵盤及 `ReadConsoleInputW` 核對[按鍵記錄](https://learn.microsoft.com/en-us/windows/console/key-event-record-str)，確認訊息掛鉤、長按、左右修飾鍵、鎖定鍵、功能鍵、數字鍵盤、不同配置和切換焦點。以可辨識的輸入檢查本機綁定、直通、選單取消、中文輸入法選字及取消、一般與括號貼上。
3. 分別在 Codex CLI 與 Claude Code 驗證 Ctrl+J 草稿換行、Enter 送出與 Esc 取消，在 Codex CLI 重測 Ctrl+/ 切換側對話。另測 Windows 本機回顯、記憶體及 CPU。
