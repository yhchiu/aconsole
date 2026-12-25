# 滑鼠與剪貼簿

[English](mouse-and-clipboard.md) | 繁體中文

## 選取文字

| 操作 | 結果 |
|---|---|
| 左鍵拖曳 | 選取文字。越過字元中點時納入該字，中文字以完整兩格計算 |
| 雙擊、三擊 | 選取單字、選取整行（包含自動折行的部分） |
| Shift+左鍵點選或拖曳 | 保留另一端並擴大現有選區 |
| Ctrl+Alt+左鍵拖曳 | 選取矩形範圍 |
| Ctrl+Shift+A | 全選目前分頁，包含回捲紀錄 |
| Esc | 取消選取 |

拖曳剛超出上下邊界時，每次自動捲動一行。指標移得越遠，捲動越快，最多每次五行。移回內容區或放開左鍵即可停止捲動。拖回按下的位置會清空選區。雙擊的分隔字元可在「設定 → 滑鼠 → 單字分隔符號」調整。

持續輸出時，選取起點會跟著按下時的文字移動。若部分選取文字已被回捲紀錄淘汰，反白會消失，放開滑鼠也會保留原有剪貼簿內容。

拖曳選取後，仍可按住 Shift 再點左鍵延伸選區。在終端區直接點左鍵、開始輸入或貼上時，反白會消失，剪貼簿內容不變。即使點擊交由 tmux 處理也一樣。

## 複製

選取後預設自動複製，可將 `clipboard.copy_on_select` 設為 `false` 關閉。視窗寬度造成的自動折行在複製時會接回同一行，只保留真正的換行。

複製格式有純文字、ANSI（保留色彩控制碼）和 HTML。`clipboard.default_copy_format` 決定預設格式，也可用 Ctrl+Shift+1、2、3 單次指定。選單的編輯組另可複製目前畫面，或複製包含回捲紀錄的整個分頁，不必先選取。單次複製上限為 8 MiB。

若習慣使用 Ctrl+C 和 Ctrl+V，可在「設定 → 剪貼簿」將「有選取時 Ctrl+C 複製，Ctrl+V 貼上」設為開啟（`clipboard.ctrl_copy_paste = "on"`）。沒有選取文字時，Ctrl+C 照常送出中斷。設為 `"platform"` 時只在 Windows 啟用。

## 貼上

按 Ctrl+Shift+V、Shift+Insert 或滑鼠中鍵貼上。內容含有換行或超過 64 KiB 時，會先顯示行數、大小與最多 8 行的預覽，確認後才送出。行尾的「…」表示該行還有內容，未顯示的行數會另外列出。

![貼上確認框顯示多行內容的行數、大小與預覽](images/zh-TW/paste.png)

可用 `clipboard.confirm_multiline_paste`、`clipboard.confirm_large_paste` 和 `clipboard.large_paste_threshold` 調整確認條件。含有 ESC 等控制字元或超過 8 MiB 的內容會直接拒絕。

## 滑鼠按鍵

右鍵預設開啟選單，中鍵預設貼上。在「設定 → 滑鼠」可分別改為貼上（`"paste"`）、選單（`"menu"`）或無動作（`"none"`）。按住 Ctrl+Shift 再點右鍵，可暫時對調貼上與選單。

終端文字區的指標預設為箭頭，可在「滑鼠指標形狀」（`mouse.cursor`）改為 I 字形（`"text"`）。

## tmux 與遠端工作階段

按住 **Shift** 捲動可查看本機歷史。滾輪每格移動 `scrolling.wheel_lines` 列（預設三列），快速捲動會保留格數。小幅移動可累積，以像素捲動時每滿一個字元高度移動一列。啟用滑鼠回報時，未按 Shift 就會把每格各回報一次給前景程式。

tmux、vim 等程式啟用滑鼠回報時，滑鼠操作會交給程式。

- **本機選取**　按住 Shift 再拖曳，不受 tmux 的滑鼠模式影響。
- **本機按鍵功能**　按住 Shift 再點中鍵或右鍵。若想省去 Shift，在「設定 → 滑鼠」勾選「保留中鍵給 aconsole」（`mouse.keep_middle_click`）或「保留右鍵給 aconsole」（`mouse.keep_right_click`）。例如將中鍵設為「選單」並保留中鍵，就能在 tmux 內直接按中鍵開啟選單。
- **tmux 選取**　tmux 可透過 OSC 52 將選取內容寫入本機剪貼簿，經由 SSH 也有效。預設只接受目前分頁且視窗有焦點時的寫入。將 `clipboard.osc52_write` 設為 `false` 可停用，將 `clipboard.osc52_background` 設為 `true` 可允許背景寫入。aconsole 不允許程式讀取剪貼簿。

## 連結

按住 Ctrl 移到連結上可查看目的地，Ctrl 加左鍵以系統瀏覽器開啟。支援文字中的網址和 OSC 8 連結，只會開啟 HTTP 與 HTTPS。
