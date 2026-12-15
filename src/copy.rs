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
    out: Output,
    fmt: &'a str,
    last: Option<Style>,
    limit: usize,
}
impl<'a> Encoder<'a> {
    pub fn new(fmt: &'a str) -> Self {
        Self {
            fmt,
            out: Output {
                text: String::new(),
                html: (fmt == "html").then(|| "<pre>".into()),
            },
            last: None,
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
        let mut fg = rgb(c.fg);
        let mut bg = rgb(c.bg);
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
                self.style(cell);
                self.push(cell.c)?;
                for &ch in cell.zerowidth().unwrap_or_default() {
                    self.push(ch)?
                }
            }
            if (y != end || !trim && y != r.end.line.0) && (r.is_block || !wrap) {
                self.push('\n')?
            }
        }
        Ok(())
    }
    pub fn finish(mut self) -> Result<Output, Failure> {
        if self.last.is_none() {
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
        let mut enc = Encoder::new(fmt);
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
        let mut enc = Encoder::new(fmt);
        enc.limit = 160;
        assert_eq!(enc.add(&s, r, false), Err(Failure::Limit));
    }
}
