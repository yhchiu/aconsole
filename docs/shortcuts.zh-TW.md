# 快捷鍵

[English](shortcuts.md) | 繁體中文

## 預設快捷鍵

| 操作 | 預設按鍵 |
|---|---|
| 開啟主選單 | Ctrl+Shift+M |
| 偏好設定 | Ctrl+Shift+,（逗號） |
| 新增、關閉分頁 | Ctrl+Shift+T、Ctrl+Shift+W |
| 下一頁、上一頁 | Ctrl+Tab、Ctrl+Shift+Tab，或 Ctrl+PageDown、Ctrl+PageUp |
| 分頁清單 | Ctrl+Shift+L |
| [複製輸入到](tabs-and-windows.zh-TW.md#複製輸入到其他分頁)及三個同步範圍 | 未綁定 |
| 切到第 1 至 9 頁、第 10 頁 | Alt+1 至 Alt+9、Alt+0 |
| 複製選取文字 | Ctrl+Shift+C 或 Ctrl+Insert |
| 複製為純文字、ANSI、HTML | Ctrl+Shift+1、Ctrl+Shift+2、Ctrl+Shift+3 |
| 貼上 | Ctrl+Shift+V 或 Shift+Insert |
| 全選 | Ctrl+Shift+A |
| 搜尋 | Ctrl+Shift+F |
| 捲動一頁 | Shift+PageUp、Shift+PageDown |
| 捲到最上面、最下面 | Ctrl+Shift+Home、Ctrl+Shift+End |
| 清除回捲紀錄 | Ctrl+Shift+K |
| 放大、縮小、還原字級 | Ctrl+=、Ctrl+-、Ctrl+0。也可用數字鍵盤的 + 和 -，或 Ctrl 加滾輪 |
| 全螢幕 | F11 |
| 資源診斷 | Ctrl+Shift+I |
| 快捷鍵直通 | Ctrl+Shift+F12 |

重新命名、分頁色彩、關閉其他分頁、複製目前畫面、複製整個分頁、設定檔路徑、關於，以及第 11 至 19 頁預設沒有綁定按鍵。Alt+Shift+數字是 shell 和編輯器常用的按鍵，所以留空。

vim、less 等全螢幕程式執行時，捲動回看的按鍵會交給程式。

## 自訂快捷鍵

在「設定 → 快捷鍵」修改。按鍵依用途分組，上方的搜尋框可輸入動作名稱或按鍵，例如「複製」或 `ctrl+shift+f`。按「錄製」後直接按下要用的按鍵，或手動輸入按鍵名稱。單獨的字母、數字等按鍵需搭配 Ctrl 或 Alt，按 Esc 取消錄製。

留空會解除綁定，「＋ 按鍵」替同一個動作再加一組按鍵，「重設」恢復鍵位檔或內建值。

![快捷鍵設定頁有搜尋框，並列出每個動作的按鍵，以及錄製與新增按鍵的按鈕](images/zh-TW/settings-shortcuts.png)

也可以直接編輯[設定檔](configuration.zh-TW.md)的 `[keys]`。每個動作可寫一組按鍵或一份清單，選單會顯示第一組。所有動作名稱見[設定範例](../examples/aconsole.toml)。

~~~toml
[keys]
copy = ["Ctrl+Shift+C", "Ctrl+Insert"]
settings = "F9"
clear_scrollback = ""

[keys.select_tab]
11 = "Alt+Shift+1"
~~~

- 修飾鍵可用 Ctrl、Alt、Shift，再搭配一個主鍵。
- 主鍵可用字母、數字、F1 到 F12、方向鍵、Tab、PageUp、PageDown、Home、End、Insert、Equal、Minus、Comma、NumpadAdd 和 NumpadSubtract。
- 按鍵依實體位置比對，以美式鍵盤的位置命名。
- 將 `keys.enable_tab_numbers` 設為 `false`，可一次停用所有依序號切換分頁的按鍵。

升級前就把 Ctrl+Shift+L 綁到其他動作時，會維持原本的用途，分頁清單則不綁定按鍵。

若想在多份設定之間共用按鍵，可將 `[keys]` 放在獨立的 TOML 檔，再以 `general.keymap_file` 指定。路徑相對於主設定檔，主設定檔的 `[keys]` 優先。

## 快捷鍵直通

需要將 aconsole 已占用的按鍵交給前景程式時，按 **Ctrl+Shift+F12** 開啟直通，再按一次退出。直通只影響目前分頁。選單會以括號標示暫停攔截的快捷鍵。

## 送往程式的 Ctrl 組合鍵

沒有綁定快捷鍵的 Ctrl 組合會依鍵盤配置產生的字元編碼。例如 Ctrl+/ 和 Ctrl+7 都送出 `0x1F`，Ctrl+2 與 Ctrl+空白都送出 `0x00`。美式鍵盤的 Ctrl+Shift+2 預設用於複製 ANSI，開啟直通後才會送出 Ctrl+@。完整對照見[控制碼對照表](plans/20261222_control_keys/map.md)。
