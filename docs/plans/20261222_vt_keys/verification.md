# VT 鍵盤相容性驗證

## 2026-12-22　Backspace 與 Enter

基準為 `68c0089`。Debian 13、Rust 1.100.1 的 Linux release，英文介面、美式配置、預設字型 14 點、100% 縮放、120 × 40 字格、穩定游標。建置和測試循序執行，Cargo 工作數和 Rust 測試執行緒均為 1。

基準版在前景程式送出 `CSI ? 67 h` 與 `CSI 20 h` 後，Backspace、Ctrl+Backspace 和 Enter 仍送 `7F 08 0D`。Alacritty 0.15.1 的結果相同。xterm 398 改送 `08 7F 0D 0A`，解除後恢復預設。修正版採用 xterm 的模式切換行為。

### 桌面

用 raw PTY 接收器逐鍵記錄十六進位值，並將各組結果印在畫面。開主選單後按 Esc 取消。在預設、啟用兩項模式、解除兩項模式三個階段，依序按 Backspace、Ctrl+Backspace、Enter、數字鍵盤 Enter、Alt+Backspace 和 Alt+Enter。以 x 結束每組，接收檔應另有一個 `78`。

| 階段 | 預期畫面上的位元組 |
| --- | --- |
| 預設及解除 | `7F 08 0D 0D 1B 7F 1B 0D` |
| 啟用 | `08 7F 0D 0A 0D 0A 1B 08 1B 0D 0A` |

| 桌面 | 畫面與獨立證據 | 結果 |
| --- | --- | --- |
| Xvfb，X11 CPU | XWD 讀回三列均符合上表，選單已消失。核對焦點及接收檔，30 個位元組逐一相符 | 通過 |
| 巢狀 Sway，Wayland Vulkan CPU | 受測程式移除 DISPLAY，從外層 Xvfb 送鍵。grim 擷取三列與完成標記，另比對 30 個位元組相符 | 通過 |

### 自動檢查

- `cargo test --locked vt_keyboard_modes` 的 PTY 測試先重現錯誤。修正後三項通過，包括每種分塊位置、逐位元組、多參數、取消、重設、分頁隔離、過長參數、字串內的偽序列、狀態回報與順序。
- Rust 1.94.0 的 `sh tools/build.sh check` 通過格式、Clippy 及 214 項測試，9 項預設略過。另跑 Vim、less、tmux 三項，以及 `tools/smoke.py` 英文與繁中，均通過。
- Linux release 及 Windows 交叉建置成功，仍有設定預覽的浮點型別警告和 Windows DX12 的既有警告。無原生 Windows 桌面。
- 嘗試用兩版 release 量測 Ctrl+Backspace 傳遞及本機回顯。專案的獨占檢查在第一輪開始時回報 `busy`，無有效資料。未指定 VM 實驗室，未跑完整雙平台基準、穩定版比較或長期穩定性測試。

## 2026-12-22　特殊鍵、快捷鍵與數字鍵盤

延續上述環境及單工作建置限制，以 `1797c4e` 為基準。修正版沿用既有的 winit 事件，沒有新增相依套件、背景工作或輪詢。按鍵預期值見[對照表](map.md)。

### X11 參考終端比較

各終端分別在獨立 Xvfb 執行。以 XTest 按美式鍵盤實體位置，用 raw PTY 接收，依序放開修飾鍵後以 `abc` 分隔紀錄，核對段數和每段位元組。aconsole 使用 X11 CPU、英文介面、80 × 24 字格、預設字型、100% 縮放、穩定游標。將直通切換暫改為 Ctrl+Shift+X 並先開直通，讓 Ctrl+Shift+F12 也能參測。xterm 398 使用 Alt 的 ESC 前綴設定。Alacritty 0.15.1 將衝突快捷鍵設為 ReceiveChar，詳見[前次測法](../20261222_control_keys/map.md)，本次另處理 Shift+Insert、Ctrl+Insert 與 Shift 搭配 Home、End、PageUp、PageDown。

每鍵各測無修飾、Shift、Alt、Alt+Shift、Ctrl、Ctrl+Shift、Ctrl+Alt、Ctrl+Alt+Shift。26 鍵含四方向、Home、End、Insert、Delete、PageUp、PageDown、Tab、Enter、Esc、Backspace、F1 至 F12。數字鍵盤含十個數字、四個運算鍵、小數點和 Enter。以 `CSI ? 1 h` 啟用應用程式游標，`ESC =` 啟用應用程式數字鍵盤。以 xmodmap 把鍵碼 191 至 202 明確設為 F13 至 F24。

以下兩欄差異數只計入兩個參考程式相同且 aconsole 不同的項目。兩個參考程式都沒送資料的樣本也計入統計，另行標明限制。

