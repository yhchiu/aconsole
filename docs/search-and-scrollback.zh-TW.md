# 搜尋與回捲紀錄

[English](search-and-scrollback.md) | 繁體中文

## 搜尋

按 **Ctrl+Shift+F** 開啟搜尋框，搜尋目前分頁的畫面與回捲紀錄。搜尋區分大小寫，自動折行的文字視為同一行。

![搜尋框顯示目前位置與總數，畫面標示所有符合的文字](images/zh-TW/search.png)

- 按 Enter 或點 ↓ 前往下一筆，按 Shift+Enter 或點 ↑ 前往上一筆。
- 按 Ctrl+R 或點 **.\*** 切換正規表示式。
- 按 Esc 或點 × 離開。

搜尋框預設在右上角，會避免遮住目前的結果。

## 捲動回看

按 Shift+PageUp、Shift+PageDown 捲動一頁，Ctrl+Shift+Home、Ctrl+Shift+End 捲到最上或最下面，也可使用滾輪或捲軸。前景程式接管滑鼠時，按住 Shift 再滾動滾輪。

輸入時會回到底部。閱讀歷史時若有新輸出，會停在目前位置。可在「設定 → 滑鼠」調整「輸入時捲到底部」、「輸出時捲到底部」、每次滾動的列數與捲軸顯示方式。

## 容量上限

回捲紀錄同時受下列上限限制，任何一項先到就移除最舊的內容。可在「設定 → 資源」調整。

| 設定 | TOML | 預設 |
|---|---|---|
| 單頁回捲列數上限 | `scrollback.max_lines_per_tab` | 10,000 列 |
| 單頁回捲容量 | `scrollback.max_mib_per_tab` | 32 MiB |
| 總回捲容量 | `scrollback.max_mib_total` | 128 MiB |

按 Ctrl+Shift+K 可清除目前分頁的回捲紀錄，保留畫面上的內容。

## 資源診斷

按 **Ctrl+Shift+I** 顯示記憶體用量、工作階段數、字形快取，以及各分頁的回捲與讀寫佇列用量。再按一次關閉。面板每秒更新一次，關閉後不再取樣。

![資源診斷面板列出記憶體用量與各分頁的目前用量和峰值](images/zh-TW/resources.png)
