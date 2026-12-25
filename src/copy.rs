use super::*;
use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line},
    selection::SelectionRange,
    term::cell::{Cell, LineLength},
};
#[derive(PartialEq, Clone, Copy)]
struct Style(Rgb, Rgb, bool, bool);
#[derive(Debug, PartialEq)]
pub enum Failure {
    Empty,
    Limit,
}
#[derive(Default, Debug)]
pub struct Output {
    pub text: String,
    pub html: Option<String>,
}
pub const LIMIT: usize = 8 * MIB;
pub struct Encoder<'a> {
    colors: config::Colors,
    out: Output,
    fmt: &'a str,
    last: Option<Style>,
    has_cells: bool,
    limit: usize,
}
impl<'a> Encoder<'a> {
    pub fn new(fmt: &'a str, colors: config::Colors) -> Self {
        Self {
            colors,
            fmt,
            out: Output {
                text: String::new(),
                html: (fmt == "html").then(|| "<pre>".into()),
            },
            last: None,
            has_cells: false,
            limit: LIMIT,
        }
    }
    fn check(&self) -> Result<(), Failure> {
        if self.out.text.len() + self.out.html.as_ref().map_or(0, String::len) > self.limit {
            Err(Failure::Limit)
        } else {
            Ok(())
        }
    }
    fn style(&mut self, c: &Cell) {
        let mut fg = rgb(c.fg, &self.colors);
        let mut bg = rgb(c.bg, &self.colors);
        if c.flags.contains(Flags::INVERSE) {
            std::mem::swap(&mut fg, &mut bg)
        }
        let bold = c.flags.contains(Flags::BOLD);
        let under = c.flags.intersects(Flags::ALL_UNDERLINES);
        let style = Style(fg, bg, bold, under);
        if self.last == Some(style) {
            return;
        }
        let [r, g, b] = fg;
        let [x, y, z] = bg;
        if let Some(html) = &mut self.out.html {
            if self.last.is_some() {
                html.push_str("</span>")
            }
            html.push_str(&format!("<span style=\"color:#{r:02x}{g:02x}{b:02x};background:#{x:02x}{y:02x}{z:02x};{}{}\">",if bold{"font-weight:bold;"}else{""},if under{"text-decoration:underline;"}else{""}));
        } else if self.fmt == "ansi" {
            self.out.text.push_str(&format!(
                "\x1b[0;38;2;{r};{g};{b};48;2;{x};{y};{z}{}{}m",
                if bold { ";1" } else { "" },
                if under { ";4" } else { "" }
            ));
        }
        self.last = Some(style);
    }
    fn push(&mut self, ch: char) -> Result<(), Failure> {
        self.out.text.push(ch);
        if let Some(html) = &mut self.out.html {
            match ch {
                '&' => html.push_str("&amp;"),
                '<' => html.push_str("&lt;"),
                '>' => html.push_str("&gt;"),
                '"' => html.push_str("&quot;"),
                _ => html.push(ch),
            }
        }
        self.check()
    }
    pub fn add(&mut self, s: &Screen, r: SelectionRange, trim: bool) -> Result<(), Failure> {
        let styled = self.out.html.is_some() || self.fmt == "ansi";
        let g = s.term.grid();
        let last = g.last_column();
        let mut end = r.end.line.0;
        if trim {
            while end >= r.start.line.0 && g[Line(end)].line_length().0 == 0 {
                end -= 1
            }
        }
        for y in r.start.line.0..=end {
            let row = &g[Line(y)];
            let wrap = row[last].flags.contains(Flags::WRAPLINE);
            let mut from = if r.is_block || y == r.start.line.0 {
                r.start.column.0
            } else {
                0
            };
            if row[Column(from)].flags.contains(Flags::WIDE_CHAR_SPACER) {
                from = from.saturating_sub(1)
            }
            let to = if r.is_block || y == r.end.line.0 {
                r.end.column.0 + 1
            } else {
                g.columns()
            };
            for x in from..to.min(row.line_length().0) {
                let cell = &row[Column(x)];
                if cell
                    .flags
                    .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                {
                    continue;
                }
                // Plain copies need neither a palette lookup nor HTML escaping.
                // Separators alone do not make a blank selection nonempty.
                self.has_cells = true;
                if styled {
                    self.style(cell);
                    self.push(cell.c)?;
                } else {
                    self.out.text.push(cell.c);
                    if self.out.text.len() > self.limit {
                        return Err(Failure::Limit);
                    }
                }
                for &ch in cell.zerowidth().unwrap_or_default() {
                    self.push(ch)?
                }
            }
            if y != end && (r.is_block || !wrap) {
                self.push('\n')?
            }
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<Output, Failure> {
        if !self.has_cells {
            return Err(Failure::Empty);
        }
        if let Some(h) = &mut self.out.html {
            h.push_str("</span></pre>")
        }
        if self.fmt == "ansi" {
            self.out.text.push_str("\x1b[0m")
        }
        self.check()?;
        Ok(self.out)
    }
}
#[test]
fn formats() {
    use alacritty_terminal::index::Point;
    let mut s = Screen::new(Size(80, 6), 100, String::new());
    s.feed(b"\x1b[31;1;4m");
    s.feed(&[b'x'; 161]);
    s.feed("\r\n\r\n字e\u{301}<&".as_bytes());
    let r = SelectionRange::new(
        Point::new(Line(0), Column(0)),
        Point::new(Line(4), Column(7)),
        false,
    );
    for fmt in ["plain", "html", "ansi"] {
        let mut enc = Encoder::new(fmt, Config::safe().colors);
        enc.add(&s, r, false).unwrap();
        let data = enc.finish().unwrap();
        assert!(
            data.text
                .contains(&format!("{}\n\n字e\u{301}<&", "x".repeat(161)))
        );
        if let Some(html) = data.html {
            assert!(html.contains("&lt;&amp;") && html.contains("underline"))
        }
        if fmt == "ansi" {
            assert!(data.text.ends_with("\x1b[0m"))
        }
        let mut enc = Encoder::new(fmt, Config::safe().colors);
        enc.limit = 160;
        assert_eq!(enc.add(&s, r, false), Err(Failure::Limit));
    }
}
use alacritty_terminal::index::Point;
pub fn capture(
    s: &mut Screen,
    key: &str,
    fmt: &str,
    colors: config::Colors,
) -> Result<Output, Failure> {
    let visible = key == "copy_screen";
    if key == "copy_tab" || !visible && s.selected_all && selection::range(s).is_some() {
        return tab(s, fmt, colors);
    }
    let r = if visible {
        selection::screen_range(s)
    } else {
        selection::range(s).ok_or(Failure::Empty)?
    };
    let mut e = Encoder::new(fmt, colors);
    e.add(s, r, visible)?;
    e.finish()
}
pub fn tab(s: &mut Screen, fmt: &str, colors: config::Colors) -> Result<Output, Failure> {
    let mut e = Encoder::new(fmt, colors);
    let alt = s.term.mode().contains(TermMode::ALT_SCREEN);
    if alt {
        s.with_primary(|s| {
            if s.term.history_size() > 0 {
                let last = s.term.last_column();
                let r = SelectionRange::new(
                    Point::new(s.term.topmost_line(), Column(0)),
                    Point::new(Line(-1), last),
                    false,
                );
                e.add(s, r, false).and_then(|_| {
                    if !s.term.grid()[Line(-1)][last]
                        .flags
                        .contains(Flags::WRAPLINE)
                    {
                        e.push('\n')
                    } else {
                        Ok(())
                    }
                })
            } else {
                Ok(())
            }
        })?;
    }
    let r = SelectionRange::new(
        Point::new(s.term.topmost_line(), Column(0)),
        Point::new(s.term.bottommost_line(), s.term.last_column()),
        false,
    );
    e.add(s, r, true)?;
    e.finish()
}
#[test]
fn retained() {
    let mut s = Screen::new(Size(4, 2), 20, String::new());
    s.feed(b"abcdefghij");
    s.term.scroll_display(alacritty_terminal::grid::Scroll::Top);
    assert_eq!(
        tab(&mut s, "plain", Config::safe().colors).unwrap().text,
        "abcdefghij"
    );
    assert_eq!(s.term.grid().display_offset(), 1);
    s.feed(b"\x1b[?1049h\x1b[Hxy");
    assert_eq!(
        tab(&mut s, "plain", Config::safe().colors).unwrap().text,
        "abcdxy"
    );
    s.feed(b"\x1b[?1049l");
    assert_eq!(
        tab(&mut s, "plain", Config::safe().colors).unwrap().text,
        "abcdefghij"
    );
}
#[test]
fn alternate_selection() {
    let mut s = Screen::new(Size(8, 2), 20, String::new());
    s.feed(b"old\r\nprimary\r\nlast\x1b[?1049h\x1b[Halt");
    selection::all(&mut s);
    let c = Config::safe().colors;
    assert_eq!(
        capture(&mut s, "copy", "plain", c).unwrap().text,
        "old\nalt"
    );
    assert_eq!(
        capture(&mut s, "copy_screen", "plain", c).unwrap().text,
        "alt"
    );
    assert!(selection::range(&s).is_some());
}

#[test]
fn plain_and_styled_copies_agree_on_wraps_blank_lines_and_block_edges() {
    let mut s = Screen::new(Size(6, 6), 10, String::new());
    s.feed("\x1b[38;2;1;2;3;48;2;4;5;6;1;4mabcde中e\u{301}<&\r\n\r\nZ".as_bytes());
    let colors = Config::safe().colors;
    for (block, text) in [
        (false, "abcde中e\u{301}<&\n\nZ"),
        (true, "abcde\n中e\u{301}<&\n\nZ"),
    ] {
        let r = SelectionRange::new(
            Point::new(Line(0), Column(0)),
            Point::new(Line(3), Column(5)),
            block,
        );
        let encode = |fmt| {
            let mut e = Encoder::new(fmt, colors);
            e.add(&s, r, false).unwrap();
            e.finish().unwrap()
        };
        let plain = encode("plain");
        assert_eq!(plain.text, text);
        assert!(plain.html.is_none());
        assert_eq!(
            encode("ansi").text,
            format!("\x1b[0;38;2;1;2;3;48;2;4;5;6;1;4m{text}\x1b[0m")
        );
        let html = encode("html");
        assert_eq!(html.text, text);
        let escaped = text.replace("<&", "&lt;&amp;");
        assert_eq!(
            html.html.unwrap(),
            format!(
                "<pre><span style=\"color:#010203;background:#040506;font-weight:bold;text-decoration:underline;\">{escaped}</span></pre>"
            )
        );
    }
}

#[test]
fn plain_limit_counts_utf8_bytes_and_ignores_separator_only_output() {
    let mut s = Screen::new(Size(4, 3), 0, String::new());
    let colors = Config::safe().colors;
    let r = selection::screen_range(&s);
    let mut blank = Encoder::new("plain", colors);
    blank.add(&s, r, false).unwrap();
    assert!(matches!(blank.finish(), Err(Failure::Empty)));
    s.feed("中e\u{301}".as_bytes());
    for extra in [0, 1] {
        let mut e = Encoder::new("plain", colors);
        e.out.text = "a".repeat(LIMIT - "中e\u{301}".len() + extra);
        let out = e.add(&s, r, true).and_then(|_| e.finish());
        if extra == 0 {
            let text = out.unwrap().text;
            assert_eq!(text.len(), LIMIT);
            assert!(text.ends_with("中e\u{301}"));
        } else {
            assert!(matches!(out, Err(Failure::Limit)));
        }
    }
}
