# 安裝

[English](installation.md) | 繁體中文

從 [GitHub Releases](https://github.com/yhchiu/aconsole/releases/latest) 下載發行檔，解壓後即可執行，不需要安裝程式。想自行編譯請參閱[從原始碼建置](building.zh-TW.md)。

| 平台 | 檔案 | 需求 |
|---|---|---|
| Windows | `aconsole-VERSION-windows-x86_64.zip` | x86-64。以 Windows 11 測試 |
| Linux | `aconsole-VERSION-linux-x86_64.tar.gz` | x86-64，glibc 2.28 以上，X11 或 Wayland 桌面。以 Debian 10 至 13 測試 |

## 核對下載檔案

將同一版本的 `SHA256SUMS` 下載到相同目錄。在 Linux 執行以下指令。

~~~sh
sha256sum -c --ignore-missing SHA256SUMS
~~~

在 Windows PowerShell 執行以下指令，再與 `SHA256SUMS` 中的數值比對。

~~~powershell
Get-FileHash .\aconsole-*-windows-x86_64.zip
~~~

## Windows

解壓 ZIP 後執行 `aconsole.exe`。也可以只取出 `aconsole.exe` 放到任意目錄，圖示與預設字型都已內嵌。預設啟動 Windows PowerShell。要改用 PowerShell 7 或 Git Bash，請參閱[設定與 Profile](configuration.zh-TW.md#profile)。

## Linux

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

更新時關閉 aconsole，以新版執行檔取代舊檔。設定檔存放在[另外的目錄](configuration.zh-TW.md#設定檔位置)，不受影響。移除時刪除執行檔、設定目錄，以及加入選單時複製的檔案。
