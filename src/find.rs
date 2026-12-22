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
    /// Matches passed over when the window of kept matches moved on.
    skipped: usize,
    /// The match the view last scrolled to.
    shown: Option<Point>,
}
const CAP: usize = 4096;
/// Cells kept for the status, enough for "No matches" and "1234 / 4096+".
const STATUS: u32 = 12;
impl Find {
    fn restart(&mut self, s: &Screen) {
        self.matches.clear();
        self.at = 0;
        self.resume = 0;
        self.skipped = 0;
        self.shown = None;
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
            self.skipped = 0;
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
    #[cfg(test)]
    fn batch(&mut self, s: &Screen) {
        self.batch_rows(s, 64)
    }
    fn batch_rows(&mut self, s: &Screen, rows: i32) {
        let Some(mut y) = self.scan else { return };
        let g = s.term.grid();
        y = y.max(g.topmost_line().0);
        let end = g.bottommost_line().0;
        let until = (y + rows).min(end + 1);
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
                if self.matches.len() >= CAP {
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
    /// Whether more of the scrollback remains to be searched or counted.
    pub fn pending(&self) -> bool {
        self.scan.is_some() && self.matches.len() < CAP
    }
    /// Matches that touch lines `top..=bottom`, at most 512 of them.
    pub fn visible(&self, top: i32, bottom: i32) -> impl Iterator<Item = &SelectionRange> {
        self.matches
            .iter()
            .filter(move |r| r.end.line.0 >= top && r.start.line.0 <= bottom)
            .take(512)
    }
    fn step(&mut self, forward: bool) {
        if self.matches.is_empty() {
            return;
        }
        if forward && self.at + 1 == self.matches.len() && self.scan.is_some() {
            self.skipped += self.matches.len();
            self.matches.clear();
            self.at = 0;
        } else {
            let len = self.matches.len();
            self.at = (self.at + if forward { 1 } else { len - 1 }) % len;
        }
    }
    /// Position and total for the status text, such as "3 / 6" or "12 / 40+".
    pub fn status(&self) -> Option<(usize, String)> {
        if self.matches.is_empty() {
            return None;
        }
        let total = self.skipped + self.matches.len();
        Some((
            self.skipped + self.at + 1,
            if self.scan.is_some() {
                format!("{total}+")
            } else {
                total.to_string()
            },
        ))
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
            "enter" if !f.matches.is_empty() => f.step(!self.mods.shift_key()),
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
        if f.pending() {
            // Find the first match quickly, then keep counting in larger steps.
            let rows = if f.matches.is_empty() { 64 } else { 512 };
            f.batch_rows(&self.active().screen, rows);
            self.dirty = true;
            if f.pending() {
                (self.wake)()
            }
        }
        if let Some(r) = f.hit()
            && f.shown != Some(r.start)
        {
            f.shown = Some(r.start);
            self.tab().screen.term.scroll_to_point(r.start)
        }
        self.find = Some(f)
    }
    /// The floating find box and its controls.
    pub fn find_box(&self) -> FindBox {
        let (cw, ch) = self.cell;
        let (ox, oy, _, _) = self.margins();
        let width = self.size.0 as u32 * cw;
        let w = (47 * cw).min(width);
        let h = ch + self.px(14.);
        let gap = self.px(6.);
        let covered = (h + gap) / ch + 1;
        let low = self.find.as_ref().and_then(Find::hit).is_some_and(|hit| {
            let line = hit.start.line.0 + self.active().screen.term.grid().display_offset() as i32;
            line >= 0 && (line as u32) < covered
        });
        let x = ox + width - w;
        let y = if low {
            (oy + self.size.1 as u32 * ch).saturating_sub(h + gap)
        } else {
            oy + gap
        };
        let b = ch + self.px(4.);
        let inner = y + (h - b) / 2;
        let pad = self.px(6.);
        let close = Rect(x + w - pad - b, inner, b, b);
        let down = Rect(close.0 - b, inner, b, b);
        let up = Rect(down.0 - b, inner, b, b);
        let regex = Rect(up.0 - pad - 3 * cw, inner, 3 * cw, b);
        // Later matches need more digits. A narrow window shortens the query first.
        let status = self.find.as_ref().map(|f| cells(&self.find_status(f).0));
        let room = regex.0.saturating_sub(x + 3 * pad);
        let sw = (status.unwrap_or(0).max(STATUS) * cw).min(room.saturating_sub(6 * cw));
        let status = Rect(regex.0.saturating_sub(pad + sw), inner, sw, b);
        let input = Rect(x + pad, inner, status.0.saturating_sub(x + 2 * pad), b);
        FindBox {
            outer: Rect(x, y, w, h),
            input,
            status,
            regex,
            up,
            down,
            close,
        }
    }
    /// The match position, or why there is none, and its color.
    fn find_status(&self, f: &Find) -> (String, Rgb) {
        let th = self.theme();
        if f.regex && f.pattern.is_none() {
            (self.lang.tr("Invalid", "格式錯誤").into(), th.danger)
        } else if let Some((at, total)) = f.status() {
            (format!("{at} / {total}"), th.muted)
        } else if f.query.is_empty() {
            (String::new(), th.muted)
        } else if f.scan.is_some() {
            ("…".into(), th.muted)
        } else {
            (self.lang.tr("No matches", "無符合").into(), th.danger)
        }
    }
    pub fn find_click(&mut self) {
        let b = self.find_box();
        let p = self.pointer;
        self.dirty = true;
        if !b.outer.contains(p) || b.close.contains(p) {
            self.find = None;
            return;
        }
        let Some(mut f) = self.find.take() else {
            return;
        };
        if b.regex.contains(p) {
            f.regex = !f.regex;
            f.restart(&self.active().screen)
        } else if b.up.contains(p) || b.down.contains(p) {
            f.step(b.down.contains(p))
        }
        self.find = Some(f);
        self.find_more()
    }
    /// Top left corner of the find input's caret, for the input method window.
    pub fn find_caret(&self) -> Option<(u32, u32)> {
        let f = self.find.as_ref()?;
        let b = self.find_box();
        let room = b.input.2 / self.cell.0;
        let shown = cells(&f.query).min(room.saturating_sub(2));
        Some((
            b.input.0 + self.cell.0 / 2 + shown * self.cell.0,
            b.input.1 + (b.input.3 - self.cell.1) / 2,
        ))
    }
    pub fn draw_find(&self, c: &mut Canvas) {
        let Some(f) = &self.find else { return };
        let th = self.theme();
        let b = self.find_box();
        let Rect(x, y, w, h) = b.outer;
        c.panel([x, y, w, h], self.px(7.), th.raised, th.border, th.dark);
        let small = self.px(5.);
        let Rect(ix, iy, iw, ih) = b.input;
        c.boxed([ix, iy, iw, ih], small, th.bg, th.accent);
        let room = iw / c.cw;
        if f.query.is_empty() {
            let hint = if f.regex {
                self.lang.tr("Regex", "正規表示式")
            } else {
                self.lang.tr("Find", "搜尋")
            };
            c.label(ix + c.cw / 2, iy, ih, &ellipsize(hint, room - 1), th.faint)
        } else {
            // Keep the end of a long query, where the caret is, in view.
            let max = room.saturating_sub(2) as usize;
            let mut shown = f.query.clone();
            while cells(&shown) as usize > max {
                shown.remove(0);
            }
            c.grid(ix + c.cw / 2, iy, ih, &shown, th.fg)
        }
        if let Some((cx, cy)) = self.find_caret() {
            c.rect(
                cx + 1,
                cy + self.px(2.),
                self.px(2.).max(1),
                c.ch - self.px(4.),
                th.accent,
            )
        }
        let (status, color) = self.find_status(f);
        let Rect(sx, sy, sw, sh) = b.status;
        let status = ellipsize(&status, sw / c.cw);
        c.grid(sx + sw - cells(&status) * c.cw, sy, sh, &status, color);
        let Rect(rx, ry, rw, rh) = b.regex;
        if f.regex {
            c.round(rx, ry, rw, rh, small, th.selection);
        }
        c.label(
            rx + (rw - 2 * c.cw) / 2,
            ry,
            rh,
            ".*",
            if f.regex { th.fg } else { th.muted },
        );
        let hover = |r: Rect| r.contains(self.pointer);
        for (r, kind) in [(b.up, 0), (b.down, 1), (b.close, 2)] {
            let Rect(bx, by, bw, bh) = r;
            if hover(r) {
                c.round(bx, by, bw, bh, small, th.hover)
            }
            let (cx, cy) = (bx + bw / 2, by + bh / 2);
            let s = (c.ch * 2 / 5).max(5);
            let color = if hover(r) { th.fg } else { th.muted };
            match kind {
                0 => c.chevron(cx, cy, s, true, color),
                1 => c.chevron(cx, cy, s, false, color),
                _ => c.cross(cx, cy, s * 4 / 5, color),
            }
        }
    }
}
pub struct FindBox {
    pub outer: Rect,
    pub input: Rect,
    pub status: Rect,
    pub regex: Rect,
    pub up: Rect,
    pub down: Rect,
    pub close: Rect,
}
use bar::Rect;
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
    assert_eq!(f.status().unwrap(), (1, "4096+".into()));
    f.at = 4095;
    f.step(true);
    f.batch(&s);
    assert_eq!(f.matches[0].start.line, Line(40));
    assert_eq!(f.status().unwrap().0, 4097);
}
#[test]
fn counts() {
    let mut s = Screen::new(Size(20, 10), 100, String::new());
    s.feed(b"ab\r\nab ab\r\nxx\r\nab");
    let mut f = Find {
        query: "ab".into(),
        ..Default::default()
    };
    f.restart(&s);
    while f.scan.is_some() {
        f.batch_rows(&s, 2)
    }
    assert_eq!(f.status().unwrap(), (1, "4".into()));
    f.step(false);
    assert_eq!(f.status().unwrap(), (4, "4".into()));
    assert_eq!(f.visible(0, 1).count(), 3);
}
#[cfg(target_os = "linux")]
#[test]
fn text_on_other_matches_stays_readable_and_nothing_else_changes() {
    let dir = tempfile::tempdir().unwrap();
    let script = "printf '\\033[31m█i \\033[32m█i \\033[0m█x'; exec cat";
    let mut app = App::fixture(dir.path().join("test.toml"), script);
    app.extent = PhysicalSize::new(880, 420);
    app.pump_until(|a| a.active().screen.term.grid()[Line(0)][Column(7)].c == 'x');
    let (cw, ch) = app.cell;
    let (ox, oy, _, _) = app.margins();
    let c = app.c.colors;
    let mark = app.theme().mark;
    let mut frame = vec![0; (app.extent.width * app.extent.height * 4) as usize];
    // A full block shows the text color, the corner beside "i" the background.
    let mut row = |app: &mut App| {
        app.paint(&mut frame, false);
        let at = |x: u32, y: u32| {
            let p = ((y * app.extent.width + x) * 4) as usize;
            [frame[p], frame[p + 1], frame[p + 2]]
        };
        [0, 3, 6].map(|col| {
            let x = ox + col * cw;
            (at(x + cw / 2, oy + ch / 2), at(x + 2 * cw - 1, oy))
        })
    };
    let plain = [c.ansi[1], c.ansi[2], c.foreground].map(|text| (text, c.background));
    assert_eq!(row(&mut app), plain);
    app.find = Some(Find::default());
    app.find_key("", "█i");
    let shown = row(&mut app);
    assert_eq!(shown[0], (c.ansi[1], c.selection));
    assert_eq!(shown[1], (c.background, mark));
    assert!(contrast(c.ansi[2], mark) < READABLE && contrast(shown[1].0, mark) >= READABLE);
    assert_eq!(shown[2], plain[2]);
    app.find = None;
    assert_eq!(row(&mut app), plain);
}
#[cfg(target_os = "linux")]
#[test]
fn status_fits_beside_the_query_without_overlapping() {
    let dir = tempfile::tempdir().unwrap();
    let mut app = App::fixture(dir.path().join("test.toml"), "exec cat");
    app.find = Some(Find::default());
    app.find_key("", "absent");
    let check = |app: &mut App, expected: &str, cols: &[usize]| {
        for &cols in cols {
            app.size.0 = cols;
            let b = app.find_box();
            let (status, _) = app.find_status(app.find.as_ref().unwrap());
            assert_eq!(status, expected);
            assert!(cells(&status) * app.cell.0 <= b.status.2, "{status} {cols}");
            assert!(b.input.2 >= 6 * app.cell.0 && b.input.0 > b.outer.0);
            assert!(b.input.0 + b.input.2 <= b.status.0);
            assert!(b.status.0 + b.status.2 <= b.regex.0);
        }
    };
    app.lang = Lang(true);
    check(&mut app, "無符合", &[30, 44, 80, 200]);
    app.lang = Lang(false);
    check(&mut app, "No matches", &[30, 44, 80, 200]);
    let f = app.find.as_mut().unwrap();
    let p = Point::new(Line(0), Column(0));
    f.matches = vec![SelectionRange::new(p, p, false); CAP];
    f.scan = Some(1);
    f.at = 1233;
    check(&mut app, "1234 / 4096+", &[44, 80, 200]);
    app.find.as_mut().unwrap().skipped = 3 * CAP;
    check(&mut app, "13522 / 16384+", &[44, 80, 200]);
}
