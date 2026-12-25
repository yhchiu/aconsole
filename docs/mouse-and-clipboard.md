# Mouse and clipboard

English | [繁體中文](mouse-and-clipboard.zh-TW.md)

## Select text

| Action | Result |
|---|---|
| Drag with the left button | Selects text. A character is included once you pass its midpoint, and wide characters count as two full cells |
| Double-click, triple-click | Selects a word, or a whole line including its wrapped parts |
| Shift+click or Shift+drag | Keeps the other end and extends the current selection |
| Ctrl+Alt+drag | Selects a rectangle |
| Ctrl+Shift+A | Selects the whole tab, including its history |
| Esc | Clears the selection |

Drag just past the top or bottom edge to scroll one row at a time. Move farther out to scroll faster, up to five rows at a time. Move back inside or release the button to stop scrolling. Dragging back to where you pressed clears the selection. To change where double-click splits words, use **Settings → Mouse → Word delimiters**.

While new output scrolls past, the selection follows the text where you pressed. If part of the selection drops out of scrollback, the highlight disappears. Releasing the button then leaves the clipboard unchanged.

After dragging, you can still hold Shift and click to extend the selection. A plain left click in the terminal, typing or pasting clears the highlight and leaves the clipboard intact. This also works when tmux handles the click.

## Copy

Selected text is copied automatically. Set `clipboard.copy_on_select` to `false` to turn this off. Lines that wrapped only because of the window width are joined again when copied, so only real line breaks remain.

You can copy as plain text, ANSI (keeps color codes), or HTML. `clipboard.default_copy_format` sets the default, and Ctrl+Shift+1, 2, or 3 picks a format for one copy. The Edit group in the menu can also copy the current screen, or the whole tab with its history, without selecting first. One copy is limited to 8 MiB.

If you prefer Ctrl+C and Ctrl+V, turn on **Settings → Clipboard → Ctrl+C copies a selection, Ctrl+V pastes** (`clipboard.ctrl_copy_paste = "on"`). With nothing selected, Ctrl+C still sends an interrupt. `"platform"` turns this on for Windows only.

## Paste

Paste with Ctrl+Shift+V, Shift+Insert, or the middle mouse button. If the text contains line breaks or is larger than 64 KiB, aconsole first shows the number of lines, the size, and a preview of up to 8 lines, and sends it only after you confirm. A line that ends with "…" continues past the preview, and any lines left out are counted.

![The paste confirmation shows the line count, size, and a preview of multiline text](images/en/paste.png)

Adjust this with `clipboard.confirm_multiline_paste`, `clipboard.confirm_large_paste`, and `clipboard.large_paste_threshold`. Text that contains control characters such as ESC, or is larger than 8 MiB, is always rejected.

## Mouse buttons

By default, right click opens a menu and middle click pastes. In **Settings → Mouse**, set each one to Paste (`"paste"`), Menu (`"menu"`), or No action (`"none"`). Ctrl+Shift+right click temporarily swaps paste and menu.

The pointer over terminal text is an arrow by default. To use an I-beam, change **Mouse pointer shape** (`mouse.cursor`) to `"text"`.

## tmux and remote sessions

Hold **Shift** and scroll to read local history. One wheel notch moves `scrolling.wheel_lines` rows (three by default). Fast wheel movements retain their distance. Small movements accumulate, and a pixel scroll of one cell height moves one row. With mouse reporting enabled, scrolling without Shift sends one report per notch to the program.

When a program such as tmux or vim turns on mouse reporting, mouse actions go to that program.

- **Select locally**: hold Shift and drag. This works regardless of tmux's mouse mode.
- **Use your own button settings**: hold Shift and middle-click or right-click. To skip Shift, turn on **Keep middle clicks in aconsole** (`mouse.keep_middle_click`) or **Keep right clicks in aconsole** (`mouse.keep_right_click`) in **Settings → Mouse**. For example, set middle click to Menu and keep it, and it opens the aconsole menu directly inside tmux.
- **Select in tmux**: tmux can write its selection to your local clipboard through OSC 52, including over SSH. By default this works only for the active tab while the window has focus. Set `clipboard.osc52_write` to `false` to turn it off, or `clipboard.osc52_background` to `true` to allow it in the background. Programs can never read your clipboard.

## Links

Hold Ctrl and point at a link to see where it goes, and Ctrl+click to open it in your browser. aconsole recognizes URLs in text and OSC 8 links, and opens only HTTP and HTTPS.
