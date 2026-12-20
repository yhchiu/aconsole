# Debian 顯示問題驗證紀錄

基準為 `10a6186`。分開驗證終端寬字游標，以及舊版 OpenGL 下的終端畫面與設定文字。測試只使用合成內容。

## 2026-12-21　寬字游標

在 Debian 13 以 RGBA、BGRA 畫布比對 `A中B` 與用 ANSI 反白「中」的參考列。修正前在游標位於「中」第一欄時，第一列像素即不符。修正後游標位於任一欄的結果都與參考列相同，終端記錄的欄位不變。另檢查移回半形字、行尾寬字的方塊和底線寬度，以及直線游標位置。

`sh tools/build.sh check` 通過格式、Clippy 與 156 項測試，預設略過 7 項。另跑字型測試 5 項（含繁中遞補）與 Vim、less、tmux 三項 PTY 測試均通過。沙箱內六項設定測試及 tmux 受本機通訊端權限限制，改在沙箱外重跑通過。

`sh tools/build.sh release` 及 `sh tools/build.sh windows` 皆通過。Windows 交叉建置第一次遭中斷，重新執行後完成。

## 驗證範圍

遠端測試機由其他工作使用，本次未連線。Linux 和 Windows 完整 benchmark、Windows 原生桌面及原 VirtualBox 工作階段尚未驗證。
