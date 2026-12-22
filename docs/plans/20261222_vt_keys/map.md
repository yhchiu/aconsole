# 傳統終端特殊鍵對照

依據 Debian 13 上 xterm 398、Alacritty 0.15.1 和 aconsole 的 [raw PTY 實測](verification.md)。以下以 `CSI` 表示 `ESC [`，以 `SS3` 表示 `ESC O`。序列中的空格只用來分隔欄位。可列印字元另見[傳統 Ctrl 對照表](../20261222_control_keys/map.md)。

## 游標、編輯與功能鍵

修飾參數 `m` 從 1 開始，Shift 加 1、Alt 加 2、Ctrl 加 4。例如 Ctrl+Alt+左送 `CSI 1 ; 7 D`。Alt 已計入參數，不能再多送 ESC。

| 按鍵 | 一般模式 | 應用程式游標模式 | 加修飾鍵 |
| --- | --- | --- | --- |
| 上、下、右、左、Home、End、Begin | `CSI c` | `SS3 c` | `CSI 1 ; m c` |
| F1 至 F4 | `SS3 c` | `SS3 c` | `CSI 1 ; m c` |
| Insert、Delete、PageUp、PageDown、F5 至 F24 | `CSI n ~` | `CSI n ~` | `CSI n ; m ~` |

| 按鍵順序 | 結尾字元 c 或十進位參數 n |
| --- | --- |
| 上、下、右、左、Home、End、Begin | A、B、C、D、H、F、E |
| F1 至 F4 | P、Q、R、S |
| Insert、Delete、PageUp、PageDown | 2、3、5、6 |
| F5 至 F12 | 15、17、18、19、20、21、23、24 |
| F13 至 F20 | 25、26、28、29、31、32、33、34 |
| F21 至 F24 | 42、43、44、45 |

基準版 `1797c4e` 已處理 F1 至 F12，但 F13 至 F24 沒有輸出。F13 至 F20 兩個參考程式一致。F21 至 F24 只有 xterm 送出序列，採用其結果。以鍵盤配置回報的功能鍵為準，避免多媒體鍵誤觸。這次只增加 PTY 編碼，快捷鍵設定可指定的功能鍵範圍仍是 F1 至 F12。

實體 F13 與 Shift+F1 在 xterm 分別送 `CSI 25 ~` 和 `CSI 1 ; 2 P`。本機 `infocmp -1 xterm-256color` 的 `kf13` 對應後者。若程式只認得這組 terminfo 序列，可使用 Shift+F1。其他高階功能鍵也應檢查前景程式所用的終端描述。

## Tab、Enter、Esc 與 Backspace

按鍵通過本機處理後，Tab 送 HT，Shift+Tab 送 `CSI Z`，Esc 送 ESC。Ctrl 不改變上述結果。Alt 在結果前加一次 ESC。Ctrl+Shift+Tab 在 xterm 仍送 `CSI Z`，Alacritty 沒有輸出。加上 Alt 時兩者分別送 `CSI Z` 和單一 ESC。aconsole 保留原規則。Enter 和 Backspace 的預設值及其模式開關見 [KEY-01](../20261215_aconsole/spec.md)。

## 數字鍵盤

| 系統回報 | 基準版 | 處理方式 |
| --- | --- | --- |
| 0–4、6–9 或小數點的導覽功能 | 一般模式依位置編碼，應用程式數字鍵盤誤送 SS3 數字序列 | 兩種模式都按實際導覽功能編碼，跟隨游標模式和修飾鍵 |
| 中央 5 的 KP_Begin 或 Clear | 一般模式沒有輸出，應用程式數字鍵盤送 `SS3 u` | 採用 xterm 的 Begin。Alacritty 沒有輸出 |
| 小數點產生文字 | 應用程式數字鍵盤一律送 `SS3 n` | 保留配置產生的分隔符號與 Alt 前綴 |
| 數字文字、右側 Enter | 已支援 screen、tmux 視窗編號及 less 搜尋 | 維持與主鍵盤相同的規則 |
| 加、減、乘、除 | 應用程式數字鍵盤固定送無參數 SS3 | 依 xterm 的 Num Lock 和修飾鍵規則處理，詳見下表 |
| 數字鍵或小數點沒有文字也沒有可辨識的邏輯鍵 | 一般模式依實體位置推算導覽功能，應用程式數字鍵盤送 SS3 | 保留這條後備路徑。無法確定中央 5 是 Begin 時，一般模式仍不輸出 |

### 應用程式數字鍵盤的運算鍵

下表適用於前景程式送出 `ESC =` 後，且按鍵已通過本機快捷鍵判斷。預設 Ctrl+右側加減號會縮放，需開直通或解除綁定才能送到前景程式。

| 右側按鍵 | Num Lock 開 | Num Lock 關，單按 | Num Lock 關，搭配修飾鍵 |
| --- | --- | --- | --- |
| 加 | `+` | `SS3 k` | `SS3 {m} k` |
| 減 | `-` | `SS3 m` | `SS3 {m} m` |
| 乘 | `*` | `SS3 j` | `SS3 {m} j` |
| 除 | `/` | `SS3 o` | `SS3 {m} o` |

最後一欄的 `{m}` 代入前述十進位修飾參數。例如 Ctrl+右側減號送 `1B 4F 35 6D`。開啟 Num Lock 時即使有修飾鍵也只送運算字元。無法取得狀態時保留單按的 SS3 序列。回到一般模式後，Alt 仍會在運算字元前加 ESC。

## 定位按鍵遺失的原因

1. 在獨立桌面確認按鍵事件是否抵達視窗。Xvfb 測試中三個程式的 Ctrl+Alt+F1 至 F12 全無 PTY 資料，無法用這些樣本確認編碼。桌面或輸入法先攔截的事件，直通也無法恢復。
2. 關閉選單、搜尋及對話框，檢查選取和組字狀態。以 Ctrl+Shift+F12 切換目前分頁直通，對照[預設快捷鍵](../../../examples/aconsole.toml)。直通保留退出鍵，可改綁後測原本的組合。在替代畫面，四個回捲快捷鍵自動交給前景程式。
3. 分開比較本機 raw PTY、SSH、tmux 或 screen 內的接收結果，再查前景程式的鍵位設定。一般 shell 的行規則也可能處理 Ctrl+C、Ctrl+S、Ctrl+Q 等控制碼。
4. 傳統編碼有相同位元組代表不同按鍵的情況，例如 Ctrl+I 與 Tab、Ctrl+M 與預設 Enter、Ctrl+[ 與 Esc、Ctrl+/ 與 Ctrl+_。直通只改變快捷鍵路由，不能消除這些重疊。

## 擴充模式評估

送出 `CSI > 4 ; 2 m` 後，xterm 的 Ctrl+Enter 和 Ctrl+I 分別變成 `CSI 27 ; 5 ; 13 ~` 和 `CSI 27 ; 5 ; 105 ~`。Alacritty 與 aconsole 仍送 CR 和 HT。此次維持傳統編碼，不啟用 modifyOtherKeys 或 Kitty Keyboard Protocol。若有前景程式依賴 modifyOtherKeys，需再核對各層級、格式、查詢與重設，以及多工器轉送，避免改變未要求擴充模式的工作階段。
