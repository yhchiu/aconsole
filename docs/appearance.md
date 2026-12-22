# Appearance

English | [繁體中文](appearance.zh-TW.md)

## Color schemes

In **Settings → Appearance → Color schemes**, choose separate schemes for the interface and the terminal. The defaults are Aconsole · Light for the interface and Aconsole · Dark for the terminal. The preview shows your choice right away, including custom colors you have not saved yet.

![The Appearance page has menus for the interface and terminal schemes with a live preview](images/en/settings-appearance.png)

| Light schemes | Dark schemes |
|---|---|
| Aconsole (`aconsole-light`) | Aconsole (`aconsole-dark`) |
| Paper (`paper`) | Graphite (`graphite`) |
| High contrast (`high-contrast-light`) | High contrast (`high-contrast-dark`) |

For the interface, **Follow system** (`"system"`) uses Aconsole light or dark to match the desktop and switches with it while aconsole is running. On Linux this needs a desktop that offers the setting through `xdg-desktop-portal`, such as GNOME or KDE Plasma. Without it, the interface stays light.

The terminal can also use **Follow interface** (`"follow-ui"`) to share the interface scheme. The image below uses Paper for the interface with the terminal following it.

![The Paper scheme applied to the tab bar and the terminal](images/en/paper.png)

~~~toml
[ui]
theme = "paper"

[terminal]
theme = "follow-ui"
~~~

## Terminal colors

In **Appearance → Terminal**, you can override the text, background, selection, and 16 ANSI colors. In the config file, `[colors]` needs only the entries you want to change. Each color is three integers from 0 to 255. This example uses white on pure black with a dark blue selection.

~~~toml
[colors]
foreground = [255, 255, 255]
background = [0, 0, 0]
selection = [0, 72, 160]
~~~

**Reset** restores the color from the current scheme. Custom colors stay when you switch schemes.

## Interface colors

In **Appearance → Interface**, or `[ui.colors]` in the config file, you can change the colors of the tab bar, menus, dialogs, settings window, and [inner window border](tabs-and-windows.md#windows). The brightness of the interface background decides between light and dark mode, and colors you leave out, such as borders and secondary text, adapt to it. **Back to auto** returns to the color computed from the scheme. Interface colors do not affect terminal content.

## Fonts

aconsole uses its built-in **JetBrains Mono NL** Regular and Bold by default, with nothing to install. In **Settings → Font & cursor** or `[font]`, you can choose another monospaced font and a list of fallback fonts to try in order for missing characters.

In settings, type a font name or open the list with the arrow or the Down key, then search it. Press Enter to choose and Esc to go back without a change. Names of fonts that are not installed are kept. Each fallback font has the same list, and the arrow buttons move it up or down. Restart settings to list newly installed fonts, and restart aconsole to use them.

~~~toml
[font]
family = "DejaVu Sans Mono"
fallback = ["Noto Sans CJK TC", "Noto Sans TC"]
size = 12.0
letter_spacing = 0
line_height = 1.0
ligatures = false
cjk_locale = "auto"
~~~

- Remove `font.family` to go back to the built-in font. If you set only `fallback`, English text keeps the built-in font.
- The regular face determines the column width and row height. At 100% scale, the built-in font uses 10 × 22 px at 12 pt and 11 × 26 px at 14 pt. A full-width character occupies two columns.
- `letter_spacing` adds an integer number of logical pixels per column, from -4 to 8. Try `1` for more space or `-1` for less. Tight spacing can clip strokes. `line_height` multiplies the font's row height. Both settings update the grid in open tabs.
- The same Han character can look different in Chinese, Japanese, and Korean fonts. **CJK character shapes**, or `cjk_locale` in the config file, chooses whose shapes to use for shared Han characters and full-width punctuation: `"zh-TW"`, `"zh-CN"`, `"ja-JP"`, or `"ko-KR"`. The default, `"auto"`, follows the system locale and leaves the choice to system substitution if the locale is none of these. The interface language has no effect.

  | `cjk_locale` | Fonts tried in order, after `family` and `fallback` |
  |---|---|
  | `zh-TW` | Microsoft JhengHei, Noto Sans CJK TC, Noto Sans TC |
  | `zh-CN` | Microsoft YaHei, Noto Sans CJK SC, Noto Sans SC |
  | `ja-JP` | Yu Gothic, Noto Sans CJK JP, Noto Sans JP |
  | `ko-KR` | Malgun Gothic, Noto Sans CJK KR, Noto Sans KR |

  Bopomofo, kana, and Hangul always try the fonts for Taiwan, Japan, and Korea first. On Debian, install `fonts-noto-cjk`. If you use the Traditional Chinese interface on an English system, set `"zh-TW"` to keep Traditional Chinese shapes.
- To choose a font for certain characters only, such as icons, add a table to the config file. It takes a single code point or a range, and is tried before all other fonts:

  ~~~toml
  [font.codepoint_map]
  "U+E000-U+F8FF" = "Symbols Nerd Font Mono"
  "U+2192" = "DejaVu Sans Mono"
  ~~~

  The first code point decides for a character with combining marks. If the font is not installed or lacks the character, the normal order applies. The column width and row height do not change, so a wider glyph is clipped to its columns. Ranges that overlap, run backward, or include surrogates are errors. The settings window does not show these rules, but keeps them when it saves.
- **Emoji font**, or `emoji_family`, is tried first for text shown as emoji: characters that are emoji by default, such as 😀, and sequences that ask for it, such as ❤️. Characters shown as text, such as ❤ and ©, keep the normal order, and so does everything if the font lacks the emoji. aconsole draws in one color, so a color font leaves only silhouettes. Choose an outline font, such as Noto Emoji, or Segoe UI Symbol on Windows.

  Each part of a joined emoji, a skin tone, or a flag takes its own columns, because the grid stores them separately. An emoji such as ❤️ takes one column, and a wide glyph can reach into the next one.
- The built-in NL edition has no programming ligatures. To use them, choose a font that has them and turn on `font.ligatures`. Only some symbol pairs are supported at present.

To see which font draws each character, run `aconsole --explain-font` with the text. It uses your settings and the same rules as the terminal for regular weight, prints one line per character, and opens no window:

~~~console
$ aconsole --explain-font "A繁か"
A   U+0041  JetBrains Mono NL
繁  U+7E41  Noto Sans CJK TC
か  U+304B  Noto Sans CJK JP
~~~

`missing glyph` means that no installed font has the character. Several fonts on one line mean that the character is drawn in parts, as with some joined emoji.

Run `aconsole --font-license` to read the license of the built-in font.

## Cursor

Set `cursor.shape` to `"block"`, `"bar"`, or `"underline"`. `cursor.blink` controls blinking and is off by default.
