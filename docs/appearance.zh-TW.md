# 外觀

[English](appearance.md) | 繁體中文

## 配色方案

在「設定 → 外觀 → 配色方案」分別選擇介面與終端機的配色。介面預設為「Aconsole · 淺色」，終端機預設為「Aconsole · 深色」。「搭配預覽」會立即顯示效果，包含尚未儲存的自訂顏色。

![外觀設定頁有介面與終端機的配色選單及即時預覽](images/zh-TW/settings-appearance.png)

| 淺色方案 | 深色方案 |
|---|---|
| Aconsole（`aconsole-light`） | Aconsole（`aconsole-dark`） |
| 紙張（`paper`） | 石墨（`graphite`） |
| 高對比（`high-contrast-light`） | 高對比（`high-contrast-dark`） |

介面可選「跟隨系統」（`"system"`），依桌面的深淺色偏好使用 Aconsole 淺色或深色，執行中也會跟著切換。在 Linux 上，桌面須透過 `xdg-desktop-portal` 提供這項設定，例如 GNOME 或 KDE Plasma。沒有提供時維持淺色。

終端機另可選「跟隨介面」（`"follow-ui"`），與介面使用同一個方案。下圖為介面選擇「紙張」、終端機跟隨介面的效果。

![紙張配色套用到分頁列與終端機](images/zh-TW/paper.png)

~~~toml
[ui]
theme = "paper"

[terminal]
theme = "follow-ui"
~~~

## 終端機顏色

在「外觀 → 終端機」可覆寫文字、背景、選取範圍和 16 個 ANSI 顏色。設定檔的 `[colors]` 只需寫要改的項目，每個顏色由三個 0 到 255 的整數組成。以下設定使用純黑底白字和深藍色選取範圍。

~~~toml
[colors]
foreground = [255, 255, 255]
background = [0, 0, 0]
selection = [0, 72, 160]
~~~

「重設」會恢復目前配色方案的顏色。切換方案時會保留已自訂的顏色。

## 介面顏色

在「外觀 → 介面」可調整分頁列、選單、對話框、設定視窗及[視窗內框](tabs-and-windows.zh-TW.md#視窗)的顏色，對應設定檔的 `[ui.colors]`。介面背景的亮度決定深淺色模式，未指定的邊框與次要文字等顏色會自動搭配。「改回自動」會恢復由配色方案計算的顏色。介面顏色不影響終端機內容。

## 字型

預設使用內建的 **JetBrains Mono NL** Regular 和 Bold，不必另外安裝。在「設定 → 字型與游標」或 `[font]` 可改用其他等寬字型，並指定缺字時依序嘗試的遞補字型。

在設定中可直接輸入字型名稱，也可按箭頭或向下鍵展開清單搜尋。按 Enter 選用，按 Esc 返回而不變更。未安裝的字型名稱會保留。每個遞補字型都有相同的清單，並可用上下箭頭調整順序。新安裝的字型在重新開啟設定後列出，重新啟動 aconsole 後才能使用。

~~~toml
[font]
family = "DejaVu Sans Mono"
fallback = ["Noto Sans CJK TC", "Noto Sans TC"]
size = 12.0
letter_spacing = 0
line_height = 1.0
ligatures = false
cjk_locale = "auto"
~~~

- 移除 `font.family` 即可恢復內建字型。只設定 `fallback` 時，英文仍使用內建字型。
- 格寬和行高取自一般字重的字型。100% 縮放時，內建字型 12 點為 10 × 22 px，14 點為 11 × 26 px。每個全形字佔兩格。
- `letter_spacing` 可為每格增減 -4 到 8 個邏輯像素，只接受整數。可先試 `1` 放寬或 `-1` 縮緊，過窄可能裁掉筆畫。`line_height` 是字型行高的倍率。套用後，已開啟的分頁會一併調整欄列。
- 同一個漢字在中日韓字型裡的寫法可能不同。「CJK 字形偏好」（設定檔的 `cjk_locale`）決定共用漢字和全形標點採用哪個地區的字形，可選 `"zh-TW"`、`"zh-CN"`、`"ja-JP"` 或 `"ko-KR"`。預設的 `"auto"` 依系統語系決定，語系不屬於這幾種時交由系統遞補。介面語言不影響字形。

  | `cjk_locale` | 在 `family` 與 `fallback` 之後依序嘗試的字型 |
  |---|---|
  | `zh-TW` | Microsoft JhengHei、Noto Sans CJK TC、Noto Sans TC |
  | `zh-CN` | Microsoft YaHei、Noto Sans CJK SC、Noto Sans SC |
  | `ja-JP` | Yu Gothic、Noto Sans CJK JP、Noto Sans JP |
  | `ko-KR` | Malgun Gothic、Noto Sans CJK KR、Noto Sans KR |

  注音、假名與諺文一律先嘗試臺灣、日本與韓國的字型。Debian 可安裝 `fonts-noto-cjk`。在英文系統上使用繁體中文介面時，請設定 `"zh-TW"` 以保留繁中字形。
- 只想替特定字元（例如圖示）指定字型時，可在設定檔加入對照表。可寫單一碼位或範圍，優先於其他所有字型：

  ~~~toml
  [font.codepoint_map]
  "U+E000-U+F8FF" = "Symbols Nerd Font Mono"
  "U+2192" = "DejaVu Sans Mono"
  ~~~

  帶有組合記號的字元以第一個碼位為準。指定的字型未安裝或缺字時，依一般順序選用。格寬與行高不變，較寬的字形會裁切到所佔的欄位。範圍重疊、前後顛倒或包含代理碼時視為設定錯誤。設定視窗不顯示這些規則，但儲存時會保留。
- 「Emoji 字型」（設定檔的 `emoji_family`）優先用於以 Emoji 呈現的文字，包括預設為 Emoji 的字元（例如 😀）及要求 Emoji 呈現的序列（例如 ❤️）。以文字呈現的 ❤ 和 © 仍依一般順序選用，指定的字型缺字時也是如此。aconsole 以單色繪字，彩色字型只會留下剪影，請選用輪廓字型，例如 Noto Emoji，或 Windows 的 Segoe UI Symbol。

  組合 Emoji 的各部分、膚色與旗幟字母在格線中分開存放，因此各佔欄位，不會合併。❤️ 這類 Emoji 只佔一格，較寬的字形可能延伸到下一格。
- 內建的 NL 版不含程式碼連字。要使用連字，請選用支援的字型並開啟 `font.ligatures`。目前只支援部分符號組合。

想知道某個字用了哪個字型，可用 `aconsole --explain-font` 加上文字查詢。查詢使用目前的設定，選字規則與終端的一般字重相同，每個字元列出一行，不會開啟視窗：

~~~console
$ aconsole --explain-font "A繁か"
A   U+0041  JetBrains Mono NL
繁  U+7E41  Noto Sans CJK TC
か  U+304B  Noto Sans CJK JP
~~~

「缺字」表示已安裝的字型都沒有這個字元。同一行列出多個字型，表示這個字元由幾個部分組成，例如部分組合 Emoji。

執行 `aconsole --font-license` 可查看內建字型的授權。

## 游標

`cursor.shape` 可選方塊（`"block"`）、直線（`"bar"`）或底線（`"underline"`）。`cursor.blink` 控制閃爍，預設關閉。
