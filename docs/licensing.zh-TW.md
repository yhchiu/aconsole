# 授權

[English](licensing.md) | 繁體中文

aconsole 採用 [GNU 通用公共授權條款第 3 版](../LICENSE)（僅限第 3 版，`GPL-3.0-only`），不提供任何擔保。第三方程式庫和字型保留各自的授權。

## 離線查看授權

「設定 → 關於」顯示 aconsole 版本和授權摘要。選擇「檢視授權條款」可閱讀 GPL 全文。「第三方元件與字型授權」為每個套件版本和內嵌字型各設一個唯讀分頁，依名稱的字母順序排列。執行 `aconsole --font-license` 可輸出內建字型的授權。

分頁列出上游宣告的授權。若可擇一使用，隨附的全文可能只涵蓋採用的授權。

## 第三方元件

- **內建字型**　JetBrains Mono NL 採用 [SIL Open Font License 1.1](../assets/jetbrains-mono/OFL.txt)，版本與摘要見[字型說明](../assets/jetbrains-mono/README.md)。
- **修改過的 `wgpu-hal`**　依 MIT 使用。修正 OpenGL ES 紋理配置的高度，並明確標示 EGL 鎖定期間的生命週期。詳見[來源紀錄](../vendor/README.md)。
- **修改過的 `sctk-adwaita`**　依 MIT 使用。Wayland 視窗裝飾緩衝區留在合成器仍在讀取的記憶體池。詳見[來源紀錄](../vendor/README.md)。
- **`self_cell`**　依 Apache-2.0 使用。

建置時會離線讀取 Cargo 針對目標平台解析的套件（含建置相依套件），將授權聲明編入執行檔。更新套件或字型時，請核對上游版權聲明、授權全文，以及 `build_licenses.rs` 中的備用授權來源與字型清單。

## 散布執行檔

免安裝壓縮檔、Windows 安裝程式和 RPM 均附有 `LICENSE`。Debian 套件的 `copyright` 檔會指向 Debian 系統內建的 GPL 全文。散布執行檔時，請依 GPL 第 6 節提供該版本的完整對應原始碼，包含本專案的建置腳本及 `vendor/` 的原始碼。
