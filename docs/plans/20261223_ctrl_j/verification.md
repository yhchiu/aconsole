# Windows 的 Ctrl+J 換行

2026-12-23。修正前為 `b97f555`，也是穩定版 `v1.0.0`。修正版與本紀錄一起提交。依 [KEY-01](../20261215_aconsole/acceptance.md#key-01find-01快捷鍵與搜尋)檢查草稿、按鍵及取消操作。測試範圍為本機 Linux、Windows 按鍵解析重播和交叉建置。

## 按鍵重播

前景接收器先送 `CSI ? 9001 h`，再以 raw 模式記錄 Ctrl+J。用修正前的 Linux release 重現原有共用編碼。修正後另在暫存目錄建置 Linux 測試副本，僅移除按鍵分派處的 Windows 平台判斷，讓接收器能測試模式切換。正式 Linux 版保留平台判斷。

將實際位元組交給 [ConPTY 輸入解析器](https://github.com/microsoft/terminal/blob/main/src/terminal/parser/InputStateMachineEngine.cpp)的控制字元及 Win32 按鍵解碼函式，接著交給 [Codex 所用的 crossterm 解析函式](https://github.com/openai-oss-forks/crossterm/blob/dba8a0c326f197ff20ad2653cbecd736eb8374d0/src/event/sys/windows/parse.rs)。只移植這些函式，系統呼叫和事件結構用測試替身。LF 的鍵盤對照採用 [Microsoft Terminal #6912](https://github.com/microsoft/terminal/issues/6912) 記錄的 Ctrl+Enter。這項測試未執行 Windows 系統 API。

| 案例 | 預期與實測 | 判定 |
| --- | --- | --- |
| 基準版按 Ctrl+J | 應辨識為 Ctrl+J。兩次皆只有 `0A`，還原的虛擬鍵為 `0D`，crossterm 判為 Ctrl+Enter。 | 重現按鍵誤判 |
| 測試副本按 Ctrl+J | 兩次皆各收到一組 J 按下與放開，虛擬鍵為 `4A`，字元為 `0A`，修飾鍵為 Ctrl。crossterm 辨識為 Ctrl+J。 | 解析通過 |
| 測試副本依序使用預設、啟用、解除、再啟用、完整重設 | 各按 Ctrl+J、Esc、x。啟用時為 J、Esc 各一組 Win32 事件及單一 x。其餘三次皆為 `0A 1B 78`。 | 位元組通過 |

[ConPTY 狀態機](https://github.com/microsoft/terminal/blob/main/src/terminal/parser/stateMachine.cpp)收過 Win32 按鍵後會暫存未完成的序列。新增的 Windows 原生測試透過實際工作階段執行 Windows PowerShell，連讀兩次 Ctrl+J 和一次 Esc，等 Esc 讀取成功才按 Enter。可用 `cargo test --locked --bin aconsole conpty_ctrl_j` 重跑。

## 桌面與獨立檢查

Debian 13，Rust 1.100.1，前後兩版均以 `sh tools/build.sh release` 建置。在獨立 Xvfb 使用 X11 CPU 後端、英文介面、美式配置、預設字型 14 點、100% 縮放、120 × 40 字格及穩定游標。Codex CLI 0.180.0 使用獨立設定、離線提供者與 `--no-alt-screen`。等輸入提示出現後用 xdotool 送鍵，核對視窗焦點、XWD 擷取與複製分頁文字。

| 平台與操作 | 預期 | 畫面與獨立檢查 | 判定 |
| --- | --- | --- | --- |
| Linux 兩版，輸入 ab、Ctrl+J、cd | 同一份草稿保留兩行 | 畫面游標停在 cd 後，複製結果含 ab 和 cd 兩行。沒有送出訊息。 | 通過 |
| Linux 兩版，再按兩次 Ctrl+J、輸入 e、開主選單、Esc 取消、輸入 f | 保留中間空白行，取消後輸入一次 | 畫面及複製結果依序是 ab、cd、空白行、ef。 | 通過 |
| Linux 兩版，raw 接收器記錄 a、兩次 Ctrl+J、b、Enter、開選單、Esc 取消、Esc、x | 每次按鍵只送一次，取消選單的 Esc 不送到 PTY | 兩次皆為 `61 0A 0A 62 0D 1B 78`。 | 位元組通過 |
| Windows 原生 Codex CLI、Claude Code、PowerShell | 草稿換行，Esc 即時生效，Enter 獨立 | 本機沒有 Windows 桌面或 VM，未執行原生測試及桌面驗收。 | 未測 |

## 自動檢查與限制

- 修正前兩項新增編碼測試分別只收到 LF 和 Esc。修正後通過，另涵蓋配置字元、本機改綁、直通、分段序列、取消、分頁隔離與重設。
- Rust 1.94.0 的 `sh tools/build.sh check` 通過格式、Clippy 和 298 項測試。另跑 `cargo test --locked --test tui -- --ignored`，Vim、less、tmux 全部通過。`xvfb-run -a python3 tools/smoke.py` 英文、繁中與桌面操作通過。沙箱內的本機通訊端測試曾停住，改在允許本機通訊的環境重跑。另有一次檢查與桌面測試中斷，分開重跑均通過。
- Windows GNU x86-64 的全目標 Clippy、`sh tools/build.sh windows` 及 `cargo test --locked --target x86_64-pc-windows-gnu --release --bin aconsole --no-run` 均通過。沿用的 wgpu-hal 仍有 DX12 `bind_cbv` 警告。
- Linux 本機回顯比較依序嘗試兩次基準與一次修正版，三次都被專案的獨占負載檢查判為 `busy`，全部捨棄。無有效延遲比較。未執行 Windows 效能、雙平台完整基準及長期穩定性測試。
