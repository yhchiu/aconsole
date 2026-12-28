# Keyboard shortcuts

English | [繁體中文](shortcuts.zh-TW.md)

## Default shortcuts

| Action | Default keys |
|---|---|
| Open the main menu | Ctrl+Shift+M |
| Preferences | Ctrl+Shift+, (comma) |
| New tab, close tab | Ctrl+Shift+T, Ctrl+Shift+W |
| Next tab, previous tab | Ctrl+Tab, Ctrl+Shift+Tab, or Ctrl+PageDown, Ctrl+PageUp |
| Tab list | Ctrl+Shift+L |
| [Copy input to](tabs-and-windows.md#copy-input-to-other-tabs) and its three options | Unbound |
| Go to tabs 1 to 9, tab 10 | Alt+1 to Alt+9, Alt+0 |
| Copy the selection | Ctrl+Shift+C or Ctrl+Insert |
| Copy as plain text, ANSI, or HTML | Ctrl+Shift+1, Ctrl+Shift+2, Ctrl+Shift+3 |
| Paste | Ctrl+Shift+V or Shift+Insert |
| Select all | Ctrl+Shift+A |
| Find | Ctrl+Shift+F |
| Scroll one page | Shift+PageUp, Shift+PageDown |
| Scroll to the top or bottom | Ctrl+Shift+Home, Ctrl+Shift+End |
| Clear history | Ctrl+Shift+K |
| Zoom in, zoom out, reset | Ctrl+=, Ctrl+-, Ctrl+0. Numpad + and - or Ctrl with the mouse wheel also work |
| Fullscreen | F11 |
| Resource usage | Ctrl+Shift+I |
| Pass shortcuts through | Ctrl+Shift+F12 |

Rename tab, Tab color, Close other tabs, Copy screen, Copy tab with history, Configuration path, About, and tabs 11 to 19 have no default keys. Alt+Shift+digit is left free because shells and editors often use it.

While a full-screen program such as vim or less is running, the scrolling keys go to that program.

## Customize shortcuts

Change them in **Settings → Shortcuts**. Shortcuts are grouped by purpose, and the search box takes an action or a key, such as `copy` or `ctrl+shift+f`. Select **Record** and press the keys you want, or type their names. Letters, digits, and other keys that produce text need Ctrl or Alt. Press Esc to cancel.

A blank field removes the shortcut, **+ Key** adds another key to the same action, and **Reset** goes back to the keymap file or the built-in value.

![The Shortcuts page has a search box and lists the keys for each action with buttons to record or add keys](images/en/settings-shortcuts.png)

You can also edit `[keys]` in the [config file](configuration.md). Each action takes one key or a list, and menus show the first one. For all action names, see the [example config](../examples/aconsole.toml).

~~~toml
[keys]
copy = ["Ctrl+Shift+C", "Ctrl+Insert"]
settings = "F9"
clear_scrollback = ""

[keys.select_tab]
11 = "Alt+Shift+1"
~~~

- Combine the modifiers Ctrl, Alt, and Shift with one main key.
- Main keys are letters, digits, F1 to F12, the arrow keys, Tab, PageUp, PageDown, Home, End, Insert, Equal, Minus, Comma, NumpadAdd, and NumpadSubtract.
- Keys match by physical position and are named after their position on a US keyboard.
- Set `keys.enable_tab_numbers` to `false` to turn off all numbered tab shortcuts at once.

If your config file already used Ctrl+Shift+L for another action, that action keeps it and the tab list has no key.

To share keys between several configs, put `[keys]` in its own TOML file and point `general.keymap_file` to it. The path is relative to the main config file, whose own `[keys]` take priority.

## Pass shortcuts through

To send a key that aconsole uses to the program in the terminal, press **Ctrl+Shift+F12**. Press it again to leave this mode. It affects only the current tab. Menus show suspended shortcuts in parentheses.

## Ctrl keys sent to programs

Ctrl combinations that are not shortcuts are encoded from the character your keyboard layout produces. For example, Ctrl+/ and Ctrl+7 both send `0x1F`, and Ctrl+2 and Ctrl+Space both send `0x00`. On a US keyboard, Ctrl+Shift+2 copies ANSI text by default, so it sends Ctrl+@ only while shortcuts pass through. For the full list, see the [control key map](plans/20261222_control_keys/map.md) (Traditional Chinese).
