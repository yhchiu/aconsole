# Troubleshooting

English | [繁體中文](troubleshooting.zh-TW.md)

## The display stops and the title mentions F5

When the display is temporarily unavailable, for example after a remote desktop disconnects or a graphics device resets, the window title mentions **F5**. Press F5 once the display is back. Programs in your tabs keep running, so you do not need to restart the shell or reconnect SSH. The window may leave fullscreen and show its title bar while retrying, and returns to its previous state afterwards.

Over remote desktop, the operating system must keep the original desktop and programs while you are disconnected, or there is no session to return to.

## Graphics problems on Linux

aconsole chooses a rendering backend automatically. If it does not start or the display looks wrong, try each backend.

~~~sh
WGPU_BACKEND=vulkan ./aconsole
WGPU_BACKEND=gl ./aconsole
~~~

If only software rendering is available on X11, the terminal sends frames through X11 directly. Setting `WGPU_BACKEND` or `WGPU_ADAPTER_NAME` keeps the choice you specify instead.

Also check that the [runtime packages](installation.md#runtime-packages) and the driver for your GPU are installed.

## Wayland does not start

Native Wayland needs a compositor with stable xdg-shell support. If `DISPLAY` is also set, aconsole retries once with X11 when Wayland fails to initialize. You can also choose X11 yourself.

~~~sh
WAYLAND_DISPLAY= ./aconsole
~~~

## Chinese text shows boxes or mixed fonts

Install a suitable font, such as `fonts-noto-cjk` on Debian, then set the fallback order under [Fonts](appearance.md#fonts). The order applies to the terminal, tabs, and menus. Run `aconsole --explain-font "TEXT"` to see which font is used for each character. The settings window picks an installed Traditional Chinese font by itself, so reopen it after installing one.

## Settings have no effect

- **Configuration path** in the main menu shows the file in use.
- If the file has an error, aconsole keeps the last valid settings. Open the settings window to see which field is wrong.
- Changes to programs, arguments, and environment variables affect only new tabs.
- The settings window cannot overwrite a read-only file or a symbolic link. Use a text editor instead.

## Report a problem

Open an issue on [GitHub Issues](https://github.com/yhchiu/aconsole/issues) with the aconsole version, your operating system, X11 or Wayland, the steps to reproduce, and the expected and actual results. The version is under **Settings → About**. Remove private information before posting a config file or screenshot.
