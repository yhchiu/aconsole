use super::*;
use alacritty_terminal::{
    grid::Dimensions,
    index::{Column, Line, Point},
    selection::SelectionRange,
    term::cell::LineLength,
};
#[derive(Default)]
pub struct Find {
    pub query: String,
    regex: bool,
    pattern: Option<regex::Regex>,
    resume: usize,
    scan: Option<i32>,
    matches: Vec<SelectionRange>,
    at: usize,
}
impl Find {
    fn restart(&mut self, s: &Screen) {
        self.matches.clear();
        self.at = 0;
        self.resume = 0;
        let source = if self.regex {
            self.query.clone()
        } else {
            regex::escape(&self.query)
        };
        self.pattern = regex::RegexBuilder::new(&source)
            .size_limit(MIB)
            .dfa_size_limit(MIB)
            .build()
            .ok();
        self.scan =
            (!self.query.is_empty() && self.pattern.is_some()).then_some(s.term.topmost_line().0);
    }
    pub fn invalidate(&mut self, s: &Screen) {
        if self.pattern.is_some() && !self.query.is_empty() {
            self.at = 0;
            self.matches.clear();
            self.resume = 0;
            self.scan = Some(s.term.topmost_line().0)
        }
    }
    pub fn discard_evicted(&mut self, s: &Screen) {
        if self
            .matches
            .first()
            .is_some_and(|r| r.start.line < s.term.topmost_line())
        {
            self.invalidate(s)
        }
    }
    fn batch(&mut self, s: &Screen) {
        let Some(mut y) = self.scan else { return };
        let g = s.term.grid();
        y = y.max(g.topmost_line().0);
        let end = g.bottommost_line().0;
        let until = (y + 64).min(end + 1);
        while y < until {
            let start = y;
            let mut text = String::new();
            let mut map = Vec::new();
            loop {
                let row = &g[Line(y)];
                for x in 0..row.line_length().0 {
                    let cell = &row[Column(x)];
                    if cell
                        .flags
                        .intersects(Flags::WIDE_CHAR_SPACER | Flags::LEADING_WIDE_CHAR_SPACER)
                    {
                        continue;
                    }
                    let p = Point::new(Line(y), Column(x));
                    text.push(cell.c);
                    text.extend(cell.zerowidth().unwrap_or_default());
                    map.resize(text.len(), p);
                }
                y += 1;
                if y > end
                    || !row[g.last_column()].flags.contains(Flags::WRAPLINE)
                    || text.len() >= 65536
                {
                    break;
                }
            }
            let resume = std::mem::take(&mut self.resume);
            let Some(pattern) = &self.pattern else { return };
            for m in pattern
                .find_iter(&text)
                .filter(|m| !m.is_empty() && m.start() >= resume)
            {
                if self.matches.len() >= 4096 {
                    self.resume = m.start();
                    self.scan = Some(start);
                    return;
                }
                self.matches
                    .push(SelectionRange::new(map[m.start()], map[m.end() - 1], false));
            }
        }
        self.scan = (y <= end).then_some(y)
    }
    pub fn hit(&self) -> Option<SelectionRange> {
        self.matches.get(self.at).copied()
    }
}
impl App {
    pub fn find_key(&mut self, k: &str, text: &str) {
        self.dirty = true;
        if matches!(
            k,
            "shiftleft" | "shiftright" | "controlleft" | "controlright" | "altleft" | "altright"
        ) {
            return;
        }
        let Some(mut f) = self.find.take() else {
            return;
        };
        match k {
            "escape" => return,
            "r" if self.mods.control_key() => {
                f.regex = !f.regex;
                f.restart(&self.active().screen)
            }
            "enter" if !f.matches.is_empty() => {
                if !self.mods.shift_key() && f.at + 1 == f.matches.len() && f.scan.is_some() {
                    f.matches.clear();
                    f.at = 0;
                } else {
                    f.at = (f.at
                        + if self.mods.shift_key() {
                            f.matches.len() - 1
                        } else {
                            1
                        })
                        % f.matches.len();
                }
            }
            _ => {
                if k == "backspace" {
                    f.query.pop();
                } else if !self.mods.control_key() {
                    f.query.extend(
                        text.chars()
                            .filter(|c| !c.is_control())
                            .take(1024usize.saturating_sub(f.query.len())),
                    );
                }
                f.restart(&self.active().screen);
            }
        }
        self.find = Some(f);
        self.find_more();
    }
    pub fn find_more(&mut self) {
        if self.tabs.is_empty() {
            return;
        }
        let Some(mut f) = self.find.take() else {
            return;
        };
        if f.scan.is_some() && f.matches.is_empty() {
            f.batch(&self.active().screen);
            self.dirty = true;
            if f.scan.is_some() && f.matches.is_empty() {
                (self.wake)()
            }
        }
        if let Some(r) = f.hit() {
            self.tab().screen.term.scroll_to_point(r.start)
        }
        self.find = Some(f)
    }
    pub fn find_y(&self) -> u32 {
        let top = self.margins().1;
        if self.find.as_ref().and_then(Find::hit).is_some_and(|hit| {
            hit.start.line.0 + self.active().screen.term.grid().display_offset() as i32 == 0
        }) {
            top + (self.size.1.saturating_sub(1) as u32) * self.cell.1
        } else {
            top
        }
    }
    pub fn draw_find(&self, c: &mut Canvas) {
        if let Some(f) = &self.find {
            let y = self.find_y();
            c.rect(0, y, c.width, c.ch, menu::PANEL);
            let msg = if f.regex && f.pattern.is_none() {
                self.lang.tr("Invalid regex", "正規表示式無效")
            } else if f.query.is_empty() || f.scan.is_some() {
                ""
            } else if f.matches.is_empty() {
                self.lang.tr("No matches", "找不到符合項目")
            } else {
                ""
            };
            c.text(
                c.cw,
                y,
                &format!(
                    "{}  {}  {msg}",
                    if f.regex {
                        self.lang.tr("Regex", "正規表示式")
                    } else {
                        self.lang.tr("Find", "搜尋")
                    },
                    f.query
                ),
                FG,
            )
        }
    }
}
#[test]
fn across() {
    let mut s = Screen::new(Size(4, 8), 20, String::new());
    s.feed(b"xxAbCd\r\nAb\r\nCd\r\nabcd");
    let mut f = Find {
        query: "AbCd".into(),
        ..Default::default()
    };
    f.restart(&s);
    f.batch(&s);
    assert_eq!(f.matches.len(), 1);
    assert_eq!(f.hit().unwrap().end.line, Line(1));
}
#[test]
fn patterns() {
    let mut s = Screen::new(Size(100, 100), 1, String::new());
    s.feed(&[b'x'; 9000]);
    let mut f = Find {
        query: "(".into(),
        regex: true,
        ..Default::default()
    };
    f.restart(&s);
    assert!(f.pattern.is_none());
    f.query = "x+".into();
    f.restart(&s);
    f.batch(&s);
    assert_eq!(f.matches.len(), 1);
    f.query = ".".into();
    f.restart(&s);
    f.batch(&s);
    assert_eq!(f.matches.len(), 4096);
    f.matches.clear();
    f.batch(&s);
    assert_eq!(f.matches[0].start.line, Line(40));
}
