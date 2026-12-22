# Configuration and profiles

English | [繁體中文](configuration.zh-TW.md)

All settings live in one TOML file. Change them in the settings window or edit the file directly. Either way, running terminals pick up the changes right away.

## Settings window

Press **Ctrl+Shift+,** (comma) or choose **Preferences** in the main menu. Run `aconsole --settings` to open only the settings window. Hover over a field name to see its TOML name.

- **Apply** writes the config file and keeps the window open.
- **Save** (Ctrl+S) writes the config file and closes the window. Fix any problems listed at the bottom of the page first.
- **Cancel** (Esc) asks whether to save, discard, or keep editing if you have unsaved changes. Changes you already applied stay.
- **Reset** removes your value for one field and goes back to the inherited one.
- **Reload from disk** discards unsaved changes and reads the file again.

Each config file has at most one settings window. Opening it again returns to the existing window with your unsaved changes. If your desktop does not bring it to the front, switch to it yourself. A settings window opened from a terminal closes with that terminal, and asks first if you have unsaved changes.

## File locations

| Platform | Path |
|---|---|
| Windows | `%APPDATA%\aconsole\aconsole.toml` |
| Linux | `$XDG_CONFIG_HOME/aconsole/aconsole.toml`, by default `~/.config/aconsole/aconsole.toml` |

Without a file, aconsole uses its built-in defaults. The settings window creates the file the first time you save. The [example config](../examples/aconsole.toml) lists every field with its default, and your own file needs only the fields you change.

aconsole reloads the file whenever it is saved. If the new content is invalid, running terminals keep the last valid settings. If the file is invalid at startup, aconsole shows a message and uses safe defaults without changing the file. Avoid saving from another editor while the settings window is open. On Windows, an empty `.aconsole-settings.lock` stays in the same directory to lock the file briefly during writes.

## Profiles

A profile defines a program with its arguments, environment variables, and working directory. Edit profiles in **Settings → Profiles** or in the config file.

~~~toml
[general]
default_profile = "powershell"

[profiles.powershell]
name = "PowerShell 7"
program = "pwsh.exe"

[profiles.git-bash]
name = "Git Bash"
program = 'C:\Program Files\Git\bin\bash.exe'
args = ["--login", "-i"]
env = { TERM = "xterm-256color" }
working_directory = 'C:\work'

[keys.new_tab_profile]
git-bash = "Ctrl+Shift+G"
~~~

To open a tab with a profile, right-click + on the tab bar or choose **New from profile** in the main menu. `[keys.new_tab_profile]` gives a profile its own shortcut. Changes to a profile affect only new tabs.

Without `default_profile`, aconsole uses `[shell]` if present, then the system default: Windows PowerShell on Windows and `$SHELL` on Linux.

`working_directory` applies only when `tabs.new_tab_directory` is `"profile"`, or when the current tab's directory cannot be used.

## Command-line options

| Option | Purpose |
|---|---|
| `--config PATH` | Use this config file |
| `--profile NAME` | Open the first tab with this profile |
| `--working-directory DIR` | Start the first tab in this directory |
| `--title TITLE` | Set the first tab's title |
| `-e PROGRAM ARGS…` | Run this program. Must come last, because everything after it goes to the program unchanged |
| `--settings` | Open only the settings window. Can be combined only with `--config` |
| `--explain-font TEXT` | Print which font draws each character of the text, then exit. Can be combined only with `--config` |
| `--font-license` | Print the license of the built-in font. Must be used alone |
| `--version` | Print the aconsole version. Must be used alone |

~~~sh
aconsole --config ./aconsole.toml --working-directory . --title Demo
aconsole --profile dev -e git log --oneline
~~~

With both `--profile` and `-e`, aconsole keeps the profile's environment variables and runs the program given with `-e`.
