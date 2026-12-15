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
    scan: Option<i32>,
    matches: Vec<SelectionRange>,
    at: usize,
}
impl Find {
    fn restart(&mut self, s: &Screen) {
        self.matches.clear();
        self.at = 0;
        self.scan = (!self.query.is_empty()).then_some(s.term.topmost_line().0);
    }
    fn batch(&mut self, s: &Screen) {
        let Some(mut y) = self.scan else { return };
        let g = s.term.grid();
        y = y.max(g.topmost_line().0);
        let end = g.bottommost_line().0;
        let until = (y + 64).min(end + 1);
        while y < until {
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
            for (i, m) in text.match_indices(&self.query) {
                self.matches
                    .push(SelectionRange::new(map[i], map[i + m.len() - 1], false));
                if self.matches.len() == 4096 {
                    self.scan = Some(y);
                    return;
                }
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
        let Some(mut f) = self.find.take() else {
            return;
        };
        match k {
            "escape" => return,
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
    pub fn draw_find(&self, c: &mut Canvas) {
        if let Some(f) = &self.find {
            let y = self.margins().1;
            c.rect(0, y, c.width, c.ch, menu::PANEL);
            let msg = if f.query.is_empty() || f.scan.is_some() {
                ""
            } else if f.matches.is_empty() {
                self.lang.tr("No matches", "找不到符合項目")
            } else {
                ""
            };
            c.text(
                c.cw,
                y,
                &format!("{}  {}  {msg}", self.lang.tr("Find", "搜尋"), f.query),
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