| 測組 | 案例數 | 兩參考不同 | 基準版差異 | 修正版差異 |
| --- | ---: | ---: | ---: | ---: |
| 26 鍵，一般游標 | 208 | 20 | 0 | 0 |
| 26 鍵，應用程式游標 | 208 | 20 | 0 | 0 |
| F13 至 F24 | 96 | 32 | 64 | 0 |
| 一般數字鍵盤，Num Lock 關 | 128 | 29 | 0 | 0 |
| 一般數字鍵盤，Num Lock 開 | 128 | 54 | 0 | 0 |
| 一般數字鍵盤，應用程式游標，Num Lock 關 | 128 | 29 | 0 | 0 |
| 應用程式數字鍵盤，Num Lock 關 | 128 | 44 | 82 | 2 |
| 應用程式數字鍵盤，Num Lock 開 | 128 | 54 | 56 | 14 |
| 合計 | 1,152 | 282 | 202 | 16 |

- 兩種游標模式的 416 組結果均與基準版相同。各有 12 組 Ctrl+Alt+F1 至 F12 在三個終端都未產生資料。這些組合另以單元測試核對編碼器。
- F13 至 F24 的 96 組均與 xterm 一致。Alacritty 的 F21 至 F24 沒有輸出。中央 5 的 Begin 也採用 xterm 結果。
- 剩下 16 組都在應用程式數字鍵盤。12 組是 Num Lock 開啟後，兩參考都送文字而 aconsole 保留 SS3 的運算鍵。另 4 組是兩種鎖定狀態下 Ctrl+Alt 搭配除號或乘號，兩參考都沒送資料，無法確定是否遭到攔截。未以猜測的 Num Lock 狀態覆寫 SS3。
- 另重播[先前](../20261222_control_keys/verification.md)美式 196 組及德文、法文、俄文各 343 組，共 1,225 組主鍵盤輸入。含右 Alt、非 ASCII、Ctrl+/ 等，接收結果與上次修正版完全相同。

### 桌面、前景程式與轉送

改用 120 × 40 字格、14 點、100% 縮放和穩定游標。先以 Ctrl+Shift+M 開主選單並按 Esc 取消。接收器啟用應用程式數字鍵盤，每列結尾另按 z，應多收到一個 `7A`。

| 操作順序 | 預期畫面上的位元組 |
| --- | --- |
| Num Lock 關。Ctrl+PageUp、Ctrl+右側 9、右側 2、5、小數點 | `1B 5B 35 3B 35 7E 1B 5B 42 1B 5B 45 1B 5B 33 7E` |
| 啟用應用程式游標。右側 2、5、Alt+右側 4、F13、Ctrl+F24 | `1B 4F 42 1B 4F 45 1B 5B 31 3B 33 44 1B 5B 32 35 7E 1B 5B 34 35 3B 35 7E` |
| 恢復一般游標，Num Lock 開。右側 2、5、小數點、Shift+右側 2。開直通、Ctrl+PageUp、退出直通、Ctrl+/ | `32 35 2E 1B 5B 31 3B 32 42 1B 5B 35 3B 35 7E 1F` |

X11 CPU 的 XWD 畫面和巢狀 Sway 的 Wayland Vulkan CPU 畫面均呈現三列預期內容、完成標記及關閉的選單。兩邊接收檔均逐位元組符合全部 59 個位元組。X11 另核對焦點。Wayland 程式移除 DISPLAY，以外層 Xvfb 送鍵，並將相同的 XKB 配置載入 Sway。

在 X11 CPU 依序測本機、tmux 3.5a、GNU screen 4.09.01、OpenSSH 10.0p2 用戶端。按 Ctrl+/、Ctrl+Backspace、Ctrl+左、右側下、主鍵盤下、Shift+F2、z，四組畫面與獨立接收檔都符合 `1F 08 1B 5B 31 3B 35 44 1B 5B 42 1B 5B 42 1B 5B 31 3B 32 51 7A`。本機 sshd 的登入帳號被鎖定，未更動登入設定。SSH 改用匿名管線連至只接收測試資料的本機 SSH 端點及 PTY，未測外部主機。

另各建一個專用 tmux、screen 工作階段。Num Lock 開啟後，在視窗 0 輸入 a，按前綴及右側 1，在視窗 1 輸入 b 和右側 Enter，按前綴及右側 0，輸入 c 和右側 Enter。兩次畫面均回到視窗 0，顯示 a、c 與 CR。接收檔記錄的視窗和位元組依序為 `0/61 1/62 1/0D 0/63 0/0D`。screen 第一次擷取未取得 XWD，獨立重跑後畫面和接收檔均符合預期。

### 自動檢查與未測範圍

