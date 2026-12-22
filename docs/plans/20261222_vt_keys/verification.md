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
