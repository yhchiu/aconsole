# 設定與 Profile

[English](configuration.md) | 繁體中文

所有設定都存放在一份 TOML 檔。可用圖形設定視窗修改，也可以直接編輯檔案。兩種方式都會立即套用到執行中的終端機。

## 設定視窗

按 **Ctrl+Shift+,**（逗號），或在主選單選「偏好設定」。執行 `aconsole --settings` 可只開啟設定視窗。滑鼠停在欄位名稱上會顯示對應的 TOML 名稱。

- **套用**　寫入設定檔並保持設定視窗開啟。
- **儲存**（Ctrl+S）　寫入設定檔並關閉設定視窗。有錯誤時須先修正頁面下方列出的問題。
- **取消**（Esc）　若有未儲存的修改，會詢問要儲存、捨棄或繼續編輯。已套用的設定不會撤銷。
- **重設**　移除單一欄位的自訂值，恢復繼承的值。
- **重新載入**　捨棄尚未儲存的修改，重新讀取檔案。

每份設定檔只會開啟一個設定視窗，再次開啟時會回到原視窗並保留未儲存的修改。若桌面環境沒有將它移到前景，請手動切換。從終端開啟的設定視窗會在該終端關閉時一併關閉，有未儲存的修改時會先詢問。

## 設定檔位置

| 平台 | 路徑 |
|---|---|
| Windows | `%APPDATA%\aconsole\aconsole.toml` |
| Linux | `$XDG_CONFIG_HOME/aconsole/aconsole.toml`，預設為 `~/.config/aconsole/aconsole.toml` |

檔案不存在時使用內建預設值，首次在設定視窗儲存時會自動建立。[設定範例](../examples/aconsole.toml)列出所有欄位與預設值，自己的檔案只需寫要改的項目。

儲存檔案後會自動重新載入。若內容有誤，執行中的終端會沿用上一組有效設定。啟動時設定有誤則會顯示提示並使用安全的預設值，原檔保持不變。設定視窗開啟時，請避免同時用其他編輯器存檔。Windows 會在同一目錄保留空的 `.aconsole-settings.lock`，供寫入時短暫鎖定。

## Profile

每個 Profile 定義一組啟動程式、參數、環境變數與工作目錄。可在「設定 → 啟動設定」編輯，或寫入設定檔。

~~~toml
[general]
default_profile = "powershell"

[profiles.powershell]
name = "PowerShell 7"
program = "pwsh.exe"

[profiles.git-bash]
name = "Git Bash"
program = 'C:\Program Files\Git\bin\bash.exe'
args = ["--login", "-i"]
env = { TERM = "xterm-256color" }
working_directory = 'C:\work'

[keys.new_tab_profile]
git-bash = "Ctrl+Shift+G"
~~~

在分頁列的 + 上按右鍵，或從主選單選「依 Profile 新增」，即可用指定的 Profile 開啟分頁。`[keys.new_tab_profile]` 可替 Profile 指定快捷鍵。修改 Profile 只影響新分頁。

沒有指定 `default_profile` 時，依序使用 `[shell]` 與系統預設的 shell。Windows 為 Windows PowerShell，Linux 為 `$SHELL`。

`working_directory` 只在 `tabs.new_tab_directory` 設為 `"profile"`，或無法沿用目前分頁的目錄時使用。

## 命令列選項

| 選項 | 用途 |
|---|---|
| `--config 路徑` | 使用指定的設定檔 |
| `--profile 名稱` | 以指定的 Profile 開啟第一個分頁 |
| `--working-directory 目錄` | 指定第一個分頁的工作目錄 |
| `--title 標題` | 指定第一個分頁的標題 |
| `-e 程式 參數…` | 執行指定程式。必須放在最後，其後的內容原樣傳給程式 |
| `--settings` | 只開啟設定視窗。只能搭配 `--config` |
| `--explain-font 文字` | 列出這段文字的每個字元實際使用的字型後結束。只能搭配 `--config` |
| `--font-license` | 顯示內建字型的授權。須單獨使用 |
| `--version` | 顯示 aconsole 版本。須單獨使用 |

~~~sh
aconsole --config ./aconsole.toml --working-directory . --title Demo
aconsole --profile dev -e git log --oneline
~~~

同時指定 `--profile` 與 `-e` 時，會保留 Profile 的環境變數，改為執行 `-e` 指定的程式。
