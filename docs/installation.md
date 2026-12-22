# Installation

English | [繁體中文](installation.zh-TW.md)

Download a release from [GitHub Releases](https://github.com/yhchiu/aconsole/releases/latest), extract it, and run it. There is no installer. To compile it yourself, see [Building from source](building.md).

| Platform | File | Requirements |
|---|---|---|
| Windows | `aconsole-VERSION-windows-x86_64.zip` | x86-64. Tested on Windows 11 |
| Linux | `aconsole-VERSION-linux-x86_64.tar.gz` | x86-64, glibc 2.28 or later, an X11 or Wayland desktop. Tested on Debian 10 to 13 |

## Verify the download

Download `SHA256SUMS` from the same release into the same directory. On Linux, run:

~~~sh
sha256sum -c --ignore-missing SHA256SUMS
~~~

On Windows, run this in PowerShell and compare the result with the value in `SHA256SUMS`.

~~~powershell
Get-FileHash .\aconsole-*-windows-x86_64.zip
~~~

## Windows

Extract the ZIP and run `aconsole.exe`. You can also keep only `aconsole.exe` and place it anywhere, because the icon and default font are embedded. It starts Windows PowerShell by default. To use PowerShell 7 or Git Bash, see [Configuration and profiles](configuration.md#profiles).

## Linux

The archive has no top-level directory, so create one before extracting.

~~~sh
mkdir aconsole
tar -xzf aconsole-*-linux-x86_64.tar.gz -C aconsole
./aconsole/aconsole
~~~

You can also copy just the `aconsole` executable to another machine, as long as it stays executable.

### Runtime packages

The executable includes a font for English text. Chinese, Japanese, and Korean text needs a system font. If your desktop lacks the graphics or input libraries, install these packages on Debian. For a physical GPU, install its driver as well.

~~~sh
sudo apt-get install libx11-xcb1 libxkbcommon-x11-0 libxcursor1 libxi6 libxrandr2 \
  libwayland-client0 libwayland-egl1 libegl1 libgles2 libgl1-mesa-dri \
  libvulkan1 mesa-vulkan-drivers fonts-dejavu-core fonts-noto-cjk
~~~

Native Wayland needs a compositor with stable xdg-shell support. Weston 5 in Debian 10 lacks it, so use X11 there. If aconsole does not start or the display looks wrong, see [Troubleshooting](troubleshooting.md).

### Add it to the application menu

Run these commands in the extracted directory, and make sure your desktop session's `PATH` includes `$HOME/.local/bin`. Wayland desktops usually rely on `aconsole.desktop` to find the window icon too.

~~~sh
data=${XDG_DATA_HOME:-"$HOME/.local/share"}
install -Dm755 aconsole "$HOME/.local/bin/aconsole"
install -Dm644 assets/icon/aconsole.svg "$data/icons/hicolor/scalable/apps/aconsole.svg"
install -Dm644 assets/icon/aconsole.png "$data/icons/hicolor/512x512/apps/aconsole.png"
install -Dm644 assets/aconsole.desktop "$data/applications/aconsole.desktop"
~~~

## Update or remove

To update, close aconsole and replace the old executable with the new one. Your settings live in [a separate directory](configuration.md#file-locations) and stay as they are. To remove aconsole, delete the executable, the settings directory, and any files you copied for the application menu.
