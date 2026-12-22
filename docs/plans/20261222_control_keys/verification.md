# 傳統 Ctrl 輸入驗證

2026-12-22，依[控制碼盤點](map.md)重播修正前後的實體按鍵。修正前的 Linux release 建自 `bcd822e`，緊鄰修正的 `e3ba00e` 僅新增盤點文件。修正版使用相同的 Debian 13、Rust 1.100.1 和 `sh tools/build.sh release`。建置、測試與各項桌面測程循序執行，Cargo 及測試執行緒都限為一個。

## 原始 PTY 位元組

各終端在獨立 Xvfb 使用同一組 1,497 個案例。aconsole 採 X11 CPU 後端、預設字型、英文介面、100% 縮放、80 × 24 字格和穩定游標。以下按兩個參考終端輸出相同的案例計算差異。最後一欄也包含兩個參考終端分歧的案例。

| 測組 | 案例數 | 修正前差異 | 修正後差異 | 與基準版相比有改變 |
| --- | ---: | ---: | ---: | ---: |
| 美式 | 196 | 36 | 0 | 36 |
| 德文 | 343 | 30 | 0 | 30 |
| 法文 | 343 | 44 | 0 | 46 |
| 俄文 | 343 | 128 | 0 | 128 |
| Tab、Enter、Backspace、Esc | 16 | 4 | 0 | 4 |
| 一般數字鍵盤 | 128 | 50 | 0 | 64 |
| 應用程式數字鍵盤 | 128 | 66 | 66 | 14 |
| 合計 | 1,497 | 358 | 66 | 322 |

主鍵盤四種配置共 1,225 組均與 Alacritty 相符。主鍵盤的 Ctrl 搭配問號與 Alt 變體仍有別於 xterm。法文配置的兩組問號原本誤送 Ctrl+M，已恢復問號。數字鍵盤在兩種模式下各有 14 組跟隨數字列改為送控制碼，涵蓋 Num Lock 開啟時 Ctrl、Ctrl+Alt 搭配右側 2 到 8。

保留的 66 組差異集中於應用程式數字鍵盤。50 組是無數字文字時的導覽鍵，16 組是運算鍵和小數點。這些沿用原有 SS3 編碼。一般數字鍵盤模式已補齊導覽鍵，右側除號不會觸發 Ctrl+/。

## 桌面操作

用英文介面、預設字型 14 點、100% 縮放、120 × 40 字格和穩定游標，指定 `keys.zoom_in = "Ctrl+3"`。前景程式進入 raw 模式，將收到的每一個位元組顯示在畫面並寫入獨立檔案。

1. 按 Ctrl+3、Ctrl+0、Ctrl+Shift+2。本機快捷鍵應攔截這三次操作。
2. 按 Ctrl+Shift+F12 進入直通，依序按 Ctrl+Shift+2、Ctrl+3 到 8、Ctrl+Backspace、Ctrl+Alt+[、Ctrl+Shift+減號、Ctrl+Shift+/ 和 Ctrl+/。
3. 再按 Ctrl+Shift+F12 退出，以 Ctrl+Shift+M 開啟選單並按 Esc 取消。最後單按 /。預期共收到 `00 1B 1C 1D 1E 1F 7F 08 1B 1B 1F 3F 1F 2F`。

| 桌面與案例 | 畫面 | 獨立檢查 | 結果 |
| --- | --- | --- | --- |
| Xvfb，X11 CPU | XWD 擷取逐行顯示預期的 14 個位元組，選單已關閉 | 接收檔逐位元組相符，焦點仍在原視窗 | 通過 |
| Xvfb 內的 Sway，Wayland Vulkan CPU | 從外層送實體鍵，grim 擷取顯示相同的 14 個位元組，選單已關閉 | 受測程式無 DISPLAY，接收檔逐位元組相符 | 通過 |
| X11 複製與直通 | 另選取紅色合成文字 `sample`，在直通前後各測 Ctrl+Shift+2 | 各次剪貼簿都含 ANSI 與合成文字。直通時按同一鍵，退出後按 x，PTY 只有 `00 78` | 通過 |

首次桌面腳本使用小寫 f12，xdotool 回報找不到按鍵。改用 F12 後重跑兩個桌面。未在 Windows 原生桌面、實體輸入法或遠端 SSH 測試。未重跑 Codex CLI，Ctrl+/ 依[先前實測](../20261222_ctrl_slash/verification.md)的 PTY 輸入驗證。

## 自動檢查與效能

- `cargo test --locked --bin aconsole legacy_ctrl` 的四項新測試都先在修改前失敗，再於修改後通過。涵蓋所有可列印 ASCII 字元搭配 Ctrl、Shift、Alt 的輸入、配置差異、數字鍵盤、快捷鍵與直通的 Linux PTY 位元組。
- `RUSTUP_TOOLCHAIN=1.94.0 sh tools/build.sh check` 通過格式、Clippy 和 211 項測試。另跑預設略過的 9 項測試，包含 Vim、less、tmux、X11、字型及 legacy_gl，全部通過。字型測試用臨時 fontconfig 載入 Noto CJK。獨立 Xvfb 的 `tools/smoke.py` 英文和繁中均通過。
- Rust 1.100.1 的 Linux release 與 `sh tools/build.sh windows` 交叉建置通過。兩版仍有設定預覽的浮點型別警告，Windows 另有既有的 DX12 `bind_cbv` 警告。
- 在獨立 Xvfb 嘗試比較相同設定下的 Ctrl+2 傳遞時間與本機回顯。兩次基準量測都由專案的獨占檢查回報 `busy`，資料已捨棄。無有效的前後延遲比較。未提供 VM 實驗室，未執行完整雙平台基準、穩定版比較及長期穩定性測試。