- 新增測試先重現 F13 和中央 5 無輸出。修正後測試涵蓋兩種游標模式、兩種數字鍵盤模式、八種修飾鍵、兩種小數分隔符號，以及多媒體鍵。另核對全部 41 組預設綁定在兩種畫面、開關直通時的攔截判斷。PTY 測試另驗證本機切頁、右側 PageUp、F13 及 IME 確認文字各自的處理。
- Rust 1.94.0 的 `sh tools/build.sh check` 通過格式、Clippy 與 219 項測試，9 項預設略過。另外執行 Vim、less、tmux 及右側 Enter 提交 less 搜尋共四項，全部通過。英文及繁中 `tools/smoke.py` 首次中途終止，從頭重跑完整通過，包含工作階段結束、滑鼠、重新載入、視窗還原與顯示復原。
- Rust 1.100.1 的 Linux release 和 Windows 交叉建置成功。仍有既存的設定預覽浮點型別警告和 Windows DX12 警告。IME 測試以合成事件驗證確認、取消和切頁，未測實機輸入法候選窗。沒有原生 Windows、ConPTY 或 Windows AltGr 桌面結果。

### Linux 按鍵與回顯短測

沿用上述 X11 CPU、120 × 40 字格、14 點、100% 縮放和穩定游標。基準版 `1797c4e` 及本次修正版均使用 release。每批依序跑基準、修正、修正、基準，各暖機 10 次、取 120 筆。開啟應用程式數字鍵盤並關閉 Num Lock，從 XTest 送 Ctrl+右側 2 到管線讀回接收器回報，逐筆核對基準的 `SS3 r` 和修正的 `CSI 1 ; 5 B`。本機回顯另用 `ACONSOLE_BENCH=verified` 驗證畫面提交。只列出通過專案獨占負載檢查的完整批次。兩次遇到 `busy` 的批次皆捨棄，待環境清閒後從頭重跑。

| P95，毫秒 | 基準兩輪 | 修正兩輪 |
| --- | --- | --- |
| 按鍵傳遞，接收器逐位元組讀取 | 0.428、0.420 | 0.449、0.449 |
| 本機回顯，第一批 | 4.642、4.842 | 4.558、4.906 |
| 按鍵傳遞，接收器一次讀取最多 6 個位元組 | 0.439、0.422 | 0.401、0.381 |
| 本機回顯，第二批 | 4.782、4.668 | 4.569、5.016 |

逐位元組讀取時，修正後的序列由 3 個位元組增至 6 個，接收器增加三次讀取，P95 增加約 0.02 毫秒。改用整段讀取後沒有重現增加。兩批本機回顯各有一輪低於、另一輪高於基準範圍，均低於 16.7 毫秒。未確認有可重現的退化。未指定 VM 實驗室，未跑完整雙平台基準、穩定版比較或長期穩定性。

## 2026-12-22　右側運算鍵與 Num Lock

基準版 `57b2162` 與本次修正版均以 Rust 1.100.1 建置 Linux release。Debian 13，英文介面、美式配置，沿用前述單工作建置和單執行緒測試限制。這一節更新前述保留的運算鍵差異。數字、導覽、小數點、右側 Enter 和主鍵盤 Ctrl+/ 的規則不變。

### 實作範圍

