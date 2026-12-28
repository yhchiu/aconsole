# <img src="assets/icon/aconsole.png" width="40" height="40" alt=""> aconsole

[English](README.md) | 繁體中文

aconsole 是一款支援 Windows 與 Linux 的輕量終端機，設計目標是在長時間使用多個分頁時，仍能維持低 CPU 與低記憶體用量。

![aconsole 開啟四個分頁，顯示 Git 歷史、中英文混排與終端機色彩](docs/images/zh-TW/terminal.png)

## 特色

- **閒置時輕量**　等待事件而不輪詢，並合併重繪請求，只繪製看得到的變化。
- **多分頁低負擔**　同一視窗的分頁共用字型與繪圖資源。回捲歷史、字形快取與輸入輸出佇列都有容量上限。
- **複製不多換行**　因視窗寬度折成多列的文字，複製時會接回同一行。可複製為純文字、ANSI 或 HTML。
- **適合搭配 tmux 與 SSH**　按住 Shift 可選取本機文字，也可讓遠端 tmux 將選取內容寫入本機剪貼簿。
- **圖形設定與 TOML**　快捷鍵、配色、字型與 Profile 可在設定視窗或文字檔修改，立即生效。
- **配色方案**　內建六種淺色與深色方案，介面與終端機可分別選擇。
- **繁體中文與英文**　介面依系統語言顯示，全形字依格線對齊。

| 主選單 | 設定 |
|---|---|
| ![主選單列出操作及快捷鍵](docs/images/zh-TW/menu.png) | ![配色方案設定與即時預覽](docs/images/zh-TW/settings-appearance.png) |

## 安裝

從 [GitHub Releases](https://github.com/yhchiu/aconsole/releases/latest) 下載最新版本。

- **Windows（x64）**　執行 `aconsole-VERSION-windows-x86_64-setup.exe`。只安裝到目前的使用者帳號，不需要系統管理員權限。若要免安裝版，解壓 `aconsole-VERSION-windows-x86_64.zip`，執行 `aconsole.exe`。
- **Debian 10 以上（x86-64）**　在下載目錄安裝套件。

  ~~~sh
  sudo apt install ./aconsole-*-linux-amd64.deb
  ~~~

- **Fedora、RHEL 8 以上及相容系統（x86-64）**

  ~~~sh
  sudo dnf install ./aconsole-*-linux-x86_64.rpm
  ~~~

- **其他 Linux（x86-64，glibc 2.28 以上）**　解壓 `aconsole-VERSION-linux-x86_64.tar.gz`，執行 `aconsole`。

  ~~~sh
  mkdir aconsole
  tar -xzf aconsole-*-linux-x86_64.tar.gz -C aconsole
  ./aconsole/aconsole
  ~~~

檔案沒有程式碼簽章，Windows 可能會顯示 SmartScreen 警告。校驗碼、執行期套件、更新與移除方法見[安裝說明](docs/installation.zh-TW.md)。想自行編譯請參閱[從原始碼建置](docs/building.zh-TW.md)。

## 使用方法

aconsole 啟動時會開啟預設 shell，Windows 為 Windows PowerShell，Linux 為 `$SHELL`。點 **☰** 或按 Ctrl+Shift+M 可查看所有操作。

| 操作 | 預設按鍵 |
|---|---|
| 新增、關閉分頁 | Ctrl+Shift+T、Ctrl+Shift+W |
| 切換分頁 | Ctrl+Tab，或 Alt+1 至 Alt+9 |
| 複製、貼上 | Ctrl+Shift+C、Ctrl+Shift+V |
| 搜尋 | Ctrl+Shift+F |
| 縮放 | Ctrl+=、Ctrl+-、Ctrl+0 |
| 偏好設定 | Ctrl+Shift+,（逗號） |

選取文字後會自動複製。右鍵開啟選單，中鍵貼上。也可以直接啟動指定程式。

~~~sh
aconsole --working-directory ~/project -e git log
~~~

## 文件

**使用 aconsole**

- [安裝](docs/installation.zh-TW.md)
- [分頁與視窗](docs/tabs-and-windows.zh-TW.md)
- [快捷鍵](docs/shortcuts.zh-TW.md)
- [滑鼠與剪貼簿](docs/mouse-and-clipboard.zh-TW.md)
- [搜尋與回捲紀錄](docs/search-and-scrollback.zh-TW.md)
- [外觀](docs/appearance.zh-TW.md)
- [設定與 Profile](docs/configuration.zh-TW.md)
- [疑難排解](docs/troubleshooting.zh-TW.md)

**開發**

- [從原始碼建置](docs/building.zh-TW.md)
- [測試與畫面驗證](docs/testing.zh-TW.md)
- [發布版本](docs/releasing.zh-TW.md)

## 授權

Copyright (C) Yu-Hsiung Chiu

aconsole 採用 [GNU 通用公共授權條款第 3 版](LICENSE)（僅限此版本，GPL-3.0-only）。詳見[授權說明](docs/licensing.zh-TW.md)。
