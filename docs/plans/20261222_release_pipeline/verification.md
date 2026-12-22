# 發布流程驗證紀錄

2026-12-22 · 使用方式見[發布版本](../../releasing.zh-TW.md) · 測試方式見[安裝套件](../../testing.zh-TW.md#安裝套件)

## 範圍與決定

- 產物為 Windows x64 的安裝程式與 ZIP，以及 Linux x86-64 的 DEB、RPM 與 tar.gz，另附 `SHA256SUMS`。RPM 的對象是 Fedora 和 RHEL 8 以上的相容系統，以 soname 宣告執行期載入的函式庫。
- 每個平台只建置一次，安裝版與免安裝版使用同一個執行檔。
- 只接受 `X.Y.Z` 穩定版號，以及完全相符的 `vX.Y.Z` tag。
- 檔案沒有程式碼簽章，RPM 也沒有 GPG 簽章。Fedora 45 的 `dnf` 會顯示警告並完成安裝，直接執行 `rpm -U` 則會拒絕，因此文件只建議使用 `dnf`。AlmaLinux 8 至 10 的 `dnf` 沒有顯示警告。
- CI 與發布固定使用 Rust 1.94.0。修改前以 Rust 1.100.1 執行 `sh tools/build.sh check`，Clippy 在 `src/settings/preview.rs` 和 `src/draw.rs` 共回報 3 個錯誤。原有 workflow 使用 runner 內建的 stable，會停在這一步。

## 環境

Debian 13 主機，版本 0.1.0。Linux 執行檔以 Rust 1.94.0、cargo-zigbuild 0.20.1 和 Zig 0.14.1 建置。Windows 執行檔以 MinGW-w64 交叉建置，安裝程式以 NSIS 3.11 製作。桌面測試使用合成資料、容器內的 Xvfb 和 Weston，繪圖為軟體算繪。

## 結果

| 案例 | 方式 | 結果 |
|---|---|---|
| 格式、Clippy、Rust 測試 | Rust 1.94.0 執行 `sh tools/build.sh check` | 通過 |
| Windows 目標的 Clippy 與 release 建置 | Rust 1.94.0 交叉檢查與建置 | 通過 |
| 版號與 tag 比對、舊檔清除、版號不符的執行檔 | `tools/test-build.sh`，本機、Ubuntu 24.04（NSIS 3.09）與 Debian 13 容器的乾淨 clone | 通過 |
| 改版演練 | 在暫存副本改為 0.2.0，lockfile 只更新一行，所有檔名隨之變更 | 通過 |
| 錯誤 tag、缺檔、空檔、多餘檔案、遭竄改的檔案、既有 Release | `tools/test-workflow.py`，以模擬的 `gh` 執行。另逐一改壞 7 處設定，都能被測試攔截 | 通過 |
| workflow 語法 | actionlint | 通過 |
| ABI | 真實執行檔最高需要 GLIBC_2.28，`tools/test-linux-abi.sh` | 通過 |
| DEB 相依、安裝、升級、X11、Wayland、移除 | `tools/compat/deb.sh`，Debian 10、11、12、13 容器 | 通過。Debian 10 的 Weston 5 依預期改用 X11 |
| RPM 相依、安裝、升級、桌面、移除 | `tools/compat/rpm.sh`。Fedora 45 和 AlmaLinux 9 測 X11 與 Wayland，AlmaLinux 8 只測 X11，AlmaLinux 10 只測 Wayland | 通過 |
| RPM 建置環境差異 | 用同一個執行檔分別以 rpm 4.20（Debian 13）和 4.18（Ubuntu 24.04）封裝，相依與檔案清單相同，只有檔案時間不同 | 通過 |
| Linux 免安裝版 | `tools/compat/debian.sh`，Debian 10、11、12、13 容器。本機沒有 Weston，Debian 10 的原生 Wayland 用戶端改連 Debian 13 容器內的 Weston | 通過 |
| Windows 安裝程式 | Wine 10 容器。安裝、舊版覆蓋、捷徑選擇、自訂目錄、移除、保留設定與非本程式檔案。以替身程式佔用檔案時，安裝與移除都以代碼 4 結束且未改動檔案 | 通過，僅代表相容層 |
| 安裝程式畫面 | Wine 內擷取英文元件頁與完成頁，圖示、版號與選項正確 | 通過，繁中畫面未檢查 |
| `tools/test-windows-package.ps1` | PowerShell 7 容器。語法解析、以替身型別編譯內嵌的 C#，並以真實及遭竄改的檔案執行檔案選取與校驗段落 | 僅部分檢查 |

升級測試的舊版是將同一套件改標為 0.0.1 並換掉執行檔，因為目前沒有已發布的舊版安裝檔。

AlmaLinux 10 的 Wayland 啟動曾在四組容器平行執行時超過 30 秒期限。之後在相同映像重跑 32 次都正常。清除軟體繪圖函式庫的檔案快取並讓磁碟忙碌時，同一步驟需要 13 至 23 秒，因此判斷是主機磁碟負載造成，並將期限改為與 X11 相同的 60 秒。

## 未執行

- **原生 Windows 的安裝與 GUI 測試**　本機沒有 Windows。aconsole 在 Wine 內無法開啟視窗，因此畫面、輸入與正常關閉要等 GitHub 的 Windows runner 驗證。
- **GitHub Actions 實際執行**　儲存庫尚未設定遠端，沒有推送、建立 tag 或發布。
- **`tools/compat/kernel.sh`**　QEMU 客體需要 1.5 GiB 記憶體，本機可用量不足。只以模擬的 `docker` 確認它能從壓縮檔取出執行檔。
