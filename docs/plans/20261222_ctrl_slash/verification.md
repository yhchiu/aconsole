# Ctrl+/ 切換 Codex 側對話

2026-12-22，以 `7725f89` 和本次修正版執行 `sh tools/build.sh release`。兩版使用 Debian 13、Rust 1.100.1、英文介面、預設字型 14 點、100% 縮放、120 × 40 字格、穩定游標和美式鍵盤配置。

## 桌面與輸入

在隔離的 Xvfb 上以 X11 CPU 後端執行 Codex CLI 0.179.0。使用獨立設定、離線測試提供者及 `--no-alt-screen`。輸入合成訊息開始主對話，以 `/side` 進入側對話。以 xdotool 送鍵，擷取畫面並用「複製分頁含歷史文字」核對狀態。另以 raw 模式的 PTY 接收器獨立記錄按鍵。

| 案例 | 畫面與操作結果 | 判定 |
| --- | --- | --- |
| X11 基準版在側對話按 Ctrl+/ | 預期回到主對話。畫面仍為 `Side 1/1`，輸入框出現 `/` 及指令清單。PTY 收到 `2F`。 | 重現 |
| X11 修正版連按兩次 Ctrl+/ | 依序看到 `Main [default]` 和 `Side 1/1`，兩邊都維持空白提示。單按 `/` 仍顯示指令，取消並清空後再按 Ctrl+/ 可回主對話。 | 通過 |
| X11 修正版原始輸入 | 連按兩次 Ctrl+/，放開 Ctrl 再輸入 `/`、`?`，按 Ctrl+Shift+M 開選單、Esc 取消後再按 `/`。接收器只收到預期的 `1F 1F 2F 3F 2F`。 | 通過 |
| Wayland 修正版原始輸入 | 在 Xvfb 內的 Sway 以 Vulkan CPU 後端重做上一列。從外層送鍵，畫面逐鍵顯示和接收檔都為 `1F 1F 2F 3F 2F`，取消後沒有選單殘影。 | 通過 |

Wayland 初次使用 wtype 注入時連單按斜線也送出 `1B`，無法驗證實體鍵碼。改用巢狀桌面並以 xdotool 送鍵。未在 Wayland 重跑 Codex，未提供 Windows 原生測試桌面或 VM 實驗室。

## 自動檢查

- `cargo test --locked --bin aconsole ctrl_slash` 新增兩項測試。修改前編碼器回傳 `/`，Linux PTY 收到 `2F 2F 2F`。修改後兩項通過，接收端為 `1F 1F 2F`。
- Rust 1.100.1 的 `sh tools/build.sh check` 在未修改的設定預覽和繪圖程式碼遇到 2 項浮點型別推斷、5 項像素分塊的 Clippy 錯誤。改用 README 指定的 Rust 1.94.0，在允許本機通訊端的環境執行 `RUSTUP_TOOLCHAIN=1.94.0 sh tools/build.sh check`，格式、Clippy 和 207 項測試通過。沙箱內有 7 項設定視窗測試受通訊權限限制。
- 另跑預設略過的 9 項測試。Vim、less、tmux、Xvfb 桌面及 legacy_gl 全部通過。字型測試初次缺少 Noto CJK，使用臨時 fontconfig 載入測程指定的字型後通過。英文、繁中 `tools/smoke.py` 通過。
- `sh tools/build.sh release` 和 `sh tools/build.sh windows` 通過。Linux 和 Windows 交叉建置均有上述設定預覽的型別警告。

## 效能

在 Xvfb 嘗試比較 `7725f89` 和修正版的 Ctrl+/ 傳遞與本機回顯。兩次量測都在基準版遇到獨占負載檢查回報 `busy`，已捨棄，無有效的延遲比較。未執行完整雙平台基準、穩定版比較或長期穩定性測試。
