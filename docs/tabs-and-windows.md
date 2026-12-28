# Tabs and windows

English | [繁體中文](tabs-and-windows.zh-TW.md)

## Main menu

Click **☰** on the tab bar or press Ctrl+Shift+M to open the main menu. It shows shortcuts on the right and a check mark next to anything that is turned on.

![The main menu lists tab, edit, view, settings, and help commands with their shortcuts](images/en/menu.png)

- Use Up and Down to move, and Left and Right to jump between groups. On an item with ›, press Right or Enter to open the submenu, and Esc or Left to go back.
- In the Zoom row, click − or +, or click the percentage to reset.
- With **Settings → General → Always show menu bar** on, a menu bar stays at the top of the window, and Ctrl+Shift+M opens its File menu instead.

## Work with tabs

- **Open**: press Ctrl+Shift+T or click + on the tab bar. Right-click + to choose a [profile](configuration.md#profiles).
- **Switch**: press Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+PageDown, or Ctrl+PageUp. Alt+1 to Alt+9 select tabs 1 to 9, and Alt+0 selects tab 10.
- **Find**: press Ctrl+Shift+L to open the tab list, type part of a title or a number, and press Enter. The list is also under Tabs in the main menu.
- **Reorder**: drag a tab. Press Esc while dragging to cancel.
- **Close**: press Ctrl+Shift+W, click × on the tab, or middle-click the tab. In the confirmation, press Tab to switch options and Enter to choose.
- **Rename or color**: right-click a tab. Clear the name to go back to the title set by the program. A program that sets no title is shown by name, such as `bash`.

Tabs shrink as you add more. When they no longer fit, ‹ N › appears on the right of the tab bar. Click an arrow to scroll, or the number to open the tab list. The active tab is tinted with the accent color and has a thicker line next to the terminal. Until you switch to it, a background tab shows a dot for new output, an exclamation mark for a bell, or a square for an exited program. Rest the pointer on a tab to see a title that was cut off and what the mark means.

New tabs start in the current tab's working directory. To use your home directory or the profile's directory, change **Settings → Tabs → Starting directory**.

## Copy input to other tabs

Choose **☰ → Copy input to** or open **Tabs** on the menu bar.

- **None** (default) sends input only to the current tab and clears the group.
- **All tabs in this window** includes every running tab, including tabs opened later.
- **Selected tabs…** opens a list you can filter by title or number. Click a row or use the arrow keys and Space to toggle it. Press Enter or click Apply to confirm. Press Esc or click outside to cancel. The current live tab starts checked when creating a group. Clear every check and apply to turn sync off.

Search for `sync_` in **Settings → Shortcuts → Tabs** to assign these four actions. All start unbound. You can also set them under `[keys]` in the config file.

| Setting | What the shortcut does |
|---|---|
| `sync_input` | Opens the **Copy input to** menu next to ☰. Press Esc to cancel. |
| `sync_off` | Turns off sync immediately. |
| `sync_all` | Starts syncing all tabs in this window immediately. |
| `sync_selected` | Opens the list of tabs. The group changes only when you apply your selection. |

Type in any member to send input to the group. Switching to another tab outside the group pauses sync and sends input to that tab alone. Return to a member to resume. Reordering tabs keeps the group intact. When a selected session ends, select it again after restarting it. Closing the window clears the group.

An orange ☰ means sync is enabled. An orange line on the outer edge of each member and ⇉ in the tab list show which tabs participate. Hover over ☰ or a member for the count, including the source, and the paused status.

**Check the group before entering passwords or sensitive commands.** Members receive keystrokes, committed input method text and pastes. Each tab uses its own terminal mode, so the same key can have different effects. Menu actions, mouse reports, terminal output and automatic replies stay local. If a tab is still pasting or its input queue is full, a notice lists the tabs that missed input. Check each command line before pressing Enter.

## Code Snippets

Open **☰ → Code Snippets…** or **Edit → Code Snippets…**. Press F2 or click **Manage** to create, edit, group or reorder snippets in Settings. You can also use **Save selection as snippet…** to start a plain text draft without changing the clipboard. Assign optional shortcuts with `snippets` and `save_snippet` under `[keys]`. Both start unbound.

Type words from a name or category, use the arrow keys to preview a match and press Enter or click a row to select it. **Selecting can send immediately.** When prompted, check the receiving tab count (including this tab), review long text with Page Up and Page Down, then press Right and Enter to send. Cancel is selected by default. Esc, clicking outside or losing focus cancels.

- Plain text is the default. It pastes `git status{Enter}` literally. No extra Enter is added.
- **Enable special keys** turns on **Confirm before sending** for that snippet. Use **Insert special key** or type markers. For example, `git status{Enter}` runs a command, `{Ctrl+C}clear{Enter}` can interrupt a program and `{Esc}:wq{Enter}` can save and quit an editor. Text between keys is sent directly, without bracketed paste.
- Keys include Enter, Tab, Esc, Backspace, Up, Down, Left, Right, Home, End, Insert, Delete, PageUp, PageDown and F1 through F12. Combine Ctrl, Alt or Shift with a named key or A–Z, as in `{Ctrl+D}`, `{Alt+B}` and `{Shift+Tab}`. Names ignore case. Double braces to send literal braces, so `{{Enter}}` sends `{Enter}`. An invalid marker rejects the whole snippet.

Multiline and large paste safeguards still apply. **Copy input to** determines recipients. Each tab encodes keys in its own terminal mode. Busy tabs are listed for confirmation before they are skipped. If the group changes before sending, select again. A running program may act on input immediately. There is no delay or wait for a prompt.

Snippets are stored as local text in a directory next to the configuration file, for example `aconsole.toml.snippets`. A selection passes through a temporary file there until Settings reads it. Avoid storing secrets. Limits are 5,000 entries, 8 MiB of text per entry and 4,096 key markers per sequence.

## Tab bar

Use **Settings → Tabs → Tab bar** to place the tab bar at the top, bottom, left, or right.

![A vertical tab bar on the left in the Graphite scheme, with the menu and window buttons at the bottom](images/en/vertical-tabs.png)

| Setting | TOML | Description |
|---|---|---|
| Minimum tab width | `tabs.min_width` | For top and bottom tab bars, 4 to 26 cells, 12 by default. A smaller value shows more tabs at once |
| Width of a side tab bar | `tabs.vertical_width` | For tab bars on the left or right, 8 to 40 cells, 18 by default, and at most half of the window. A larger value shows longer titles |
| Number format | `tabs.number_format` | `"[{n}] "` by default. `{n:02}` pads to two digits |
| Close button on each tab | `tabs.tab_close_button` | Closes the tab you click. Shown when active or hovered (`"active_or_hover"`, default), always (`"always"`), or never (`"never"`). Left out on tabs narrower than 8 cells |
| Show close button on the tab bar | `tabs.close_button.visible` | A separate × that closes the active tab |
| Tab bar close button placement | `tabs.close_button.position` | `"start"`, `"end"`, or after the last tab (`"after_last"`) |

Without a config file, the separate × on the tab bar is hidden. To keep the behavior of older versions, an existing config file that leaves out `tabs.close_button.visible` shows it. To hide it when editing by hand, add `close_button = { visible = false, position = "end" }` under `[tabs]`.

## When a session ends

**Settings → General → When a session ends** (`tabs.close_on_exit`) decides what happens to a tab when its shell, or the program given with `-e`, exits. Changes also apply to tabs that are already running.

| Option | Value | Behavior |
|---|---|---|
| Close only on success (default) | `"success"` | Closes on exit code 0 and keeps the last screen otherwise |
| Always close | `"always"` | Closes on any exit code |
| Always keep the screen | `"never"` | Keeps the last screen on any exit code |

![A kept tab shows exit code 3 and how to restart at the bottom](images/en/session-end.png)

You can scroll, search, and copy from a kept screen. Press **Enter** to run the original command again, or **Ctrl+D** to close the tab. If you just ended the shell with Ctrl+D, release D before pressing it again. When a program fails to start, every option keeps the error on screen.

In Bash, `exit` without a number reuses the status of the previous command. Running `false` and then `exit` keeps the screen, while `exit 0` reports success explicitly.

## Windows

- **Fullscreen**: press F11.
- **Hidden title bar**: turn it on in **Settings → General**, or set `window.hide_title_bar = true`. Drag an empty part of the tab bar to move the window, double-click it to maximize, and drag any edge or corner to resize. Minimize, maximize, and close buttons appear after ☰, and the last × closes the whole window. They are hidden in fullscreen or when there is no room.
- **Inner border**: a thin line inside the terminal window helps you tell overlapping dark windows apart. Turn it off with `window.show_border = false`, or change the focused and unfocused colors under [interface colors](appearance.md#interface-colors).
- **Size and position**: `window.remember` is off by default. When on, the window's size, position, and maximized state are saved in `aconsole-window.toml` next to the config file. On Wayland, the compositor decides the position.
