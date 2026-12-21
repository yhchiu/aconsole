# screen 與 tmux 數字鍵盤切換視窗驗證

基準為 `c6144d9`，修正版沿用按鍵事件中的文字判斷是否輸入數字。兩版均使用 Linux release 和 `TERM=xterm-256color`。

## 功能

- 在獨立 Xvfb 啟動 GNU screen 4.09.01 及 tmux 3.5a，各建立 0 至 9 號視窗。兩者都啟用應用程式數字鍵盤模式。基準版開啟 Num Lock 後，按 `Ctrl+A` 或 `Ctrl+B` 再按右側 1，送出的是 `ESC O q`，兩者都停在視窗 0。改按上排 1 則切換成功。
- 修正後，兩個程式都能用上排及右側的 1 至 9、0 依序切換。每次都核對視窗內的識別文字。另在 X11 及巢狀 Weston 的 Wayland 視窗核對 PTY 輸入。Num Lock 開啟時收到 `0123456789`，關閉時仍收到 `ESC O p` 至 `ESC O y`，數字鍵盤 Enter 仍送出 `ESC O M`。
- 新增的按鍵編碼與 Linux PTY 測試在修正前均失敗，修正後通過。涵蓋十個數字、Ctrl 和 Alt、前綴鍵及退出應用程式數字鍵盤模式。
- `sh tools/build.sh check` 通過格式、Clippy 和 197 項測試，預設略過 8 項。另跑其中的 Vim、less、tmux 三項均通過。Linux release 和 Windows 交叉建置成功，Windows 沿用既有的 wgpu-hal DX12 `bind_cbv` 警告。

## Linux 本機短測

在獨立 Xvfb 使用 X11 CPU 後端、120 × 40 字格、14 點字、100% 縮放和穩定游標，通過專案的獨占負載檢查。依基準、修正、修正、基準順序執行。每項暖機 10 次後取 120 筆。

| P95，毫秒 | 基準兩輪 | 修正兩輪 |
| --- | --- | --- |
| 數字鍵盤按鍵送出至讀回 PTY 接收端回報 | 0.437、0.518 | 0.515、0.451 |
| 本機回顯 | 4.574、5.336 | 4.948、3.951 |

兩項均啟用應用程式數字鍵盤模式。第一項以 XTest 依序送出右側 0 至 9，逐鍵核對接收端經管線回傳的位元組。第二項使用專案的 `ACONSOLE_BENCH=verified` 核對回顯及畫面提交。兩項 P95 均落在基準兩輪範圍內。

未指定 VM 實驗室。未測 Windows 原生桌面、遠端 SSH、完整雙平台基準、穩定版比較或長期穩定性。

## 2026-12-22　less 搜尋與數字鍵盤 Enter

基準為上一節的修正版 `67a9b7e`。本次將數字鍵盤 Enter 改為與主鍵盤 Enter 一致。在應用程式數字鍵盤模式中，單按 Enter 也會送出一個 `CR`。上一節的 `ESC O M` 是修改前的行為。

- 在獨立 Xvfb 的 Linux release 版執行 less 668，搜尋第 125 行的 `needle`。基準版在 `TERM=screen` 和 `TERM=tmux-256color` 下按右側 Enter 會讓搜尋列變成 `/needleESCOM`，畫面仍在第一行。兩個終端描述都啟用應用程式數字鍵盤模式，且都缺少 `kent`。使用有定義 `kent` 的 `xterm-256color` 時，基準版已能送出搜尋。
- 修正後，三種終端設定下主鍵盤 Enter、Num Lock 開啟及關閉時的右側 Enter 全部跳到第 125 行。另在實際的 GNU screen 和 tmux 工作階段各用右側 Enter 搜尋成功。巢狀 Weston 的 Wayland 視窗也確認右側 Enter 送出單一 `CR`，數字鍵行為不變。
- 按鍵編碼、PTY 位元組和 less 搜尋三項回歸測試均先重現問題。修正後 `sh tools/build.sh check` 通過格式、Clippy 和 198 項測試，預設略過 9 項。另跑其中的 `numpad_enter_submits_a_less_search` 及 Vim、less、tmux 三項 TUI 測試，全部通過。Linux release 及 Windows 交叉建置通過，Windows 仍有既存的 DX12 警告。

沿用上一節的環境、獨占負載檢查、順序及取樣數，改用右側 Enter 測試按鍵傳遞。

| P95，毫秒 | 基準兩輪 | 修正兩輪 |
| --- | --- | --- |
| 右側 Enter 送出至讀回 PTY 接收端回報 | 0.438、0.480 | 0.424、0.435 |
| 本機回顯 | 4.047、4.706 | 4.469、4.712 |

本機回顯第二輪比基準最高值多 0.006 毫秒，遠小於基準兩輪差距，未見可重現的退化。未測 Windows 原生桌面、遠端 SSH、完整雙平台基準、穩定版比較或長期穩定性。
