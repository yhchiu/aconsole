# 安裝

[English](installation.md) | 繁體中文

從 [GitHub Releases](https://github.com/yhchiu/aconsole/releases/latest) 下載發行檔，可選擇安裝版或免安裝版，兩者的執行檔相同。檔名中的 `VERSION` 代表版號。想自行編譯請參閱[從原始碼建置](building.zh-TW.md)。

| 平台 | 檔案 | 需求 |
|---|---|---|
| Windows | `aconsole-VERSION-windows-x86_64-setup.exe`（安裝版）或 `aconsole-VERSION-windows-x86_64.zip`（免安裝版） | x86-64，Windows 10 1809 以上。以 Windows 11 測試 |
| Debian | `aconsole-VERSION-linux-amd64.deb` | x86-64，X11 或 Wayland 桌面。以 Debian 10 至 13 測試 |
| Fedora、RHEL 及相容系統 | `aconsole-VERSION-linux-x86_64.rpm` | x86-64，RHEL 8 以上，X11 或 Wayland 桌面。以 Fedora 45 和 AlmaLinux 8 至 10 測試 |
| 其他 Linux | `aconsole-VERSION-linux-x86_64.tar.gz`（免安裝版） | x86-64，glibc 2.28 以上，X11 或 Wayland 桌面 |

## 核對下載檔案

將同一版本的 `SHA256SUMS` 下載到相同目錄。在 Linux 執行以下指令。

~~~sh
sha256sum -c --ignore-missing SHA256SUMS
~~~

在 Windows PowerShell 執行以下指令，再與 `SHA256SUMS` 中的數值比對。

~~~powershell
Get-FileHash .\aconsole-*-windows-x86_64*
~~~

檔案沒有程式碼簽章，Windows 首次啟動前可能會顯示 SmartScreen 警告。確認校驗碼相符後，選擇「其他資訊 → 仍要執行」。

## Windows

執行安裝程式。程式會安裝到目前帳號的 `%LOCALAPPDATA%\Programs\aconsole`，不需要系統管理員權限，並加入開始功能表。可選擇是否建立桌面捷徑。

自動化安裝可使用下列參數。`/S` 不顯示任何視窗，`/DESKTOP=1` 或 `/DESKTOP=0` 建立或移除桌面捷徑，`/D=C:\path` 變更安裝目錄。`/D` 須放在最後且不加引號。

使用免安裝版時，解壓 ZIP 後執行 `aconsole.exe`。也可以只取出 `aconsole.exe` 放到任意目錄，圖示與預設字型都已內嵌。

aconsole 預設啟動 Windows PowerShell。要改用 PowerShell 7 或 Git Bash，請參閱[設定與 Profile](configuration.zh-TW.md#profile)。

## Debian 套件

~~~sh
sudo apt install ./aconsole-*-linux-amd64.deb
~~~

apt 會安裝所需的函式庫，預設也會安裝軟體繪圖驅動和中日韓字型。安裝後可從應用程式選單開啟 aconsole。

## RPM 套件

~~~sh
sudo dnf install ./aconsole-*-linux-x86_64.rpm
~~~

和 Debian 套件一樣，dnf 會一併安裝所需的函式庫、軟體繪圖驅動和中日韓字型。套件沒有簽章。在 Fedora 上，dnf 會顯示警告並繼續安裝，但 `rpm` 指令可能會拒絕，因此請使用 dnf 安裝。

## Linux 免安裝版

壓縮檔的內容直接位於根目錄，請先建立資料夾再解壓。

~~~sh
mkdir aconsole
tar -xzf aconsole-*-linux-x86_64.tar.gz -C aconsole
./aconsole/aconsole
~~~

也可以只複製 `aconsole` 執行檔到目標機器，保留執行權限即可。

### 執行期套件

執行檔已內建英文字型。顯示中日韓文字需要另外安裝系統字型。若桌面環境缺少圖形或輸入函式庫，可在 Debian 安裝下列套件。使用實體 GPU 時，請安裝對應的驅動。

~~~sh
sudo apt-get install libx11-xcb1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 \
  libwayland-client0 libwayland-egl1 libegl1 libgles2 libgl1-mesa-dri \
  libvulkan1 mesa-vulkan-drivers fonts-dejavu-core fonts-noto-cjk
~~~

原生 Wayland 需要合成器支援穩定版 xdg-shell。Debian 10 的 Weston 5 不支援，請改用 X11。無法啟動或畫面異常時，請參閱[疑難排解](troubleshooting.zh-TW.md)。

### 加入應用程式選單

在解壓後的目錄執行下列指令，並確認桌面工作階段的 `PATH` 包含 `$HOME/.local/bin`。Wayland 桌面通常也依靠 `aconsole.desktop` 找到視窗圖示。

~~~sh
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
install -Dm755 aconsole "$HOME/.local/bin/aconsole"
install -Dm644 assets/icon/aconsole.svg "$data/icons/hicolor/scalable/apps/aconsole.svg"
install -Dm644 assets/icon/aconsole.png "$data/icons/hicolor/512x512/apps/aconsole.png"
install -Dm644 assets/aconsole.desktop "$data/applications/aconsole.desktop"
~~~

## 更新與移除

設定檔存放在[另外的目錄](configuration.zh-TW.md#設定檔位置)，更新或移除時都會保留，不再需要時請自行刪除該目錄。操作前先關閉所有 aconsole 視窗。

| 安裝方式 | 更新 | 移除 |
|---|---|---|
| Windows 安裝程式 | 執行新版安裝程式，會沿用安裝目錄和捷徑選擇 | 「設定 → 應用程式」，或執行安裝目錄中的 `Uninstall.exe` |
| Debian 套件 | 以相同指令安裝新的 `.deb` | `sudo apt remove aconsole` |
| RPM 套件 | 以相同指令安裝新的 `.rpm` | `sudo dnf remove aconsole` |
| 免安裝版 | 以新版執行檔取代舊檔 | 刪除執行檔，以及加入選單時複製的檔案 |
