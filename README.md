# <img src="assets/icon/aconsole.png" width="40" height="40" alt=""> aconsole

English | [繁體中文](README.zh-TW.md)

aconsole is a lightweight terminal emulator for Windows and Linux. It is built to keep CPU and memory use low while many tabs stay open for a long time.

![aconsole with four tabs showing a Git history, wide characters, and terminal colors](docs/images/en/terminal.png)

## Features

- **Light when idle**: waits for events instead of polling, and merges redraws so only visible changes are painted.
- **Many tabs, little overhead**: tabs in a window share fonts and rendering resources. History, glyph caches, and I/O queues all have size limits.
- **Copy without stray line breaks**: lines wrapped by the window width are joined again when copied. Copy as plain text, ANSI, or HTML.
- **Works with tmux and SSH**: select locally with Shift, or let tmux write to your clipboard over SSH.
- **Settings window or TOML**: change shortcuts, colors, fonts, and profiles in a window or a text file, and see the changes right away.
- **Color schemes**: six built-in light and dark schemes, chosen separately for the interface and the terminal.
- **English and Traditional Chinese**: the interface follows your system language, and wide characters stay aligned to the grid.

| Main menu | Settings |
|---|---|
| ![The main menu with commands and their shortcuts](docs/images/en/menu.png) | ![Color scheme settings with a live preview](docs/images/en/settings-appearance.png) |

## Installation

Download the latest version from [GitHub Releases](https://github.com/yhchiu/aconsole/releases/latest).

- **Windows (x64)**: run `aconsole-VERSION-windows-x86_64-setup.exe`. It installs for your account only and needs no administrator rights. For a portable copy, extract `aconsole-VERSION-windows-x86_64.zip` and run `aconsole.exe`.
- **Debian 10 or later (x86-64)**: install the package in the directory you downloaded it to.

  ~~~sh
  sudo apt install ./aconsole-*-linux-amd64.deb
  ~~~

- **Fedora, RHEL 8 or later, and compatible systems (x86-64)**:

  ~~~sh
  sudo dnf install ./aconsole-*-linux-x86_64.rpm
  ~~~

- **Other Linux (x86-64, glibc 2.28 or later)**: extract `aconsole-VERSION-linux-x86_64.tar.gz` and run `aconsole`.

  ~~~sh
  mkdir aconsole
  tar -xzf aconsole-*-linux-x86_64.tar.gz -C aconsole
  ./aconsole/aconsole
  ~~~

The files are not code-signed, so Windows may show a SmartScreen warning. For checksums, runtime packages, updates, and removal, see [Installation](docs/installation.md). To compile it yourself, see [Building from source](docs/building.md).

## Usage

aconsole starts your default shell: Windows PowerShell on Windows, and `$SHELL` on Linux. Click **☰** or press Ctrl+Shift+M to see every command.

| Action | Default keys |
|---|---|
| New tab, close tab | Ctrl+Shift+T, Ctrl+Shift+W |
| Switch tabs | Ctrl+Tab, or Alt+1 to Alt+9 |
| Copy, paste | Ctrl+Shift+C, Ctrl+Shift+V |
| Find | Ctrl+Shift+F |
| Zoom | Ctrl+=, Ctrl+-, Ctrl+0 |
| Preferences | Ctrl+Shift+, (comma) |

Selected text is copied automatically. Right-click opens a menu, and middle-click pastes. You can also start a program directly:

~~~sh
aconsole --working-directory ~/project -e git log
~~~

## Documentation

**Using aconsole**

- [Installation](docs/installation.md)
- [Tabs and windows](docs/tabs-and-windows.md)
- [Keyboard shortcuts](docs/shortcuts.md)
- [Mouse and clipboard](docs/mouse-and-clipboard.md)
- [Search and scrollback](docs/search-and-scrollback.md)
- [Appearance](docs/appearance.md)
- [Configuration and profiles](docs/configuration.md)
- [Troubleshooting](docs/troubleshooting.md)

**Development**

- [Building from source](docs/building.md)
- [Testing and visual verification](docs/testing.md)
- [Releasing](docs/releasing.md)

## License

Copyright (C) Yu-Hsiung Chiu

aconsole is licensed under the [GNU General Public License version 3 only](LICENSE) (GPL-3.0-only). See [Licensing](docs/licensing.md) for details.