- 四個運算鍵的文字在兩種鎖定狀態下可能相同。通過本機快捷鍵處理後，只有應用程式數字鍵盤的四個運算鍵需要查詢。Linux 共用每個視窗一份結果，收到 Num Lock 按鍵或焦點事件後清除，下一次需要時重查。沒有常駐計時器、輪詢或額外執行緒。
- X11 透過既有 x11rb 短暫連線，查詢 XKB 的 Num Lock 具名指示燈。Wayland 與設定視窗啟用功能共用既有顯示連線和全域物件清單。取得目前表面的 [wl_keyboard 進入及修飾鍵事件](https://wayland.freedesktop.org/docs/html/apa.html#protocol-spec-wl_keyboard)後釋放臨時鍵盤與 seat。使用 [XKB 的標準 Mod2 對應](https://xkbcommon.org/doc/current/xkbcommon-names_8h.html)。未驗證非標準修飾鍵配置或多 seat。Linux 若有外部程式直接改變鎖定狀態且未觸發 Num Lock 或焦點事件，快取要等下次事件才會更新。
- Windows 在處理按鍵的執行緒讀取 [GetKeyState](https://learn.microsoft.com/en-us/windows/win32/api/winuser/nf-winuser-getkeystate) 的切換位元。沿用 windows-sys。Cargo 僅明列既有套件功能，沒有新增套件。

### 逐鍵對照

使用與上一節相同的 Xvfb 及 raw PTY 接收器，開直通後測 4 個運算鍵、8 組修飾狀態、Num Lock 開與關。啟動終端前先設好鎖定狀態。表中只比較 xterm 398 有送資料的項目，三輪範圍重疊。

| 應用程式數字鍵盤 | xterm 有輸出 | 基準版不同 | 修正版不同 |
| --- | ---: | ---: | ---: |
| 保留 xterm 預設按鍵綁定 | 40 / 64 | 36 | 0 |
| 加設 `XTerm*omitTranslation: shift-fonts`，讓 Shift 配右側加減號通過 | 56 / 64 | 52 | 0 |
| 再將四個右側運算鍵改成單層 XKB 鍵位 | 64 / 64 | 60 | 0 |

預設 XKB 的 Ctrl+Alt 層對應 XF86 功能。最後一輪在隔離顯示器以 xkbcomp 僅把 KPAD、KPSU、KPMU、KPDV 改為 ONE_LEVEL，各自保留 KP_Add、KP_Subtract、KP_Multiply、KP_Divide。Ctrl+Alt+右側除號在 Num Lock 關閉時兩邊都送 `1B 4F 37 6F`，開啟時都送 `2F`。這一輪驗證按鍵抵達終端後的編碼。實際桌面仍可能攔截。

以預設 XKB 配置另比對兩版的完整數字鍵盤。一般模式 256 組及應用程式模式的非運算鍵 192 組均未改變。包含一般模式 Alt 搭配運算鍵仍送 ESC 前綴，以及右側 Enter 送 CR 的既有決策。

### 桌面操作

沿用 120 × 40 字格、14 點、100% 縮放及穩定游標。開選單後按 Esc 取消。前景程式送 `ESC =`。Num Lock 起始關閉，按 Ctrl+右側加號再用 Ctrl+0 重設字型，兩鍵均由本機處理。以 Ctrl+Shift+F12 開直通。以下每步以 z 分隔，接收檔另有四個 `7A`。

| 操作 | 預期接收內容 |
| --- | --- |
| 依序按右側加減乘除、Ctrl+加、Shift+乘、Alt+除、Ctrl+除、Ctrl+Alt+Shift+乘、右側 Enter、主鍵盤 Ctrl+/ | `SS3 k`、`SS3 m`、`SS3 j`、`SS3 o`、`SS3 5k`、`SS3 2j`、`SS3 3o`、`SS3 5o`、`SS3 8j`、`0D 1F` |
| 打開 Num Lock，重做上一步並在 Enter 前加按右側 2 | 文字 `+-*/+*//*2`，接著 `0D 1F` |
| 關閉 Num Lock，按 Ctrl+加、Alt+減、Ctrl+除 | `SS3 5k`、`SS3 3m`、`SS3 5o` |
| 前景程式送 `ESC >`，按右側 Alt+除、Ctrl+除、除，再按主鍵盤 Ctrl+/，退出直通 | `1B 2F 2F 2F 1F` |

X11 CPU 的 XWD 和巢狀 Sway 的 Wayland Vulkan CPU 畫面均顯示四列預期內容和完成標記。兩份接收檔都與預期的 67 個位元組完全相符。X11 另核對焦點。Wayland 移除受測程式的 DISPLAY，從外層 Xvfb 送鍵。

另在 Sway 按右側加號，開設定並在設定視窗切換 Num Lock。將焦點交還終端後按右側加號，再次要求開設定，關閉設定後再按一次右側加號。基準版三次都送 `SS3 k`。修正版接收檔及畫面依序為 `1B 4F 6B 2B 2B`。兩版均以合成器視窗樹確認設定視窗重用。第二次要求開設定時焦點仍留在終端，兩版相同。環境未安裝 Weston，未執行 Weston 測程。

### 自動檢查

- 新增的單元測試先重現右側加號在 Num Lock 開啟時收到 `SS3 k`。修正後覆蓋全部修飾鍵、兩種游標模式、無法讀取鎖定狀態、無須查詢的按鍵，以及 PTY 直通、縮放、焦點切換和退出模式。
- Rust 1.94.0 執行 `sh tools/build.sh check` 通過格式、Clippy 和 224 項測試，9 項預設略過。另跑 Vim、less、tmux 和右側 Enter 搜尋四項均通過。`tools/smoke.py` 英文及繁中通過。
- `sh tools/build.sh release` 和 `sh tools/build.sh windows` 通過，保留既有設定預覽浮點及 DX12 警告。未提供 Windows 原生桌面及 VM 實驗室，未測 ConPTY、完整雙平台效能、穩定版比較及長期穩定性。

### 效能檢查

以相同的 X11 CPU 桌面、120 × 40 字格、14 點、100% 縮放和穩定游標，安排兩版 release 依基準、修正、修正、基準順序量測。測項為應用程式數字鍵盤下 Ctrl+右側除號的首次傳遞及暖機 10 次後 120 筆 P95、本機回顯、啟動、閒置 CPU、使用前後的私有記憶體及檔案描述符數。獨占檢查回報 `busy`。待負載回落從頭重試仍無完整合格批次，依規則捨棄，無法判定效能差異。
