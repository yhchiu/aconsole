# Search and scrollback

English | [繁體中文](search-and-scrollback.zh-TW.md)

## Search

Press **Ctrl+Shift+F** to search the current tab's screen and history. Search is case-sensitive, and wrapped text counts as one line.

![The search box shows the current match and the total while every match is highlighted](images/en/search.png)

- Press Enter or click ↓ for the next match, and press Shift+Enter or click ↑ for the previous one.
- Press Ctrl+R or click **.\*** to switch regular expressions on or off.
- Press Esc or click × to leave.

The search box normally sits at the top right and moves so that it does not cover the current match.

## Scroll back

Press Shift+PageUp or Shift+PageDown to scroll one page, and Ctrl+Shift+Home or Ctrl+Shift+End to jump to the top or bottom. The mouse wheel and scrollbar work too. When a program handles the mouse, hold Shift while scrolling.

Typing returns to the bottom. New output does not move the view while you read history. In **Settings → Mouse**, you can change **Follow input**, **Follow output**, the rows per wheel step, and when the scrollbar appears.

## Limits

History is subject to all of these limits, and the oldest lines are removed as soon as any one is reached. Change them in **Settings → Resources**.

| Setting | TOML | Default |
|---|---|---|
| History rows per tab | `scrollback.max_lines_per_tab` | 10,000 rows |
| History per tab | `scrollback.max_mib_per_tab` | 32 MiB |
| Total history | `scrollback.max_mib_total` | 128 MiB |

Press Ctrl+Shift+K to clear the current tab's history and keep what is on screen.

## Resource usage

Press **Ctrl+Shift+I** to show memory use, the number of sessions, the glyph cache, and each tab's history and read and write queues. The panel updates once per second.

Click **Copy** to copy the full report as plain text, including rows and columns that don't fit in the window. The report excludes terminal text. Click **Close** or press **Ctrl+Shift+I** again to hide the panel and stop sampling.

![The resource panel lists memory use and each tab's current and peak usage](images/en/resources.png)
