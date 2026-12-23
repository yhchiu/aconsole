# Win32 Input Mode 驗證紀錄

2026-12-23。依 [KEY-01](../20261215_aconsole/acceptance.md#key-01find-01快捷鍵與搜尋) 檢查。比較基準為 `dd1f9bb`，含[原有的 Ctrl+J 修正](../20261223_ctrl_j/verification.md)。`096adbd` 加入逐筆編碼和模式追蹤，`b83f0a8` 接上 Windows 鍵盤事件。初次桌面結果來自 Linux，另見[Windows 原生與遠端效能結果](#遠端-kvm-補驗)。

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

## 本機測試當時的限制

沿用 winit、windows-sys 與既有 PTY 佇列，沒有新增相依套件、背景工作或輪詢。每個終端視窗只保留一筆待比對的鍵盤訊息及目前分頁的按鍵狀態。Linux 本機回顯用專案的 X11 驅動與獨占負載檢查，依序嘗試 `dd1f9bb` 兩次、`b83f0a8` 一次。三次均判定 `busy`，全部捨棄。沒有有效的 P95 比較。未另測中間提交 `096adbd`、穩定版 `v1.0.0`（`b97f555`）、雙平台完整基準或長期穩定性。

以下為本機階段未執行的驗收清單。後續執行情況見[遠端 KVM 補驗](#遠端-kvm-補驗)。

1. 在 Windows 執行 `cargo test --locked --bin aconsole conpty_preserves_control_chords`。透過 ConPTY 讓 PowerShell 讀回七組合成按鍵，確認第二次 Ctrl+J 和單按 Esc 都能即時讀到，再送 Enter。這項測試從應用程式分派開始。
2. 在獨立的 Windows 視窗用實體鍵盤及 `ReadConsoleInputW` 核對[按鍵記錄](https://learn.microsoft.com/en-us/windows/console/key-event-record-str)，確認訊息掛鉤、長按、左右修飾鍵、鎖定鍵、功能鍵、數字鍵盤、不同配置和切換焦點。以可辨識的輸入檢查本機綁定、直通、選單取消、中文輸入法選字及取消、一般與括號貼上。
3. 分別在 Codex CLI 與 Claude Code 驗證 Ctrl+J 草稿換行、Enter 送出與 Esc 取消，在 Codex CLI 重測 Ctrl+/ 切換側對話。另測 Windows 本機回顯、記憶體及 CPU。

## 遠端 KVM 補驗

2026-12-23。環境、版本及選取重現步驟見[Shift 選取紀錄](../20261223_shift_selection/verification.md#遠端-kvm-補驗)。使用隔離的 Windows 11 Enterprise LTSC 2024 繁中評估版和美式鍵盤。Windows GNU release 包含 `b83f0a8` 的鍵盤分派及 `1e77808` 的選取修正。功能案例透過前景視窗送入 Windows 鍵盤事件，並以 PowerShell 5.1、ConPTY 或 Codex 草稿獨立核對。

| 操作 | 預期與觀察 |
| --- | --- |
| 執行 Windows 測試檔內的 `conpty_preserves_control_chords_and_escape_does_not_wait` | 1 項通過。連續兩次 Ctrl+J、其餘六組按鍵、Esc 與 Enter 均符合預期 |
| 在實際視窗依上表送七組鍵，接著送 Esc，最後才送 Enter | `Console.ReadKey` 的鍵碼、字元碼與 .NET 修飾鍵依序為 `74/10/4`、`77/13/4`、`13/13/2`、`72/8/4`、`73/9/4`、`90/26/6`、`191/0/4`。Enter 前已有八筆，最後兩筆為 `27/27/0` 和 `13/13/0` |
| 開啟直通，使用 `ReadConsoleInputW` 讀取實際事件 | A 連續按下四次後放開一次，收到四次 a 與一次放開。F3、F24、NumLock、數字鍵盤 1、除號、Enter 和主鍵盤 Enter 都有配對。兩個 Enter 的狀態分別為 288 和 32。左、右 Ctrl+J 的 J 狀態分別為 8、4。Ctrl+Shift+T 送出 T 和放開，切換直通的 F12 未送出 |
| Codex 使用隔離的離線提供者，輸入 ab、Ctrl+J、cd | Windows 直接執行 0.178.0、Ubuntu 在 tmux 內外執行 0.180.0，均確認草稿分成兩行，沒有提交內容。Windows 另經 OpenSSH 連至 Ubuntu 的 tmux 執行 0.180.0，草稿也能換行 |
| 微軟注音輸入「你」，再組字並按一次 Esc 取消，切回英文輸入 z，Ctrl+Shift+V 貼上「中文測試」 | 候選窗位於組字處下方。前版 `dd1f9bb` 與修正版均依序讀到 `READYa你`、`READYa你z`、`READYa你z中文測試`。先前一次送出兩次 Esc，內容改變，未採作單次取消的證據 |

### 專案回歸

- `prepare` 通過。Windows 安裝完成後曾在取樣前退回鎖定畫面。排除該次登入，以目視確認且連續兩次一致的非空登入區域重新驗證。
- `ee17bdd` 讓 VM 工具能找到 Cargo 兩種測試目錄配置對應的 release。`e8bf529` 改成等終端設定第一個標題後才送出關閉要求。修正前兩次在尚未出現標題時送出關閉要求都逾時，修正後兩次冷啟動 `smoke` 均通過，含三個原生 ConPTY 案例及正常關閉。
- `desktop` 曾在 ConPTY 測試結果檢查失敗一次，未取得失敗子項，另一次通過此處後在讀取已退出的設定程序結束碼時失敗。`0b77fb0` 在設定程序仍存在時取得控制代碼，完整重跑通過。包含三種 shell 各三種寬度的選取與複製、雙語設定與取消、注音選字、20 個分頁、各 shell 十次開關分頁、Neovim 與 Codex 快捷鍵直通和返回 shell。單次 ConPTY 失敗未確認原因。
- `ssh` 通過，包含 Windows 連至 Ubuntu tmux、OSC 52、跨分頁貼上與取消、Vim、less、htop、取消 Git 互動操作、斷線及另一分頁繼續接受輸入。VM 工具 78 項測試及 `test all --dry-run` 通過。各次測試的拋棄式磁碟均已回收。

### 單分頁效能

針對輸入路徑，以專案 `benchmark --probe idle` 驅動程式及 `exclusive = true` 分開冷啟動。同一平台使用相同的 1600 × 1200、120 × 40 字格、14 點、100% 縮放、穩定游標、隱藏選單列。Ubuntu 24.04 為 X11 CPU、2 GiB，Windows 11 組建 26100 為 RDP GDI CPU、6 GiB。每輪暖機 60 秒，取樣 300 秒，再核對 1,000 次本機回顯及畫面提交。每格依各版執行順序列出兩輪。Windows 有三輪被標示 `busy`，整輪捨棄後重跑。單項模式回報 `samples`，下表只使用通過筆數和獨占檢查的項目。

| 系統與 release | 私有記憶體中位數 MiB | 平均 CPU，單核 % | 本機回顯 P95 毫秒 |
| --- | --- | --- | --- |
| Linux `dd1f9bb` | 68.336、68.254 | 0.0100、0.0067 | 5.750、2.768 |
| Linux `56f1641` | 68.277、68.246 | 0.0067、0.0067 | 6.472、2.614 |
| Linux `0b77fb0` | 68.637、68.379 | 0.0067、0.0067 | 3.930、6.716 |
| Windows `dd1f9bb` | 12.965、12.984 | 0.0208、0.0104 | 18.979、17.587 |
| Windows `56f1641` | 13.070、13.074 | 0.0312、0.0312 | 18.558、18.881 |
| Windows `0b77fb0` | 13.063、13.043 | 0.0260、0.0156 | 18.206、18.506 |

兩平台均符合 80 MiB 和單核 0.5% 限制。Linux 交換空間用量均為 0。Windows 修正版工作集為 49.105、49.230 MiB。Windows 的第一輪 `dd1f9bb` 和第一輪 `0b77fb0` 另有檢視端 `1 server` 記錄，兩輪都收到完整資料，第二輪沒有該記錄。

Linux 回顯達標，兩版基準各自的最大與最小差距達 2.982 和 3.858 毫秒，未確認新增延遲。**Windows 六輪回顯都超過 16.7 毫秒，未通過。** 修正版兩次都低於選取修正前的兩次讀值，仍在 Win32 改動前的波動範圍內。[先前測試](../20261220_settings_process/verification.md)也曾記錄 Windows 回顯超標。這組結果無法判定超標原因。

下次里程碑需追蹤兩項小幅記憶體差異。Linux 修正版兩輪中位數的平均比 `56f1641` 多約 0.25 MiB，Windows 比 `dd1f9bb` 多約 0.08 MiB、比 `56f1641` 少約 0.02 MiB。變更未增加背景工作或依賴。樣本不足以將差異歸因於某個配置或持續成長。

本次未跑完整 benchmark、穩定版 `b97f555`、長期穩定性或 72 小時測試。未以實體鍵盤、其他語系配置或實體 GPU 驗收。Claude Code、Codex 的 Ctrl+/ 功能、提交對話、遠端桌面多客戶端切換和 Wayland 未另測。
