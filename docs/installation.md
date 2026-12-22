# Installation

English | [繁體中文](installation.zh-TW.md)

Download a release from [GitHub Releases](https://github.com/yhchiu/aconsole/releases/latest), then install it or run the portable copy. Both contain the same executable. `VERSION` in the file names stands for the release version. To compile it yourself, see [Building from source](building.md).

| Platform | File | Requirements |
|---|---|---|
| Windows | `aconsole-VERSION-windows-x86_64-setup.exe` (installer) or `aconsole-VERSION-windows-x86_64.zip` (portable) | x86-64, Windows 10 version 1809 or later. Tested on Windows 11 |
| Debian | `aconsole-VERSION-linux-amd64.deb` | x86-64, an X11 or Wayland desktop. Tested on Debian 10 to 13 |
| Fedora, RHEL, and compatible | `aconsole-VERSION-linux-x86_64.rpm` | x86-64, RHEL 8 or later, an X11 or Wayland desktop. Tested on Fedora 45 and AlmaLinux 8 to 10 |
| Other Linux | `aconsole-VERSION-linux-x86_64.tar.gz` (portable) | x86-64, glibc 2.28 or later, an X11 or Wayland desktop |

## Verify the download

Download `SHA256SUMS` from the same release into the same directory. On Linux, run:

~~~sh
sha256sum -c --ignore-missing SHA256SUMS
~~~

On Windows, run this in PowerShell and compare the result with the value in `SHA256SUMS`.

~~~powershell
Get-FileHash .\aconsole-*-windows-x86_64*
~~~

The files are not code-signed. Windows may therefore show a SmartScreen warning before the first start. Once the checksum matches, choose **More info → Run anyway**.

## Windows

Run the installer. It installs to `%LOCALAPPDATA%\Programs\aconsole` for your account only, without administrator rights, and adds aconsole to the Start menu. A desktop shortcut is optional.

For unattended installation, `/S` hides all windows, `/DESKTOP=1` or `/DESKTOP=0` adds or removes the desktop shortcut, and `/D=C:\path` changes the directory. `/D` must come last, without quotes.

For the portable copy, extract the ZIP and run `aconsole.exe`. You can also keep only `aconsole.exe` and place it anywhere, because the icon and default font are embedded.

aconsole starts Windows PowerShell by default. To use PowerShell 7 or Git Bash, see [Configuration and profiles](configuration.md#profiles).

## Debian package

~~~sh
sudo apt install ./aconsole-*-linux-amd64.deb
~~~

apt installs the libraries that aconsole needs, and by default also the software graphics drivers and a font for Chinese, Japanese, and Korean text. aconsole then appears in the application menu.

## RPM package

~~~sh
sudo dnf install ./aconsole-*-linux-x86_64.rpm
~~~

As with the Debian package, dnf also installs the libraries, software graphics drivers, and a font for Chinese, Japanese, and Korean text. The package has no signature. On Fedora, dnf prints a warning about this and continues, but the `rpm` command may refuse the package, so install it with dnf.

## Portable Linux archive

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

Your settings live in [a separate directory](configuration.md#file-locations). Updating or removing aconsole leaves them in place, so delete that directory yourself if you no longer need it. Close all aconsole windows first.

| Installed with | Update | Remove |
|---|---|---|
| Windows installer | Run the new installer. It keeps the directory and your shortcut choice | **Settings → Apps**, or `Uninstall.exe` in the installation directory |
| Debian package | Install the new `.deb` the same way | `sudo apt remove aconsole` |
| RPM package | Install the new `.rpm` the same way | `sudo dnf remove aconsole` |
| Portable copy | Replace the old executable with the new one | Delete the executable and any files you copied for the application menu |
